use super::content::{bounds_of, Rect};
use super::{bands, gate, UNREAD};
use anyhow::{anyhow, Result};
use pdfium_render::prelude::*;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::ops::Range;
use std::sync::LazyLock;
use unicode_normalization::char::{compose, is_combining_mark};
use unicode_normalization::UnicodeNormalization;

const SOLID: usize = 5;
const LONG: usize = 8;
const SHORT_ENDING: usize = 2;
const LABEL: usize = 60;
const TONES: [char; 5] = ['\u{300}', '\u{301}', '\u{303}', '\u{309}', '\u{323}'];
const LINE_BELOW: f64 = 1.5;
const MOST_LOOSE: usize = 20_000;
const MOST_HALVES: usize = 8;
const HYPHENS: [char; 5] = ['-', '\u{2010}', '\u{2011}', '\u{2}', '\u{FFFE}'];
const UNSEEN: [char; 6] = ['\u{AD}', '\u{200B}', '\u{200C}', '\u{200D}', '\u{2060}', '\u{FEFF}'];
const IN_NUMBERS: [char; 7] = ['.', ',', '\'', '\u{2019}', '-', '/', '\u{2011}'];
const TITLES: [&str; 9] = ["mr", "mrs", "ms", "dr", "prof", "st", "ts", "ths", "bs"];
const LITTLE: &str = "about after all am an and any are as at be been but by can com date did do dr edu for from go gov had has have he her him his how htm html http https if in into \
     is it its may me mr mrs ms my name net no not of on one or org our out page pdf php she so some such than that the their them then there these they this to up us vn was we were \
     when which who will with www you anh bà bạn bị cho chị các có của do em hay hoặc không khi là một mà ngày những này năm người như ra sẽ số tháng theo thì trên trong tại tôi từ vào và về với ông đã được đến để ở";

static LITTLE_KEYS: LazyLock<HashSet<Key>> = LazyLock::new(|| LITTLE.split_whitespace().map(key_of).collect());

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
struct Key {
    base: String,
    tones: String,
}

#[derive(Clone, Copy)]
pub struct Letter {
    pub sign: char,
    tone: Option<char>,
    pub capital: bool,
    pub cell: Rect,
    pub ink: Option<Rect>,
    pub painted: bool,
    raw: usize,
}

struct Token {
    at: Range<usize>,
    running: bool,
    opens: bool,
    joined: bool,
}

#[derive(Default)]
pub struct Reading {
    pub size: (f64, f64),
    pub letters: Vec<Letter>,
    pub unknown: usize,
    tokens: Vec<Token>,
    own: usize,
    text: Vec<char>,
    twins: Vec<usize>,
}

fn is_letter(c: char) -> bool {
    c.is_alphanumeric() || ('\u{E000}'..='\u{F8FF}').contains(&c)
}

fn is_running(c: char) -> bool {
    matches!(c as u32, 0x0E00..=0x0EFF | 0x1000..=0x109F | 0x1780..=0x17FF | 0x3040..=0x30FF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF | 0x20000..=0x3FFFF)
}

fn signs_of(c: char) -> Vec<char> {
    if matches!(c as u32, 0xAC00..=0xD7AF) {
        return vec![c];
    }
    c.nfkd().flat_map(char::to_lowercase).collect()
}

fn add_mark(sign: &mut char, tone: &mut Option<char>, mark: char) -> bool {
    if TONES.contains(&mark) {
        *tone = Some(mark);
        return true;
    }
    compose(*sign, mark).map(|c| *sign = c).is_some()
}

fn key_of(text: &str) -> Key {
    let mut letters: Vec<(char, Option<char>)> = Vec::new();
    for c in text.chars().flat_map(signs_of) {
        let done = is_combining_mark(c) && letters.last_mut().is_some_and(|(s, t)| add_mark(s, t, c));
        if !done && (is_letter(c) || is_combining_mark(c)) {
            letters.push((c, None));
        }
    }
    joined_key(letters.into_iter())
}

fn joined_key(letters: impl Iterator<Item = (char, Option<char>)>) -> Key {
    let (mut base, mut tones) = (String::new(), Vec::new());
    for (sign, tone) in letters {
        base.push(sign);
        tones.extend(tone);
    }
    tones.sort_unstable();
    Key { base, tones: tones.into_iter().collect() }
}

