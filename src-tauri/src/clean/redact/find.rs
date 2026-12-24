use super::again::{self, Again};
use super::words::{self, Reading};
use super::*;
use crate::engines::CoverPage;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

const MOST: usize = 500;
const TRIM: f64 = 0.06;
const SHEET: [f64; 4] = [0.0, 0.0, 1.0, 1.0];
const UNKNOWN_SHARE: usize = 5;
const SLOW: &str = "the search took longer than Clean allows";
const STOPPED: &str = "the search was stopped, because the areas changed";

#[derive(Serialize, Debug, Default, Clone, PartialEq)]
pub struct Group {
    pub word: String,
    pub again: bool,
    pub places: Vec<CoverPage>,
}

#[derive(Serialize, Debug, Default, Clone, PartialEq)]
pub struct Found {
    pub words: Vec<String>,
    pub groups: Vec<Group>,
    pub pages: usize,
    pub read: usize,
    pub more: bool,
    pub unread: Vec<usize>,
    pub in_name: Option<String>,
}

pub struct Search<'a> {
    pub(super) clock: Clock,
    pub(super) stopped: &'a dyn Fn() -> bool,
}

impl Search<'_> {
    pub fn new(stopped: &dyn Fn() -> bool) -> Search<'_> {
        Search { clock: Clock::for_a_search(), stopped }
    }

    pub fn is_late(&self) -> bool {
        self.clock.is_late()
    }

    pub fn check(&self) -> Result<()> {
        if (self.stopped)() {
            bail!(STOPPED);
        }
        if self.is_late() {
            bail!(SLOW);
        }
        Ok(())
    }
}

impl Found {
    pub fn count(&self) -> usize {
        self.groups.iter().flat_map(|g| &g.places).map(|p| p.rects.len()).sum()
    }

    fn add(&mut self, word: &str, again: bool, page: usize, rects: Vec<[f64; 4]>) {
        let at = self.groups.iter().position(|g| g.word == word && g.again == again).unwrap_or_else(|| {
            self.groups.push(Group { word: word.to_string(), again, places: Vec::new() });
            self.groups.len() - 1
        });
        let places = &mut self.groups[at].places;
        match places.iter_mut().find(|p| p.page == page) {
            Some(p) => p.rects.extend(rects),
            None => places.push(CoverPage { page, rects }),
        }
    }
}

fn flattened(d: &[u8], search: &Search) -> Result<(Document, Vec<u8>)> {
    let mut base = opened(d)?;
    let layers = flat::layers(&base);
    let (mut gone, mut left) = (BTreeSet::new(), Vec::new());
    for page in base.get_pages().into_values() {
        search.check()?;
        flat::annotations(&mut base, page, &[], &layers, &mut gone, &mut left);
        if layers.any {
            flat::forms(&mut base, page, &layers);
        }
    }
    lists::tidy(&mut base);
    search.check()?;
    let mut out = Vec::new();
    base.save_to(&mut out).map_err(|_| anyhow!(UNREAD))?;
    Ok((base, out))
}

fn lines_of(r: &Reading, at: &Range<usize>) -> Vec<[f64; 4]> {
    let mut lines: Vec<Rect> = Vec::new();
    for l in r.letters[at.clone()].iter().map(|l| l.cell) {
        let beside = |b: &&mut Rect, k: usize| b[k + 2].min(l[k + 2]) - b[k].max(l[k]) > 0.5 * (b[k + 2] - b[k]).min(l[k + 2] - l[k]);
        match lines.last_mut().filter(|b| beside(b, 1) || beside(b, 0)) {
            Some(b) => *b = [b[0].min(l[0]), b[1].min(l[1]), b[2].max(l[2]), b[3].max(l[3])],
            None => lines.push(l),
        }
    }
    let trimmed = |b: Rect| {
        let (w, h) = (b[2] - b[0], b[3] - b[1]);
        [b[0] + TRIM * w.min(h), b[1] + TRIM * h, w - 2.0 * TRIM * w.min(h), h * (1.0 - 2.0 * TRIM)]
    };
    lines.into_iter().map(trimmed).collect()
}

pub fn elsewhere(d: &[u8], asked: &[CoverPage], name: &str, search: &Search) -> Result<Found> {
    let mut boxes: BTreeMap<usize, Vec<[f64; 4]>> = BTreeMap::new();
    for a in asked.iter().filter(|a| !a.rects.is_empty()) {
        boxes.entry(a.page).or_default().extend(&a.rects);
    }
    let mut out = Found::default();
    if boxes.is_empty() {
        return Ok(out);
    }
    search.check()?;
    let (base, flat) = flattened(d, search)?;
    let covered = words::covered(&[&flat, d], &boxes)?;
    search.check()?;
    out.in_name = covered.in_text(name).map(str::to_string);
    out.words = covered.labels.clone();
    let (pdf, source) = (gate::open(&flat)?, gate::open(d)?);
    let has_fields = source.form().is_some();
    out.pages = pdf.pages().len() as usize;
    let mut again = Again::of(&base, &boxes);
    let nothing = Vec::new();
    for index in 0..out.pages {
        if (search.stopped)() {
            bail!(STOPPED);
        }
        if search.is_late() || out.count() >= MOST {
            out.more = out.count() >= MOST;
            break;
        }
        let page = gate::page_of(&pdf, index)?;
        let read = words::read(&page)?;
        let own = boxes.get(&index).unwrap_or(&nothing);
        let mut here: Vec<[f64; 4]> = Vec::new();
        for p in covered.places(&read, true) {
            if !read.is_all_under(&p.at, own) {
                let lines: Vec<[f64; 4]> = lines_of(&read, &p.at).into_iter().filter(|r| again::meet(r, &SHEET)).collect();
                if !lines.is_empty() {
                    here.extend(&lines);
                    out.add(&p.label, false, index, lines);
                }
            }
        }
        let fields = if has_fields { words::typed(&gate::page_of(&source, index)?)? } else { Vec::new() };
        for (cell, value) in fields.iter().filter(|(_, v)| !v.is_all_under(&(0..v.letters.len()), own)) {
            let field = [cell[0], cell[1], cell[2] - cell[0], cell[3] - cell[1]];
            if let Some(p) = covered.places(value, true).first().filter(|_| again::meet(&field, &SHEET) && !here.iter().any(|h| again::meet(&field, h))) {
                here.push(field);
                out.add(&p.label, false, index, vec![field]);
            }
        }
        let same: Vec<[f64; 4]> = again.on(&base, index, own).into_iter().filter(|r| !here.iter().any(|h| again::meet(r, h))).collect();
        let same = again::that_show_something(&page, same)?;
        if !same.is_empty() {
            out.add("", true, index, same);
        }
        if read.unknown * UNKNOWN_SHARE > read.letters.len() || read.letters.is_empty() {
            out.unread.push(index + 1);
        }
        out.read += 1;
    }
    let order = |g: &Group| (g.again, covered.labels.iter().position(|l| *l == g.word));
    out.groups.sort_by_key(order);
    Ok(out)
}
