use super::ties::whole;
use super::{gate, lists};
use lopdf::content::{Content, Operation};
use lopdf::{dictionary, Dictionary, Document, Object, ObjectId, Stream};
use pdfium_render::prelude::PdfPageObject;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::rc::Rc;

pub const FEW_DOTS: i64 = 64;
const TONE_DOTS: usize = 1024;
const CELLS: usize = 32;
const SAME_SHAPE: f64 = 0.03;
const SAME_TONE: f64 = 4.0;
const ALIKE: f64 = 0.98;
const OFF: f64 = 0.25;
const KEPT: [&[u8]; 9] = [b"Type", b"Subtype", b"Width", b"Height", b"BitsPerComponent", b"ColorSpace", b"Decode", b"Filter", b"DecodeParms"];
const MASKS: [&[u8]; 2] = [b"SMask", b"Mask"];

struct Tone {
    shape: f64,
    cells: Vec<f64>,
    power: f64,
    range: f64,
}

impl Tone {
    fn of(w: usize, h: usize, dots: &[u8]) -> Option<Tone> {
        if w * h <= TONE_DOTS {
            return None;
        }
        let across = spans(w);
        let mut sums = vec![0.0f64; CELLS * CELLS];
        for (row, down) in spans(h).iter().enumerate() {
            let cells = &mut sums[row * CELLS..(row + 1) * CELLS];
            for (y, part) in down {
                let line = &dots[y * w..(y + 1) * w];
                for (cell, span) in cells.iter_mut().zip(&across) {
                    *cell += part * span.iter().map(|(x, share)| line[*x] as f64 * share).sum::<f64>();
                }
            }
        }
        let mean = sums.iter().sum::<f64>() / sums.len() as f64;
        let cells: Vec<f64> = sums.iter().map(|v| v - mean).collect();
        let (low, high) = cells.iter().fold((f64::MAX, f64::MIN), |(l, h), v| (l.min(*v), h.max(*v)));
        let power = cells.iter().map(|v| v * v).sum();
        (high - low > SAME_TONE).then_some(Tone { shape: w as f64 / h as f64, cells, power, range: high - low })
    }

    fn is_like(&self, o: &Tone) -> bool {
        let both: f64 = self.cells.iter().zip(&o.cells).map(|(a, b)| a * b).sum();
        let step = both / self.power;
        is_near(self.shape, o.shape) && both.abs() >= ALIKE * (self.power * o.power).sqrt() && self.cells.iter().zip(&o.cells).all(|(a, b)| (b - step * a).abs() <= OFF * o.range)
    }
}

fn spans(size: usize) -> Vec<Vec<(usize, f64)>> {
    let step = size as f64 / CELLS as f64;
    (0..CELLS)
        .map(|k| {
            let (from, to) = (k as f64 * step, (k + 1) as f64 * step);
            let last = (to.ceil() as usize).min(size);
            (from as usize..last).map(|i| (i, ((i + 1) as f64).min(to) - (i as f64).max(from))).filter(|(_, v)| *v > 0.0).map(|(i, v)| (i, v / step)).collect()
        })
        .collect()
}

fn is_near(a: f64, b: f64) -> bool {
    (a / b - 1.0).abs() <= SAME_SHAPE
}

#[derive(Default)]
pub struct Sight {
    dots: Vec<u64>,
    shapes: Vec<f64>,
    tone: Option<Tone>,
}

impl Sight {
    fn of(w: usize, h: usize, dots: &[u8]) -> Sight {
        if (w * h) as i64 <= FEW_DOTS || dots.len() != w * h || dots.iter().all(|v| *v == dots[0]) {
            return Sight::default();
        }
        let key = |turn: u8| {
            let mut k = std::collections::hash_map::DefaultHasher::new();
            (w, h).hash(&mut k);
            dots.chunks(4096).for_each(|c| c.iter().map(|v| v ^ turn).collect::<Vec<u8>>().hash(&mut k));
            k.finish()
        };
        Sight { dots: vec![key(0).min(key(255))], shapes: vec![w as f64 / h as f64], tone: Tone::of(w, h, dots) }
    }

    pub fn of_thing(o: &PdfPageObject, near: &[Rc<Sight>]) -> Option<Sight> {
        let i = o.as_image_object()?;
        let (w, h) = (i.width().ok()? as f64, i.height().ok()? as f64);
        if w * h <= FEW_DOTS as f64 || !near.is_empty() && !near.iter().any(|s| s.has_shape(w / h)) {
            return None;
        }
        let colours = i.get_raw_image().ok()?.to_rgb8();
        let grey: Vec<u8> = colours.as_raw().as_chunks::<3>().0.iter().map(|[r, g, b]| ((*r as u32 * 299 + *g as u32 * 587 + *b as u32 * 114 + 500) / 1000) as u8).collect();
        Some(Sight::of(colours.width() as usize, colours.height() as usize, &grey)).filter(Sight::tells)
    }

