use std::collections::HashMap;
use std::sync::OnceLock;
use unicode_normalization::UnicodeNormalization;

#[derive(Clone, Debug, PartialEq)]
pub enum Token {
    Key(&'static str),
    Format(&'static str),
    Algo(&'static str),
    Number(f64, String),
    Time(f64),
    Percent(f64),
    Megabytes(f64),
    Minutes(f64),
    Pixels(f64),
    Lines(u32),
    Box(u32, u32),
    Times(f64),
    Degrees(f64),
    Kilobits(f64),
    Dash,
    Break,
    Unknown,
}

#[derive(Clone, Debug)]
pub struct Item {
    pub token: Token,
    pub raw: String,
    pub start: usize,
    pub end: usize,
    pub used: bool,
}

struct Word {
    source: String,
    exact: String,
    plain: String,
    english: bool,
}

struct Piece {
    word: Word,
    number: Option<String>,
    mark: Option<char>,
    start: usize,
    end: usize,
}

const TONES: [char; 5] = ['\u{300}', '\u{301}', '\u{303}', '\u{309}', '\u{323}'];

fn word(text: &str) -> Word {
    let (mut exact, mut plain, mut tone) = (String::new(), String::new(), None);
    for c in text.nfd().flat_map(char::to_lowercase) {
        match c {
            'đ' => {
                exact.push('đ');
                plain.push('d');
            }
            c if TONES.contains(&c) => tone = Some(c),
            c if ('\u{300}'..='\u{36f}').contains(&c) => exact.push(c),
            c => {
                exact.push(c);
                plain.push(c);
            }
        }
    }
    exact.extend(tone);
    Word { source: text.to_lowercase().nfc().collect(), exact, plain, english: false }
}

impl Word {
    fn fits(&self, entry: &Word) -> bool {
        self.exact == entry.exact || (!self.english && self.exact == self.plain && self.plain == entry.plain)
    }
}

fn sounds_english(list: &[Piece]) -> bool {
    const ENGLISH: [&str; 46] = [
        "the", "this", "and", "my", "for", "of", "is", "with", "make", "them", "please", "pls", "that", "from", "into", "then", "it", "its", "all", "by", "down", "keep", "remove",
        "save", "turn", "take", "put", "get", "as", "in", "on", "i", "need", "want", "only", "just", "not", "no", "first", "last", "each", "every", "out", "off", "under", "below",
    ];
    const VIETNAMESE: [&str; 44] = [
        "cho", "giay", "anh", "nay", "roi", "thanh", "sang", "doi", "nen", "xoa", "nha", "trang", "duoi", "cai", "giup", "chuyen", "tach", "gop", "ghep", "dau", "cuoi", "phut",
        "lay", "tieng", "bo", "luu", "voi", "nhe", "tung", "moi", "mot", "chu", "hinh", "mat", "khau", "nhac", "phim", "xuong", "cat", "tu", "den", "lam", "ra", "giu",
    ];
    if list.iter().any(|p| p.word.exact != p.word.plain) {
        return false;
    }
    let count = |names: &[&str]| list.iter().filter(|p| names.contains(&p.word.plain.as_str())).count();
    let (english, vietnamese) = (count(&ENGLISH), count(&VIETNAMESE));
    english > vietnamese
}

struct Phrase {
    words: Vec<Word>,
    key: &'static str,
}

struct Table {
    by_first: HashMap<String, Vec<Phrase>>,
    english: Vec<String>,
}

fn table() -> &'static Table {
    static TABLE: OnceLock<Table> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut by_first: HashMap<String, Vec<Phrase>> = HashMap::new();
        let mut english = Vec::new();
        for line in include_str!("words.txt").lines() {
            let Some((key, phrases)) = line.split_once(" = ") else { continue };
            for phrase in phrases.split("; ") {
                let words: Vec<Word> = phrase.split_whitespace().map(word).collect();
                for w in words.iter().filter(|w| w.exact == w.plain && w.plain.len() >= 5 && w.plain.is_ascii()) {
                    english.push(w.plain.clone());
                }
                if let Some(first) = words.first() {
                    by_first.entry(first.plain.clone()).or_default().push(Phrase { words, key });
                }
            }
        }
        for list in by_first.values_mut() {
            list.sort_by_key(|p| std::cmp::Reverse(p.words.len()));
        }
        english.sort();
        english.dedup();
        Table { by_first, english }
    })
}

