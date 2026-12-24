use super::fontnames::{said_in, without_digits};
use super::lists::{self, Holder};
use super::words::{self, Covered, Letter};
use super::{gate, Rect, UNREAD};
use crate::clean::limits::{Clock, LETTERS_COMPARED};
use anyhow::{anyhow, Result};
use lopdf::{Dictionary, Document, Object, ObjectId};
use pdfium_render::prelude::*;
use std::collections::{BTreeMap, BTreeSet};

const DPI: f32 = 150.0;
const LONGEST: i32 = 6000;
const SEEN: u8 = 40;
const CROSSED: f64 = 0.3;
const ROWS: f64 = 256.0;

pub struct Wanted {
    covered: Covered,
    solid: BTreeSet<String>,
}

fn is_letter(c: char) -> bool {
    c.is_alphanumeric() || ('\u{E000}'..='\u{F8FF}').contains(&c)
}

impl Wanted {
    pub fn under(pdfs: &[&[u8]], boxes: &BTreeMap<usize, Vec<[f64; 4]>>) -> Result<Wanted> {
        let covered = words::covered(pdfs, boxes)?;
        let solid = covered.solid().clone();
        Ok(Wanted { covered, solid })
    }

    pub fn is_empty(&self) -> bool {
        self.covered.is_empty()
    }

    pub fn is_in(&self, text: &str) -> bool {
        self.covered.in_text(text).is_some()
    }

    pub fn is_inside(&self, bytes: &[u8]) -> bool {
        let plain =
            |step: usize, from: usize| -> String { bytes.iter().skip(from).step_by(step).map(|b| *b as char).filter(|c| is_letter(*c)).flat_map(char::to_lowercase).collect() };
        [plain(1, 0), plain(2, 0), plain(2, 1)].iter().any(|t| self.solid.iter().any(|s| t.contains(s.as_str())))
    }

    pub fn is_written(&self, bytes: &[u8]) -> bool {
        let mut marks: Vec<Vec<u8>> = Vec::new();
        for w in &self.solid {
            marks.push(w.as_bytes().to_vec());
            marks.push(w.encode_utf16().flat_map(u16::to_be_bytes).collect());
        }
        let mut starts = [false; 256];
        for b in marks.iter().filter_map(|m| m.first()) {
            starts[b.to_ascii_lowercase() as usize] = true;
            starts[b.to_ascii_uppercase() as usize] = true;
        }
        bytes.iter().enumerate().any(|(at, b)| starts[*b as usize] && marks.iter().any(|m| bytes.get(at..at + m.len()).is_some_and(|part| part.eq_ignore_ascii_case(m))))
    }
}

fn without_text(doc: &Document, pages: &[ObjectId]) -> (Document, BTreeSet<ObjectId>) {
    let (mut out, mut clipped) = (doc.clone(), BTreeSet::new());
    for pid in pages {
        let forms = lists::reach(doc, *pid).into_iter().filter(|id| doc.get_object(*id).and_then(|o| o.as_stream()).is_ok_and(|s| s.dict.has(b"BBox"))).map(Holder::Stream);
        for h in std::iter::once(Holder::Page(*pid)).chain(forms) {
            let Some((mut ops, res)) = lists::read(doc, h) else { continue };
            if ops.iter().any(|o| o.operator == "Tr" && o.operands.first().and_then(super::content::num).is_some_and(|v| v >= 4.0)) {
                clipped.insert(*pid);
            }
            ops.retain(|o| !matches!(o.operator.as_str(), "Tj" | "TJ" | "'" | "\""));
            let _ = lists::write(&mut out, h, ops, Some(res));
        }
    }
    (out, clipped)
}

fn drawn(page: &PdfPage) -> Result<image::RgbImage> {
    let config = PdfRenderConfig::new().scale_page_by_factor(DPI / 72.0).set_maximum_width(LONGEST).set_maximum_height(LONGEST);
    Ok(page.render_with_config(&config).map_err(|_| anyhow!(UNREAD))?.as_image()?.to_rgb8())
}

