use anyhow::{bail, Result};
use lopdf::{DecompressError, Dictionary, Document, Error, Object, ObjectId, Stream};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

pub(super) const PAGE_GROUPS_DEEP: usize = 60;
const FORMS_DEEP: usize = 60;
pub(super) const OPERATIONS_ON_A_PAGE: usize = 1_200_000;
pub(super) const OPERATIONS_IN_ALL: usize = 10_000_000;
pub(super) const UNPACKED_AT_ONCE: usize = 256 << 20;
pub(super) const UNPACKED_IN_ALL: usize = 1 << 30;
pub(super) const TABLE_ENTRIES: usize = 1_000_000;
pub(super) const LAST_CODE: u32 = 0xFFFF;
pub(super) const LETTERS_ON_A_PAGE: usize = 1_200_000;
pub(super) const LETTERS_IN_ALL: usize = 60_000_000;
pub(super) const LETTERS_ON_A_LINE: usize = 20_000;
pub(super) const CLIP_STEPS: usize = 200_000_000;
pub(super) const LETTERS_COMPARED: usize = 200_000_000;
pub(super) const PLACES_BESIDE_LINES: usize = 20_000_000;
const TIME_FOR_A_FILE: f64 = 100.0;
const TIME_FOR_A_PAGE: f64 = 0.25;
const TIME_FOR_A_COVERED_PAGE: f64 = 3.0;
const TIME_FOR_A_SEARCH: f64 = 45.0;

pub(super) const LATE: &str = "covering parts of this PDF takes longer than Clean allows, so no copy was made";

#[derive(Clone, Copy, Default)]
pub(super) struct Clock(Option<std::time::Instant>);

impl Clock {
    pub fn new(pages: usize, covered: usize) -> Clock {
        Clock::of(TIME_FOR_A_FILE + TIME_FOR_A_PAGE * pages as f64 + TIME_FOR_A_COVERED_PAGE * covered as f64)
    }

    pub fn for_a_search() -> Clock {
        Clock::of(TIME_FOR_A_SEARCH)
    }

    #[cfg(test)]
    pub fn over() -> Clock {
        Clock::of(0.0)
    }

    fn of(seconds: f64) -> Clock {
        Clock(std::time::Instant::now().checked_add(std::time::Duration::from_secs_f64(seconds)))
    }

    pub fn is_late(&self) -> bool {
        self.0.is_some_and(|t| std::time::Instant::now() > t)
    }

    pub fn check(&self) -> Result<()> {
        if self.is_late() {
            bail!(LATE);
        }
        Ok(())
    }
}

const GROUPS: &str = "the groups of pages in this PDF are nested without end or lead in a circle, so Clean cannot read it and no copy was made";
const LARGE: &str = "this PDF unpacks to more than Clean can hold safely, so no copy was made";
const WORDY: &str = "this PDF has more text on a page than Clean can cover parts of safely, so no copy was made";
const BUSY: &str = "this PDF has too many drawing instructions for Clean to cover parts of it safely, so no copy was made";

pub(super) fn page_groups(doc: &Document) -> Result<Vec<ObjectId>> {
    let root = doc.catalog().ok().and_then(|c| c.get(b"Pages").ok()).and_then(|o| o.as_reference().ok());
    let mut todo: Vec<(ObjectId, usize)> = root.map(|r| (r, 0)).into_iter().collect();
    let mut seen: HashSet<ObjectId> = HashSet::new();
    let mut groups = Vec::new();
    while let Some((id, depth)) = todo.pop() {
        let Ok(d) = doc.get_dictionary(id) else { continue };
        let Some(kids) = d.get(b"Kids").ok().and_then(|k| doc.dereference(k).ok()).and_then(|(_, k)| k.as_array().ok()) else { continue };
        if depth > PAGE_GROUPS_DEEP || !seen.insert(id) {
            bail!(GROUPS);
        }
        groups.push(id);
        todo.extend(kids.iter().filter_map(|k| k.as_reference().ok()).map(|k| (k, depth + 1)));
    }
    Ok(groups)
}

pub(super) fn each_operator(d: &[u8], seen: &mut dyn FnMut(&[u8], &[u8])) {
    each_token(d, &mut |t| {
        if let Token::Operator(op, before) = t {
            seen(op, before);
        }
    });
}

enum Token<'a> {
    Operator(&'a [u8], &'a [u8]),
    Name(&'a [u8]),
    Text(usize),
}