fn pieces(text: &str) -> Vec<Piece> {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let at = |i: usize| chars.get(i).map_or(text.len(), |c| c.0);
    let is_digit = |i: usize| chars.get(i).is_some_and(|c| c.1.is_ascii_digit());
    let is_letter = |i: usize| chars.get(i).is_some_and(|c| c.1.is_alphabetic() || ('\u{300}'..='\u{36f}').contains(&c.1));
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i].1;
        let from = i;
        if c.is_ascii_digit() {
            while is_digit(i) || (matches!(chars.get(i), Some((_, '.' | ',' | ':'))) && is_digit(i + 1)) {
                i += 1;
            }
            let raw = text[at(from)..at(i)].to_string();
            out.push(Piece { word: word(&raw), number: Some(raw), mark: None, start: at(from), end: at(i) });
        } else if is_letter(i) {
            let after_number = from > 0 && is_digit(from - 1);
            let times = matches!(c, 'x' | 'X') && is_digit(from + 1) && (from == 0 || !is_digit(from - 1));
            while times && (is_digit(i) || i == from || (matches!(chars.get(i), Some((_, '.' | ','))) && is_digit(i + 1))) {
                i += 1;
            }
            while is_letter(i) || (!after_number && is_digit(i)) || (matches!(chars.get(i), Some((_, '\'' | '’'))) && is_letter(i + 1)) {
                i += 1;
            }
            let raw: String = text[at(from)..at(i)].chars().filter(|c| !matches!(c, '\'' | '’')).collect();
            out.push(Piece { word: word(&raw), number: None, mark: None, start: at(from), end: at(i) });
        } else {
            i += 1;
            if !c.is_whitespace() {
                out.push(Piece { word: word(""), number: None, mark: Some(c), start: at(from), end: at(i) });
            }
        }
    }
    out
}

fn small_number(w: &Word) -> Option<f64> {
    const NAMES: [(&str, f64); 47] = [
        ("one", 1.0),
        ("two", 2.0),
        ("three", 3.0),
        ("four", 4.0),
        ("five", 5.0),
        ("six", 6.0),
        ("seven", 7.0),
        ("eight", 8.0),
        ("nine", 9.0),
        ("ten", 10.0),
        ("eleven", 11.0),
        ("twelve", 12.0),
        ("thirteen", 13.0),
        ("fourteen", 14.0),
        ("fifteen", 15.0),
        ("sixteen", 16.0),
        ("seventeen", 17.0),
        ("eighteen", 18.0),
        ("nineteen", 19.0),
        ("twenty", 20.0),
        ("thirty", 30.0),
        ("forty", 40.0),
        ("fifty", 50.0),
        ("sixty", 60.0),
        ("seventy", 70.0),
        ("eighty", 80.0),
        ("ninety", 90.0),
        ("một", 1.0),
        ("mốt", 1.0),
        ("hai", 2.0),
        ("ba", 3.0),
        ("bốn", 4.0),
        ("tư", 4.0),
        ("năm", 5.0),
        ("lăm", 5.0),
        ("sáu", 6.0),
        ("bảy", 7.0),
        ("bẩy", 7.0),
        ("tám", 8.0),
        ("chín", 9.0),
        ("mười", 10.0),
        ("mươi", -10.0),
        ("hundred", -100.0),
        ("trăm", -100.0),
        ("thousand", -1000.0),
        ("nghìn", -1000.0),
        ("ngàn", -1000.0),
    ];
    static WORDS: OnceLock<Vec<(Word, f64)>> = OnceLock::new();
    WORDS.get_or_init(|| NAMES.iter().map(|(n, v)| (word(n), *v)).collect()).iter().find(|(n, _)| w.fits(n)).map(|x| x.1)
}

fn spelled(list: &[Piece]) -> Option<(f64, usize)> {
    let (mut total, mut last, mut n) = (0.0f64, None::<f64>, 0);
    for p in list {
        if p.number.is_some() || p.mark.is_some() {
            break;
        }
        let Some(v) = small_number(&p.word) else { break };
        match (v < 0.0, last) {
            (true, Some(before)) => {
                let base = if total > 0.0 && -v > before { before } else { total.max(before) };
                total += base * (-v - 1.0);
            }
            (true, None) => break,
            (false, Some(before)) if before.abs() < 10.0 && last.is_some_and(|l| l > 0.0) => break,
            (false, _) => total += v,
        }
        last = Some(v);
        n += 1;
    }
    (n > 0).then_some((total, n))
}