fn is_seen(l: &Letter, with: &image::RgbImage, bare: &image::RgbImage) -> bool {
    let Some(ink) = l.ink.filter(|_| l.painted) else { return false };
    let (w, h) = (with.width() as f64, with.height() as f64);
    let side = |v: f64, most: f64| v.clamp(0.0, most) as u32;
    let (x0, y0, x1, y1) = (side(ink[0] * w, w), side(ink[1] * h, h), side((ink[2] * w).ceil(), w), side((ink[3] * h).ceil(), h));
    (y0..y1).any(|y| (x0..x1).any(|x| with.get_pixel(x, y).0.iter().zip(bare.get_pixel(x, y).0).any(|(a, b)| a.abs_diff(b) >= SEEN)))
}

fn is_crossed(all: &[Letter], at: &BTreeSet<usize>, clock: Clock) -> Result<bool> {
    let area = |r: &Rect| (r[2] - r[0]).max(0.0) * (r[3] - r[1]).max(0.0);
    let shared = |a: &Rect, b: &Rect| area(&[a[0].max(b[0]), a[1].max(b[1]), a[2].min(b[2]), a[3].min(b[3])]);
    let rows = |r: &Rect| (r[1] * ROWS).floor() as i64..=(r[3] * ROWS).floor().min(r[1] * ROWS + ROWS) as i64;
    let mut others: BTreeMap<i64, Vec<(char, Rect)>> = BTreeMap::new();
    for (sign, ink) in all.iter().enumerate().filter(|(k, _)| !at.contains(k)).filter_map(|(_, l)| Some((l.sign, l.ink?))) {
        rows(&ink).for_each(|y| others.entry(y).or_default().push((sign, ink)));
    }
    let mut compared = 0;
    for (l, ink) in at.iter().filter_map(|k| Some((&all[*k], all[*k].ink?))) {
        clock.check()?;
        for near in rows(&ink).filter_map(|y| others.get(&y)) {
            compared += near.len();
            if compared > LETTERS_COMPARED || near.iter().any(|(sign, r)| *sign != l.sign && shared(&ink, r) > CROSSED * area(&ink).min(area(r))) {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

pub fn pages(base: &Document, flat: &[u8], wanted: &Wanted, pass: impl Fn(usize) -> bool, clock: Clock) -> Result<BTreeSet<usize>> {
    let mut out = BTreeSet::new();
    if wanted.is_empty() || super::planted("no_hidden") {
        return Ok(out);
    }
    let pdf = gate::open(flat)?;
    let ids = base.get_pages();
    let mut found: BTreeMap<usize, Vec<Letter>> = BTreeMap::new();
    for index in (0..pdf.pages().len() as usize).filter(|i| !pass(*i)) {
        clock.check()?;
        let read = words::read(&gate::page_of(&pdf, index)?)?;
        let at: BTreeSet<usize> = wanted.covered.places(&read, false).into_iter().flat_map(|p| p.at).map(|k| read.original(k)).collect();
        if is_crossed(&read.letters, &at, clock)? {
            out.insert(index);
        } else if !at.is_empty() {
            found.insert(index, read.letters.into_iter().enumerate().filter(|(k, _)| at.contains(k)).map(|(_, l)| l).collect());
        }
    }
    let on: Vec<ObjectId> = found.keys().filter_map(|i| ids.get(&(*i as u32 + 1)).copied()).collect();
    if on.is_empty() {
        return Ok(out);
    }
    let (mut bare, clipped) = without_text(base, &on);
    let mut bytes = Vec::new();
    bare.save_to(&mut bytes).map_err(|_| anyhow!(UNREAD))?;
    let bare = gate::open(&bytes)?;
    for (index, letters) in found {
        clock.check()?;
        if ids.get(&(index as u32 + 1)).is_some_and(|p| clipped.contains(p)) {
            out.insert(index);
            continue;
        }
        let (with, without) = (drawn(&gate::page_of(&pdf, index)?)?, drawn(&gate::page_of(&bare, index)?)?);
        if with.dimensions() != without.dimensions() || !letters.iter().all(|l| is_seen(l, &with, &without)) {
            out.insert(index);
        }
    }
    Ok(out)
}

fn mask_groups(o: &Object, out: &mut BTreeSet<ObjectId>) {
    let inside = |d: &Dictionary, out: &mut BTreeSet<ObjectId>| {
        if d.get(b"S").and_then(|n| n.as_name()).is_ok_and(|n| matches!(n, b"Alpha" | b"Luminosity")) {
            out.extend(d.get(b"G").and_then(|g| g.as_reference()));
        }
        d.iter().for_each(|(_, v)| mask_groups(v, out));
    };
    match o {
        Object::Dictionary(d) => inside(d, out),
        Object::Stream(s) => inside(&s.dict, out),
        Object::Array(a) => a.iter().for_each(|o| mask_groups(o, out)),
        _ => {}
    }
}

fn is_pattern(o: &Object) -> bool {
    o.as_stream().is_ok_and(|s| s.dict.get(b"PatternType").is_ok_and(|n| n.as_i64().ok() == Some(1)))
}

fn writes(doc: &Document, id: ObjectId) -> Option<bool> {
    let mut text = false;
    for id in lists::reach(doc, id).into_iter().filter(|i| *i == id || doc.get_object(*i).and_then(|o| o.as_stream()).is_ok_and(|s| s.dict.has(b"BBox"))) {
        text |= lists::read(doc, Holder::Stream(id))?.0.iter().any(|o| matches!(o.operator.as_str(), "Tj" | "TJ" | "'" | "\""));
    }
    Some(text)
}

pub fn inside_of(base: &Document, wanted: &Wanted, pass: impl Fn(usize) -> bool, clock: Clock) -> Result<BTreeSet<usize>> {
    let mut out = BTreeSet::new();
    if wanted.is_empty() || super::planted("no_inside") {
        return Ok(out);
    }
    let mut all: BTreeSet<ObjectId> = base.objects.iter().filter(|(_, o)| is_pattern(o)).map(|(id, _)| *id).collect();
    base.objects.values().for_each(|o| mask_groups(o, &mut all));
    if all.is_empty() {
        return Ok(out);
    }
    let pages: Vec<(usize, Vec<ObjectId>)> = base
        .get_pages()
        .into_iter()
        .map(|(no, page)| (no as usize - 1, page))
        .filter(|(index, _)| !pass(*index))
        .map(|(index, page)| (index, lists::reach(base, page).into_iter().filter(|id| all.contains(id)).collect()))
        .collect();
    let used: BTreeSet<ObjectId> = pages.iter().flat_map(|(_, ids)| ids).copied().collect();
    let mut bad = BTreeSet::new();
    let mut written = Vec::new();
    for id in used {
        clock.check()?;
        match writes(base, id) {
            Some(true) => written.push(id),
            Some(false) => {}
            None => {
                bad.insert(id);
            }
        }
    }
    if !written.is_empty() {
        let bytes = as_pages(base, &written)?;
        let pdf = gate::open(&bytes)?;
        for (k, id) in written.iter().enumerate() {
            clock.check()?;
            let read = words::read(&gate::page_of(&pdf, k)?)?;
            if read.unknown > 0 || read.letters.is_empty() || !wanted.covered.places(&read, false).is_empty() {
                bad.insert(*id);
            }
        }
    }
    out.extend(pages.into_iter().filter(|(_, ids)| ids.iter().any(|id| bad.contains(id))).map(|(index, _)| index));
    Ok(out)
}

fn as_pages(base: &Document, streams: &[ObjectId]) -> Result<Vec<u8>> {
    let mut doc = base.clone();
    let tree = doc.new_object_id();
    let mut kids: Vec<Object> = Vec::new();
    for id in streams {
        let mut look = doc.get_object(*id).and_then(|o| o.as_stream()).map_err(|_| anyhow!(UNREAD))?.clone();
        for k in [b"PatternType".as_slice(), b"PaintType", b"TilingType", b"XStep", b"YStep", b"Matrix", b"Group"] {
            look.dict.remove(k);
        }
        look.dict.set("Type", "XObject");
        look.dict.set("Subtype", "Form");
        let look = doc.add_object(look);
        let draw = doc.add_object(lopdf::Stream::new(Dictionary::new(), b"/X Do".to_vec()));
        let mut forms = Dictionary::new();
        forms.set("X", look);
        let mut lists = Dictionary::new();
        lists.set("XObject", forms);
        let mut page = Dictionary::new();
        page.set("Type", "Page");
        page.set("Parent", tree);
        page.set("MediaBox", vec![0.into(), 0.into(), 612.into(), 792.into()]);
        page.set("Contents", draw);
        page.set("Resources", lists);
        kids.push(doc.add_object(page).into());
    }
    let mut group = Dictionary::new();
    group.set("Type", "Pages");
    group.set("Count", kids.len() as i64);
    group.set("Kids", kids);
    doc.objects.insert(tree, Object::Dictionary(group));
    let mut catalog = Dictionary::new();
    catalog.set("Type", "Catalog");
    catalog.set("Pages", tree);
    let catalog = doc.add_object(catalog);
    doc.trailer.set("Root", catalog);
    doc.prune_objects();
    let mut out = Vec::new();
    doc.save_to(&mut out).map_err(|_| anyhow!(UNREAD))?;
    Ok(out)
}

const NAMING: [&[u8]; 3] = [b"BaseFont", b"FontName", b"FontFamily"];

fn neutral_fonts(o: &mut Object, wanted: &Wanted) {
    let Some(d) = super::own_dict(o) else { return };
    for k in NAMING {
        if let Ok(Object::Name(n)) = d.get(k) {
            if wanted.is_inside(n) {
                d.set(k, "AAAAAA+Font");
            }
        }
    }
    d.iter_mut().filter(|(_, v)| !matches!(v, Object::Stream(_))).for_each(|(_, v)| neutral_fonts(v, wanted));
}

fn told(o: &Object, custom: bool, wanted: &Wanted) -> bool {
    let inside = |d: &Dictionary| {
        d.iter().any(|(k, v)| {
            let glyphs = k == b"CharProcs";
            let named = v.as_dict().is_ok_and(|v| glyphs && v.iter().any(|(k, _)| wanted.is_inside(k)));
            named || told(v, NAMING.contains(&k.as_slice()) || matches!(k.as_slice(), b"Differences" | b"CMapName" | b"Name"), wanted)
        })
    };
    match o {
        Object::Name(n) => custom && wanted.is_inside(n),
        Object::String(s, _) => wanted.is_inside(s),
        Object::Array(a) => match a.as_slice() {
            [Object::Name(n), rest @ .., Object::String(colours, _)] if n == b"Indexed" || n == b"I" => {
                wanted.is_written(&without_digits(colours)) || rest.iter().any(|o| told(o, custom, wanted))
            }
            a => a.iter().any(|o| told(o, custom, wanted)),
        },
        Object::Dictionary(d) => inside(d),
        Object::Stream(s) => inside(&s.dict),
        _ => false,
    }
}

pub fn is_font_file(s: &lopdf::Stream) -> bool {
    match s.dict.get(b"Subtype").and_then(|n| n.as_name()) {
        Ok(n) => matches!(n, b"Type1C" | b"CIDFontType0C" | b"OpenType"),
        Err(_) => s.dict.has(b"Length1"),
    }
}

pub fn in_names(doc: &mut Document, wanted: &Wanted, pass: impl Fn(usize) -> bool) -> Result<BTreeSet<usize>> {
    let mut out = BTreeSet::new();
    if super::planted("names_stay") {
        return Ok(out);
    }
    doc.prune_objects();
    doc.objects.values_mut().for_each(|o| neutral_fonts(o, wanted));
    let program = |o: &Object| {
        o.as_stream().is_ok_and(|s| {
            is_font_file(s)
                && s.decompressed_content_with_limit(64 << 20).is_ok_and(|d| {
                    let said = said_in(&d);
                    said.names.iter().any(|n| wanted.is_inside(n)) || said.remarks.iter().any(|r| wanted.is_inside(&without_digits(r)))
                })
        })
    };
    let data = |o: &Object| o.as_stream().is_ok_and(|s| holds_data(&s.dict) && in_data(s, 256 << 20, wanted));
    let bad: BTreeSet<ObjectId> =
        doc.objects.iter().filter(|(_, o)| told(o, false, wanted) || program(o) || data(o) || in_pictures_between(o, wanted)).map(|(id, _)| *id).collect();
    if bad.is_empty() {
        return Ok(out);
    }
    let mut explained = BTreeSet::new();
    for (no, pid) in doc.get_pages() {
        let index = no as usize - 1;
        let met: Vec<ObjectId> = lists::reach(doc, pid).into_iter().filter(|id| bad.contains(id)).collect();
        if !met.is_empty() && !pass(index) {
            out.insert(index);
        }
        explained.extend(met);
    }
    if bad.iter().any(|b| !explained.contains(b)) {
        return Err(anyhow!("a name in the copy held a covered word, so none was written"));
    }
    Ok(out)
}

fn in_data(s: &lopdf::Stream, most: usize, wanted: &Wanted) -> bool {
    let packed = s.dict.has(b"Filter") || s.dict.has(b"F");
    packed && wanted.is_written(&s.content) || s.decompressed_content_with_limit(most).is_ok_and(|d| wanted.is_written(&without_digits(&d)))
}

fn in_pictures_between(o: &Object, wanted: &Wanted) -> bool {
    let Ok(s) = o.as_stream() else { return false };
    if holds_data(&s.dict) || is_font_file(s) {
        return false;
    }
    let Ok(all) = s.decompressed_content_with_limit(64 << 20) else { return false };
    let has = |mark: &[u8; 2]| all.windows(2).any(|w| w == mark);
    if !has(b"BI") || !has(b"ID") {
        return false;
    }
    let Ok(read) = lopdf::content::Content::decode(&all) else { return false };
    let pictures = read.operations.iter().filter(|op| op.operator == "BI").filter_map(|op| op.operands.first()?.as_stream().ok());
    pictures.into_iter().any(|s| in_data(s, 64 << 20, wanted))
}

fn holds_data(d: &Dictionary) -> bool {
    let image = d.get(b"Subtype").and_then(|n| n.as_name()).is_ok_and(|n| n == b"Image");
    image || [b"N".as_slice(), b"FunctionType", b"ShadingType"].iter().any(|k| d.has(k))
}

const FONT: &[&[u8]] = &[
    b"Type",
    b"Subtype",
    b"BaseFont",
    b"FirstChar",
    b"LastChar",
    b"Widths",
    b"FontDescriptor",
    b"Encoding",
    b"ToUnicode",
    b"DescendantFonts",
    b"CIDSystemInfo",
    b"DW",
    b"W",
    b"DW2",
    b"W2",
    b"CIDToGIDMap",
    b"FontBBox",
    b"FontMatrix",
    b"CharProcs",
    b"Resources",
];
const DESCRIPTOR: &[&[u8]] = &[
    b"Type",
    b"FontName",
    b"FontStretch",
    b"FontWeight",
    b"Flags",
    b"FontBBox",
    b"ItalicAngle",
    b"Ascent",
    b"Descent",
    b"Leading",
    b"CapHeight",
    b"XHeight",
    b"StemV",
    b"StemH",
    b"AvgWidth",
    b"MaxWidth",
    b"MissingWidth",
    b"FontFile",
    b"FontFile2",
    b"FontFile3",
];
const STATE: &[&[u8]] = &[
    b"Type", b"LW", b"LC", b"LJ", b"ML", b"D", b"RI", b"OP", b"op", b"OPM", b"Font", b"BG", b"BG2", b"UCR", b"UCR2", b"TR", b"TR2", b"HT", b"FL", b"SM", b"SA", b"BM", b"SMask",
    b"CA", b"ca", b"AIS", b"TK",
];
const GROUP: &[&[u8]] = &[b"Type", b"S", b"CS", b"I", b"K"];
const MASK: &[&[u8]] = &[b"Type", b"S", b"G", b"BC", b"TR"];
const PATTERN: &[&[u8]] =
    &[b"Type", b"PatternType", b"PaintType", b"TilingType", b"BBox", b"XStep", b"YStep", b"Resources", b"Matrix", b"Shading", b"ExtGState", b"Filter", b"DecodeParms", b"Length"];

fn known_keys(d: &Dictionary) -> Option<&'static [&'static [u8]]> {
    let is = |k: &[u8], n: &[u8]| d.get(k).and_then(|o| o.as_name()).is_ok_and(|o| o == n);
    match () {
        _ if is(b"Type", b"Font") => Some(FONT),
        _ if is(b"Type", b"FontDescriptor") || d.has(b"FontName") && d.has(b"Flags") => Some(DESCRIPTOR),
        _ if is(b"Type", b"ExtGState") => Some(STATE),
        _ if is(b"S", b"Transparency") => Some(GROUP),
        _ if d.has(b"G") && (is(b"S", b"Alpha") || is(b"S", b"Luminosity")) => Some(MASK),
        _ if d.has(b"PatternType") => Some(PATTERN),
        _ => None,
    }
}

fn plain(o: &mut Object, states: &mut BTreeSet<ObjectId>) {
    if let Object::Array(a) = o {
        a.iter_mut().for_each(|o| plain(o, states));
        return;
    }
    let Some(d) = super::own_dict(o) else { return };
    if let Some(keep) = known_keys(d) {
        super::keep_only(d, keep);
    }
    if let Ok(Object::Dictionary(all)) = d.get_mut(b"ExtGState") {
        for (_, state) in all.iter_mut() {
            match state {
                Object::Reference(id) => {
                    states.insert(*id);
                }
                Object::Dictionary(d) => super::keep_only(d, STATE),
                _ => {}
            }
        }
    }
    d.iter_mut().for_each(|(_, v)| plain(v, states));
}

pub fn only_known_keys(doc: &mut Document) {
    let mut states = BTreeSet::new();
    doc.objects.values_mut().for_each(|o| plain(o, &mut states));
    for id in states {
        if let Ok(d) = doc.get_dictionary_mut(id) {
            super::keep_only(d, STATE);
        }
    }
}

fn spots(o: &mut Object, names: &mut Vec<Vec<u8>>) {
    const KNOWN: [&[u8]; 6] = [b"All", b"None", b"Cyan", b"Magenta", b"Yellow", b"Black"];
    let mut renamed = |o: &mut Object| {
        if let Object::Name(n) = o {
            if !KNOWN.contains(&n.as_slice()) {
                let at = names.iter().position(|k| k == n).unwrap_or_else(|| {
                    names.push(n.clone());
                    names.len() - 1
                });
                *n = format!("Spot{}", at + 1).into_bytes();
            }
        }
    };
    match o {
        Object::Array(a) => {
            match a.first() {
                Some(Object::Name(n)) if n == b"Separation" => a.get_mut(1).into_iter().for_each(renamed),
                Some(Object::Name(n)) if n == b"DeviceN" => {
                    if let Some(Object::Array(all)) = a.get_mut(1) {
                        all.iter_mut().for_each(&mut renamed);
                    }
                    a.truncate(4);
                }
                _ => {}
            }
            a.iter_mut().for_each(|o| spots(o, names));
        }
        Object::Dictionary(d) => d.iter_mut().for_each(|(_, o)| spots(o, names)),
        Object::Stream(s) => s.dict.iter_mut().for_each(|(_, o)| spots(o, names)),
        _ => {}
    }
}

pub fn neutral_spots(doc: &mut Document) {
    if !super::planted("spots_stay") {
        let mut names = Vec::new();
        doc.objects.values_mut().for_each(|o| spots(o, &mut names));
    }
}