#[derive(Default)]
struct Gap {
    signs: Vec<char>,
    soft: bool,
    line: bool,
}

impl Gap {
    fn is_broken(&self, lower: bool) -> bool {
        let Some(first) = self.signs.first() else { return false };
        let blank = |c: &char| c.is_whitespace() || c.is_control() || HYPHENS.contains(c);
        let hyphen = self.soft || HYPHENS.contains(first);
        hyphen && self.signs.iter().all(blank) && (self.line || lower || *first == '\u{2}' || *first == '\u{FFFE}')
    }

    fn may_be_broken(&self) -> bool {
        let hyphen = self.soft || self.signs.first().is_some_and(|c| HYPHENS.contains(c));
        hyphen && self.signs.iter().all(|c| c.is_whitespace() || c.is_control() || HYPHENS.contains(c))
    }

    fn ends_a_sentence(&self) -> bool {
        self.signs
            .iter()
            .rev()
            .find(|c| !c.is_whitespace() && !c.is_control() && !matches!(c, '"' | '\'' | '(' | '[' | '\u{201C}' | '\u{2018}' | '\u{AB}'))
            .is_some_and(|c| matches!(c, '.' | '!' | '?' | '\u{2026}' | '\u{3002}'))
    }
}

#[derive(Default)]
struct Reader {
    out: Reading,
    gap: Gap,
    broken: Vec<usize>,
    loose: Vec<usize>,
    starts: Vec<usize>,
}

impl Reader {
    fn between(&mut self, c: char) {
        match c {
            '\u{AD}' => self.gap.soft = true,
            c if UNSEEN.contains(&c) => {}
            c => {
                self.gap.line |= matches!(c, '\n' | '\r');
                self.gap.signs.push(c);
            }
        }
    }

    fn is_title(&self) -> bool {
        let Some(last) = self.out.tokens.last() else { return false };
        let key = self.out.key(&last.at).base;
        key.chars().count() == 1 || TITLES.contains(&key.as_str())
    }

    fn letter(&mut self, l: Letter) {
        let at = self.out.letters.len();
        let running = is_running(l.sign);
        let digit = |l: &Letter| l.sign.is_numeric();
        let before = self.out.letters.last();
        let goes_on = before.is_some_and(|p| {
            let in_number = self.gap.signs.len() == 1 && IN_NUMBERS.contains(&self.gap.signs[0]) && digit(p) && digit(&l);
            is_running(p.sign) == running && (self.gap.signs.is_empty() || in_number)
        });
        let lower = before.is_some_and(|p| l.cell[1] > (p.cell[1] + p.cell[3]) / 2.0);
        if goes_on {
            self.out.tokens.last_mut().into_iter().for_each(|t| t.at.end = at + 1);
        } else {
            let (token, after_word) = (self.out.tokens.len(), before.is_some_and(|p| !is_running(p.sign)));
            if after_word && !running && self.gap.is_broken(lower) {
                self.broken.push(token);
            } else if after_word && self.gap.may_be_broken() {
                self.loose.push(token - 1);
            }
            if !running && (before.is_none() || self.gap.line || lower) {
                self.starts.push(token);
            }
            let opens = before.is_none() || self.gap.ends_a_sentence() && !self.is_title();
            self.out.tokens.push(Token { at: at..at + 1, running, opens, joined: false });
        }
        self.out.letters.push(l);
        self.gap = Gap::default();
    }

    fn done(mut self) -> Reading {
        let joined: Vec<Token> = self
            .broken
            .iter()
            .map(|k| (&self.out.tokens[k - 1], &self.out.tokens[*k]))
            .map(|(a, b)| Token { at: a.at.start..b.at.end, running: false, opens: a.opens, joined: true })
            .collect();
        self.out.own = self.out.tokens.len();
        self.out.tokens.extend(joined);
        if self.gap.may_be_broken() && self.out.letters.last().is_some_and(|l| !is_running(l.sign)) {
            self.loose.push(self.out.own - 1);
        }
        for (a, b) in self.halves() {
            self.out.put_together(a, b);
        }
        self.out
    }

