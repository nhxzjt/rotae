use super::hidden::{self, Wanted};
use super::links;
use super::seal::{self, Made, TIED};
use super::shot::{self, Shot};
use super::*;
use std::collections::{BTreeMap, BTreeSet};

pub const BOXED: &str = "there is a box on it";
const HIDDEN: &str = "a covered word stands on it where nobody can see it";
const INSIDE: &str = "a covered word stands inside a pattern or a mask on it, or the text in there cannot be read";
const UNFIT: &str = "a font that a covered page uses too could not be cut down to the letters that are still shown";
const DARK: &str = "it could not be read to its end";
const LOOK: &str = "a comment or a form field on it has a look that cannot be read";
const IN_LAYERS: &str = "what stood in layers that are switched off";
const NAMED: &str = "a name inside it holds a covered word";
const CHOSEN: &str = "you chose to turn every page into a picture";
const LOOK_THERE: &str = "what you covered may still be seen here, so look at this page in the copy and cover it there too";
const LOOK_ELSEWHERE: &str =
    "The same picture on another page, or a smaller copy of it, is usually recognised, but not when it is turned, cropped or changed, so look at the other pages before you pass the copy on";

#[derive(Serialize, Debug, Clone, Default)]
pub struct Told {
    pub as_wide: bool,
    pub locked: bool,
    pub links_gone: Vec<usize>,
    pub links_telling: Vec<usize>,
    pub links_odd: Vec<usize>,
    pub others: bool,
}

pub type Back<'a> = &'a mut dyn FnMut(Vec<u8>) -> Result<Vec<u8>>;

fn across(way: Way, b: &[f64; 4]) -> [f64; 4] {
    match if planted("level_bands") { Way::Level } else { way } {
        Way::Level => [0.0, b[1], 1.0, b[3]],
        Way::Upright => [b[0], 0.0, b[2], 1.0],
        Way::Mixed => [0.0, 0.0, 1.0, 1.0],
    }
}

fn bars_of(d: &[u8], flat: &[u8], base: &Document, page: ObjectId, r: &Request) -> Result<Vec<[f64; 4]>> {
    if !r.whole_lines {
        return bands::over_letters(&[flat, d], r.page, &r.rects);
    }
    let ways = ways(flat, base, page, r.page, &r.rects)?;
    let over: Vec<[f64; 4]> = r.rects.iter().zip(&ways).map(|(b, w)| across(*w, b)).collect();
    bands::over_lines(&[flat, d], r.page, &r.rects, &over, &ways)
}

fn saved(doc: &mut Document) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    doc.save_to(&mut out).map_err(|_| anyhow!("the copy could not be written, so no copy was made"))?;
    Ok(out)
}