enum Unit {
    Seconds(f64),
    Megabytes(f64),
    M,
    Percent,
    Pixels,
    Times,
    Degrees,
    P,
    K,
    Kilobits,
}

fn unit(list: &[Piece]) -> Option<(Unit, usize)> {
    let first = list.first()?;
    if let Some(c) = first.mark {
        return match c {
            '%' => Some((Unit::Percent, 1)),
            '°' => Some((Unit::Degrees, 1)),
            '×' => Some((Unit::Times, 1)),
            _ => None,
        };
    }
    const TWO: [(&str, &str, Unit); 2] = [("phần", "trăm", Unit::Percent), ("điểm", "ảnh", Unit::Pixels)];
    for (a, b, u) in TWO {
        if first.word.fits(&word(a)) && list.get(1).is_some_and(|p| p.word.fits(&word(b))) {
            return Some((u, 2));
        }
    }
    let accented = |s: &str| first.word.fits(&word(s));
    let u = match first.word.plain.as_str() {
        "s" | "sec" | "secs" | "second" | "seconds" | "giay" if first.word.exact == first.word.plain || accented("giây") => Unit::Seconds(1.0),
        "min" | "mins" | "minute" | "minutes" => Unit::Seconds(60.0),
        "phut" if accented("phút") => Unit::Seconds(60.0),
        "h" | "hour" | "hours" | "hr" | "hrs" => Unit::Seconds(3600.0),
        "gio" if accented("giờ") => Unit::Seconds(3600.0),
        "tieng" if accented("tiếng") => Unit::Seconds(3600.0),
        "mb" | "mbs" | "megabyte" | "megabytes" | "meg" | "megs" | "mega" | "mebibytes" | "mib" => Unit::Megabytes(1.0),
        "me" if accented("mê") => Unit::Megabytes(1.0),
        "kb" | "kbs" | "kilobyte" | "kilobytes" | "kib" => Unit::Megabytes(0.001),
        "ky" | "ki" if accented("ký") || accented("kí") => Unit::Megabytes(0.001),
        "gb" | "gbs" | "gigabyte" | "gigabytes" | "gig" | "gigs" | "giga" | "gib" => Unit::Megabytes(1000.0),
        "m" => Unit::M,
        "percent" | "pct" => Unit::Percent,
        "px" | "pixel" | "pixels" => Unit::Pixels,
        "x" | "times" => Unit::Times,
        "lan" if accented("lần") => Unit::Times,
        "deg" | "degs" | "degree" | "degrees" => Unit::Degrees,
        "do" if accented("độ") => Unit::Degrees,
        "p" => Unit::P,
        "k" => Unit::K,
        "kbps" | "kbit" | "kbits" => Unit::Kilobits,
        _ => return None,
    };
    Some((u, 1))
}

fn clock(raw: &str) -> Option<f64> {
    let parts: Option<Vec<f64>> = raw.split(':').map(|p| p.parse().ok()).collect();
    parts.filter(|p| p.len() > 1).map(|p| p.iter().fold(0.0, |sum, v| sum * 60.0 + v))
}

fn value(raw: &str) -> f64 {
    raw.replace(',', ".").parse().unwrap_or(f64::NAN)
}

fn format_name(plain: &str) -> Option<&'static str> {
    const NAMES: [(&str, &str); 43] = [
        ("jpg", "jpg"),
        ("jpeg", "jpg"),
        ("jpgs", "jpg"),
        ("jpegs", "jpg"),
        ("png", "png"),
        ("pngs", "png"),
        ("webp", "webp"),
        ("avif", "avif"),
        ("heic", "heic"),
        ("pdf", "pdf"),
        ("pdfs", "pdf"),
        ("ico", "ico"),
        ("bmp", "bmp"),
        ("tif", "tiff"),
        ("tiff", "tiff"),
        ("gif", "gif"),
        ("gifs", "gif"),
        ("mp4", "mp4"),
        ("mp4s", "mp4"),
        ("mov", "mov"),
        ("webm", "webm"),
        ("mkv", "mkv"),
        ("avi", "avi"),
        ("mp3", "mp3"),
        ("mp3s", "mp3"),
        ("m4a", "m4a"),
        ("wav", "wav"),
        ("wave", "wav"),
        ("flac", "flac"),
        ("ogg", "ogg"),
        ("opus", "opus"),
        ("txt", "txt"),
        ("docx", "docx"),
        ("md", "md"),
        ("markdown", "md"),
        ("html", "html"),
        ("csv", "csv"),
        ("json", "json"),
        ("yaml", "yaml"),
        ("yml", "yaml"),
        ("toml", "toml"),
        ("xlsx", "xlsx"),
        ("pptx", "pptx"),
    ];
    NAMES.iter().find(|n| n.0 == plain).map(|n| n.1)
}

