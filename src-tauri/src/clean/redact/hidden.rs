use super::content::bounds_of;
use super::lists::{self, Holder};
use super::{gate, Rect, UNREAD};
use crate::clean::limits::Clock;
use anyhow::{anyhow, Result};
use lopdf::{Dictionary, Document, Object, ObjectId};
use pdfium_render::prelude::*;
use std::collections::{BTreeMap, BTreeSet};

const DPI: f32 = 150.0;
const LONGEST: i32 = 6000;
const SEEN: u8 = 40;
const CROSSED: f64 = 0.3;
const SOLID: usize = 5;
const LONG: usize = 8;
const COMMON: [&str; 78] = [
    "about", "after", "all", "am", "an", "and", "any", "are", "as", "at", "be", "been", "but", "by", "can", "date", "did", "do", "dr", "for", "from", "go", "had", "has", "have",
    "he", "her", "him", "his", "how", "if", "in", "into", "is", "it", "its", "may", "me", "mr", "mrs", "ms", "my", "name", "no", "not", "of", "on", "one", "or", "our", "out",
    "page", "she", "so", "some", "such", "than", "that", "the", "their", "them", "then", "there", "these", "they", "this", "to", "up", "us", "was", "we", "were", "when", "which",
    "who", "will", "with", "you",
];

struct Letter {
    sign: char,
    capital: bool,
    word: usize,
    cell: Rect,
    ink: Option<Rect>,
    painted: bool,
}

pub struct Wanted {
    words: BTreeSet<String>,
    solid: BTreeSet<String>,
}

fn is_letter(c: char) -> bool {
    c.is_alphanumeric() || ('\u{E000}'..='\u{F8FF}').contains(&c)
}

fn letters(page: &PdfPage) -> Result<Vec<Letter>> {
    let to_shown = gate::shown_place(page)?;
    let text = page.text().map_err(|_| anyhow!(UNREAD))?;
    let place = |b: PdfRect| bounds_of(&to_shown, b.left().value as f64, b.bottom().value as f64, b.right().value as f64, b.top().value as f64);
    let (mut out, mut word, mut open) = (Vec::new(), 0, false);
    for c in text.chars().iter() {
        let (sign, cell) = (c.unicode_char().unwrap_or(' '), c.loose_bounds());
        let Some(cell) = cell.ok().filter(|_| is_letter(sign)) else {
            word += open as usize;
            open = false;
            continue;
        };
        open = true;
        let ink = c.tight_bounds().ok().map(place);
        let painted = !matches!(c.render_mode(), Ok(PdfPageTextRenderMode::Invisible | PdfPageTextRenderMode::InvisibleClipping));
        out.extend(sign.to_lowercase().map(|s| Letter { sign: s, capital: !sign.is_lowercase() && !sign.is_ascii_digit(), word, cell: place(cell), ink, painted }));
    }
    Ok(out)
}

fn telling(word: &str, capital: bool) -> bool {
    let n = word.chars().count();
    !COMMON.contains(&word) && (n >= LONG || n >= 2 && capital || n >= 3 && word.chars().any(|c| c.is_ascii_digit()))
}

fn words_of(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split(|c: char| !is_letter(c)).filter(|w| !w.is_empty()).map(str::to_lowercase)
}

impl Wanted {
    pub fn under(flat: &[u8], boxes: &BTreeMap<usize, Vec<[f64; 4]>>) -> Result<Wanted> {
        let pdf = gate::open(flat)?;
        let mut out = Wanted { words: BTreeSet::new(), solid: BTreeSet::new() };
        for (index, boxes) in boxes {
            let all = letters(&gate::page_of(&pdf, *index)?)?;
            let covered = |l: &&Letter| {
                let (x, y) = ((l.cell[0] + l.cell[2]) / 2.0, (l.cell[1] + l.cell[3]) / 2.0);
                boxes.iter().any(|b| x >= b[0] && x <= b[0] + b[2] && y >= b[1] && y <= b[1] + b[3])
            };
            let mut found: BTreeMap<usize, Vec<&Letter>> = BTreeMap::new();
            all.iter().filter(covered).for_each(|l| found.entry(l.word).or_default().push(l));
            let mut row: Vec<(usize, String, bool)> = Vec::new();
            for (at, word) in found {
                let text: String = word.iter().map(|l| l.sign).collect();
                let tells = telling(&text, word[0].capital);
                if row.last().is_some_and(|r| r.0 + 1 != at) {
                    out.keep(&std::mem::take(&mut row));
                }
                row.push((at, text, tells));
            }
            out.keep(&row);
        }
        Ok(out)
    }

