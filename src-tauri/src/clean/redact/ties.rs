use super::content::{bounds_of, decode, known, meets, mul, num, Mat, Rect, ID};
use super::font::Font;
use super::lists::{self, dict_of};
use super::{bands, from_user, gate, numbers, rotation, to_user, visible_box};
use crate::clean::limits::Clock;
use anyhow::Result;
use lopdf::content::{Content, Operation};
use lopdf::{Dictionary, Document, Object, ObjectId, Stream};
use pdfium_render::prelude::{PdfPageObject, PdfPageObjectCommon};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::rc::Rc;

const DEEPEST: usize = 24;
const LARGEST: usize = 256 << 20;
const FEW_DOTS: i64 = 64;
const LONG_SHAPE: usize = 64;
const LETTER_SHAPE: usize = 6;
const RUN: usize = 5;
const GRID: usize = 96;
const SAME_SHAPE: f64 = 0.03;
const SAME_TONE: u8 = 4;
const TONE_SHARE: u8 = 10;
const SLACK: f64 = 0.5;
const NEAR: f64 = 2.0;
const BELOW: f64 = -0.35;
const ABOVE: f64 = 1.05;
const BESIDE: f64 = 0.3;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Part {
    Object(ObjectId),
    Bytes(u64),
    Drawing(u64),
}

type Parts = HashSet<Part>;

#[derive(Default)]
pub struct Ties {
    pub pages: BTreeSet<usize>,
    pub objects: BTreeSet<ObjectId>,
    pub bytes: HashSet<u64>,
}

struct Unsure;

pub fn key_of(d: &[u8]) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    d.hash(&mut h);
    h.finish()
}

fn name_in<'a>(doc: &'a Document, d: &'a Dictionary, k: &[u8]) -> &'a [u8] {
    d.get(k).ok().and_then(|o| doc.dereference(o).ok()).and_then(|(_, o)| o.as_name().ok()).unwrap_or(b"")
}

fn whole(doc: &Document, d: &Dictionary, k: &[u8]) -> i64 {
    d.get(k).ok().and_then(|o| doc.dereference(o).ok()).and_then(|(_, o)| num(o)).unwrap_or(0.0) as i64
}

fn is_picture(doc: &Document, s: &Stream) -> bool {
    name_in(doc, &s.dict, b"Subtype") == b"Image"
}

fn tells_nothing(doc: &Document, s: &Stream) -> bool {
    is_picture(doc, s) && whole(doc, &s.dict, b"Width") * whole(doc, &s.dict, b"Height") <= FEW_DOTS
}

pub fn stream_key(doc: &Document, s: &Stream) -> Option<u64> {
    if tells_nothing(doc, s) {
        return None;
    }
    if is_picture(doc, s) {
        return Some(key_of(&s.content));
    }
    Some(s.decompressed_content_with_limit(LARGEST).map_or_else(|_| key_of(&s.content), |d| key_of(&d)))
}

fn draws(s: &Stream) -> bool {
    s.dict.has(b"PatternType") || s.dict.has(b"ShadingType") || s.dict.get(b"Subtype").is_ok_and(|n| matches!(n.as_name(), Ok(b"Image" | b"Form")))
}

fn operand(op: &Operation) -> &[u8] {
    op.operands.first().and_then(|o| o.as_name().ok()).unwrap_or(b"")
}

fn entry<'a>(doc: &'a Document, res: &'a Dictionary, list: &[u8], name: &[u8]) -> Option<&'a Object> {
    res.get(list).ok().and_then(|o| dict_of(doc, o)).and_then(|d| d.get(name).ok())
}

fn numbers_of(op: &Operation, n: usize) -> Result<Vec<f64>, Unsure> {
    let v: Option<Vec<f64>> = op.operands.iter().map(num).collect();
    v.filter(|v| v.len() == n).ok_or(Unsure)
}

fn own_lists(doc: &Document, s: &Stream) -> Option<Dictionary> {
    s.dict.get(b"Resources").ok().and_then(|o| dict_of(doc, o)).cloned()
}

fn instructions(s: &Stream) -> Result<Vec<Operation>, Unsure> {
    let bytes = s.decompressed_content_with_limit(LARGEST).map_err(|_| Unsure)?;
    Ok(known(Content::decode(&bytes).map_err(|_| Unsure)?.operations))
}

fn inline_picture(op: &Operation) -> Option<Part> {
    let s = op.operands.first()?.as_stream().ok()?;
    let side = |a: &[u8], b: &[u8]| s.dict.get(a).or_else(|_| s.dict.get(b)).ok().and_then(num).unwrap_or(0.0) as i64;
    (side(b"W", b"Width") * side(b"H", b"Height") > FEW_DOTS).then(|| Part::Drawing(key_of(&s.content)))
}

