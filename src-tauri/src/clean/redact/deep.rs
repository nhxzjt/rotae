use super::content::{bounds_of, known, mul, num, Mat, Rect, Unsure, ID};
use super::fontall::named_codes;
use super::lists::dict_of;
use lopdf::content::{Content, Operation};
use lopdf::{Dictionary, Document, Object, ObjectId, Stream};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};

const DEEPEST: usize = 6;
const LARGEST: usize = 64 << 20;
const GLYPH_LARGEST: usize = 1 << 20;
const STATE_KEYS: [&[u8]; 26] = [
    b"Type", b"LW", b"LC", b"LJ", b"ML", b"D", b"RI", b"OP", b"op", b"OPM", b"FL", b"SM", b"SA", b"BM", b"SMask", b"CA", b"ca", b"AIS", b"TK", b"BG", b"BG2", b"UCR", b"UCR2",
    b"TR", b"TR2", b"HT",
];

fn unsure<T>(why: &str) -> Result<T, Unsure> {
    Err(Unsure(why.to_string()))
}

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Found {
    pub text: bool,
    pub hidden: bool,
    pub picture: bool,
    pub drawing: bool,
    pub aside: bool,
}

impl Found {
    fn and(self, o: Found) -> Found {
        Found { text: self.text || o.text, hidden: self.hidden || o.hidden, picture: self.picture || o.picture, drawing: self.drawing || o.drawing, aside: self.aside || o.aside }
    }