fn each_token<'a>(d: &'a [u8], seen: &mut dyn FnMut(Token<'a>)) {
    let blank = |b: u8| matches!(b, 0 | 9 | 10 | 12 | 13 | 32);
    let end = |b: u8| blank(b) || matches!(b, b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'{' | b'}' | b'/' | b'%');
    let (mut i, mut before) = (0, 0..0);
    while i < d.len() {
        match d[i] {
            b'(' => {
                let (mut open, start) = (0usize, i);
                while i < d.len() {
                    match d[i] {
                        b'\\' => i += 1,
                        b'(' => open += 1,
                        b')' => open -= 1,
                        _ => {}
                    }
                    i += 1;
                    if open == 0 {
                        break;
                    }
                }
                seen(Token::Text(i.saturating_sub(start + 2)));
            }
            b'<' if d.get(i + 1).is_some_and(|b| *b != b'<') => {
                let len = d[i..].iter().position(|b| *b == b'>').unwrap_or(d.len() - i);
                seen(Token::Text(len / 2));
                i += len;
            }
            b'<' => i += 2,
            b'%' => i += d[i..].iter().position(|b| matches!(b, 10 | 13)).unwrap_or(d.len() - i),
            b'/' => {
                let to = i + 1 + d[i + 1..].iter().position(|b| end(*b)).unwrap_or(d.len() - i - 1);
                seen(Token::Name(&d[i + 1..to]));
                i = to;
            }
            b if end(b) => i += 1,
            b => {
                let len = d[i..].iter().position(|b| end(*b)).unwrap_or(d.len() - i);
                if b.is_ascii_alphabetic() || matches!(b, b'\'' | b'"') {
                    seen(Token::Operator(&d[i..i + len], &d[before]));
                }
                before = i..i + len;
                let picture = &d[i..i + len] == b"ID";
                i += len;
                if picture {
                    let close = |w: &[u8]| blank(w[0]) && &w[1..3] == b"EI" && w.get(3).is_none_or(|b| end(*b));
                    i += (0..(d.len() - i).saturating_sub(2)).find(|k| close(&d[i + k..d.len().min(i + k + 4)])).map_or(d.len() - i, |k| k + 1);
                }
            }
        }
    }
}

fn unpacked(s: &Stream) -> Result<Vec<u8>> {
    match s.decompressed_content_with_limit(UNPACKED_AT_ONCE) {
        Ok(d) => Ok(d),
        Err(Error::Decompress(DecompressError::MemoryLimitExceeded { .. })) => bail!(LARGE),
        Err(_) => Ok(Vec::new()),
    }
}

pub(super) fn size(doc: &Document) -> Result<()> {
    let name = |s: &Stream, k: &[u8]| s.dict.get(k).ok().and_then(|o| o.as_name().ok()).unwrap_or(b"").to_vec();
    let mut busy: HashMap<ObjectId, (usize, usize)> = HashMap::new();
    let mut scale = Scale::new(doc);
    let mut bytes = 0;
    let pages = doc.get_pages();
    let written: HashSet<ObjectId> = pages.values().flat_map(|p| doc.get_page_contents(*p)).collect();
    for (id, o) in &doc.objects {
        let Object::Stream(s) = o else { continue };
        if name(s, b"Subtype") == b"Image" || name(s, b"Type") == b"EmbeddedFile" {
            continue;
        }
        let d = unpacked(s)?;
        bytes += d.len();
        if bytes > UNPACKED_IN_ALL {
            bail!(LARGE);
        }
        if !(written.contains(id) || s.dict.has(b"BBox")) {
            continue;
        }
        let load = Load::of(&d);
        let n = load.operations;
        if n > OPERATIONS_ON_A_PAGE {
            bail!(BUSY);
        }
        scale.loads.insert(*id, Rc::new(load));
        if written.contains(id) {
            busy.insert(*id, (n, d.len()));
        }
    }
    let (mut all, mut letters) = (0, 0);
    for p in pages.values() {
        letters += scale.page(*p)?;
        if letters > LETTERS_IN_ALL {
            bail!(WORDY);
        }
        let parts = doc.get_page_contents(*p).into_iter().filter_map(|c| busy.get(&c)).fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1));
        all += parts.0;
        if parts.0 > OPERATIONS_ON_A_PAGE || all > OPERATIONS_IN_ALL {
            bail!(BUSY);
        }
        if parts.1 > UNPACKED_AT_ONCE {
            bail!(LARGE);
        }
    }
    Ok(())
}

pub(super) fn page(doc: &Document, page: ObjectId) -> Result<()> {
    Scale::new(doc).page(page).map(|_| ())
}

#[derive(Default)]
struct Load {
    operations: usize,
    letters: usize,
    drawn: HashMap<Vec<u8>, usize>,
}

impl Load {
    fn of(d: &[u8]) -> Load {
        let mut load = Load::default();
        let mut last: &[u8] = b"";
        each_token(d, &mut |t| match t {
            Token::Name(n) => last = n,
            Token::Text(n) => load.letters += n,
            Token::Operator(op, _) => {
                load.operations += 1;
                if op == b"Do" {
                    *load.drawn.entry(plain_name(last)).or_insert(0) += 1;
                }
            }
        });
        load
    }
}

fn plain_name(n: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(n.len());
    let mut i = 0;
    while i < n.len() {
        let code = n.get(i + 1..i + 3).filter(|_| n[i] == b'#').and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok());
        out.push(code.unwrap_or(n[i]));
        i += if code.is_some() { 3 } else { 1 };
    }
    out
}

struct Scale<'a> {
    doc: &'a Document,
    loads: HashMap<ObjectId, Rc<Load>>,
    forms: HashMap<ObjectId, (usize, usize)>,
}