#[derive(Default)]
struct Shapes {
    points: Vec<(f64, f64)>,
    last: [Option<u64>; RUN],
}

impl Shapes {
    const GRID: f64 = 0.01;
    const OFF: f64 = 0.0037;

    fn add(&mut self, op: &Operation) {
        if matches!(op.operator.as_str(), "m" | "l" | "c" | "v" | "y") {
            let v: Vec<f64> = op.operands.iter().filter_map(num).collect();
            self.points.extend(v.as_chunks::<2>().0.iter().map(|p| (p[0], p[1])));
        }
    }

    fn end(&mut self) -> Vec<Part> {
        let points = std::mem::take(&mut self.points);
        let mut out = Vec::new();
        let first = points.first().copied().unwrap_or_default();
        let shape: Vec<(i64, i64)> =
            points.iter().map(|p| (((p.0 - first.0 + Self::OFF) / Self::GRID).floor() as i64, ((p.1 - first.1 + Self::OFF) / Self::GRID).floor() as i64)).collect();
        let mut h = std::collections::hash_map::DefaultHasher::new();
        shape.hash(&mut h);
        let key = h.finish();
        if points.len() >= LONG_SHAPE {
            out.push(Part::Drawing(key));
        }
        self.last.rotate_left(1);
        self.last[RUN - 1] = (points.len() >= LETTER_SHAPE).then_some(key);
        if self.last.iter().all(Option::is_some) && self.last.iter().any(|k| *k != self.last[0]) {
            out.push(Part::Drawing(key_of(&self.last.iter().flatten().flat_map(|k| k.to_be_bytes()).collect::<Vec<u8>>())));
        }
        out
    }
}

#[derive(Default)]
struct Plain {
    pieces: Vec<Rect>,
    line: Vec<(f64, f64)>,
    odd: bool,
}

impl Plain {
    fn add(&mut self, op: &str, m: &Mat, v: &[f64]) {
        let turned = m[0].abs().max(m[3].abs()) > 1e-9 && m[1].abs().max(m[2].abs()) > 1e-9;
        self.odd |= turned || !matches!(op, "re" | "m" | "l");
        if op != "l" {
            self.close();
        }
        if op == "re" {
            self.pieces.push(bounds_of(m, v[0], v[1], v[0] + v[2], v[1] + v[3]));
        } else {
            self.line.extend(v.as_chunks::<2>().0.iter().map(|p| (p[0] * m[0] + p[1] * m[2] + m[4], p[0] * m[1] + p[1] * m[3] + m[5])));
        }
    }

    fn close(&mut self) {
        let mut p = std::mem::take(&mut self.line);
        if p.len() > 2 && p.first() == p.last() {
            p.pop();
        }
        if p.len() < 2 {
            return;
        }
        let level = p.windows(2).all(|w| (w[0].0 - w[1].0).abs() < 1e-3 || (w[0].1 - w[1].1).abs() < 1e-3);
        let at = |f: fn(f64, f64) -> f64, k: fn(&(f64, f64)) -> f64| p.iter().map(k).reduce(f).unwrap_or(0.0);
        let r = [at(f64::min, |p| p.0), at(f64::min, |p| p.1), at(f64::max, |p| p.0), at(f64::max, |p| p.1)];
        let corners = p.iter().all(|p| (p.0 - r[0]).abs().min((p.0 - r[2]).abs()) < 1e-3 && (p.1 - r[1]).abs().min((p.1 - r[3]).abs()) < 1e-3);
        self.odd |= !level || !corners || p.len() > 4;
        self.pieces.push(r);
    }

    fn end(&mut self, boxes: &[Rect]) -> bool {
        self.close();
        let Plain { pieces, odd, .. } = std::mem::take(self);
        odd || pieces.iter().any(|p| ends_under(p, boxes))
    }
}

fn ends_under(p: &Rect, boxes: &[Rect]) -> bool {
    let through = |b: &Rect, k: usize| p[k] < b[k] - SLACK && p[k + 2] > b[k + 2] + SLACK;
    boxes.iter().any(|b| meets(p, std::slice::from_ref(b)) && !through(b, 0) && !through(b, 1))
}

struct Letters {
    font: Option<Font>,
    parts: Parts,
}

struct Reader<'a> {
    doc: &'a Document,
    keys: HashMap<ObjectId, Vec<Part>>,
    used: HashMap<ObjectId, Rc<Parts>>,
    fonts: HashMap<ObjectId, Rc<Letters>>,
}

impl<'a> Reader<'a> {
    fn new(doc: &'a Document) -> Self {
        Reader { doc, keys: HashMap::new(), used: HashMap::new(), fonts: HashMap::new() }
    }