    fn halves(&self) -> Vec<(usize, usize)> {
        let cell = |k: usize| self.out.letters[k].cell;
        let mut starts: Vec<(Rect, usize)> = self.starts.iter().map(|t| (cell(self.out.tokens[*t].at.start), *t)).collect();
        starts.sort_by(|a, b| a.0[1].total_cmp(&b.0[1]));
        let mut out = Vec::new();
        for t in self.loose.iter().take(MOST_LOOSE) {
            let end = cell(self.out.tokens[*t].at.end - 1);
            let (middle, lowest) = ((end[1] + end[3]) / 2.0, end[3] + LINE_BELOW * (end[3] - end[1]));
            let below = &starts[starts.partition_point(|s| s.0[1] <= middle)..];
            out.extend(below.iter().take_while(|s| s.0[1] < lowest).filter(|s| s.0[0] <= end[2]).take(MOST_HALVES).map(|s| (*t, s.1)));
        }
        out
    }

    fn sign(&mut self, sign: char, cell: Option<Rect>, ink: Option<Rect>, painted: bool) {
        let raw = self.out.text.len();
        self.out.text.push(sign);
        let Some(cell) = cell.filter(|_| is_letter(sign) || is_combining_mark(sign)) else {
            self.between(sign);
            return;
        };
        for s in signs_of(sign) {
            let last = self.out.letters.last_mut().filter(|_| is_combining_mark(s) && self.gap.signs.iter().all(|c| c.is_whitespace()));
            if last.is_some_and(|l| add_mark(&mut l.sign, &mut l.tone, s)) {
                self.gap = Gap::default();
            } else if is_letter(s) || is_combining_mark(s) {
                self.letter(Letter { sign: s, tone: None, capital: !sign.is_lowercase() && !sign.is_numeric(), cell, ink, painted, raw });
            } else {
                self.between(s);
            }
        }
    }
}

pub fn read(page: &PdfPage) -> Result<Reading> {
    let to_shown = gate::shown_place(page)?;
    let text = page.text().map_err(|_| anyhow!(UNREAD))?;
    let place = |b: PdfRect| bounds_of(&to_shown, b.left().value as f64, b.bottom().value as f64, b.right().value as f64, b.top().value as f64);
    let mut r = Reader::default();
    r.out.size = (page.width().value as f64, page.height().value as f64);
    for c in text.chars().iter() {
        let sign = c.unicode_char().unwrap_or('\0');
        r.out.unknown += (sign == '\0' || sign == '\u{FFFD}' || has_no_meaning(&c) && !c.is_generated().unwrap_or(false)) as usize;
        let known = is_letter(sign) || is_combining_mark(sign);
        let cell = c.loose_bounds().ok().filter(|_| known).map(place);
        let ink = c.tight_bounds().ok().filter(|_| known).map(place);
        let painted = !known || !matches!(c.render_mode(), Ok(PdfPageTextRenderMode::Invisible | PdfPageTextRenderMode::InvisibleClipping));
        r.sign(sign, cell, ink, painted);
    }
    Ok(r.done())
}

pub fn typed(page: &PdfPage) -> Result<Vec<(Rect, Reading)>> {
    let to_shown = gate::shown_place(page)?;
    let size = (page.width().value as f64, page.height().value as f64);
    let value = |f: &PdfFormField| f.as_text_field().and_then(|t| t.value()).or_else(|| f.as_combo_box_field().and_then(|c| c.value()));
    let mut out = Vec::new();
    for a in page.annotations().iter().filter(|a| !a.is_hidden()) {
        let Some((text, b)) = a.as_form_field().and_then(value).zip(a.bounds().ok()) else { continue };
        let cell = bounds_of(&to_shown, b.left().value as f64, b.bottom().value as f64, b.right().value as f64, b.top().value as f64);
        let mut r = Reader::default();
        r.out.size = size;
        text.chars().for_each(|c| r.sign(c, Some(cell), None, true));
        out.push((cell, r.done()));
    }
    Ok(out)
}

fn has_no_meaning(c: &PdfPageTextChar) -> bool {
    matches!(c.has_unicode_map_error(), Ok(false))
}