pub fn copy(d: &[u8], req: &[Request], back: Back) -> Result<Outcome> {
    let mut base = opened(d)?;
    let locked = base.was_encrypted();
    let asked: Vec<Request> = merged(req).into_iter().filter(|r| !r.rects.is_empty()).collect();
    let chosen: BTreeSet<usize> = req.iter().filter(|r| r.rects.is_empty()).map(|r| r.page).collect();
    let pages = base.get_pages();
    let id_of = |index: usize| pages.get(&(index as u32 + 1)).copied();
    if let Some(r) = asked.iter().find(|r| id_of(r.page).is_none()) {
        bail!("the page {} is not in the file", r.page + 1);
    }
    let boxes: BTreeMap<usize, Vec<[f64; 4]>> = asked.iter().map(|r| (r.page, r.rects.clone())).collect();
    let clock = Clock::new(pages.len(), asked.len());
    let source = base.clone();

    let mut extra: BTreeMap<usize, &'static str> = BTreeMap::new();
    let layers = flat::layers(&base);
    let mut gone: BTreeSet<&'static str> = BTreeSet::new();
    let mut left: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
    let unseen: BTreeMap<u32, Vec<usize>> = pages.iter().map(|(no, page)| (*no, flat::unseen(&base, *page, &layers))).filter(|(_, v)| !v.is_empty()).collect();
    for (no, page) in &pages {
        clock.check()?;
        let index = *no as usize - 1;
        let marked = base.get_dictionary(*page).is_ok_and(|d| d.has(b"Annots"));
        if flat::annotations(&mut base, *page, &[], &layers, &mut gone, left.entry(*no).or_default()).is_none() && !boxes.contains_key(&index) {
            extra.insert(index, LOOK);
        }
        if layers.any && flat::forms(&mut base, *page, &layers) == Some(true) {
            gone.insert(IN_LAYERS);
        }
        if marked {
            crate::clean::limits::page(&base, *page)?;
        }
    }
    for no in lists::tidy(&mut base) {
        extra.entry(no - 1).or_insert(DARK);
    }
    let flat = saved(&mut base.clone())?;
    if !unseen.is_empty() {
        gone.insert(IN_LAYERS);
    }
    unseen.iter().for_each(|(no, v)| left.entry(*no).or_default().extend(v));
    let without: Option<Vec<u8>> = if left.values().any(|v| !v.is_empty()) { Some(without_marks(d, &left)?) } else { None };
    let shown = without.as_deref().unwrap_or(d);
    let seen: Option<Vec<u8>> = if unseen.is_empty() { None } else { Some(without_marks(d, &unseen)?) };
    let d = seen.as_deref().unwrap_or(d);

    let mut bars: BTreeMap<usize, Vec<[f64; 4]>> = BTreeMap::new();
    for r in &asked {
        clock.check()?;
        let page = id_of(r.page).ok_or_else(|| anyhow!(UNREAD))?;
        bars.insert(r.page, bars_of(d, &flat, &base, page, r)?);
    }
    let mut ties = ties::find(&source, d, &bars, clock)?;
    ties.pages.iter().for_each(|p| {
        extra.insert(*p, TIED);
    });
    let wanted = Wanted::under(&[&flat, d], &boxes)?;
    let links = links::read(&source, &wanted);
    for p in hidden::pages(&base, &flat, &wanted, |p| boxes.contains_key(&p) || extra.contains_key(&p), clock)? {
        extra.insert(p, HIDDEN);
    }
    for p in hidden::inside_of(&base, &wanted, |p| boxes.contains_key(&p) || extra.contains_key(&p), clock)? {
        extra.insert(p, INSIDE);
    }
    chosen.iter().filter(|p| id_of(**p).is_some()).for_each(|p| {
        extra.entry(*p).or_insert(CHOSEN);
    });
    extra.retain(|p, _| !boxes.contains_key(p));
    let (gone_pages, rest): (Vec<_>, Vec<_>) = pages.iter().map(|(no, id)| (*no as usize - 1, *id)).partition(|(p, _)| boxes.contains_key(p) || extra.contains_key(p));
    let ids = |v: Vec<(usize, ObjectId)>| v.into_iter().map(|(_, id)| id).collect::<Vec<_>>();
    let held = shapes::shared_by(&source, &ids(gone_pages));
    drop(source);
    ties.objects.extend(shapes::part(&mut base, &held, &ids(rest), clock)?);

    let original = gate::open(d)?;
    let clock = Clock::new(pages.len(), asked.len() + extra.len());
    let mut shots: BTreeMap<usize, Shot> = BTreeMap::new();
    for _ in 0..MAX_PASSES {
        let mut doc = base.clone();
        let mut touched: BTreeSet<ObjectId> = BTreeSet::new();
        for index in boxes.keys().chain(extra.keys()) {
            clock.check()?;
            let page = id_of(*index).ok_or_else(|| anyhow!(UNREAD))?;
            if extra.get(index).is_none_or(|why| matches!(*why, TIED | HIDDEN | INSIDE)) {
                touched.extend(lists::fonts_of(&base, page));
            }
            if !shots.contains_key(index) {
                let black: Vec<[f64; 4]> = if planted("spoil_bare") { Vec::new() } else { boxes.get(index).into_iter().chain(bars.get(index)).flatten().copied().collect() };
                shots.insert(*index, shot::take(&original, *index, &black)?);
            }
            shots[index].put(&mut doc, page)?;
        }
        let mut more: BTreeMap<usize, &'static str> = BTreeMap::new();
        for (no, page) in pages.iter().filter(|(no, _)| !shots.contains_key(&(**no as usize - 1))) {
            if lists::reach(&doc, *page).iter().any(|id| ties.objects.contains(id)) {
                more.insert(*no as usize - 1, TIED);
            }
        }
        let mut removed: Vec<String> = gone.iter().filter(|g| **g != "the links").map(|g| g.to_string()).collect();
        removed.extend(finish_file(&mut doc)?);
        hidden::neutral_spots(&mut doc);
        if !planted("notes_stay") {
            hidden::only_known_keys(&mut doc);
        }
        more.extend(fontall::cut_all(&mut doc, &touched).into_keys().map(|no| (no - 1, UNFIT)));
        if more.is_empty() {
            more.extend(hidden::in_names(&mut doc, &wanted, |p| shots.contains_key(&p))?.into_iter().map(|p| (p, NAMED)));
        }
        if more.is_empty() {
            links.put(&mut doc, |p| shots.contains_key(&p))?;
            lists::canonical(&mut doc);
            #[cfg(test)]
            sealed::spoil(&mut doc);
            let out = back(saved(&mut doc)?)?;
            let made = Made { original: d, shown, flat: &flat, shots: &shots, boxes: &boxes, bars: &bars, ties: &ties, links: &links };
            more = seal::look(&out, &made, clock).map_err(|e| said(e, UNCHECKED))?;
            if more.is_empty() {
                let reason = |p: usize| extra.get(&p).copied().unwrap_or(BOXED).to_string();
                let on = |all: &mut dyn Iterator<Item = usize>, picture: bool| {
                    all.filter(|p| shots.contains_key(p) == picture).map(|p| p + 1).collect::<BTreeSet<_>>().into_iter().collect()
                };
                return Ok(Outcome {
                    pdf: out,
                    pages: shots.keys().map(|p| PageOutcome { page: p + 1, kind: Kind::Picture { reason: reason(*p) } }).collect(),
                    removed,
                    unread: Vec::new(),
                    told: Some(Told {
                        as_wide: asked.iter().any(|r| !r.whole_lines),
                        locked,
                        links_gone: on(&mut links.pages(), true),
                        links_telling: on(&mut links.telling.keys().copied(), false),
                        links_odd: on(&mut links.odd.keys().copied(), false),
                        others: !boxes.is_empty() && pages.len() > boxes.len(),
                    }),
                });
            }
        }
        let known = extra.len();
        for (p, why) in more.into_iter().filter(|(p, _)| !boxes.contains_key(p)) {
            extra.entry(p).or_insert(why);
        }
        if extra.len() == known {
            break;
        }
    }
    bail!("the copy could not be made reliable, so none was written")
}