fn algo(plain: &str) -> Option<&'static str> {
    Some(match plain {
        "sha256" | "sha" => "sha256",
        "sha1" => "sha1",
        "sha512" => "sha512",
        "md5" => "md5",
        _ => return None,
    })
}

fn one_slip_apart(a: &str, b: &str) -> bool {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let same = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let tail = a.iter().rev().zip(b.iter().rev()).take_while(|(x, y)| x == y).count();
    match a.len() as i64 - b.len() as i64 {
        0 => same + tail + 1 >= a.len() || (same + tail + 2 >= a.len() && a.get(same) == b.get(same + 1) && a.get(same + 1) == b.get(same)),
        1 => same + tail >= b.len(),
        -1 => same + tail >= a.len(),
        _ => false,
    }
}

fn phrase_at(list: &[Piece]) -> Option<(&'static str, usize)> {
    let first = list.first().filter(|p| p.mark.is_none())?;
    table().by_first.get(&first.word.plain)?.iter().find_map(|p| reach(&p.words, list).map(|n| (p.key, n)))
}

fn reach(words: &[Word], list: &[Piece]) -> Option<usize> {
    const PASSED_OVER: [&str; 19] = ["possibly", "it", "them", "this", "that", "these", "those", "the", "all", "my", "of", "mấy", "các", "cái", "này", "nó", "hết", "luôn", "giùm"];
    let mut at = 0;
    for (i, w) in words.iter().enumerate() {
        let mut skipped = 0;
        while !list.get(at).is_some_and(|p| p.mark.is_none() && p.word.fits(w)) {
            let small = list.get(at).is_some_and(|p| p.mark.is_none() && p.number.is_none() && PASSED_OVER.contains(&p.word.source.as_str()));
            if i == 0 || !small || skipped == 3 {
                return None;
            }
            at += 1;
            skipped += 1;
        }
        at += 1;
    }
    Some(at)
}

fn mend_typos(list: &mut [Piece]) {
    let known = table();
    for p in list.iter_mut().filter(|p| p.number.is_none() && p.mark.is_none()) {
        let w = &p.word.plain;
        if w.len() < 5 || !w.is_ascii() || p.word.exact != *w || known.english.binary_search(w).is_ok() || known.by_first.contains_key(w) || format_name(w).is_some() {
            continue;
        }
        if let Some(root) = w.strip_suffix("ing").filter(|r| r.len() >= 3) {
            let undoubled = root.char_indices().last().filter(|(at, c)| root[..*at].ends_with(*c)).map(|(at, _)| root[..at].to_string());
            let found = [root.to_string(), format!("{root}e")].into_iter().chain(undoubled).find(|r| known.by_first.contains_key(r));
            if let Some(r) = found {
                p.word = word(&r);
                continue;
            }
        }
        let mut close = known.english.iter().filter(|e| one_slip_apart(w, e));
        let nearest = match (close.next(), close.next()) {
            (Some(only), None) => Some(only),
            (Some(_), Some(_)) => known.english.iter().find(|e| e.len() == w.len() + 1 && e.starts_with(w.as_str())),
            _ => None,
        };
        if let Some(e) = nearest {
            p.word = word(e);
        }
    }
}