impl Reading {
    fn put_together(&mut self, a: usize, b: usize) {
        let from = self.letters.len();
        for t in [a, b] {
            let at = self.tokens[t].at.clone();
            let (first, last) = (self.letters[at.start].raw, self.letters[at.end - 1].raw);
            let marks = self.text[last + 1..].iter().take_while(|c| is_combining_mark(**c)).count();
            let to = self.text.len();
            self.text.extend_from_within(first..=last + marks);
            self.text.extend(['-', '\n']);
            for k in at {
                self.letters.push(Letter { raw: to + self.letters[k].raw - first, ..self.letters[k] });
                self.twins.push(k);
            }
        }
        self.tokens.push(Token { at: from..self.letters.len(), running: false, opens: self.tokens[a].opens, joined: true });
    }

    fn once(&self) -> usize {
        self.letters.len() - self.twins.len()
    }

    pub fn original(&self, k: usize) -> usize {
        k.checked_sub(self.once()).map_or(k, |t| self.twins[t])
    }

    fn key(&self, at: &Range<usize>) -> Key {
        joined_key(self.letters[at.clone()].iter().map(|l| (l.sign, l.tone)))
    }

    fn written(&self, at: &Range<usize>) -> String {
        let Some((a, b)) = self.letters[at.clone()].first().zip(self.letters[at.clone()].last()) else { return String::new() };
        let next = self.text[b.raw + 1..].iter().take_while(|c| is_combining_mark(**c)).count();
        self.text[a.raw..=b.raw + next].iter().map(|c| if matches!(c, '\u{2}' | '\u{FFFE}') { '-' } else { *c }).filter(|c| !c.is_control() || c.is_whitespace()).collect()
    }

    fn label(&self, at: &Range<usize>) -> String {
        let mut all = String::new();
        for w in self.written(at).split_whitespace() {
            match all.strip_suffix(HYPHENS).filter(|a| a.ends_with(is_letter)).map(str::len) {
                Some(n) => all.truncate(n),
                None if !all.is_empty() => all.push(' '),
                None => {}
            }
            all.push_str(w);
        }
        let all: String = all.nfc().collect();
        match all.char_indices().nth(LABEL) {
            Some((k, _)) => format!("{}\u{2026}", all[..k].trim_end()),
            None => all,
        }
    }

    fn is_over(&self, l: &Letter, rects: &[[f64; 4]]) -> bool {
        rects.iter().any(|b| bands::is_over(&[b[0], b[1], b[0] + b[2], b[1] + b[3]], &l.ink.unwrap_or(l.cell), &l.cell, self.size))
    }

    pub fn is_all_under(&self, at: &Range<usize>, rects: &[[f64; 4]]) -> bool {
        self.letters[at.clone()].iter().all(|l| self.is_over(l, rects))
    }
}

#[derive(Clone, Debug)]
struct Sought {
    label: String,
    telling: bool,
    offered: bool,
    only_capital: bool,
}

#[derive(Default)]
pub struct Covered {
    words: BTreeMap<Key, Sought>,
    parts: BTreeMap<String, Sought>,
    solid: BTreeSet<String>,
    pub labels: Vec<String>,
}

pub struct Place {
    pub at: Range<usize>,
    pub label: String,
}

pub fn covered(pdfs: &[&[u8]], boxes: &BTreeMap<usize, Vec<[f64; 4]>>) -> Result<Covered> {
    let mut out = Covered::default();
    for pdf in pdfs {
        let doc = gate::open(pdf)?;
        for (index, rects) in boxes.iter().filter(|(_, r)| !r.is_empty()) {
            let page = gate::page_of(&doc, *index)?;
            out.take(&read(&page)?, rects);
            typed(&page)?.iter().for_each(|(_, r)| out.take(r, rects));
        }
    }
    Ok(out)
}

fn plain(text: &str) -> String {
    text.nfc().filter(|c| is_letter(*c)).flat_map(char::to_lowercase).collect()
}

