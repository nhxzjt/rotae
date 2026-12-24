use super::content::{bounds_of, inverse, mul, num, Mat, Rect, ID};
use super::lists::{self, dict_of, Holder};
use super::{from_user, numbers, rotation, ties, to_user, visible_box, UNREAD};
use anyhow::{anyhow, Result};
use lopdf::content::Operation;
use lopdf::{Dictionary, Document, ObjectId, Stream};
use pdfium_render::prelude::*;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;

const DEEPEST: usize = 12;
const MOST_DRAWN: usize = 20_000;
const WIDE: i32 = 900;
const SHOWS: u8 = 24;
const LEAST: f64 = 0.002;
const PAINTS: [&str; 11] = ["S", "s", "f", "F", "f*", "B", "B*", "b", "b*", "sh", "BI"];

struct Drawn {
    key: u64,
    at: Mat,
    area: Rect,
}

struct Hot {
    key: u64,
    back: Mat,
    part: Rect,
}

type Instructions = Rc<(Vec<Operation>, Dictionary)>;

#[derive(Default)]
struct Reader {
    read: HashMap<ObjectId, Option<Instructions>>,
    keys: HashMap<ObjectId, Option<u64>>,
    drawn: usize,
}

#[derive(Default)]
pub struct Again {
    reader: Reader,
    hot: Vec<Hot>,
}

fn shared(a: &Rect, b: &Rect) -> Option<Rect> {
    let r = [a[0].max(b[0]), a[1].max(b[1]), a[2].min(b[2]), a[3].min(b[3])];
    (r[2] > r[0] && r[3] > r[1]).then_some(r)
}

fn placed(m: &Mat, r: &Rect) -> Rect {
    bounds_of(m, r[0], r[1], r[2], r[3])
}

pub fn meet(a: &[f64; 4], b: &[f64; 4]) -> bool {
    a[0] < b[0] + b[2] && b[0] < a[0] + a[2] && a[1] < b[1] + b[3] && b[1] < a[1] + a[3]
}

impl Reader {
    fn key(&mut self, doc: &Document, id: ObjectId, s: &Stream) -> Option<u64> {
        *self.keys.entry(id).or_insert_with(|| ties::stream_key(doc, s))
    }

    fn page(&mut self, doc: &Document, page: ObjectId) -> Vec<Drawn> {
        let mut out = Vec::new();
        self.drawn = 0;
        if let Some((ops, res)) = lists::read(doc, Holder::Page(page)) {
            self.walk(doc, &ops, &res, ID, 0, &mut out);
        }
        out
    }

    fn walk(&mut self, doc: &Document, ops: &[Operation], res: &Dictionary, from: Mat, deep: usize, out: &mut Vec<Drawn>) {
        let mut at = from;
        let mut above: Vec<Mat> = Vec::new();
        let list = res.get(b"XObject").ok().and_then(|o| dict_of(doc, o));
        for op in ops {
            match op.operator.as_str() {
                "q" => above.push(at),
                "Q" => at = above.pop().unwrap_or(at),
                "cm" => {
                    let v: Vec<f64> = op.operands.iter().filter_map(num).collect();
                    if let Ok(m) = <[f64; 6]>::try_from(v) {
                        at = mul(&m, &at);
                    }
                }
                "Do" => {
                    let id = op.operands.first().and_then(|o| o.as_name().ok()).zip(list).and_then(|(n, l)| l.get(n).ok()?.as_reference().ok());
                    let Some((id, s)) = id.and_then(|id| Some((id, doc.get_object(id).ok()?.as_stream().ok()?))) else { continue };
                    self.drawn += 1;
                    if self.drawn > MOST_DRAWN {
                        return;
                    }
                    if s.dict.get(b"Subtype").and_then(|n| n.as_name()).is_ok_and(|n| n == b"Image") {
                        out.extend(self.key(doc, id, s).map(|key| Drawn { key, at, area: [0.0, 0.0, 1.0, 1.0] }));
                    } else if deep < DEEPEST {
                        self.form(doc, id, s, &at, deep, out);
                    }
                }
                _ => {}
            }
        }
    }