impl<'a> Scale<'a> {
    fn new(doc: &'a Document) -> Self {
        Scale { doc, loads: HashMap::new(), forms: HashMap::new() }
    }

    fn load(&mut self, id: ObjectId) -> Result<Rc<Load>> {
        if let Some(l) = self.loads.get(&id) {
            return Ok(l.clone());
        }
        let load = match self.doc.get_object(id) {
            Ok(Object::Stream(s)) => Rc::new(Load::of(&unpacked(s)?)),
            _ => Rc::default(),
        };
        self.loads.insert(id, load.clone());
        Ok(load)
    }

    fn with_forms(&mut self, own: &Load, res: &Dictionary, deep: usize) -> Result<(usize, usize)> {
        if deep > FORMS_DEEP {
            bail!(BUSY);
        }
        let doc = self.doc;
        let list = res.get(b"XObject").ok().and_then(|o| doc.dereference(o).ok()).and_then(|(_, o)| o.as_dict().ok());
        let mut sum = (own.operations, own.letters);
        for (name, times) in &own.drawn {
            let Some(id) = list.and_then(|l| l.get(name).ok()).and_then(|o| o.as_reference().ok()) else { continue };
            let Some(form) = doc.get_object(id).ok().and_then(|o| o.as_stream().ok()).filter(|s| s.dict.has(b"BBox")) else { continue };
            let one = match self.forms.get(&id) {
                Some(w) => *w,
                None => {
                    self.forms.insert(id, (0, 0));
                    let inside = form.dict.get(b"Resources").ok().and_then(|o| doc.dereference(o).ok()).and_then(|(_, o)| o.as_dict().ok());
                    let load = self.load(id)?;
                    let w = self.with_forms(&load, inside.unwrap_or(res), deep + 1)?;
                    self.forms.insert(id, w);
                    w
                }
            };
            sum = (sum.0.saturating_add(one.0.saturating_mul(*times)), sum.1.saturating_add(one.1.saturating_mul(*times)));
        }
        Ok(sum)
    }

    fn page(&mut self, page: ObjectId) -> Result<usize> {
        let res = match self.doc.get_page_resources(page) {
            Ok((Some(r), _)) => r.clone(),
            Ok((None, ids)) => ids.first().and_then(|i| self.doc.get_dictionary(*i).ok()).cloned().unwrap_or_default(),
            Err(_) => Dictionary::new(),
        };
        let (mut operations, mut letters) = (0usize, 0usize);
        for id in self.doc.get_page_contents(page) {
            let load = self.load(id)?;
            let w = self.with_forms(&load, &res, 0)?;
            operations = operations.saturating_add(w.0);
            letters = letters.saturating_add(w.1);
        }
        if operations > OPERATIONS_IN_ALL {
            bail!(BUSY);
        }
        if letters > LETTERS_ON_A_PAGE {
            bail!(WORDY);
        }
        Ok(letters)
    }
}

pub(super) fn page_content(doc: &Document, page: ObjectId) -> Option<Vec<u8>> {
    let mut all = Vec::new();
    for id in doc.get_page_contents(page) {
        let Ok(Object::Stream(s)) = doc.get_object(id) else { continue };
        match s.decompressed_content_with_limit(UNPACKED_AT_ONCE - all.len()) {
            Ok(d) => all.extend_from_slice(&d),
            Err(Error::Decompress(DecompressError::MemoryLimitExceeded { .. })) => return None,
            Err(_) => {}
        }
        all.push(b'\n');
        if all.len() >= UNPACKED_AT_ONCE {
            return None;
        }
    }
    Some(all)
}

#[cfg(test)]
mod tests {
    use super::{Clock, Load, LATE};

    fn operations(d: &[u8]) -> usize {
        Load::of(d).operations
    }

    #[test]
    fn letters_and_drawn_forms_are_counted_from_the_bytes() {
        let load = Load::of(b"BT (abc) Tj [(de) -20 <00410042>] TJ ET /X#31 Do q /X1 Do Q << /A (b) >> /Y Do");
        assert_eq!((load.operations, load.letters), (9, 10));
        assert_eq!((load.drawn[&b"X1"[..]], load.drawn[&b"Y"[..]]), (2, 1));
    }

    #[test]
    fn a_file_that_takes_too_long_is_refused_with_a_sentence() {
        assert!(Clock::default().check().is_ok());
        assert!(Clock::new(1, 1).check().is_ok());
        assert_eq!(Clock(Some(std::time::Instant::now() - std::time::Duration::from_millis(5))).check().unwrap_err().to_string(), LATE);
    }

    #[test]
    fn instructions_are_counted_without_reading_them_all() {
        let some = b"q 1 0 0 1 0 0 cm /F1 12 Tf (not (a) q \\) Q) Tj [(a) -20 (b)] TJ <41> ' % q Q q\nBI /W 1 ID q Q q Q\nEI Q T* f*";
        assert_eq!(operations(some), 12);
        assert_eq!(operations(b""), 0);
        assert_eq!(operations(b"(never closed q Q"), 0);
        assert_eq!(operations(b"q ID never closed"), 2);
        assert_eq!(operations(&b"q Q ".repeat(1000)), 2000);
    }
}