impl Covered {
    fn take(&mut self, r: &Reading, rects: &[[f64; 4]]) {
        let under: Vec<bool> = r.letters.iter().map(|l| r.is_over(l, rects)).collect();
        let mut row: Vec<Range<usize>> = Vec::new();
        for t in &r.tokens {
            let n = under[t.at.clone()].iter().filter(|u| **u).count();
            if n == 0 {
                if !t.joined {
                    self.take_row(r, &std::mem::take(&mut row));
                }
                continue;
            }
            let parts: Vec<Range<usize>> = runs(&under, &t.at);
            if t.running {
                parts.iter().filter(|p| p.len() > 1).for_each(|p| self.add_part(r, p, true));
            } else {
                if n * 2 >= t.at.len() || n > 2 {
                    self.add_word(r, &t.at, t.opens);
                }
                parts.iter().filter(|p| p.len() < t.at.len() && p.len() > 2).for_each(|p| self.add_piece(r, p));
            }
            if !t.joined {
                row.extend(parts);
            }
        }
        self.take_row(r, &row);
    }

    fn sought(r: &Reading, at: &Range<usize>) -> Sought {
        let letters = &r.letters[at.clone()];
        let digit = letters.iter().any(|l| l.sign.is_numeric());
        let capital = letters[0].capital;
        let n = letters.len();
        Sought {
            label: r.label(at),
            telling: digit || capital || n >= LONG,
            offered: digit || capital || n > 2,
            only_capital: n == 2 && capital && !digit && !is_running(letters[0].sign) && letters[0].sign.is_lowercase(),
        }
    }

    fn add_word(&mut self, r: &Reading, at: &Range<usize>, opens: bool) {
        if at.len() < 2 {
            return;
        }
        let (key, mut s) = (r.key(at), Self::sought(r, at));
        let little = LITTLE_KEYS.contains(&key);
        if little && (opens || !r.letters[at.start].capital || r.letters[at.start + 1].capital) {
            return;
        }
        s.only_capital |= little;
        if !little && s.telling && at.len() >= SOLID {
            self.keep_part(key.base.clone(), s.clone());
            self.solid.insert(plain(&r.written(at)));
        }
        if at.len() >= SOLID && key.base.chars().all(char::is_alphabetic) {
            let stem = key.base.strip_suffix('s').map(|b| Key { base: b.to_string(), tones: key.tones.clone() });
            if let Some(stem) = stem.filter(|k| !LITTLE_KEYS.contains(k)) {
                self.words.entry(stem).or_insert_with(|| s.clone());
            }
        }
        if s.offered && !self.labels.iter().any(|l| key_of(l) == key) {
            self.labels.push(s.label.clone());
        }
        let (only_capital, offered) = (s.only_capital, s.offered);
        let kept = self.words.entry(key).or_insert(s);
        kept.only_capital &= only_capital;
        kept.offered |= offered;
    }

    fn add_piece(&mut self, r: &Reading, at: &Range<usize>) {
        let (key, s) = (r.key(at), Self::sought(r, at));
        if !s.telling || LITTLE_KEYS.contains(&key) {
            return;
        }
        if at.len() >= SOLID {
            self.keep_part(key.base.clone(), s.clone());
            self.solid.insert(plain(&r.written(at)));
        }
        self.words.entry(key).or_insert(s);
    }

    fn add_part(&mut self, r: &Reading, at: &Range<usize>, tell: bool) {
        let s = Self::sought(r, at);
        if tell && !self.labels.contains(&s.label) {
            self.labels.push(s.label.clone());
        }
        if at.len() >= SOLID {
            self.solid.insert(plain(&r.written(at)));
        }
        self.keep_part(r.key(at).base, s);
    }

    fn keep_part(&mut self, base: String, s: Sought) {
        self.parts.entry(base).or_insert(s);
    }

    fn take_row(&mut self, r: &Reading, row: &[Range<usize>]) {
        let Some((first, last)) = row.first().zip(row.last()) else { return };
        let tells = |at: &Range<usize>| at.len() > 1 && Self::sought(r, at).telling && !LITTLE_KEYS.contains(&r.key(at));
        let n: usize = row.iter().map(Range::len).sum();
        if row.len() < 2 || n < SOLID || !row.iter().any(tells) {
            return;
        }
        let base: String = row.iter().map(|at| r.key(at).base).collect();
        self.keep_part(base, Sought { label: r.label(&(first.start..last.end)), telling: true, offered: true, only_capital: false });
        self.solid.insert(row.iter().map(|at| plain(&r.written(at))).collect());
    }

    pub fn is_empty(&self) -> bool {
        self.words.is_empty() && self.parts.is_empty()
    }

    pub fn solid(&self) -> &BTreeSet<String> {
        &self.solid
    }