    fn stream(&self, id: ObjectId) -> Option<&'a Stream> {
        self.doc.get_object(id).ok().and_then(|o| o.as_stream().ok())
    }

    fn parts(&mut self, id: ObjectId) -> Vec<Part> {
        if let Some(p) = self.keys.get(&id) {
            return p.clone();
        }
        let p = match self.stream(id) {
            Some(s) => stream_key(self.doc, s).map(|k| vec![Part::Object(id), Part::Bytes(k)]).unwrap_or_default(),
            None => vec![Part::Object(id)],
        };
        self.keys.insert(id, p.clone());
        p
    }

    fn picture(&mut self, id: ObjectId) -> Vec<Part> {
        let Some(s) = self.stream(id) else { return Vec::new() };
        let masks = [b"SMask".as_slice(), b"Mask"].iter().filter_map(|k| s.dict.get(k).ok()?.as_reference().ok()).filter(|m| self.stream(*m).is_some()).collect::<Vec<_>>();
        let mut out = self.parts(id);
        masks.into_iter().for_each(|m| out.extend(self.parts(m)));
        out
    }

    fn below(&mut self, o: &Object) -> Parts {
        let doc = self.doc;
        let ids: Vec<ObjectId> = lists::reach_of(doc, o).into_iter().filter(|id| self.stream(*id).is_some_and(draws)).collect();
        ids.into_iter().flat_map(|id| self.parts(id)).collect()
    }

    fn everything(&mut self, page: ObjectId) -> Parts {
        let doc = self.doc;
        let mut out = self.below(&Object::Dictionary(lists::page_lists(doc, page)));
        if let Ok(a) = doc.get_dictionary(page).and_then(|d| d.get(b"Annots")) {
            out.extend(self.below(a));
        }
        for id in doc.get_page_contents(page) {
            out.extend(self.parts(id));
        }
        out
    }

    fn in_stream(&mut self, id: ObjectId, borrowed: &Dictionary, deep: usize) -> Result<Rc<Parts>, Unsure> {
        if let Some(u) = self.used.get(&id) {
            return Ok(u.clone());
        }
        let Some(s) = self.stream(id).filter(|_| deep < DEEPEST) else { return Err(Unsure) };
        let own = own_lists(self.doc, s);
        let alone = own.is_some();
        let mut out: Parts = self.parts(id).into_iter().collect();
        self.in_instructions(&instructions(s)?, &own.unwrap_or_else(|| borrowed.clone()), deep + 1, false, &mut out)?;
        let out = Rc::new(out);
        if alone {
            self.used.insert(id, out.clone());
        }
        Ok(out)
    }

    fn pattern(&mut self, o: &Object, res: &Dictionary, deep: usize) -> Result<Parts, Unsure> {
        let id = o.as_reference().ok();
        let mut out: Parts = id.map(|id| self.parts(id)).unwrap_or_default().into_iter().collect();
        if let Some(id) = id.filter(|id| self.stream(*id).is_some_and(|s| s.dict.has(b"PatternType"))) {
            out.extend(self.in_stream(id, res, deep)?.iter());
        } else if let Some(s) = dict_of(self.doc, o).and_then(|d| d.get(b"Shading").ok()) {
            out.extend(self.shading(s));
        }
        Ok(out)
    }

    fn shading(&mut self, o: &Object) -> Vec<Part> {
        o.as_reference().map(|id| self.parts(id)).unwrap_or_default()
    }

    fn soft_mask(&mut self, state: &Dictionary, res: &Dictionary, deep: usize) -> Result<Option<Parts>, Unsure> {
        let Ok(mask) = state.get(b"SMask") else { return Ok(None) };
        let Some(d) = dict_of(self.doc, mask) else { return Ok(Some(Parts::new())) };
        let Some(id) = d.get(b"G").ok().and_then(|o| o.as_reference().ok()) else { return Err(Unsure) };
        Ok(Some(self.in_stream(id, res, deep)?.iter().copied().collect()))
    }

    fn letters(&mut self, o: &Object, res: &Dictionary, deep: usize) -> Result<Rc<Letters>, Unsure> {
        let id = o.as_reference().ok();
        if let Some(l) = id.and_then(|id| self.fonts.get(&id)) {
            return Ok(l.clone());
        }
        let Some(d) = dict_of(self.doc, o) else { return Err(Unsure) };
        let mut parts = Parts::new();
        if name_in(self.doc, d, b"Subtype") == b"Type3" {
            let own = d.get(b"Resources").ok().and_then(|o| dict_of(self.doc, o)).cloned().unwrap_or_else(|| res.clone());
            for (_, glyph) in d.get(b"CharProcs").ok().and_then(|o| dict_of(self.doc, o)).ok_or(Unsure)?.iter() {
                let Some(s) = glyph.as_reference().ok().and_then(|id| self.stream(id)).filter(|_| deep < DEEPEST) else { continue };
                self.in_instructions(&instructions(s)?, &own, deep + 1, true, &mut parts)?;
            }
        }
        let l = Rc::new(Letters { font: Font::load(self.doc, d), parts });
        if let Some(id) = id {
            self.fonts.insert(id, l.clone());
        }
        Ok(l)
    }

    fn in_instructions(&mut self, ops: &[Operation], res: &Dictionary, deep: usize, letter: bool, out: &mut Parts) -> Result<(), Unsure> {
        let doc = self.doc;
        let mut shapes = Shapes::default();
        for op in ops {
            match op.operator.as_str() {
                "Do" => {
                    let Some(id) = entry(doc, res, b"XObject", operand(op)).and_then(|o| o.as_reference().ok()) else { continue };
                    let Some(s) = self.stream(id) else { continue };
                    if is_picture(doc, s) {
                        out.extend(self.picture(id));
                    } else {
                        out.extend(self.in_stream(id, res, deep)?.iter());
                    }
                }
                "gs" => {
                    if let Some(d) = entry(doc, res, b"ExtGState", operand(op)).and_then(|o| dict_of(doc, o)) {
                        out.extend(self.soft_mask(d, res, deep)?.unwrap_or_default());
                    }
                }
                "scn" | "SCN" => {
                    if let Some(p) = op.operands.last().and_then(|o| o.as_name().ok()).and_then(|n| entry(doc, res, b"Pattern", n)) {
                        out.extend(self.pattern(p, res, deep)?);
                    }
                }
                "sh" => {
                    if let Some(s) = entry(doc, res, b"Shading", operand(op)) {
                        out.extend(self.shading(s));
                    }
                }
                "Tf" if !letter => {
                    if let Some(f) = entry(doc, res, b"Font", operand(op)) {
                        out.extend(self.letters(f, res, deep)?.parts.iter());
                    }
                }
                "BI" if !letter => out.extend(inline_picture(op)),
                "m" | "l" | "c" | "v" | "y" if !letter => shapes.add(op),
                "S" | "s" | "f" | "F" | "f*" | "B" | "B*" | "b" | "b*" | "n" if !letter => out.extend(shapes.end()),
                _ => {}
            }
        }
        Ok(())
    }

    fn of_page(&mut self, page: ObjectId) -> Parts {
        let doc = self.doc;
        let mut out = Parts::new();
        let read = decode(doc, page).map_err(|_| Unsure).and_then(|ops| self.in_instructions(&ops, &lists::page_lists(doc, page), 0, false, &mut out));
        if read.is_err() {
            return self.everything(page);
        }
        for id in doc.get_page_contents(page) {
            out.extend(self.parts(id));
        }
        if let Ok(a) = doc.get_dictionary(page).and_then(|d| d.get(b"Annots")) {
            out.extend(self.below(a));
        }
        out
    }
}