    fn form(&mut self, doc: &Document, id: ObjectId, s: &Stream, at: &Mat, deep: usize, out: &mut Vec<Drawn>) {
        let Some(inner) = self.read.entry(id).or_insert_with(|| lists::read(doc, Holder::Stream(id)).map(Rc::new)).clone() else { return };
        let six = |k: &[u8]| s.dict.get(k).ok().and_then(|o| numbers(doc, o));
        let at = six(b"Matrix").and_then(|v| <[f64; 6]>::try_from(v).ok()).map_or(*at, |m| mul(&m, at));
        if inner.0.iter().any(|o| PAINTS.contains(&o.operator.as_str())) {
            if let Some((area, key)) = six(b"BBox").and_then(|v| <[f64; 4]>::try_from(v).ok()).zip(self.key(doc, id, s)) {
                out.push(Drawn { key, at, area: placed(&ID, &area) });
            }
        }
        self.walk(doc, &inner.0, &inner.1, at, deep + 1, out);
    }
}

fn page_and_place(doc: &Document, index: usize) -> Option<(ObjectId, Rect, i64)> {
    let page = *doc.get_pages().get(&(index as u32 + 1))?;
    Some((page, visible_box(doc, page)?, rotation(doc, page)?))
}

impl Again {
    pub fn of(doc: &Document, boxes: &BTreeMap<usize, Vec<[f64; 4]>>) -> Again {
        let mut out = Again::default();
        for (index, rects) in boxes {
            let Some((page, vis, rot)) = page_and_place(doc, *index) else { continue };
            for d in out.reader.page(doc, page) {
                let (area, Some(back)) = (placed(&d.at, &d.area), inverse(&d.at)) else { continue };
                let parts = rects.iter().filter_map(|b| shared(&to_user(&vis, rot, b)?, &area));
                out.hot.extend(parts.map(|part| Hot { key: d.key, back, part }));
            }
        }
        out
    }

    pub fn on(&mut self, doc: &Document, index: usize, own: &[[f64; 4]]) -> Vec<[f64; 4]> {
        let keys: HashSet<u64> = self.hot.iter().map(|h| h.key).collect();
        let Some((page, vis, rot)) = page_and_place(doc, index).filter(|_| !keys.is_empty()) else { return Vec::new() };
        let mut out: Vec<[f64; 4]> = Vec::new();
        for d in self.reader.page(doc, page).into_iter().filter(|d| keys.contains(&d.key)) {
            for h in self.hot.iter().filter(|h| h.key == d.key) {
                let Some(there) = shared(&placed(&mul(&h.back, &d.at), &h.part), &vis) else { continue };
                let r = from_user(&vis, rot, &there);
                let inside = |b: &[f64; 4]| r[0] >= b[0] - LEAST && r[1] >= b[1] - LEAST && r[0] + r[2] <= b[0] + b[2] + LEAST && r[1] + r[3] <= b[1] + b[3] + LEAST;
                if r[2] > LEAST && r[3] > LEAST && !own.iter().chain(&out).any(inside) {
                    out.push(r);
                }
            }
        }
        out
    }
}

pub fn that_show_something(page: &PdfPage, places: Vec<[f64; 4]>) -> Result<Vec<[f64; 4]>> {
    if places.is_empty() {
        return Ok(places);
    }
    let config = PdfRenderConfig::new().set_target_width(WIDE).set_maximum_height(WIDE * 2);
    let seen = page.render_with_config(&config).and_then(|b| b.as_image()).map_err(|_| anyhow!(UNREAD))?.to_luma8();
    let (w, h) = (seen.width() as f64, seen.height() as f64);
    let side = |v: f64, most: f64| v.clamp(0.0, most) as u32;
    let shows = |r: &[f64; 4]| {
        let (x0, y0, x1, y1) = (side(r[0] * w, w), side(r[1] * h, h), side(((r[0] + r[2]) * w).ceil(), w), side(((r[1] + r[3]) * h).ceil(), h));
        let dots = (y0..y1).flat_map(|y| (x0..x1).map(move |x| (x, y))).map(|(x, y)| seen.get_pixel(x, y).0[0]);
        dots.fold(None, |a: Option<(u8, u8)>, v| Some(a.map_or((v, v), |a| (a.0.min(v), a.1.max(v))))).is_some_and(|(lo, hi)| hi - lo >= SHOWS)
    };
    Ok(places.into_iter().filter(shows).collect())
}