    pub fn in_text(&self, text: &str) -> Option<&str> {
        let base = key_of(text).base;
        let part = self.parts.iter().find(|(p, _)| base.contains(p.as_str())).map(|(_, s)| s.label.as_str());
        part.or_else(|| {
            let mut words = text.split(|c: char| !is_letter(c) && !is_combining_mark(c)).filter(|w| w.chars().count() > 1);
            words.find_map(|w| self.words.get(&key_of(w)).filter(|s| s.offered && (!s.only_capital || w.starts_with(char::is_uppercase)))).map(|s| s.label.as_str())
        })
    }

    fn word_like(&self, r: &Reading, t: &Token) -> Option<&Sought> {
        let key = r.key(&t.at);
        let fits = |s: &&Sought| !s.only_capital || r.letters[t.at.start].capital;
        if let Some(s) = self.words.get(&key).filter(fits) {
            return Some(s);
        }
        if !key.base.chars().all(char::is_alphabetic) {
            return None;
        }
        (1..=SHORT_ENDING).find_map(|k| {
            let cut = key.base.char_indices().rev().nth(k - 1)?.0;
            let (stem, ending) = key.base.split_at(cut);
            let n = stem.chars().count();
            let ends = n >= SOLID || n > 2 && matches!(ending, "s" | "es");
            self.words.get(&Key { base: stem.to_string(), tones: key.tones.clone() }).filter(|_| ends).filter(fits)
        })
    }

    pub fn places(&self, r: &Reading, only_offered: bool) -> Vec<Place> {
        let mut out: Vec<Place> = Vec::new();
        let (mut text, mut starts) = (String::new(), Vec::new());
        for (k, l) in r.letters.iter().enumerate() {
            starts.extend(std::iter::repeat_n(k, l.sign.len_utf8()));
            text.push(l.sign);
        }
        for (base, s) in self.parts.iter().filter(|(b, _)| !b.is_empty()) {
            for (from, found) in text.match_indices(base.as_str()) {
                let at = starts[from]..starts[from + found.len() - 1] + 1;
                if at.start < r.once() && at.end > r.once() {
                    continue;
                }
                if !only_offered {
                    out.push(Place { at, label: s.label.clone() });
                } else if let Some(at) = whole_place(r, at) {
                    out.push(Place { at, label: s.label.clone() });
                }
            }
        }
        out.sort_by_key(|p| std::cmp::Reverse(p.at.len()));
        let mut done = vec![false; r.letters.len()];
        out.retain(|p| {
            let new = p.at.clone().any(|k| !done[k]);
            done[p.at.clone()].fill(true);
            new
        });
        for t in &r.tokens {
            let Some(s) = self.word_like(r, t).filter(|s| s.offered || !only_offered) else { continue };
            if !t.at.clone().all(|k| done[k]) {
                out.push(Place { at: t.at.clone(), label: s.label.clone() });
            }
        }
        out
    }
}

fn runs(under: &[bool], at: &Range<usize>) -> Vec<Range<usize>> {
    let mut out: Vec<Range<usize>> = Vec::new();
    for k in at.clone().filter(|k| under[*k]) {
        match out.last_mut().filter(|r| r.end == k) {
            Some(r) => r.end = k + 1,
            None => out.push(k..k + 1),
        }
    }
    out
}

fn whole_place(r: &Reading, at: Range<usize>) -> Option<Range<usize>> {
    if at.start >= r.once() || r.letters[at.clone()].iter().all(|l| is_running(l.sign)) {
        return Some(at);
    }
    let own = &r.tokens[..r.own];
    let of = |k: usize| own.partition_point(|t| t.at.end <= k);
    let (first, last) = (&own[of(at.start)], &own[of(at.end - 1)]);
    let ending = &r.letters[at.end..last.at.end];
    if first.at.start == at.start && ending.len() <= SHORT_ENDING && ending.iter().all(|l| l.sign.is_alphabetic()) {
        return Some(at.start..last.at.end);
    }
    let mail = || r.text.get(r.letters[last.at.end - 1].raw + 1) == Some(&'@');
    let inside = first.at == last.at && (at.len() >= LONG || r.letters[at.start].capital || mail());
    inside.then(|| first.at.clone())
}
