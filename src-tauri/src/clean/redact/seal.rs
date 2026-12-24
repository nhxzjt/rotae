use super::links::Links;
use super::lists::{self, dict_of};
use super::shot::Shot;
use super::ties::{stream_key, Ties};
use super::{changed_pages, content, gate, PAGE_KEEP, UNCHECKED};
use crate::clean::limits::Clock;
use anyhow::{anyhow, bail, Result};
use lopdf::{Dictionary, Document, Object, ObjectId};
use pdfium_render::prelude::*;
use std::collections::{BTreeMap, BTreeSet};

pub const TIED: &str = "it shares something with a covered page that lies under a box";
pub const LINKS: &str = "its links could not be kept as they were";
pub const CHANGED: &str = "it would not have looked and read as before";
const PICTURE_PAGE: [&[u8]; 8] = [b"Type", b"Parent", b"MediaBox", b"CropBox", b"Rotate", b"UserUnit", b"Resources", b"Contents"];
const CATALOG: [&[u8]; 4] = [b"Type", b"Pages", b"Version", b"PageLayout"];
const TRAILER: [&[u8]; 9] = [b"Root", b"Size", b"ID", b"Type", b"W", b"Index", b"Filter", b"DecodeParms", b"Length"];
const PLACE: f64 = 0.01;

pub struct Made<'a> {
    pub original: &'a [u8],
    pub shown: &'a [u8],
    pub flat: &'a [u8],
    pub shots: &'a BTreeMap<usize, Shot>,
    pub boxes: &'a BTreeMap<usize, Vec<[f64; 4]>>,
    pub bars: &'a BTreeMap<usize, Vec<[f64; 4]>>,
    pub ties: &'a Ties,
    pub links: &'a Links,
}

fn only(d: &Dictionary, keys: &[&[u8]]) -> bool {
    d.iter().all(|(k, _)| keys.contains(&k.as_slice()))
}

fn is_one_picture(doc: &Document, page: ObjectId, shot: &Shot) -> Option<ObjectId> {
    let d = doc.get_dictionary(page).ok()?;
    let lists = d.get(b"Resources").ok().and_then(|o| dict_of(doc, o)).filter(|l| l.len() == 1)?;
    let own = lists.get(b"XObject").ok().and_then(|o| dict_of(doc, o)).filter(|l| l.len() == 1)?;
    let (name, id) = own.iter().next()?;
    let id = id.as_reference().ok()?;
    let picture = doc.get_object(id).ok()?.as_stream().ok()?;
    let ops = content::decode(doc, page).ok()?;
    let [open, cm, draw, close] = ops.as_slice() else { return None };
    let words = [open, cm, draw, close].map(|o| o.operator.as_str());
    let placed: Vec<f64> = cm.operands.iter().filter_map(content::num).collect();
    let wanted = shot.place().1;
    let same = placed.len() == 6 && placed.iter().zip(wanted).all(|(a, b)| (a - b).abs() <= PLACE);
    let plain = only(d, &PICTURE_PAGE) && picture.content == shot.picture.content && picture.dict.len() == shot.picture.dict.len();
    let drawn = words == ["q", "cm", "Do", "Q"] && draw.operands.first().is_some_and(|o| o.as_name().ok() == Some(name.as_slice()));
    (plain && same && drawn).then_some(id)
}

type LinkSeen = ([i64; 4], String);

fn links_on(page: &PdfPage, doc: &PdfDocument) -> BTreeSet<LinkSeen> {
    page.links()
        .iter()
        .map(|l| {
            let at = l.rect().map_or([0; 4], |r| [r.left(), r.bottom(), r.right(), r.top()].map(|v| (v.value * 10.0).round() as i64));
            let address = l.action().and_then(|a| a.as_uri_action().and_then(|u| u.uri().ok()));
            let place = || {
                let from_action = l.action().and_then(|a| a.as_local_destination_action().and_then(|d| d.destination().ok()?.page_index().ok()));
                l.destination().and_then(|d| d.page_index().ok()).or(from_action).filter(|n| (0..doc.pages().len()).contains(n)).map(|n| n.to_string())
            };
            (at, address.or_else(place).unwrap_or_default())
        })
        .collect()
}

