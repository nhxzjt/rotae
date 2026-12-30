use super::read::{read, Item, Token};
use crate::engines::{Action, Level};
use Token::*;

#[derive(Clone, Debug)]
pub enum Want {
    Do(Action),
    To(&'static str),
    Shrink(Level),
    Text { copy: bool },
    Subtitles { burn: bool },
    Pictures,
    Lock,
    Unlock,
    OnePdf,
}

#[derive(Default, Debug)]
pub struct Heard {
    pub wants: Vec<Want>,
    pub unknown: Vec<String>,
    pub problems: Vec<String>,
}

#[derive(Clone)]
pub struct About {
    pub exts: Vec<String>,
    pub image: bool,
    pub video: bool,
    pub audio: bool,
    pub pdf: bool,
    pub office: bool,
    pub archive: bool,
    pub text: bool,
    pub many: bool,
}

pub const TO_THE_END: f64 = 1e9;
const HOW_FAST: &str = "How fast? Write for example \"2x\" or \"0.5x\"";
const WHICH_PART: &str = "Which part? Write for example \"from 1:20 to 2:00\" or \"keep the first 30 seconds\"";
const HOW_BIG: &str = "How big? Write for example \"50%\", \"1920 wide\" or \"under 2 MB\"";
const HOW_FAR: &str = "Turn it how far? Write 90, 180 or 270 degrees";
const TO_WHAT: &str = "Convert it to what? Write for example \"to JPG\"";

fn take_quoted(text: &str) -> (String, Option<String>) {
    for (open, close) in [('"', '"'), ('“', '”'), ('«', '»'), ('‘', '’')] {
        let Some(a) = text.find(open) else { continue };
        let from = a + open.len_utf8();
        let Some(b) = text[from..].find(close).map(|b| from + b) else { continue };
        let inside = text[from..b].trim();
        if !inside.is_empty() {
            return (format!("{} , {}", &text[..a], &text[b + close.len_utf8()..]), Some(inside.to_string()));
        }
    }
    (text.to_string(), None)
}

fn stamp_text(text: &str, items: &mut [Item], at: usize) -> String {
    let stop = (at + 1..items.len()).find(|&i| items[i].token == Break && !joined(text, items, i)).unwrap_or(items.len());
    let lead = [
        "with",
        "saying",
        "says",
        "that says",
        "which says",
        "text",
        "the text",
        "word",
        "the word",
        "words",
        "the words",
        "reading",
        "là",
        "chữ",
        "có chữ",
        "ghi",
        "nội dung",
        "dòng chữ",
        "bằng chữ",
        "it",
        "them",
        "this",
        "these",
        "on it",
        "on them",
        "of",
    ];
    let small = |i: &Item| matches!(i.token, Key("filler" | "images" | "documents" | "to" | "videos" | "keep" | "pdf_text" | "page" | "every") | Format("pdf"));
    let mut from = at + 1;
    while from < stop
        && (small(&items[from]) || lead.iter().any(|l| l.eq_ignore_ascii_case(&items[from].raw.to_lowercase())) || matches!(items[from].token, Key("extract_images")))
        && !shouted(&items[from].raw)
    {
        from += 1;
    }
    let mut to = stop;
    if let Some(again) = (from + 1..stop).find(|&i| is(&items[i].token, "watermark")) {
        to = again;
        let link = |i: &Item| {
            matches!(i.token, Key("to" | "filler" | "images")) || ["as", "làm", "on", "it", "across", "over", "onto", "every", "all"].contains(&i.raw.to_lowercase().as_str())
        };
        while to > from + 1 && link(&items[to - 1]) {
            to -= 1;
        }
    }
    for i in (from + 1..to).rev() {
        let edge = matches!(items[i].token, Key("to")) || ["on", "onto", "across", "in", "lên", "vào", "trên", "cho"].contains(&items[i].raw.to_lowercase().as_str());
        if edge && items[i + 1..to].iter().all(small) && i + 1 < to {
            to = i;
        }
    }
    items[at..stop].iter_mut().for_each(|i| i.used = true);
    if from >= to {
        return String::new();
    }
    text[items[from].start..items[to - 1].end].trim().to_string()
}

fn shouted(raw: &str) -> bool {
    raw.chars().count() > 1 && raw.chars().any(char::is_alphabetic) && raw.chars().all(|c| !c.is_lowercase())
}

fn joined(text: &str, items: &[Item], i: usize) -> bool {
    let mark = items[i].raw.as_str();
    matches!(mark, "." | "&" | "+") && text[items[i].end..].starts_with(|c: char| !c.is_whitespace()) || (shouted(mark) && mark.chars().count() > 1)
}

pub fn hear(text: &str, about: &About) -> Heard {
    let (open, quoted) = take_quoted(text);
    let mut items = read(&open);
    let mut heard = Heard::default();
    if let Some(at) = items.iter().rposition(|i| is(&i.token, "cancel")) {
        items.drain(..=at);
        if !items.iter().any(|i| does(i) || matches!(i.token, Format(_) | Megabytes(_) | Box(..) | Lines(_) | Percent(_))) {
            heard.problems.push("Nothing will be done, then".into());
            return heard;
        }
    }
    if let Some(at) = items.iter().position(|i| i.token == Key("watermark")) {
        let said = match quoted {
            Some(q) => {
                items[at].used = true;
                q
            }
            None => stamp_text(&open, &mut items, at),
        };
        heard.wants.push(Want::Do(Action::Watermark { text: said }));
        items[at].token = Key("stamped");
        items[at].used = true;
    } else if let Some(q) = quoted {
        heard.unknown.push(q);
    }
    let stamped = std::mem::take(&mut heard.wants);
    let has = |k: &str| items.iter().any(|i| is(&i.token, k) && !i.used);
    let whole = Whole {
        sized: items.iter().any(|i| matches!(i.token, Megabytes(_))),
        zip: has("zip"),
        subtitles: has("subtitles") || has("burn_subs") || has("burn") && about.many,
        merge: has("merge"),
        shrink: has("compress") || has("under"),
        film: items.iter().any(|i| matches!(i.token, Format("mp4" | "mov" | "webm" | "mkv" | "avi"))),
        acts: items.iter().filter(|i| does(i) || matches!(i.token, Format(_))).count() > 0,
        each: about.many.then(|| items.iter().find_map(|i| if let Time(t) = i.token { Some(t) } else { None })).flatten(),
        about,
    };
    if about.image && !about.video && !about.audio && whole.each.is_some() {
        items.iter_mut().filter(|i| matches!(i.token, Time(_) | Key("every"))).for_each(|i| i.used = true);
    }
    if about.image && !about.video && !about.audio {
        items.iter_mut().filter(|i| is(&i.token, "trim") && i.raw.to_lowercase().starts_with("cut out")).for_each(|i| i.token = Key("remove_bg"));
    }
    let mut from = 0;
    let mut reversed = false;
    while from < items.len() {
        let to = (from..items.len()).find(|&i| items[i].token == Break || i > from && is(&items[i].token, "but_first")).unwrap_or(items.len());
        let before = heard.wants.len();
        let opens = from + items[from..to].iter().take_while(|i| is(&i.token, "filler")).count();
        let jumps = opens < to && is(&items[opens].token, "but_first");
        if jumps {
            items[opens].used = true;
        }
        let clause = &mut items[from..to];
        let after = clause.iter().position(|i| i.token == Key("after"));
        let split = after.filter(|&a| clause[..a].iter().any(does) && clause[a..].iter().any(does));
        match split {
            Some(a) => {
                let (first, second) = clause.split_at_mut(a);
                second[0].used = true;
                Clause::new(second, &whole, &mut heard).hear();
                Clause::new(first, &whole, &mut heard).hear();
            }
            None => {
                Clause::new(clause, &whole, &mut heard).hear();
            }
        }
        if clause_is_stamp(&items[from..to]) {
            heard.wants.splice(before..before, stamped.iter().cloned());
            reversed = true;
        }
        if jumps {
            let added = heard.wants.len() - before;
            heard.wants.rotate_right(added);
        }
        from = if to < items.len() && items[to].token == Break { to + 1 } else { to };
    }
    if !reversed {
        heard.wants.extend(stamped);
    }
    if heard.wants.iter().any(|w| matches!(w, Want::Text { copy: false })) {
        heard.wants.retain(|w| !matches!(w, Want::Text { copy: true }));
    }
    let strongest = heard.wants.iter().rposition(|w| matches!(w, Want::Shrink(Level::High | Level::Low))).or(heard.wants.iter().rposition(|w| matches!(w, Want::Shrink(_))));
    let mut at = 0;
    heard.wants.retain(|w| {
        at += 1;
        !matches!(w, Want::Shrink(_)) || Some(at - 1) == strongest
    });
    if heard.wants.iter().filter(|w| matches!(w, Want::Do(Action::PickPages { .. }))).count() > 1 {
        heard.problems.push("Name all the pages in one go, for example \"remove pages 2, 5\"".into());
    }
    let answered = |p: &String| {
        heard.wants.iter().any(|w| match w {
            Want::Do(Action::Speed { .. }) => p == HOW_FAST,
            Want::Do(Action::Trim { .. }) => p == WHICH_PART,
            Want::Do(Action::Fit { .. } | Action::Resize { .. } | Action::TargetSize { .. }) => p == HOW_BIG,
            Want::Do(Action::Rotate { .. }) => p == HOW_FAR,
            Want::To(_) => p == TO_WHAT,
            _ => false,
        })
    };
    let open_questions: Vec<String> = heard.problems.iter().filter(|p| !answered(p)).cloned().collect();
    heard.problems = open_questions;
    let mut unknown: Vec<(usize, String)> = Vec::new();
    for i in items.iter().filter(|i| !i.used && !matches!(i.token, Break | Dash)) {
        match unknown.last_mut() {
            Some((end, said)) if open[*end..i.start].trim().is_empty() => {
                *said = format!("{said} {}", i.raw);
                *end = i.end;
            }
            _ => unknown.push((i.end, i.raw.clone())),
        }
    }
    heard.unknown.extend(unknown.into_iter().map(|u| u.1));
    heard
}

fn clause_is_stamp(items: &[Item]) -> bool {
    items.iter().any(|i| i.token == Key("stamped"))
}

fn does(i: &Item) -> bool {
    matches!(
        i.token,
        Key("convert"
            | "compress"
            | "resize"
            | "rotate"
            | "flip"
            | "clean"
            | "extract_audio"
            | "mute"
            | "trim"
            | "denoise"
            | "normalize"
            | "subtitles"
            | "merge"
            | "split"
            | "zip"
            | "remove_bg"
            | "blur_faces"
            | "upscale"
            | "drop"
            | "watermark"
            | "stamped")
    )
}

struct Whole<'a> {
    sized: bool,
    zip: bool,
    subtitles: bool,
    merge: bool,
    shrink: bool,
    acts: bool,
    film: bool,
    each: Option<f64>,
    about: &'a About,
}