    pub fn rich(&self) -> bool {
        self.text || self.picture || self.aside
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Paint {
    Plain,
    Deep,
}

#[derive(Default)]
pub struct Looked(RefCell<HashMap<ObjectId, Found>>);

fn entry<'a>(doc: &'a Document, res: &'a Dictionary, list: &[u8], name: &[u8]) -> Option<&'a Object> {
    res.get(list).ok().and_then(|o| dict_of(doc, o)).and_then(|d| d.get(name).ok())
}

fn whole(doc: &Document, d: &Dictionary, k: &[u8]) -> Option<i64> {
    d.get(k).ok().and_then(|o| doc.dereference(o).ok()).and_then(|(_, o)| o.as_i64().ok())
}

fn first_name(op: &Operation) -> &[u8] {
    op.operands.first().and_then(|o| o.as_name().ok()).unwrap_or(b"")
}

fn smooth(doc: &Document, shading: &Object) -> bool {
    dict_of(doc, shading).and_then(|d| whole(doc, d, b"ShadingType")).is_some_and(|k| k == 2 || k == 3)
}

impl Looked {
    pub fn inside(&self, doc: &Document, o: &Object, depth: usize) -> Result<Found, Unsure> {
        if depth > DEEPEST {
            return unsure("forms nested too deeply");
        }
        let id = o.as_reference().ok();
        if let Some(f) = id.and_then(|i| self.0.borrow().get(&i).copied()) {
            return Ok(f);
        }
        let Ok((_, Object::Stream(s))) = doc.dereference(o) else { return unsure("a part of the page that is missing") };
        let found = self.stream(doc, s, depth)?;
        if let Some(i) = id {
            self.0.borrow_mut().insert(i, found);
        }
        Ok(found)
    }

    fn stream(&self, doc: &Document, s: &Stream, depth: usize) -> Result<Found, Unsure> {
        let Ok(bytes) = s.decompressed_content_with_limit(LARGEST) else { return unsure("a form that cannot be unpacked") };
        let Ok(ops) = Content::decode(&bytes).map(|c| known(c.operations)) else { return unsure("a form that cannot be read") };
        let none = Dictionary::new();
        let res = s.dict.get(b"Resources").ok().and_then(|o| dict_of(doc, o)).unwrap_or(&none);
        let mut f = Found::default();
        for op in &ops {
            match op.operator.as_str() {
                "Tj" | "TJ" | "'" | "\"" => f.text = true,
                "Tr" => f.hidden |= op.operands.first().and_then(num).is_none_or(|v| !(0.0..3.0).contains(&v)),
                "BI" => f.picture = true,
                "S" | "s" | "f" | "F" | "f*" | "B" | "B*" | "b" | "b*" => f.drawing = true,
                "Do" => {
                    let Some(o) = entry(doc, res, b"XObject", first_name(op)) else { return unsure("a form that draws a missing object") };
                    match dict_of(doc, o).and_then(|d| d.get(b"Subtype").ok()).and_then(|o| o.as_name().ok()) {
                        Some(b"Image") => f.picture = true,
                        Some(b"Form") => f = f.and(self.inside(doc, o, depth + 1)?),
                        _ => return unsure("a drawn object of an unknown kind"),
                    }
                }
                "sh" => {
                    f.drawing = true;
                    f.aside |= !entry(doc, res, b"Shading", first_name(op)).is_some_and(|o| smooth(doc, o));
                }
                "gs" => {
                    let mask = self.state(doc, res, op, depth)?;
                    f.aside |= mask.is_some_and(|(m, _)| m.rich());
                    f.drawing |= mask.is_some();
                }
                "scn" | "SCN" => f.aside |= self.colour(doc, res, op, depth)?.1,
                "q" | "Q" | "cm" | "w" | "J" | "j" | "M" | "d" | "ri" | "i" | "m" | "l" | "re" | "c" | "v" | "y" | "h" | "W" | "W*" | "n" | "g" | "G" | "rg" | "RG" | "k" | "K"
                | "cs" | "CS" | "sc" | "SC" | "BT" | "ET" | "Tf" | "Tc" | "Tw" | "Tz" | "TL" | "Ts" | "Td" | "TD" | "Tm" | "T*" | "BDC" | "BMC" | "EMC" | "DP" | "MP" | "d0"
                | "d1" => {}
                _ => return unsure("an instruction that is not known here"),
            }
        }
        Ok(f)
    }

    pub fn state<'a>(&self, doc: &'a Document, res: &'a Dictionary, op: &Operation, depth: usize) -> Result<Option<(Found, &'a Stream)>, Unsure> {
        let Some(g) = entry(doc, res, b"ExtGState", first_name(op)).and_then(|o| dict_of(doc, o)) else {
            return if depth == 0 { Ok(None) } else { unsure("a state that is missing") };
        };
        if g.has(b"Font") {
            return unsure("a font set through a graphics state");
        }
        for (k, v) in g.iter().filter(|(k, _)| !STATE_KEYS.contains(&k.as_slice())) {
            if !matches!(doc.dereference(v), Ok((_, Object::Boolean(_) | Object::Integer(_) | Object::Real(_) | Object::Name(_) | Object::Null))) {
                return unsure(&format!(
                    "a graphics state with something unknown in it ({})",
                    String::from_utf8_lossy(k).chars().filter(char::is_ascii_alphanumeric).take(20).collect::<String>()
                ));
            }
        }
        let Ok(mask) = g.get(b"SMask") else { return Ok(None) };
        match doc.dereference(mask) {
            Ok((_, Object::Name(_) | Object::Null)) => Ok(None),
            Ok((_, Object::Dictionary(d))) => {
                let Some(group) = d.get(b"G").ok() else { return unsure("a mask that cannot be read") };
                let found = self.inside(doc, group, depth + 1)?;
                match doc.dereference(group) {
                    Ok((_, Object::Stream(s))) => Ok(Some((found, s))),
                    _ => unsure("a mask that cannot be read"),
                }
            }
            _ => unsure("a mask that cannot be read"),
        }
    }

    pub fn colour(&self, doc: &Document, res: &Dictionary, op: &Operation, depth: usize) -> Result<(Paint, bool), Unsure> {
        let Some(Object::Name(n)) = op.operands.last() else { return Ok((Paint::Plain, false)) };
        let Some(o) = entry(doc, res, b"Pattern", n) else { return unsure("a pattern that is missing") };
        let Some(d) = dict_of(doc, o) else { return unsure("a pattern that cannot be read") };
        match whole(doc, d, b"PatternType") {
            Some(1) => Ok((Paint::Deep, self.inside(doc, o, depth + 1)?.rich())),
            Some(2) => {
                let plain = d.get(b"Shading").is_ok_and(|s| smooth(doc, s));
                Ok((if plain { Paint::Plain } else { Paint::Deep }, false))
            }
            _ => unsure("a pattern of an unknown kind"),
        }
    }

    pub fn gradient(&self, doc: &Document, res: &Dictionary, op: &Operation) -> bool {
        entry(doc, res, b"Shading", first_name(op)).is_some_and(|o| smooth(doc, o))
    }
}

pub fn seen_through(doc: &Document, res: &Dictionary, op: &Operation) -> Option<bool> {
    let g = entry(doc, res, b"ExtGState", first_name(op)).and_then(|o| dict_of(doc, o))?;
    let value = |k: &[u8]| g.get(k).ok().and_then(|o| doc.dereference(o).ok()).map(|(_, o)| o);
    let faint = value(b"ca").map(|v| num(v).is_none_or(|v| v < 1.0));
    let mixed = value(b"BM").map(|v| !matches!(v, Object::Name(n) if n == b"Normal" || n == b"Compatible"));
    match (faint, mixed) {
        (None, None) => None,
        (a, b) => Some(a.unwrap_or(false) || b.unwrap_or(false)),
    }
}

pub type Reach = BTreeMap<u32, Option<Rect>>;

pub fn glyph_reach(doc: &Document, font: &Dictionary) -> Reach {
    if !font.get(b"Subtype").and_then(|o| o.as_name()).is_ok_and(|n| n == b"Type3") {
        return Reach::new();
    }
    let none = Dictionary::new();
    let res = font.get(b"Resources").ok().and_then(|o| dict_of(doc, o)).unwrap_or(&none);
    let procs = font.get(b"CharProcs").ok().and_then(|o| dict_of(doc, o));
    let six = |o: &Object| -> Option<Mat> {
        let v = doc.dereference(o).ok()?.1.as_array().ok()?;
        Mat::try_from(v.iter().map(|x| doc.dereference(x).ok().and_then(|(_, x)| num(x))).collect::<Option<Vec<f64>>>()?).ok()
    };
    let matrix = font.get(b"FontMatrix").ok().and_then(six);
    let reach = |name: &[u8]| {
        let Some(p) = procs.and_then(|p| p.get(name).ok()) else { return Some([0.0; 4]) };
        let Ok((_, Object::Stream(s))) = doc.dereference(p) else { return None };
        let bytes = s.decompressed_content_with_limit(GLYPH_LARGEST).ok()?;
        let ops = Content::decode(&bytes).ok()?.operations;
        let picture = |op: &Operation| {
            entry(doc, res, b"XObject", first_name(op)).and_then(|o| dict_of(doc, o)).and_then(|d| d.get(b"Subtype").ok()).is_some_and(|o| o.as_name().ok() == Some(b"Image"))
        };
        if !ops.iter().filter(|o| o.operator == "Do").all(picture) {
            return None;
        }
        painted_by(&ops, matrix?)
    };
    let mut known: BTreeMap<Vec<u8>, Option<Rect>> = BTreeMap::new();
    named_codes(doc, font).into_iter().map(|(code, name)| (code, *known.entry(name.clone()).or_insert_with(|| reach(&name)))).collect()
}

fn painted_by(ops: &[Operation], matrix: Mat) -> Option<Rect> {
    let (mut m, mut wide, mut stack) = (ID, 1.0, Vec::new());
    let (mut out, mut path): (Vec<Rect>, Vec<Rect>) = (Vec::new(), Vec::new());
    for op in ops {
        let v: Option<Vec<f64>> = op.operands.iter().map(num).collect();
        match op.operator.as_str() {
            "q" => stack.push((m, wide)),
            "Q" => (m, wide) = stack.pop()?,
            "cm" => m = mul(&Mat::try_from(v?).ok()?, &m),
            "w" => wide = *v?.first()?,
            "re" => {
                let v = v.filter(|v| v.len() == 4)?;
                path.push(bounds_of(&m, v[0].min(v[0] + v[2]), v[1].min(v[1] + v[3]), v[0].max(v[0] + v[2]), v[1].max(v[1] + v[3])));
            }
            "m" | "l" | "c" | "v" | "y" => path.extend(v?.as_chunks::<2>().0.iter().map(|p| bounds_of(&m, p[0], p[1], p[0], p[1]))),
            "S" | "s" | "B" | "B*" | "b" | "b*" => {
                let e = wide * (m[0] * m[3] - m[1] * m[2]).abs().sqrt() / 2.0;
                out.extend(path.drain(..).map(|r| [r[0] - e, r[1] - e, r[2] + e, r[3] + e]));
            }
            "f" | "F" | "f*" => out.append(&mut path),
            "n" => path.clear(),
            "Do" | "BI" => out.push(bounds_of(&m, 0.0, 0.0, 1.0, 1.0)),
            "h" | "W" | "W*" | "d0" | "d1" | "J" | "j" | "M" | "d" | "ri" | "i" | "g" | "G" | "rg" | "RG" | "k" | "K" | "cs" | "CS" | "sc" | "SC" => {}
            _ => return None,
        }
    }
    let r = out.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |r, b| [r[0].min(b[0]), r[1].min(b[1]), r[2].max(b[2]), r[3].max(b[3])]);
    Some(if out.is_empty() { [0.0; 4] } else { bounds_of(&matrix, r[0], r[1], r[2], r[3]) })
}