pub fn look(copy: &[u8], m: &Made, clock: Clock) -> Result<BTreeMap<usize, &'static str>> {
    let mut out: BTreeMap<usize, &'static str> = BTreeMap::new();
    if super::gate_open() {
        return Ok(out);
    }
    let bad = || anyhow!(UNCHECKED);
    let doc = Document::load_mem(copy).map_err(|_| bad())?;
    let pages = doc.get_pages();
    let known: BTreeSet<ObjectId> = doc.trailer.iter().flat_map(|(_, o)| lists::everything_from(&doc, o)).collect();
    if doc.was_encrypted() || crate::clean::pdf::unloaded_objects(copy, &doc) > 0 {
        bail!(UNCHECKED);
    }
    if !only(&doc.trailer, &TRAILER) || !only(doc.catalog().map_err(|_| bad())?, &CATALOG) {
        bail!("the copy held more about itself than it should, so none was written");
    }
    let index = |o: &Object| o.as_stream().is_ok_and(|s| s.dict.get(b"Type").is_ok_and(|n| matches!(n.as_name(), Ok(b"XRef" | b"ObjStm"))));
    if doc.objects.iter().any(|(id, o)| !known.contains(id) && !index(o)) {
        bail!("the copy held something that no page shows, so none was written");
    }
    gate::same_pages(m.original, copy)?;

    let mut own: BTreeSet<ObjectId> = BTreeSet::new();
    let mut rest: BTreeMap<usize, BTreeSet<ObjectId>> = BTreeMap::new();
    for (no, page) in &pages {
        let index = *no as usize - 1;
        match m.shots.get(&index) {
            Some(shot) => {
                let Some(id) = is_one_picture(&doc, *page, shot) else { bail!("page {no} of the copy was not one picture, so none was written") };
                own.insert(id);
            }
            None => {
                let d = doc.get_dictionary(*page)?;
                let marks = d.get(b"Annots").ok().and_then(|o| doc.dereference(o).ok()).and_then(|(_, o)| o.as_array().ok());
                let links = marks.is_none_or(|l| l.iter().all(|a| dict_of(&doc, a).is_some_and(|d| d.get(b"Subtype").is_ok_and(|n| n.as_name().ok() == Some(b"Link")))));
                let keys: Vec<&[u8]> = PAGE_KEEP.iter().copied().chain([b"Annots".as_slice()]).collect();
                if !links || !only(d, &keys) {
                    bail!("page {no} of the copy held more than it should, so none was written");
                }
                rest.insert(index, lists::reach(&doc, *page));
            }
        }
    }
    let hot: BTreeSet<ObjectId> = doc
        .objects
        .iter()
        .filter(|(id, _)| !own.contains(id))
        .filter(|(_, o)| o.as_stream().ok().and_then(|s| stream_key(&doc, s)).is_some_and(|k| m.ties.bytes.contains(&k)))
        .map(|(id, _)| *id)
        .collect();
    for (index, reached) in &rest {
        if own.iter().any(|p| reached.contains(p)) {
            bail!("a page of the copy led to the picture of another page, so none was written");
        }
        if hot.iter().any(|h| reached.contains(h)) {
            out.insert(*index, TIED);
        }
    }
    if hot.iter().any(|h| !rest.values().any(|r| r.contains(h))) {
        bail!("the copy held something that lay under a box, so none was written");
    }

    let covered: Vec<gate::Page> = m
        .shots
        .keys()
        .map(|i| match m.boxes.get(i) {
            Some(b) => gate::Page { index: *i, boxes: b.clone(), way: gate::Way::Picture { burnt: true, bars: m.bars.get(i).cloned().unwrap_or_default() } },
            None => gate::Page { index: *i, boxes: Vec::new(), way: gate::Way::Picture { burnt: false, bars: Vec::new() } },
        })
        .collect();
    if let Some((index, why)) = gate::Gate::new(m.original, m.flat, clock).look(copy, &covered)?.first() {
        bail!("{why} (page {}), so none was written", index + 1);
    }

    let (before, now) = (gate::open(m.original)?, gate::open(copy)?);
    for index in 0..pages.len() {
        clock.check()?;
        let (a, b) = (gate::page_of(&before, index)?, gate::page_of(&now, index)?);
        if gate::quarter_turns(&a) != gate::quarter_turns(&b) {
            bail!("page {} of the copy was turned in another way than the original, so none was written", index + 1);
        }
        if m.shots.contains_key(&index) {
            let letters = b.text().map_err(|_| bad())?.chars().len();
            if letters > 0 || !b.annotations().is_empty() {
                bail!("page {} of the copy was not one picture, so none was written", index + 1);
            }
            continue;
        }
        let (was, is) = (links_on(&a, &before), links_on(&b, &now));
        if was.difference(&is).count() > m.links.left_out(index) || is.len() > m.links.kept(index) {
            out.entry(index).or_insert(LINKS);
        }
    }
    for (index, _) in changed_pages(m.shown, m.flat, copy, clock, |p| m.shots.contains_key(&p))? {
        out.entry(index).or_insert(CHANGED);
    }
    Ok(out)
}