struct Clause<'a> {
    items: &'a mut [Item],
    whole: &'a Whole<'a>,
    heard: &'a mut Heard,
    counted: Vec<bool>,
    places: Vec<usize>,
}

fn is(token: &Token, key: &str) -> bool {
    matches!(token, Key(k) if *k == key)
}

impl<'a> Clause<'a> {
    fn new(items: &'a mut [Item], whole: &'a Whole<'a>, heard: &'a mut Heard) -> Self {
        let counted = items.iter().map(|i| i.used).collect();
        Self { items, whole, heard, counted, places: vec![] }
    }

    fn push(&mut self, w: Want) {
        let fresh = (0..self.items.len()).filter(|&i| self.items[i].used && !self.counted[i]).min();
        self.counted = self.items.iter().map(|i| i.used).collect();
        self.places.push(fresh.unwrap_or(usize::MAX));
        self.heard.wants.push(w);
    }

    fn in_spoken_order(&mut self) {
        let from = self.heard.wants.len() - self.places.len();
        let mut said: Vec<(usize, Want)> = self.places.drain(..).zip(self.heard.wants.drain(from..)).collect();
        said.sort_by_key(|s| s.0);
        self.heard.wants.extend(said.into_iter().map(|s| s.1));
    }

    fn has(&self, key: &str) -> bool {
        self.find(key).is_some()
    }