#[derive(Clone)]
struct State {
    m: Mat,
    clip: Option<Rect>,
    line: f64,
    soft: Rc<Parts>,
    fill: Rc<Parts>,
    stroke: Rc<Parts>,
    font: Option<Rc<Letters>>,
    size: f64,
    letter_gap: f64,
    word_gap: f64,
    stretch: f64,
    leading: f64,
    rise: f64,
}

impl State {
    fn new(m: Mat) -> State {
        let none = || Rc::new(Parts::new());
        State { m, clip: None, line: 1.0, soft: none(), fill: none(), stroke: none(), font: None, size: 0.0, letter_gap: 0.0, word_gap: 0.0, stretch: 1.0, leading: 0.0, rise: 0.0 }
    }
}

struct Under<'r, 'a> {
    r: &'r mut Reader<'a>,
    boxes: &'r [Rect],
    hot: Parts,
    met: Vec<Rect>,
    clock: Clock,
}

impl<'a> Under<'_, 'a> {
    fn paint(&mut self, at: Option<Rect>, with: &[&Parts], above: &[Part]) -> bool {
        let wide = |r: Rect| [r[0] - SLACK, r[1] - SLACK, r[2] + SLACK, r[3] + SLACK];
        let hit = at.is_none_or(|r| r.iter().any(|v| !v.is_finite()) || meets(&wide(r), self.boxes));
        if hit {
            self.met.push(at.map_or([f64::MIN, f64::MIN, f64::MAX, f64::MAX], wide));
            self.hot.extend(above);
            with.iter().for_each(|p| self.hot.extend(p.iter()));
        }
        hit
    }

    fn lines(&mut self, list: &[(usize, Operation)], res: &Dictionary, start: State, above: &[Vec<Part>], deep: usize) -> Result<(), Unsure> {
        let doc = self.r.doc;
        let mut g = start;
        let mut stack: Vec<State> = Vec::new();
        let (mut path, mut open, mut points): (Option<Rect>, bool, usize) = (None, false, 0);
        let mut shapes = Shapes::default();
        let mut plain = Plain::default();
        let mut recent = [false; RUN];
        let mut clipping = false;
        let (mut tm, mut tlm) = (ID, ID);
        for (n, (part, op)) in list.iter().enumerate() {
            if n % 4096 == 0 && self.clock.is_late() {
                return Err(Unsure);
            }
            let over = &above[*part];
            let mut to = |m: &Mat, x: f64, y: f64| {
                let q = bounds_of(m, x, y, x, y);
                path = Some(path.map_or(q, |o| [o[0].min(q[0]), o[1].min(q[1]), o[2].max(q[2]), o[3].max(q[3])]));
            };
            match op.operator.as_str() {
                "q" => stack.push(g.clone()),
                "Q" => g = stack.pop().unwrap_or(g),
                "cm" => g.m = mul(&Mat::try_from(numbers_of(op, 6)?).map_err(|_| Unsure)?, &g.m),
                "w" => g.line = numbers_of(op, 1)?[0].abs(),
                "gs" => {
                    let Some(d) = entry(doc, res, b"ExtGState", operand(op)).and_then(|o| dict_of(doc, o)) else { continue };
                    if let Some(p) = self.r.soft_mask(d, res, deep)? {
                        g.soft = Rc::new(p);
                    }
                    if let Some(w) = d.get(b"LW").ok().and_then(num) {
                        g.line = w.abs();
                    }
                    if d.has(b"Font") {
                        return Err(Unsure);
                    }
                }
                "g" | "rg" | "k" | "sc" | "cs" => g.fill = Rc::default(),
                "G" | "RG" | "K" | "SC" | "CS" => g.stroke = Rc::default(),
                "scn" | "SCN" => {
                    let p = match op.operands.last().and_then(|o| o.as_name().ok()) {
                        Some(n) => self.r.pattern(entry(doc, res, b"Pattern", n).ok_or(Unsure)?, res, deep)?,
                        None => Parts::new(),
                    };
                    *(if op.operator == "scn" { &mut g.fill } else { &mut g.stroke }) = Rc::new(p);
                }
                "re" => {
                    let v = numbers_of(op, 4)?;
                    plain.add("re", &g.m, &v);
                    to(&g.m, v[0], v[1]);
                    to(&g.m, v[0] + v[2], v[1]);
                    to(&g.m, v[0], v[1] + v[3]);
                    to(&g.m, v[0] + v[2], v[1] + v[3]);
                }
                "m" | "l" | "c" | "v" | "y" => {
                    let v = numbers_of(op, op.operands.len())?;
                    v.as_chunks::<2>().0.iter().for_each(|p| to(&g.m, p[0], p[1]));
                    plain.add(&op.operator, &g.m, &v);
                    points += v.len() / 2;
                    open |= op.operator != "m" && points > 2;
                    shapes.add(op);
                }
                "W" | "W*" => clipping = true,
                "S" | "s" | "f" | "F" | "f*" | "B" | "B*" | "b" | "b*" | "n" => {
                    let what = op.operator.as_str();
                    let drawn = shapes.end();
                    let own = if plain.end(self.boxes) { over.as_slice() } else { &[] };
                    if let Some(r) = path.take() {
                        let fills = !matches!(what, "S" | "s" | "n");
                        let strokes = !matches!(what, "f" | "F" | "f*" | "n");
                        let pad = if strokes { g.line * (g.m[0].hypot(g.m[1])).max(g.m[2].hypot(g.m[3])) * if open { 5.0 } else { 0.5 } } else { 0.0 };
                        let mut hit = false;
                        if fills || strokes {
                            let none = Parts::new();
                            let (soft, fill, stroke) = (g.soft.clone(), g.fill.clone(), g.stroke.clone());
                            hit = self.paint(
                                Some([r[0] - pad, r[1] - pad, r[2] + pad, r[3] + pad]),
                                &[&soft, if fills { &fill } else { &none }, if strokes { &stroke } else { &none }],
                                own,
                            );
                        }
                        recent.rotate_left(1);
                        recent[RUN - 1] = hit;
                        if recent.contains(&true) {
                            self.hot.extend(drawn);
                        }
                        if clipping {
                            g.clip = Some(g.clip.map_or(r, |c| [c[0].max(r[0]), c[1].max(r[1]), c[2].min(r[2]), c[3].min(r[3])]));
                        }
                    }
                    (clipping, open, points) = (false, false, 0);
                }
                "sh" => {
                    let own: Parts = self.r.shading(entry(doc, res, b"Shading", operand(op)).ok_or(Unsure)?).into_iter().collect();
                    let soft = g.soft.clone();
                    self.paint(g.clip, &[&soft, &own], &[]);
                }
                "BI" => {
                    let own: Parts = inline_picture(op).into_iter().collect();
                    let (soft, fill) = (g.soft.clone(), g.fill.clone());
                    let at = bounds_of(&g.m, 0.0, 0.0, 1.0, 1.0);
                    let above = if own.is_empty() && !ends_under(&at, self.boxes) { &[] } else { over.as_slice() };
                    self.paint(Some(at), &[&soft, &fill, &own], above);
                }
                "Do" => {
                    let Some(id) = entry(doc, res, b"XObject", operand(op)).and_then(|o| o.as_reference().ok()) else { continue };
                    let Some(s) = self.r.stream(id) else { continue };
                    let soft = g.soft.clone();
                    if is_picture(doc, s) {
                        let own: Parts = self.r.picture(id).into_iter().collect();
                        let fill = g.fill.clone();
                        let at = bounds_of(&g.m, 0.0, 0.0, 1.0, 1.0);
                        let above = if own.is_empty() && ends_under(&at, self.boxes) { over.as_slice() } else { &[] };
                        self.paint(Some(at), &[&soft, &fill, &own], above);
                        continue;
                    }
                    if deep >= DEEPEST {
                        return Err(Unsure);
                    }
                    let m = match s.dict.get(b"Matrix") {
                        Ok(o) => numbers(doc, o).and_then(|v| Mat::try_from(v).ok()).ok_or(Unsure)?,
                        Err(_) => ID,
                    };
                    let mut inside = g.clone();
                    inside.m = mul(&m, &g.m);
                    let mut parts = over.clone();
                    parts.extend(self.r.parts(id));
                    let ops: Vec<(usize, Operation)> = instructions(s)?.into_iter().map(|o| (0, o)).collect();
                    let lists = own_lists(doc, s).unwrap_or_else(|| res.clone());
                    self.lines(&ops, &lists, inside, &[parts], deep + 1)?;
                }
                "BT" => (tm, tlm) = (ID, ID),
                "Tc" => g.letter_gap = numbers_of(op, 1)?[0],
                "Tw" => g.word_gap = numbers_of(op, 1)?[0],
                "Tz" => g.stretch = numbers_of(op, 1)?[0] / 100.0,
                "TL" => g.leading = numbers_of(op, 1)?[0],
                "Ts" => g.rise = numbers_of(op, 1)?[0],
                "Tf" => {
                    g.size = op.operands.get(1).and_then(num).ok_or(Unsure)?;
                    g.font = match entry(doc, res, b"Font", operand(op)) {
                        Some(f) => Some(self.r.letters(f, res, deep)?),
                        None => None,
                    };
                }
                "Td" | "TD" => {
                    let v = numbers_of(op, 2)?;
                    if op.operator == "TD" {
                        g.leading = -v[1];
                    }
                    tlm = mul(&[1.0, 0.0, 0.0, 1.0, v[0], v[1]], &tlm);
                    tm = tlm;
                }
                "Tm" => {
                    tlm = Mat::try_from(numbers_of(op, 6)?).map_err(|_| Unsure)?;
                    tm = tlm;
                }
                "T*" => {
                    tlm = mul(&[1.0, 0.0, 0.0, 1.0, 0.0, -g.leading], &tlm);
                    tm = tlm;
                }
                "Tj" | "TJ" | "'" | "\"" => {
                    if op.operator == "\"" {
                        g.word_gap = op.operands.first().and_then(num).ok_or(Unsure)?;
                        g.letter_gap = op.operands.get(1).and_then(num).ok_or(Unsure)?;
                    }
                    if matches!(op.operator.as_str(), "'" | "\"") {
                        tlm = mul(&[1.0, 0.0, 0.0, 1.0, 0.0, -g.leading], &tlm);
                        tm = tlm;
                    }
                    let (at, end) = text_place(&g, &tm, op.operands.last().ok_or(Unsure)?);
                    let (soft, fill, stroke) = (g.soft.clone(), g.fill.clone(), g.stroke.clone());
                    let font = g.font.clone();
                    let none = Parts::new();
                    self.paint(at, &[&soft, &fill, &stroke, font.as_ref().map_or(&none, |f| &f.parts)], over);
                    tm = mul(&[1.0, 0.0, 0.0, 1.0, end, 0.0], &tm);
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn page(&mut self, page: ObjectId, vis: &Rect) -> Result<(), Unsure> {
        let doc = self.r.doc;
        let all = decode(doc, page).map_err(|_| Unsure)?;
        let ids = doc.get_page_contents(page);
        let mut each: Vec<Vec<Part>> = ids.iter().map(|id| self.r.parts(*id)).collect();
        let mut list: Vec<(usize, Operation)> = Vec::with_capacity(all.len());
        let apart: Option<Vec<Vec<Operation>>> = ids.iter().map(|id| self.r.stream(*id).and_then(|s| instructions(s).ok())).collect();
        let told = |o: &Operation| (o.operator.clone(), o.operands.clone());
        match apart.filter(|a| a.iter().flatten().map(told).eq(all.iter().map(told))) {
            Some(a) => list.extend(a.into_iter().enumerate().flat_map(|(k, ops)| ops.into_iter().map(move |o| (k, o)))),
            None => {
                each = vec![each.concat()];
                list.extend(all.into_iter().map(|o| (0, o)));
            }
        }
        if each.is_empty() {
            each.push(Vec::new());
        }
        let mut start = State::new(ID);
        start.clip = Some(*vis);
        self.lines(&list, &lists::page_lists(doc, page), start, &each, 0)?;
        let Some(marks) = doc.get_dictionary(page).ok().and_then(|d| d.get(b"Annots").ok()) else { return Ok(()) };
        let marks = doc.dereference(marks).ok().and_then(|(_, o)| o.as_array().ok()).ok_or(Unsure)?;
        for a in marks {
            let Some(d) = dict_of(doc, a) else { continue };
            let Ok(look) = d.get(b"AP") else { continue };
            let at = d.get(b"Rect").ok().and_then(|o| numbers(doc, o)).filter(|v| v.len() == 4).map(|r| [r[0].min(r[2]), r[1].min(r[3]), r[0].max(r[2]), r[1].max(r[3])]);
            let own = self.r.below(look);
            self.paint(at, &[&own], &[]);
        }
        Ok(())
    }
}

fn text_place(g: &State, tm: &Mat, text: &Object) -> (Option<Rect>, f64) {
    let Some(font) = g.font.as_ref().and_then(|l| l.font.as_ref()) else { return (None, 0.0) };
    let list = match text {
        Object::Array(a) => a.as_slice(),
        o => std::slice::from_ref(o),
    };
    let (mut x, mut least, mut most) = (0.0f64, 0.0f64, 0.0f64);
    for o in list {
        match o {
            Object::String(s, _) => {
                for code in s.chunks(if font.two_byte { 2 } else { 1 }) {
                    let code = code.iter().fold(0u32, |a, b| (a << 8) | *b as u32);
                    let Some(w) = font.width(code) else { return (None, x) };
                    let gap = g.letter_gap + if !font.two_byte && code == 32 { g.word_gap } else { 0.0 };
                    x += (w / 1000.0 * g.size + gap) * g.stretch;
                    (least, most) = (least.min(x), most.max(x));
                }
            }
            o => match num(o) {
                Some(v) => {
                    x -= v / 1000.0 * g.size * g.stretch;
                    (least, most) = (least.min(x), most.max(x));
                }
                None => return (None, x),
            },
        }
    }
    let em = g.size.abs();
    let (low, high) = ((font.descent / 1000.0).min(BELOW) * g.size, (font.ascent / 1000.0).max(ABOVE) * g.size);
    let m = mul(tm, &g.m);
    (Some(bounds_of(&m, least - BESIDE * em, low.min(high) + g.rise, most + BESIDE * em, low.max(high) + g.rise)), x)
}

fn read_alike(d: &[u8], index: usize, bars: &[[f64; 4]], met: &[Rect], vis: &Rect, rot: i64) -> Result<bool> {
    let seen: Vec<[f64; 4]> = met
        .iter()
        .map(|r| {
            let r = [r[0].max(vis[0]), r[1].max(vis[1]), r[2].min(vis[2]), r[3].min(vis[3])];
            let f = from_user(vis, rot, &r);
            [f[0], f[1], f[0] + f[2], f[1] + f[3]]
        })
        .collect();
    let (things, size) = bands::things_under(d, index, bars)?;
    let (x, y) = (NEAR / size.0, NEAR / size.1);
    Ok(things.iter().all(|t| seen.iter().any(|s| t[0] <= s[2] + x && t[2] >= s[0] - x && t[1] <= s[3] + y && t[3] >= s[1] - y)))
}

struct Tone {
    shape: f64,
    range: u8,
    cells: Vec<u8>,
}

impl Tone {
    fn of(o: &PdfPageObject, near: &[Tone]) -> Option<Tone> {
        let i = o.as_image_object()?;
        let (w, h) = (i.width().ok()? as f64, i.height().ok()? as f64);
        let shape = w / h;
        if w * h <= FEW_DOTS as f64 || !near.is_empty() && !near.iter().any(|t| (t.shape / shape - 1.0).abs() <= SAME_SHAPE) {
            return None;
        }
        let g = i.get_raw_image().ok()?.to_luma8();
        let (w, h) = (g.width() as usize, g.height() as usize);
        let part = |k: usize, most: usize| {
            let from = k * most / GRID;
            from..((k + 1) * most / GRID).max(from + 1).min(most)
        };
        let dots = g.as_raw();
        let mean = |x: usize, y: usize| {
            let (xs, ys) = (part(x, w), part(y, h));
            let n = (xs.len() * ys.len()).max(1) as u64;
            (ys.map(|y| dots[y * w + xs.start..y * w + xs.end].iter().map(|v| *v as u64).sum::<u64>()).sum::<u64>() / n) as u8
        };
        let cells: Vec<u8> = (0..GRID).flat_map(|y| (0..GRID).map(move |x| (x, y))).map(|(x, y)| mean(x, y)).collect();
        let (low, high) = (cells.iter().min()?, cells.iter().max()?);
        let range = high - low;
        (range > SAME_TONE).then_some(Tone { shape, range, cells })
    }

    fn is_like(&self, o: &Tone) -> bool {
        let most = (self.range / TONE_SHARE).max(SAME_TONE);
        (self.shape / o.shape - 1.0).abs() <= SAME_SHAPE && self.cells.iter().zip(&o.cells).all(|(a, b)| a.abs_diff(*b) <= most)
    }
}

fn same_pictures(d: &[u8], bars: &BTreeMap<usize, Vec<[f64; 4]>>, known: &BTreeSet<usize>, clock: Clock) -> Result<BTreeSet<usize>> {
    let pdf = gate::open(d)?;
    let mut hot: Vec<Tone> = Vec::new();
    for (index, rects) in bars {
        clock.check()?;
        let page = gate::page_of(&pdf, *index)?;
        let to_shown = gate::shown_place(&page)?;
        gate::each_thing(&page, &mut |o, m| {
            let at = o
                .bounds()
                .ok()
                .map(|q| q.to_rect())
                .map(|r| bounds_of(&mul(m, &to_shown), r.left().value as f64, r.bottom().value as f64, r.right().value as f64, r.top().value as f64));
            if at.is_some_and(|r| rects.iter().any(|b| r[0] <= b[0] + b[2] && r[2] >= b[0] && r[1] <= b[1] + b[3] && r[3] >= b[1])) {
                hot.extend(Tone::of(o, &[]));
            }
            true
        });
    }
    let mut out = BTreeSet::new();
    if hot.is_empty() {
        return Ok(out);
    }
    for index in (0..pdf.pages().len() as usize).filter(|i| !bars.contains_key(i) && !known.contains(i)) {
        clock.check()?;
        gate::each_thing(&gate::page_of(&pdf, index)?, &mut |o, _| {
            let like = Tone::of(o, &hot).is_some_and(|t| hot.iter().any(|h| h.is_like(&t)));
            if like {
                out.insert(index);
            }
            !like
        });
    }
    Ok(out)
}

pub fn find(doc: &Document, d: &[u8], bars: &BTreeMap<usize, Vec<[f64; 4]>>, clock: Clock) -> Result<Ties> {
    let mut out = Ties::default();
    if super::planted("no_ties") {
        return Ok(out);
    }
    let pages = doc.get_pages();
    let mut r = Reader::new(doc);
    let mut hot = Parts::new();
    for (index, rects) in bars {
        clock.check()?;
        let Some(page) = pages.get(&(*index as u32 + 1)).copied() else { continue };
        let geo = visible_box(doc, page).zip(rotation(doc, page));
        let boxes: Option<Vec<Rect>> = geo.and_then(|(vis, rot)| rects.iter().map(|b| to_user(&vis, rot, b)).collect());
        let read = match (geo, boxes) {
            (Some((vis, rot)), Some(boxes)) => {
                let mut u = Under { r: &mut r, boxes: &boxes, hot: Parts::new(), met: Vec::new(), clock };
                let done = u.page(page, &vis);
                let (found, met) = (u.hot, u.met);
                if done.is_ok() && read_alike(d, *index, rects, &met, &vis, rot)? {
                    Some(found)
                } else {
                    None
                }
            }
            _ => None,
        };
        match read {
            Some(found) => hot.extend(found),
            None => hot.extend(r.everything(page)),
        }
    }
    for p in &hot {
        match p {
            Part::Object(id) => {
                out.objects.insert(*id);
            }
            Part::Bytes(k) => {
                out.bytes.insert(*k);
            }
            Part::Drawing(_) => {}
        }
    }
    for (no, page) in &pages {
        let index = *no as usize - 1;
        if hot.is_empty() || bars.contains_key(&index) {
            continue;
        }
        clock.check()?;
        if r.of_page(*page).iter().any(|p| hot.contains(p)) {
            out.pages.insert(index);
        }
    }
    let again = same_pictures(d, bars, &out.pages, clock)?;
    out.pages.extend(again);
    Ok(out)
}