pub fn read(text: &str) -> Vec<Item> {
    let mut list = pieces(text);
    mend_typos(&mut list);
    if sounds_english(&list) {
        list.iter_mut().for_each(|p| p.word.english = true);
    }
    let mut out: Vec<Item> = Vec::new();
    let mut i = 0;
    while i < list.len() {
        let (token, n) = next(&list[i..], out.last().map(|o| &o.token));
        let (start, end) = (list[i].start, list[i + n - 1].end);
        i += n;
        if let (Token::Time(more), Some(Item { token: Token::Time(sum), end: until, raw, start: from, .. })) = (&token, out.last_mut()) {
            if *more < 60.0 && *sum >= 60.0 && sum.rem_euclid(60.0) == 0.0 {
                *sum += more;
                *until = end;
                *raw = text[*from..end].to_string();
                continue;
            }
        }
        out.push(Item { token, raw: text[start..end].to_string(), start, end, used: false });
    }
    let counted = |o: Option<&Item>| o.is_some_and(|o| matches!(o.token, Token::Number(..)));
    for k in 1..out.len() {
        let joins = ["and", "với", "và", "with", "&", "+", ","].contains(&out[k].raw.to_lowercase().as_str());
        let lists_pages = out[..k].iter().rev().take(9).any(|o| o.token == Token::Key("page"));
        if joins && lists_pages && counted(out.get(k - 1)) && counted(out.get(k + 1)) {
            out[k].token = Token::Key("filler");
        }
    }
    out
}