    fn find(&self, key: &str) -> Option<usize> {
        self.items.iter().position(|i| !i.used && is(&i.token, key))
    }

    fn eat(&mut self, key: &str) -> bool {
        let found = self.find(key);
        for i in self.items.iter_mut().filter(|i| is(&i.token, key)) {
            i.used = true;
        }
        found.is_some()
    }

    fn pull<T>(&mut self, pick: impl Fn(&Token) -> Option<T>) -> Option<T> {
        let i = self.items.iter().position(|i| !i.used && pick(&i.token).is_some())?;
        self.items[i].used = true;
        pick(&self.items[i].token)
    }

    fn act(&mut self, a: Action) {
        self.push(Want::Do(a));
    }

    fn problem(&mut self, p: &str) {
        self.heard.problems.push(p.to_string());
    }

    fn hear(mut self) {
        self.refusals();
        self.taken_away();
        self.pages();
        self.times();
        self.sizes();
        self.turns();
        self.speeds();
        self.formats();
        self.sound_alone();
        self.cleaned_sound();
        self.plain_verbs();
        self.leftovers();
        self.in_spoken_order();
    }

    fn refusals(&mut self) {
        while let Some(i) = self.find("not") {
            self.items[i].used = true;
            let next = (i + 1..self.items.len().min(i + 4)).find(|&k| does(&self.items[k]) || matches!(self.items[k].token, Key("speed" | "slow" | "protect" | "encrypt")));
            if let Some(k) = next {
                self.items[k].used = true;
                self.items[i..k].iter_mut().for_each(|x| x.used = true);
            }
        }
    }

    fn pages(&mut self) {
        let Some(at) = self.find("page") else { return };
        let number = |t: &Token| matches!(t, Number(..));
        let beside = |s: &Self, i: usize| s.items.get(i).is_some_and(|x| !x.used && number(&x.token));
        let numbered = self.items.iter().any(|i| !i.used && number(&i.token));
        let named_twice = self.items.iter().filter(|i| is(&i.token, "page")).count() > 1;
        let edge_at = self.find("first").or(self.find("last"));
        if let (true, Some(e)) = (named_twice, edge_at) {
            let count_before = e > 0 && number(&self.items[e - 1].token) || self.items.get(e + 1).is_some_and(|x| number(&x.token));
            let explained = self.items[e..].iter().any(|x| number(&x.token));
            if explained && !count_before {
                self.items[e].used = true;
            }
        }
        let ends = self.has("first") || self.has("last");
        if !self.whole.about.pdf || !(numbered || ends) {
            return;
        }
        let mut list: Vec<String> = Vec::new();
        let count = (at > 0 && beside(self, at - 1)).then(|| at - 1).or_else(|| (at > 1 && beside(self, at - 2)).then(|| at - 2));
        let edge = if self.eat("first") {
            Some(true)
        } else if self.eat("last") {
            Some(false)
        } else {
            None
        };
        let ahead = self.items[at + 1..].iter().any(|x| !x.used && number(&x.token));
        match (edge, count) {
            (Some(first), Some(c)) => {
                let Number(n, _) = self.items[c].token else { return };
                self.items[c].used = true;
                list.push(if first { format!("1-{n}") } else { format!("-{n}--1") });
            }
            (Some(first), None) if !ahead => list.push(if first { "1".into() } else { "-1".into() }),
            _ => {
                let mut open = false;
                for i in 0..self.items.len() {
                    match self.items[i].token.clone() {
                        Number(_, raw) => {
                            self.items[i].used = true;
                            match (open, list.last_mut()) {
                                (true, Some(last)) => {
                                    *last = format!("{last}-{raw}");
                                    open = false;
                                }
                                _ => list.push(raw),
                            }
                        }
                        Dash | Key("to" | "until") if !list.is_empty() && self.items[i + 1..].iter().any(|x| number(&x.token)) => {
                            self.items[i].used = true;
                            open = true;
                        }
                        Key("onwards") if !list.is_empty() => {
                            self.items[i].used = true;
                            if let Some(last) = list.last_mut() {
                                *last = format!("{last}--1");
                            }
                        }
                        Key("page" | "from") => self.items[i].used = true,
                        _ => {}
                    }
                }
                if edge == Some(false) {
                    list.push("-1".into());
                }
            }
        }
        self.eat("page");
        self.eat("from");
        if self.has("rotate") || self.has("page_numbers") {
            self.eat("rotate");
            self.eat("page_numbers");
            self.pull(|t| if let Degrees(d) = t { Some(*d) } else { None });
            return self.problem("Turning or numbering only some pages is done in the Pages window");
        }
        let told = self.has("drop") || self.has("keep") || self.has("trim");
        let drop = self.eat("drop");
        self.eat("keep");
        self.eat("trim");
        if let (false, Some(Want::Do(Action::PickPages { list: before, .. }))) = (told, self.heard.wants.last_mut()) {
            *before = format!("{before},{}", list.join(","));
            return;
        }
        self.act(Action::PickPages { list: list.join(","), drop });
    }