fn counted(pages: &[usize]) -> String {
    pages.iter().map(|p| p.to_string()).collect::<Vec<_>>().join(", ")
}

impl Told {
    pub fn notes(&self, w: &Written) -> Vec<String> {
        let mut out = Vec::new();
        let mut why: Vec<(&str, Vec<usize>)> = vec![(BOXED, Vec::new())];
        for p in &w.pages {
            let Kind::Picture { reason } = &p.kind else { continue };
            match why.iter_mut().find(|w| w.0 == reason) {
                Some(w) => w.1.push(p.page),
                None => why.push((reason, vec![p.page])),
            }
        }
        out.extend(why.iter().filter(|w| !w.1.is_empty()).map(|(reason, pages)| format!("Page(s) {} became a picture: {reason}", counted(pages))));
        let shared: Vec<usize> = why.iter().filter(|w| matches!(w.0, TIED | INSIDE)).flat_map(|w| w.1.iter().copied()).collect::<BTreeSet<_>>().into_iter().collect();
        if !shared.is_empty() {
            out.push(format!("Page(s) {}: {LOOK_THERE}", counted(&shared)));
        }
        if self.others {
            out.push(LOOK_ELSEWHERE.to_string());
        }
        out.push("The words on a page that is a picture cannot be searched or copied any more".to_string());
        if self.as_wide {
            out.push("A black bar is as wide as what it covers, so the space it takes shows; \"Cover whole lines\" hides that too".to_string());
        }
        if self.locked {
            out.push("The password against printing or copying is not in the copy".to_string());
        }
        for (pages, what) in [
            (&self.links_gone, "the links are gone, because the page is a picture"),
            (&self.links_telling, "a link with a covered word in its address is gone"),
            (&self.links_odd, "a link that leads to another file, to a program or nowhere is gone"),
        ] {
            if !pages.is_empty() {
                out.push(format!("Page(s) {}: {what}", counted(pages)));
            }
        }
        if !w.removed.is_empty() {
            out.push(format!("Not in the copy: {}", w.removed.join("; ")));
        }
        out
    }
}