    fn keep(&mut self, row: &[(usize, String, bool)]) {
        for (_, w, _) in row.iter().filter(|r| r.2) {
            if w.chars().count() >= SOLID {
                self.solid.insert(w.clone());
            }
            self.words.insert(w.clone());
        }
        let all: String = row.iter().map(|r| r.1.as_str()).collect();
        if row.len() > 1 && all.chars().count() >= SOLID && row.iter().any(|r| r.2) {
            self.solid.insert(all);
        }
    }

    pub fn is_empty(&self) -> bool {
        self.words.is_empty() && self.solid.is_empty()
    }

    pub fn is_in(&self, text: &str) -> bool {
        let solid: String = words_of(text).collect();
        self.solid.iter().any(|s| solid.contains(s.as_str())) || words_of(text).any(|w| self.words.contains(&w))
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

    fn places(&self, page: &[Letter]) -> Vec<std::ops::Range<usize>> {
        let mut out = Vec::new();
        let mut at = 0;
        for w in page.chunk_by(|a, b| a.word == b.word) {
            if self.words.contains(&w.iter().map(|l| l.sign).collect::<String>()) {
                out.push(at..at + w.len());
            }
            at += w.len();
        }
        let (mut text, mut starts) = (String::new(), Vec::new());
        for (k, l) in page.iter().enumerate() {
            starts.extend(std::iter::repeat_n(k, l.sign.len_utf8()));
            text.push(l.sign);
        }
        for s in &self.solid {
            out.extend(text.match_indices(s.as_str()).map(|(b, m)| starts[b]..starts[b + m.len() - 1] + 1));
        }
        out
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

fn is_crossed(all: &[Letter], at: &BTreeSet<usize>) -> bool {
    let area = |r: &Rect| (r[2] - r[0]).max(0.0) * (r[3] - r[1]).max(0.0);
    let shared = |a: &Rect, b: &Rect| area(&[a[0].max(b[0]), a[1].max(b[1]), a[2].min(b[2]), a[3].min(b[3])]);
    let others: Vec<(&Letter, Rect)> = all.iter().enumerate().filter(|(k, _)| !at.contains(k)).filter_map(|(_, l)| Some((l, l.ink?))).collect();
    at.iter().filter_map(|k| Some((&all[*k], all[*k].ink?))).any(|(l, ink)| others.iter().any(|(o, r)| o.sign != l.sign && shared(&ink, r) > CROSSED * area(&ink).min(area(r))))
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
        let all = letters(&gate::page_of(&pdf, index)?)?;
        let at: BTreeSet<usize> = wanted.places(&all).into_iter().flatten().collect();
        if is_crossed(&all, &at) {
            out.insert(index);
        } else if !at.is_empty() {
            found.insert(index, all.into_iter().enumerate().filter(|(k, _)| at.contains(k)).map(|(_, l)| l).collect());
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
        Object::Array(a) => a.iter().any(|o| told(o, custom, wanted)),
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
    doc.objects.values_mut().for_each(|o| neutral_fonts(o, wanted));
    let program = |o: &Object| o.as_stream().is_ok_and(|s| is_font_file(s) && s.decompressed_content_with_limit(64 << 20).is_ok_and(|d| wanted.is_inside(&d)));
    let data = |o: &Object| {
        o.as_stream().is_ok_and(|s| holds_data(&s.dict) && (wanted.is_written(&s.content) || s.decompressed_content_with_limit(256 << 20).is_ok_and(|d| wanted.is_written(&d))))
    };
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
    pictures.into_iter().any(|s| wanted.is_written(&s.content) || s.decompressed_content_with_limit(64 << 20).is_ok_and(|d| wanted.is_written(&d)))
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