    fn times(&mut self) {
        let about = self.whole.about;
        if !(about.video || about.audio) {
            return;
        }
        if !self.whole.shrink || self.has("trim") || self.has("first") || self.has("last") {
            for i in self.items.iter_mut() {
                if let Minutes(m) = i.token {
                    i.token = Time(m * 60.0);
                }
            }
        }
        let cuts = self.has("trim") || self.has("keep") || self.has("drop") || self.has("from") || self.has("after") || self.has("until");
        if cuts {
            for k in 0..self.items.len() {
                let near = |i: Option<usize>| i.and_then(|i| self.items.get(i)).is_some_and(|x| matches!(x.token, Dash | Key("from" | "until" | "to" | "second")));
                if let Number(v, _) = self.items[k].token {
                    if near(k.checked_sub(1)) || near(Some(k + 1)) {
                        self.items[k].token = Time(v);
                    }
                }
            }
        }
        if self.has("every") || self.has("frames") || self.has("slideshow") || self.has("thumbnail") {
            return;
        }
        let spans: Vec<usize> = (0..self.items.len()).filter(|&i| !self.items[i].used && matches!(self.items[i].token, Time(_))).collect();
        let at = |s: &Self, i: usize| if let Time(t) = s.items[i].token { t } else { 0.0 };
        let (first, last) = (self.has("first"), self.has("last"));
        let away = |i: &Item| ["off", "đi", "away"].contains(&i.raw.to_lowercase().as_str());
        let drop = self.has("drop") || self.has("trim") && (first || last) && !self.has("keep") && self.items.iter().any(away);
        let only_cut = self.has("trim") && !self.has("keep") && !self.has("to");
        let made = match spans.as_slice() {
            [] => return,
            [a] => {
                let t = at(self, *a);
                match (first, last) {
                    (true, false) | (false, true) if !drop && (only_cut || self.nothing_said()) => {
                        self.finish_times(&spans);
                        return self.problem("Keep that part or take it out? Write \"keep\" or \"remove\"");
                    }
                    (true, false) if drop => (t, TO_THE_END),
                    (true, false) => (0.0, t),
                    (false, true) if drop => (0.0, -t),
                    (false, true) => (-t, TO_THE_END),
                    _ => {
                        let back = |k: &str| self.items[..*a].iter().rev().take(2).any(|x| is(&x.token, k));
                        let onwards = self.has("onwards");
                        if back("until") || back("before") {
                            if drop {
                                (t, TO_THE_END)
                            } else {
                                (0.0, t)
                            }
                        } else if back("from") || back("after") || onwards {
                            if drop {
                                (0.0, t)
                            } else {
                                (t, TO_THE_END)
                            }
                        } else if back("to") || self.has("keep") || self.has("under") {
                            (0.0, t)
                        } else if self.has("trim") || drop {
                            self.finish_times(&spans);
                            return self.problem(WHICH_PART);
                        } else {
                            return;
                        }
                    }
                }
            }
            [a, b] => {
                let (from, to) = (at(self, *a), at(self, *b));
                if drop && !self.has("trim") && !self.has("keep") {
                    if from == 0.0 {
                        (to, TO_THE_END)
                    } else {
                        self.finish_times(&spans);
                        return self.problem("Taking a piece out of the middle is not possible in one go: keep the part before it and the part after it, then merge them");
                    }
                } else if to <= from {
                    self.finish_times(&spans);
                    return self.problem("The end has to be after the start");
                } else {
                    (from, to)
                }
            }
            _ => {
                self.finish_times(&spans);
                return self.problem("One part at a time, please: a start and an end");
            }
        };
        self.finish_times(&spans);
        self.act(Action::Trim { start: made.0, end: made.1 });
    }

    fn nothing_said(&self) -> bool {
        !self.whole.acts && !self.items.iter().any(|i| does(i) || matches!(i.token, Format(_) | Key("keep" | "to" | "from" | "until" | "speed" | "slow")))
    }

    fn finish_times(&mut self, spans: &[usize]) {
        spans.iter().for_each(|&i| self.items[i].used = true);
        for k in ["trim", "keep", "drop", "from", "until", "after", "before", "onwards", "first", "last"] {
            self.eat(k);
        }
        self.items.iter_mut().filter(|i| i.token == Dash).for_each(|i| i.used = true);
    }

    fn sizes(&mut self) {
        let about = self.whole.about;
        if !(about.video || about.audio) || self.whole.shrink {
            for i in self.items.iter_mut() {
                if let Minutes(m) = i.token {
                    i.token = Megabytes(m);
                }
            }
        }
        let from = self.find("from");
        if let Some(i) = from.filter(|&i| matches!(self.items.get(i + 1).map(|x| &x.token), Some(Megabytes(_) | Box(..) | Lines(_)))) {
            self.items[i].used = true;
            self.items[i + 1].used = true;
        }
        if let Some(mb) = self.pull(|t| if let Megabytes(m) = t { Some(*m) } else { None }) {
            self.eat("compress");
            self.eat("resize");
            self.eat("keep");
            self.eat("under");
            if mb <= 0.0 {
                return self.problem("The size limit has to be more than zero");
            }
            self.act(Action::TargetSize { mb });
        }
        if let Some((w, h)) = self.pull(|t| if let Box(w, h) = t { Some((*w, *h)) } else { None }) {
            self.sized_by();
            self.act(Action::Fit { width: w, height: h });
        }
        if let Some(h) = self.pull(|t| if let Lines(h) = t { Some(*h) } else { None }) {
            self.sized_by();
            self.act(Action::Fit { width: 0, height: h });
        }
        self.sides();
        self.shares();
    }