    pub fn tells(&self) -> bool {
        !self.dots.is_empty()
    }

    fn has_shape(&self, shape: f64) -> bool {
        self.shapes.iter().any(|s| is_near(*s, shape))
    }

    pub fn is_like(&self, o: &Sight) -> bool {
        self.dots.iter().any(|k| o.dots.contains(k)) || self.tone.as_ref().zip(o.tone.as_ref()).is_some_and(|(a, b)| a.is_like(b))
    }
}

pub fn masks_of(doc: &Document, s: &Stream) -> Vec<ObjectId> {
    MASKS.iter().filter_map(|k| s.dict.get(k).ok()?.as_reference().ok()).filter(|id| doc.get_object(*id).is_ok_and(|o| o.as_stream().is_ok())).collect()
}

fn alone(doc: &Document, s: &Stream) -> Option<Vec<u8>> {
    let mut d = Dictionary::new();
    KEPT.iter().filter_map(|k| Some((*k, s.dict.get(k).ok()?))).for_each(|(k, v)| d.set(k, v.clone()));
    let is_stencil = s.dict.get(b"ImageMask").ok().and_then(|o| doc.dereference(o).ok()).is_some_and(|(_, o)| o.as_bool().unwrap_or(false));
    if is_stencil {
        d.set("ColorSpace", "DeviceGray");
        d.set("BitsPerComponent", 1);
    }
    let mut out = Document::with_version("1.7");
    for id in lists::reach_of(doc, &Object::Dictionary(d.clone())) {
        out.objects.insert(id, doc.get_object(id).ok()?.clone());
    }
    out.max_id = doc.max_id;
    let picture = out.add_object(Stream::new(d, s.content.clone()));
    let side = |v: i64| Object::Integer(v);
    let ops = vec![Operation::new("cm", [100, 0, 0, 100, 0, 0].map(side).to_vec()), Operation::new("Do", vec!["P".into()])];
    let text = out.add_object(Stream::new(Dictionary::new(), Content { operations: ops }.encode().ok()?));
    let pages = out.new_object_id();
    let page = out.add_object(dictionary! {
        "Type" => "Page", "Parent" => pages, "MediaBox" => [0, 0, 100, 100].map(side).to_vec(), "Contents" => text,
        "Resources" => dictionary! {"XObject" => dictionary! {"P" => picture}},
    });
    out.objects.insert(pages, dictionary! {"Type" => "Pages", "Kids" => vec![page.into()], "Count" => 1}.into());
    let root = out.add_object(dictionary! {"Type" => "Catalog", "Pages" => pages});
    out.trailer.set("Root", root);
    let mut bytes = Vec::new();
    out.save_to(&mut bytes).ok()?;
    Some(bytes)
}

fn look_at(doc: &Document, s: &Stream) -> Option<Sight> {
    let bytes = alone(doc, s)?;
    let pdf = gate::open(&bytes).ok()?;
    let mut out = None;
    gate::each_thing(&gate::page_of(&pdf, 0).ok()?, &mut |o, _| {
        out = Sight::of_thing(o, &[]);
        false
    });
    out
}

pub struct Sights<'a> {
    doc: &'a Document,
    seen: HashMap<ObjectId, Rc<Sight>>,
}

impl<'a> Sights<'a> {
    pub fn new(doc: &'a Document) -> Self {
        Sights { doc, seen: HashMap::new() }
    }

    pub fn of(&mut self, id: ObjectId, near: Option<&[Rc<Sight>]>) -> Option<Rc<Sight>> {
        let s = self.doc.get_object(id).ok()?.as_stream().ok()?;
        let layers: Vec<&Stream> = std::iter::once(s).chain(masks_of(self.doc, s).into_iter().filter_map(|m| self.doc.get_object(m).ok()?.as_stream().ok())).collect();
        let shape = |s: &Stream| whole(self.doc, &s.dict, b"Width") as f64 / whole(self.doc, &s.dict, b"Height") as f64;
        if near.is_some_and(|near| !layers.iter().any(|s| near.iter().any(|n| n.has_shape(shape(s))))) {
            return None;
        }
        if let Some(known) = self.seen.get(&id) {
            return Some(known.clone());
        }
        let mut all = Sight::default();
        for one in layers.into_iter().filter_map(|s| look_at(self.doc, s)) {
            all.dots.extend(one.dots);
            all.shapes.extend(one.shapes);
            all.tone = all.tone.or(one.tone);
        }
        let all = Rc::new(all);
        self.seen.insert(id, all.clone());
        Some(all)
    }
}