fn next(list: &[Piece], before: Option<&Token>) -> (Token, usize) {
    let first = &list[0];
    if let Some(c) = first.mark {
        return match c {
            '.' if list.get(1).is_some_and(|p| p.start == first.end && format_name(&p.word.plain).is_some()) => (Token::Key("filler"), 1),
            ',' | ';' | '.' | '!' | '?' | '+' | '&' | '\n' => (Token::Break, 1),
            '-' | '–' | '—' | '~' if list.get(1).is_some_and(|p| p.mark == Some('>')) => (Token::Key("to"), 2),
            '-' | '–' | '—' | '~' => (Token::Dash, 1),
            '→' | '>' => (Token::Key("to"), 1),
            '(' | ')' | '"' | '“' | '”' | '\'' | ':' | '/' | '«' | '»' | '…' | '=' | '*' => (Token::Key("filler"), 1),
            _ => (Token::Unknown, 1),
        };
    }
    let number = first.number.as_ref().map(|raw| (clock(raw).unwrap_or_else(|| value(raw)), 1, raw.clone())).or_else(|| spelled(list).map(|(v, n)| (v, n, v.to_string())));
    let and_a_half = |n: usize| ["and", "a", "half"].iter().enumerate().all(|(i, w)| list.get(n + i).is_some_and(|p| p.word.plain == *w));
    let number = number.map(|(v, n, raw)| if and_a_half(n) { (v + 0.5, n + 3, format!("{}", v + 0.5)) } else { (v, n, raw) });
    let phrase = phrase_at(list);
    if let Some((v, n, raw)) = number {
        let rest = &list[n..];
        let is_digits = first.number.is_some();
        let long_phrase = phrase.filter(|p| p.1 > n && !matches!(p.0, "filler"));
        if let Some((key, len)) = long_phrase {
            return (Token::Key(key), len);
        }
        if is_digits && raw.contains(':') {
            return (Token::Time(v), n);
        }
        let by = |p: &Piece| p.mark == Some('×') || p.word.plain == "x" || p.word.plain == "by";
        if let (true, Some(w), Some(h)) = (is_digits && rest.first().is_some_and(by), whole(v), rest.get(1).and_then(|p| p.number.as_ref()).and_then(|r| whole(value(r)))) {
            if w >= 16 && h >= 16 {
                let px = usize::from(matches!(unit(&rest[2..]), Some((Unit::Pixels, _))));
                return (Token::Box(w, h), n + 2 + px);
            }
        }
        if let Some((u, k)) = unit(rest) {
            let half = if rest.get(k).is_some_and(|p| p.word.fits(&word("rưỡi"))) { 1 } else { 0 };
            let total = v + 0.5 * half as f64;
            let used = n + k + half;
            return match u {
                Unit::Seconds(each) => {
                    let odd = rest.get(k).and_then(|p| p.number.as_ref()).map(|r| value(r)).filter(|s| half == 0 && each == 60.0 && *s < 60.0);
                    let alone = !matches!(rest.get(k + 1..).and_then(unit), Some((Unit::Megabytes(_) | Unit::Percent | Unit::Pixels | Unit::P | Unit::Times, _)));
                    match odd.filter(|_| alone) {
                        Some(s) => {
                            let named = usize::from(matches!(rest.get(k + 1..).and_then(unit), Some((Unit::Seconds(_), _))));
                            (Token::Time(v * 60.0 + s), used + 1 + named)
                        }
                        None => (Token::Time(total * each), used),
                    }
                }
                Unit::Megabytes(each) => (Token::Megabytes(total * each), used),
                Unit::M => match rest.get(k).and_then(|p| p.number.as_ref()).map(|r| value(r)).filter(|s| *s < 60.0) {
                    Some(s) => (Token::Time(v * 60.0 + s), n + k + 1 + usize::from(rest.get(k + 1).is_some_and(|p| p.word.plain == "s"))),
                    None => (Token::Minutes(v), used),
                },
                Unit::Percent => (Token::Percent(total), used),
                Unit::Pixels => (Token::Pixels(v), used),
                Unit::Times => (Token::Times(total), used),
                Unit::Degrees => (Token::Degrees(v), used),
                Unit::P => match whole(v).filter(|h| *h >= 100) {
                    Some(h) => (Token::Lines(h), used),
                    None => (Token::Time(v * 60.0), used),
                },
                Unit::K => match v as u32 {
                    8 => (Token::Lines(4320), used),
                    4 => (Token::Lines(2160), used),
                    2 => (Token::Lines(1440), used),
                    32.. => (Token::Kilobits(v), used),
                    _ => (Token::Unknown, used),
                },
                Unit::Kilobits => (Token::Kilobits(v), used),
            };
        }
        let counts = matches!(before, Some(Token::Key("page" | "width" | "height" | "first" | "last")) | Some(Token::Dash))
            || rest.first().is_some_and(|p| matches!(p.word.plain.as_str(), "trang" | "page" | "pages"));
        if is_digits || counts {
            return (Token::Number(v, raw), n);
        }
    }
    let named = |w: &str| first.word.fits(&word(w));
    let article = usize::from(list.get(1).is_some_and(|p| matches!(p.word.plain.as_str(), "a" | "an")));
    if named("nửa") || named("half") {
        if let Some((Unit::Seconds(each), k)) = list.get(1 + article..).and_then(unit).filter(|u| !matches!(u.0, Unit::Seconds(1.0))) {
            return (Token::Time(each / 2.0), 1 + article + k);
        }
    }
    let beside_edge = matches!(before, Some(Token::Key("first" | "last"))) || list.get(1).is_some_and(|p| ["đầu", "cuối"].iter().any(|w| p.word.fits(&word(w))));
    if beside_edge && first.number.is_none() {
        if let Some((Unit::Seconds(each), k)) = unit(list).filter(|u| !matches!(u.0, Unit::Seconds(1.0))) {
            return (Token::Time(each), k);
        }
    }
    if let Some((key, n)) = phrase {
        return (if key == "break" { Token::Break } else { Token::Key(key) }, n);
    }
    if named("giây") || named("phút") || matches!(first.word.plain.as_str(), "second" | "minute") {
        let skip = usize::from(list.get(1).is_some_and(|p| p.word.fits(&word("thứ"))));
        if let Some(raw) = list.get(1 + skip).and_then(|p| p.number.as_ref()) {
            let each = if first.word.plain.starts_with(['g', 's']) { 1.0 } else { 60.0 };
            return (Token::Time(clock(raw).unwrap_or_else(|| value(raw) * each)), 2 + skip);
        }
    }
    let plain = first.word.plain.as_str();
    if plain == "x" {
        if let Some(raw) = list.get(1).and_then(|p| p.number.as_ref()) {
            return (Token::Times(value(raw)), 2);
        }
    }
    if let Some(n) = plain.strip_prefix('x').and_then(|n| n.replace(',', ".").parse::<f64>().ok()) {
        return (Token::Times(n), 1);
    }
    if first.word.exact == first.word.plain {
        if let Some(f) = format_name(plain) {
            return (Token::Format(f), 1);
        }
        if let Some(a) = algo(plain) {
            let split = list.get(if list.get(1).is_some_and(|p| p.mark == Some('-')) { 2 } else { 1 }).and_then(|p| p.number.as_deref());
            let dash = usize::from(list.get(1).is_some_and(|p| p.mark == Some('-')));
            return match (plain, split) {
                ("sha", Some("256")) => (Token::Algo("sha256"), 2 + dash),
                ("sha", Some("1")) => (Token::Algo("sha1"), 2 + dash),
                ("sha", Some("512")) => (Token::Algo("sha512"), 2 + dash),
                _ => (Token::Algo(a), 1),
            };
        }
    }
    (Token::Unknown, 1)
}

fn whole(v: f64) -> Option<u32> {
    (v.fract() == 0.0 && (1.0..=100_000.0).contains(&v)).then_some(v as u32)
}