    fn sized_by(&mut self) {
        for k in ["resize", "keep", "width", "height", "horizontally", "vertically"] {
            self.eat(k);
        }
    }

    fn sides(&mut self) {
        let about = self.whole.about;
        if !(about.image || about.video) {
            return;
        }
        let side = |t: &Token| match t {
            Pixels(v) => Some(*v),
            Number(v, _) if *v >= 100.0 => Some(*v),
            _ => None,
        };
        let turning = self.has("rotate") || self.has("flip");
        let named = |s: &Self, i: usize| {
            let look = |k: Option<usize>| {
                k.and_then(|k| s.items.get(k)).and_then(|x| match x.token {
                    Key("width") => Some(true),
                    Key("height") => Some(false),
                    Key("horizontally") if !turning => Some(true),
                    Key("vertically") if !turning => Some(false),
                    _ => None,
                })
            };
            look(Some(i + 1)).or(look(i.checked_sub(1))).or(look(i.checked_sub(2)))
        };
        let (mut w, mut h) = (0, 0);
        for i in 0..self.items.len() {
            let Some(v) = side(&self.items[i].token).filter(|_| !self.items[i].used) else { continue };
            let bare = matches!(self.items[i].token, Number(..));
            let which = named(self, i);
            if bare && which.is_none() && !self.has("resize") {
                continue;
            }
            self.items[i].used = true;
            if bare && which.is_none() && about.image {
                self.sized_by();
                return self.problem("Is that the width or the height? Write for example \"1080 wide\"");
            }
            if which.unwrap_or(true) {
                w = v as u32;
            } else {
                h = v as u32;
            }
        }
        if w > 0 || h > 0 {
            self.sized_by();
            self.eat("compress");
            self.act(Action::Fit { width: w, height: h });
        }
    }

    fn shares(&mut self) {
        let about = self.whole.about;
        if !about.image || self.has("speed") || self.has("slow") {
            return;
        }
        let said = self.pull(|t| if let Percent(p) = t { Some(*p) } else { None });
        if said.is_some() {
            self.eat("half");
        }
        let word = if said.is_none() && !self.has("upscale") {
            if self.eat("half") {
                Some(50.0)
            } else if self.eat("quarter") {
                Some(25.0)
            } else {
                None
            }
        } else {
            None
        };
        let Some(p) = said.or(word) else { return };
        let by = self.eat("by") || self.items.iter().any(|i| i.raw.eq_ignore_ascii_case("smaller"));
        if self.has("compress") && !self.has("resize") && !self.has("to") && !by && said.is_some() {
            self.eat("compress");
            return self.problem("Smaller in pixels or in megabytes? Write \"resize to 50%\" or \"under 2 MB\"");
        }
        self.sized_by();
        self.eat("compress");
        let p = if by { 100.0 - p } else { p };
        if p == 200.0 || p == 400.0 {
            return self.act(Action::Upscale { scale: p as u32 / 100 });
        }
        if !(1.0..100.0).contains(&p) {
            return self.problem("Making a picture bigger is \"upscale 2x\" or \"upscale 4x\"");
        }
        self.act(Action::Resize { value: p.round() as u32 });
    }

    fn turns(&mut self) {
        let degrees = self.pull(|t| if let Degrees(d) = t { Some(*d) } else { None });
        let turned = self.has("rotate");
        let over = self.has("upside_down");
        let quarter = |t: &Token| if let Number(v @ (90.0 | 180.0 | 270.0), _) = t { Some(*v) } else { None };
        let degrees = degrees.or_else(|| if self.has("flip") { self.pull(quarter) } else { None });
        if degrees.is_some() && !self.has("vertically") && !self.has("horizontally") {
            self.eat("flip");
        }
        if self.has("flip") {
            self.eat("flip");
            self.eat("rotate");
            let v = self.eat("vertically") || over;
            self.eat("upside_down");
            self.eat("horizontally");
            self.eat("left");
            self.eat("right");
            return self.act(Action::Flip { dir: if v { "v" } else { "h" }.into() });
        }
        if degrees.is_none() && !over && !(self.has("left") || self.has("right")) {
            if turned && self.items.iter().any(|i| i.raw.to_lowercase().starts_with("turn ")) {
                for i in self.items.iter_mut().filter(|i| i.token == Key("rotate")) {
                    i.token = Key("convert");
                }
            } else if self.eat("rotate") {
                self.eat("horizontally");
                self.eat("vertically");
                let n = self.pull(|t| if let Number(v, _) = t { Some(*v) } else { None });
                match n {
                    Some(v) => self.turn(v),
                    None => self.problem(HOW_FAR),
                }
            }
            return;
        }
        if !turned && !over && degrees.is_none() {
            return;
        }
        self.eat("rotate");
        self.eat("convert");
        self.eat("once");
        let number = if turned { self.pull(|t| if let Number(v, _) = t { Some(*v) } else { None }) } else { None };
        let left = self.eat("left");
        self.eat("right");
        let base = if self.eat("upside_down") { 180.0 } else { degrees.or(number).unwrap_or(90.0) };
        self.turn(if left { 360.0 - base } else { base });
    }

    fn turn(&mut self, degrees: f64) {
        match degrees.rem_euclid(360.0) as u32 {
            d @ (90 | 180 | 270) => self.act(Action::Rotate { deg: d }),
            _ => self.problem("Pictures, videos and pages turn by 90, 180 or 270 degrees"),
        }
    }

    fn speeds(&mut self) {
        let about = self.whole.about;
        let (fast, slow) = (self.has("speed"), self.has("slow"));
        let grow = self.has("upscale");
        let said = |s: &mut Self| {
            let n = s.pull(|t| match t {
                Times(n) => Some(*n),
                Percent(p) => Some(*p / 100.0),
                _ => None,
            });
            let word = [("double", 2.0), ("triple", 3.0), ("quadruple", 4.0), ("half", 0.5), ("quarter", 0.25)].iter().find(|w| s.eat(w.0)).map(|w| w.1);
            n.or(word)
        };
        if grow || (about.image && !fast && !slow && self.items.iter().any(|i| !i.used && matches!(i.token, Times(_) | Key("double" | "quadruple")))) {
            self.eat("upscale");
            self.eat("resize");
            let n = said(self).or_else(|| self.pull(|t| if let Number(v, _) = t { Some(*v) } else { None })).unwrap_or(2.0);
            return match n as u32 {
                s @ (2 | 4) if n.fract() == 0.0 => self.act(Action::Upscale { scale: s }),
                _ => self.problem("Pictures can be made 2 or 4 times bigger"),
            };
        }
        if !(about.video || about.audio) {
            return;
        }
        let loose = self.items.iter().any(|i| !i.used && matches!(i.token, Times(_) | Key("double" | "triple" | "quadruple")));
        if !(fast || slow || loose) {
            return;
        }
        let others = self.items.iter().any(|i| !i.used && does(i)) || !self.heard.wants.is_empty();
        let n = said(self).or_else(|| if fast || slow { self.pull(|t| if let Number(v, _) = t { Some(*v) } else { None }) } else { None });
        self.eat("speed");
        self.eat("slow");
        self.eat("by");
        match n {
            Some(n) if n > 0.0 => {
                let factor = if slow && n > 1.0 { 1.0 / n } else { n };
                self.act(Action::Speed { factor: (factor * 1000.0).round() / 1000.0 });
            }
            _ if others => {}
            _ => self.problem(HOW_FAST),
        }
    }

    fn formats(&mut self) {
        let about = self.whole.about;
        for i in 0..self.items.len() {
            let Format(f) = self.items[i].token else { continue };
            if self.items[i].used {
                continue;
            }
            self.items[i].used = true;
            let telling = |x: &&Item| !matches!(x.token, Key("filler" | "images" | "videos" | "sounds" | "documents" | "one_file" | "to_text" | "every"));
            let prev = self.items[..i].iter().rev().find(telling).map(|x| x.token.clone());
            let next = self.items[i + 1..].iter().find(telling).map(|x| x.token.clone());
            let aimed = matches!(prev, Some(Key("to" | "one_file")));
            let later = self.items[i + 1..].iter().any(|x| matches!(x.token, Format(_)));
            let theirs = about.exts.iter().any(|e| super::is_format(e, f));
            let source = !aimed && (matches!(next, Some(Key("to"))) || theirs && !matches!(prev, Some(Key("convert"))) || later && self.same_kind(f));
            if source {
                continue;
            }
            self.want_format(f, about);
        }
        let aimed = |s: &Self, k: &str| {
            s.find(k).is_some_and(|i| {
                let back = s.items[..i].iter().rev().find(|x| x.token != Key("filler")).map(|x| &x.token);
                matches!(back, Some(Key("to" | "convert" | "one_file")))
            })
        };
        let named = self.heard.wants.iter().any(|w| matches!(w, Want::To(_)));
        if about.pdf && !about.image && !named && aimed(self, "images") {
            self.eat("images");
            self.eat("split");
            self.want_format("jpg", about);
        }
        if about.video && aimed(self, "sounds") {
            self.eat("sounds");
            self.push(Want::Do(Action::ExtractAudio { to: "mp3".into() }));
        }
        if about.image && aimed(self, "videos") && !about.many && about.exts.iter().all(|e| e == "gif") {
            self.eat("videos");
            if !self.heard.wants.iter().any(|w| matches!(w, Want::To(_))) && !self.whole.film {
                self.want_format("mp4", about);
            }
        }
        if about.image && aimed(self, "videos") {
            self.eat("videos");
            self.items.iter_mut().for_each(|i| {
                if matches!(i.token, Key("merge" | "convert")) {
                    i.token = Key("slideshow");
                }
            });
        }
        if self.has("word") {
            self.eat("word");
            if !about.office {
                self.want_format("docx", about);
            }
        }
    }

    fn same_kind(&self, f: &str) -> bool {
        let a = self.whole.about;
        let kind = crate::naming::kind(std::path::Path::new(&format!("a.{f}")));
        use crate::naming::Kind;
        match kind {
            Kind::Image => a.image,
            Kind::Video => a.video,
            Kind::Audio => a.audio,
            Kind::Pdf => a.pdf,
            Kind::Office => a.office,
            Kind::Text => a.text,
            _ => false,
        }
    }

    fn want_format(&mut self, f: &'static str, about: &About) {
        let audio = matches!(f, "mp3" | "m4a" | "wav" | "flac" | "ogg" | "opus");
        self.eat("convert");
        if f == "txt" && (about.pdf || about.image) {
            self.eat("pdf_text");
            self.eat("read_text");
            self.eat("to_text");
            return self.push(Want::Text { copy: false });
        }
        if f == "pdf" && about.many && (about.image || about.pdf) && self.has("one_file") {
            self.eat("one_file");
            self.eat("merge");
            return self.push(Want::OnePdf);
        }
        if f == "pdf" && self.whole.merge {
            return self.push(Want::OnePdf);
        }
        if about.image && about.many && self.same_video(f) {
            for k in ["merge", "slideshow"] {
                self.eat(k);
            }
            let seconds = self.seconds().unwrap_or(2.0);
            return self.act(Action::Slideshow { seconds });
        }
        if audio && about.video {
            self.eat("extract_audio");
            self.eat("keep");
            self.eat("sounds");
            return self.act(Action::ExtractAudio { to: f.into() });
        }
        self.eat("extract_audio");
        self.push(Want::To(f));
    }

    fn same_video(&self, f: &str) -> bool {
        matches!(f, "mp4" | "mov" | "webm" | "mkv" | "avi")
    }

    fn seconds(&mut self) -> Option<f64> {
        let t = self.pull(|t| if let Time(s) = t { Some(*s) } else { None });
        self.eat("every");
        t.or_else(|| self.pull(|t| if let Number(v, _) = t { Some(*v) } else { None })).or(self.whole.each)
    }

    fn taken_away(&mut self) {
        let away = self.items.iter().any(|i| ["off", "away"].contains(&i.raw.to_lowercase().as_str()));
        for i in self.items.iter_mut().filter(|i| !i.used && is(&i.token, "keep")) {
            if away && i.raw.to_lowercase().starts_with("take") {
                i.token = Key("drop");
            }
        }
    }

    fn sound_alone(&mut self) {
        let about = self.whole.about;
        if !about.video || !self.has("sounds") {
            return;
        }
        if self.eat("drop") {
            self.eat("sounds");
            self.act(Action::Mute);
        } else if self.eat("keep") {
            self.eat("sounds");
            self.act(Action::ExtractAudio { to: "mp3".into() });
        }
    }

    fn cleaned_sound(&mut self) {
        if self.has("denoise") || self.has("normalize") {
            self.eat("clean");
            self.eat("trim");
            self.eat("drop");
        }
        if self.has("contact_sheet") {
            self.eat("thumbnail");
        }
    }

    fn plain_verbs(&mut self) {
        let about = self.whole.about;
        for i in 0..self.items.len() {
            if self.items[i].used {
                continue;
            }
            let Key(key) = self.items[i].token else { continue };
            match key {
                "clean" => {
                    self.eat("clean");
                    self.eat("drop");
                    self.act(clean());
                }
                "extract_audio" => {
                    self.eat("extract_audio");
                    self.eat("keep");
                    if about.audio && !about.video {
                        self.problem("This is a sound file already");
                    } else {
                        self.act(Action::ExtractAudio { to: "mp3".into() });
                    }
                }
                "mute" => {
                    self.eat("mute");
                    self.eat("drop");
                    self.act(Action::Mute);
                }
                "denoise" | "normalize" => {
                    self.eat(key);
                    self.act(Action::AudioFix { mode: key.into() });
                }
                "subtitles" => {
                    self.eat("subtitles");
                    let burn = self.eat("burn");
                    self.push(Want::Subtitles { burn });
                }
                "burn_subs" => {
                    self.eat("burn_subs");
                    self.eat("burn");
                    self.eat("subtitles");
                    self.push(Want::Subtitles { burn: true });
                }
                "burn" if self.whole.subtitles => {
                    self.eat("burn");
                    let burn = !self.eat("subtitles");
                    match self.heard.wants.iter_mut().find(|w| matches!(w, Want::Subtitles { .. })) {
                        Some(w) => *w = Want::Subtitles { burn: true },
                        None => self.push(Want::Subtitles { burn: burn || about.video }),
                    }
                }
                "frames" if about.video => {
                    self.eat("frames");
                    self.eat("images");
                    self.eat("keep");
                    self.eat("split");
                    let every = self.seconds().unwrap_or(1.0);
                    self.act(Action::Frames { every });
                }
                "frames" if about.pdf => {
                    self.eat("frames");
                    self.push(Want::Pictures);
                }
                "thumbnail" => {
                    self.eat("thumbnail");
                    self.act(Action::Thumbnail);
                }
                "slideshow" => {
                    self.eat("slideshow");
                    self.eat("merge");
                    self.eat("one_file");
                    self.eat("videos");
                    let seconds = self.seconds().unwrap_or(2.0);
                    self.act(Action::Slideshow { seconds });
                }
                "contact_sheet" => {
                    self.eat("contact_sheet");
                    self.eat("merge");
                    self.eat("one_file");
                    self.act(Action::ContactSheet);
                }
                "merge" => {
                    self.eat("merge");
                    self.eat("one_file");
                    let done = self.heard.wants.iter().any(|w| matches!(w, Want::OnePdf | Want::Do(Action::Slideshow { .. } | Action::ContactSheet)));
                    if !done {
                        self.act(Action::Merge);
                    }
                }
                "one_file" if about.many && !self.whole.merge && !self.whole.zip => {
                    self.eat("one_file");
                    let done = self.heard.wants.iter().any(|w| matches!(w, Want::OnePdf | Want::Do(Action::Slideshow { .. } | Action::ContactSheet | Action::Zip)));
                    if !done {
                        self.act(Action::Merge);
                    }
                }
                "split" if !about.archive => {
                    self.eat("split");
                    self.act(Action::Split);
                }
                "page_numbers" => {
                    self.eat("page_numbers");
                    self.act(Action::PageNumbers);
                }
                "pdf_text" | "read_text" => {
                    let file = key == "pdf_text" && !self.has("to_clipboard") || self.has("to_text");
                    for k in ["pdf_text", "read_text", "to_clipboard", "to_text"] {
                        self.eat(k);
                    }
                    self.push(Want::Text { copy: !file });
                }
                "to_text" if !self.has("subtitles") => {
                    self.eat("to_text");
                    if self.eat("convert") || self.eat("keep") {
                        self.push(Want::Text { copy: false });
                    }
                }
                "extract_images" => {
                    self.eat("extract_images");
                    self.push(Want::Pictures);
                }
                "protect" => {
                    self.eat("protect");
                    self.push(Want::Lock);
                }
                "unlock" => {
                    self.eat("unlock");
                    self.push(Want::Unlock);
                }
                "encrypt" => {
                    self.eat("encrypt");
                    self.eat("protect");
                    self.act(Action::Encrypt { password: String::new() });
                }
                "decrypt" => {
                    self.eat("decrypt");
                    self.act(Action::Decrypt { password: String::new() });
                }
                "remove_bg" => {
                    self.eat("remove_bg");
                    self.act(Action::RemoveBg);
                }
                "blur_faces" => {
                    self.eat("blur_faces");
                    self.act(Action::BlurFaces);
                }
                "qr_read" => {
                    self.eat("qr_read");
                    self.eat("read_text");
                    self.act(Action::QrRead);
                }
                "svg" => {
                    self.eat("svg");
                    self.eat("convert");
                    self.act(Action::Vectorize);
                }
                "palette" => {
                    self.eat("palette");
                    self.eat("keep");
                    self.act(Action::Palette);
                }
                "favicon" | "icon" => {
                    let was = self.heard.wants.len();
                    if let Some(at) = self.heard.wants.iter().rposition(|w| matches!(w, Want::To("ico"))) {
                        self.heard.wants.remove(at);
                        let mine = was - self.places.len();
                        if at >= mine {
                            self.places.remove(at - mine);
                        }
                    }
                    self.eat(key);
                    self.eat("convert");
                    self.act(Action::IconSet { web: key == "favicon" });
                }
                "zip" => {
                    self.eat("zip");
                    self.eat("one_file");
                    self.eat("merge");
                    self.eat("compress");
                    self.act(Action::Zip);
                }
                "extract" => {
                    self.eat("extract");
                    self.act(Action::Extract);
                }
                "keep" | "split" if about.archive && self.heard.wants.is_empty() => {
                    self.eat("keep");
                    self.act(Action::Extract);
                }
                "hash" => {
                    self.eat("hash");
                    let algo = self.pull(|t| if let Algo(a) = t { Some(*a) } else { None }).unwrap_or("sha256");
                    self.act(Action::Hashes { algo: algo.into() });
                }
                "copy_path" => {
                    self.eat("copy_path");
                    self.act(Action::CopyPath);
                }
                "strings" => {
                    self.eat("strings");
                    self.act(Action::Strings);
                }
                "to_clipboard" if about.text => {
                    self.eat("to_clipboard");
                    self.act(Action::CopyText);
                }
                _ => {}
            }
        }
        if let Some(a) = self.pull(|t| if let Algo(a) = t { Some(*a) } else { None }) {
            self.act(Action::Hashes { algo: a.into() });
        }
        if about.video && !about.image && self.has("every") && self.items.iter().any(|i| !i.used && matches!(i.token, Time(_))) {
            self.eat("images");
            let every = self.seconds().unwrap_or(1.0);
            self.act(Action::Frames { every });
        }
        if about.image && self.has("every") && self.items.iter().any(|i| !i.used && matches!(i.token, Time(_))) {
            let seconds = self.seconds();
            for w in self.heard.wants.iter_mut() {
                if let (Want::Do(Action::Slideshow { seconds: s }), Some(n)) = (w, seconds) {
                    *s = n;
                }
            }
        }
        let bits = self.pull(|t| if let Kilobits(k) = t { Some(*k) } else { None });
        if let Some(k) = bits {
            self.eat("compress");
            let level = match k as u32 {
                0..=111 => Level::High,
                112..=159 => Level::Medium,
                _ => Level::Low,
            };
            self.push(Want::Shrink(level));
        }
        self.shrink();
    }

    fn shrink(&mut self) {
        let level = if self.eat("high") {
            Some(Level::High)
        } else if self.eat("low") {
            Some(Level::Low)
        } else if self.eat("medium") {
            Some(Level::Medium)
        } else {
            None
        };
        let asked = self.has("compress");
        let only_level = matches!(level, Some(Level::High)) && self.heard.wants.is_empty() && self.nothing_else();
        if self.whole.sized || !(asked || only_level || (level.is_some() && self.has("resize"))) {
            return;
        }
        self.eat("compress");
        self.eat("resize");
        self.push(Want::Shrink(level.unwrap_or(Level::Medium)));
    }

    fn nothing_else(&self) -> bool {
        self.items.iter().all(|i| i.used || matches!(i.token, Key("filler" | "images" | "videos" | "sounds" | "documents" | "to")))
    }

    fn leftovers(&mut self) {
        let acted = !self.heard.wants.is_empty() || !self.heard.problems.is_empty();
        if self.eat("convert") && !acted && self.items.iter().all(|i| i.token != Unknown) {
            self.problem(TO_WHAT);
        }
        if self.has("resize") {
            self.eat("resize");
            self.problem(HOW_BIG);
        }
        if self.eat("trim") {
            let about = self.whole.about;
            if about.video || about.audio || self.places.is_empty() {
                self.problem(WHICH_PART);
            }
        }
        for i in self.items.iter_mut() {
            let harmless = match &i.token {
                Key(k) => matches!(
                    *k,
                    "filler"
                        | "to"
                        | "under"
                        | "by"
                        | "from"
                        | "until"
                        | "every"
                        | "one_file"
                        | "images"
                        | "videos"
                        | "sounds"
                        | "documents"
                        | "low"
                        | "medium"
                        | "high"
                        | "once"
                        | "page"
                        | "after"
                        | "before"
                        | "to_clipboard"
                        | "to_text"
                        | "pdf_text"
                ),
                _ => false,
            };
            let kept = acted && i.token == Key("keep");
            i.used |= harmless || kept;
        }
    }
}

fn clean() -> Action {
    Action::Clean { remove_credentials: false, boxes: vec![], keep_markup: false, remove_notes: false, pages: vec![], whole_lines: false, every_page: false }
}
