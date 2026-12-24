use super::content::{bounds_of, inverse, mul, Mat, Rect};
use super::{pixels, rotation, shown_size, visible_box};
use crate::clean::limits::Clock;
use anyhow::{anyhow, bail, Result};
use lopdf::{Document, ObjectId};
use pdfium_render::prelude::*;
use std::collections::{BTreeMap, HashMap};

pub const LETTER: &str = "the last look at the copy found a covered letter in it";
pub const INK: &str = "the last look at the copy still saw something of the original under a box";
pub const PICTURE: &str = "the last look at the copy found a picture under a box that still shows something";
pub const BARE_BOX: &str = "the last look at the copy found a box that is not black";
pub const NOT_ALONE: &str = "the last look at the copy did not find one readable picture on a page that became a picture";
pub const TIPS: &str = "the last look at the copy found a part of a covered letter beside a box";

const COUNT: &str = "the pages of this PDF are counted in two ways by different readers, so parts of it cannot be covered safely and no copy was made";
const COPY_COUNT: &str = "the copy did not have the same pages as the original, so none was written";

const SAME_SIZE: f64 = 0.5;
const LEAST_DPI: f64 = 100.0;
const LEAST_BOX_PIXELS: f64 = 8.0;
const MOST_PIXELS: f64 = 24e6;
const LONGEST_SIDE: f64 = 9000.0;
const INK_TOUCH: f64 = 0.4;
const INK_SHARE: f64 = 0.4;
const SAME_PLACE: f64 = 0.06;
const NEAR_COLOUR: i32 = 60;
const NEAR_BLACK: u8 = 48;
const STRAY_PIXELS: usize = 3;
const FORMS_DEEP: usize = 30;
const TREE_DEEP: usize = 200;

#[derive(Clone)]
pub struct Kept {
    pub at: [f64; 4],
    pub moved: bool,
}

pub enum Way {
    Text { kept: Vec<Kept> },
    Picture { burnt: bool, bars: Vec<[f64; 4]> },
}

pub struct Page {
    pub index: usize,
    pub boxes: Vec<[f64; 4]>,
    pub way: Way,
}

pub fn open(d: &[u8]) -> Result<PdfDocument<'_>> {
    crate::engines::pdf::pdfium()?.load_pdf_from_byte_slice(d, None).map_err(|_| anyhow!("this PDF cannot be opened, so no copy was made"))
}

pub fn page_of<'a>(pdf: &PdfDocument<'a>, index: usize) -> Result<PdfPage<'a>> {
    pdf.pages().get(index as PdfPageIndex).map_err(|_| anyhow!("page {} of this PDF cannot be opened, so no copy was made", index + 1))
}

pub fn quarter_turns(page: &PdfPage) -> i64 {
    match page.rotation() {
        Ok(PdfPageRenderRotation::Degrees90) => 90,
        Ok(PdfPageRenderRotation::Degrees180) => 180,
        Ok(PdfPageRenderRotation::Degrees270) => 270,
        _ => 0,
    }
}

fn leaves(doc: &Document) -> Option<Vec<ObjectId>> {
    fn walk(doc: &Document, id: ObjectId, above: &mut Vec<ObjectId>, out: &mut Vec<ObjectId>) -> Option<()> {
        let node = doc.get_dictionary(id).ok()?;
        let kids = node.get(b"Kids").ok();
        let fitting: &[u8] = if kids.is_some() { b"Pages" } else { b"Page" };
        if node.get(b"Type").is_ok_and(|t| !doc.dereference(t).is_ok_and(|(_, t)| t.as_name().is_ok_and(|t| t == fitting))) {
            return None;
        }
        let Some(kids) = kids else {
            out.push(id);
            return Some(());
        };
        if above.contains(&id) || above.len() > TREE_DEEP {
            return None;
        }
        above.push(id);
        for kid in doc.dereference(kids).ok()?.1.as_array().ok()? {
            walk(doc, kid.as_reference().ok()?, above, out)?;
        }
        above.pop();
        Some(())
    }
    let root = doc.catalog().ok()?.get(b"Pages").ok()?.as_reference().ok()?;
    let mut out = Vec::new();
    walk(doc, root, &mut Vec::new(), &mut out)?;
    Some(out)
}

pub fn same_reading(d: &[u8], doc: &Document) -> Result<()> {
    let pdf = open(d)?;
    let pages = doc.get_pages();
    if pages.is_empty() || pdf.pages().len() as usize != pages.len() || !leaves(doc).is_some_and(|v| v.iter().eq(pages.values())) {
        bail!(COUNT);
    }
    for (at, (no, id)) in pages.iter().enumerate() {
        let page = page_of(&pdf, at)?;
        let Some((vis, rot)) = visible_box(doc, *id).zip(rotation(doc, *id)) else { continue };
        let (w, h) = shown_size(&vis, rot);
        let same = (w - page.width().value as f64).abs() <= SAME_SIZE && (h - page.height().value as f64).abs() <= SAME_SIZE;
        if !same || rot != quarter_turns(&page) || *no as usize != at + 1 {
            bail!("the size or the turn of page {no} of this PDF is read in two ways by different readers, so parts of it cannot be covered safely and no copy was made");
        }
    }
    Ok(())
}

pub fn same_pages(d: &[u8], copy: &[u8]) -> Result<()> {
    let (a, b) = (open(d)?, open(copy).map_err(|_| anyhow!(COPY_COUNT))?);
    if b.pages().is_empty() || a.pages().len() != b.pages().len() {
        bail!(COPY_COUNT);
    }
    for i in 0..a.pages().len() {
        let size = |p: &PdfDocument| p.pages().page_size(i).map(|r| (r.width().value as f64, r.height().value as f64)).map_err(|_| anyhow!(COPY_COUNT));
        let (x, y) = (size(&a)?, size(&b)?);
        if (x.0 - y.0).abs() > SAME_SIZE || (x.1 - y.1).abs() > SAME_SIZE {
            bail!("page {} of the copy did not have the size of the original, so none was written", i + 1);
        }
    }
    Ok(())
}

#[derive(Clone)]
pub struct Letter {
    sign: Option<char>,
    pub ink: Rect,
    pub cell: Rect,
    foot: Option<(f64, f64)>,
    pub turn: i32,
}

pub struct Sheet {
    pub size: (f64, f64),
    pub to_shown: Mat,
    pub letters: Vec<Letter>,
    gaps: Vec<Rect>,
}

pub fn shown_place(page: &PdfPage) -> Result<Mat> {
    const FAR: i32 = 1_000_000;
    const STEP: f32 = 1000.0;
    let big = PdfRenderConfig::new().set_target_size(FAR, FAR);
    let at = |x: f32, y: f32| -> Result<(f64, f64)> {
        let (u, v) = page.points_to_pixels(PdfPoints::new(x), PdfPoints::new(y), &big).map_err(|_| anyhow!(super::UNREAD))?;
        Ok((u as f64 / FAR as f64, v as f64 / FAR as f64))
    };
    let (o, x, y) = (at(0.0, 0.0)?, at(STEP, 0.0)?, at(0.0, STEP)?);
    let s = STEP as f64;
    Ok([(x.0 - o.0) / s, (x.1 - o.1) / s, (y.0 - o.0) / s, (y.1 - o.1) / s, o.0, o.1])
}

pub fn sheet(page: &PdfPage) -> Result<Sheet> {
    let to_shown = shown_place(page)?;
    let size = (page.width().value as f64, page.height().value as f64);
    let text = page.text().map_err(|_| anyhow!(super::UNREAD))?;
    let (mut letters, mut gaps) = (Vec::new(), Vec::new());
    for c in text.chars().iter() {
        let sign = c.unicode_char().filter(|c| *c != '\0');
        let cell = c.loose_bounds().ok().map(|b| bounds_of(&to_shown, b.left().value as f64, b.bottom().value as f64, b.right().value as f64, b.top().value as f64));
        if sign.is_some_and(|c| c.is_whitespace() || c.is_control()) {
            gaps.extend(cell);
            continue;
        }
        if c.is_generated().unwrap_or(false) {
            continue;
        }
        let Ok(b) = c.tight_bounds() else { continue };
        let b = [b.left().value as f64, b.bottom().value as f64, b.right().value as f64, b.top().value as f64];
        if !(b[2] - b[0] > 1e-3 && b[3] - b[1] > 1e-3) {
            continue;
        }
        let ink = bounds_of(&to_shown, b[0], b[1], b[2], b[3]);
        let foot = c.origin().ok().map(|(x, y)| (x.value as f64, y.value as f64));
        let turn = c.angle_degrees().map_or(0, |a| a.round() as i32).rem_euclid(360);
        letters.push(Letter { sign, ink, cell: cell.unwrap_or(ink), foot, turn });
    }
    Ok(Sheet { size, to_shown, letters, gaps })
}

fn corners(b: &[f64; 4]) -> Rect {
    [b[0], b[1], b[0] + b[2], b[1] + b[3]]
}

pub fn ink_touched(ink: &Rect, b: &Rect, size: (f64, f64)) -> bool {
    let x = (ink[2].min(b[2]) - ink[0].max(b[0])) * size.0;
    let y = (ink[3].min(b[3]) - ink[1].max(b[1])) * size.1;
    let (w, h) = ((ink[2] - ink[0]) * size.0, (ink[3] - ink[1]) * size.1);
    x > INK_TOUCH.min(INK_SHARE * w) && y > INK_TOUCH.min(INK_SHARE * h)
}

fn covers(b: &[f64; 4], l: &Letter, size: (f64, f64)) -> bool {
    ink_touched(&l.ink, &corners(b), size)
}

pub fn touched(flat: &[u8], boxes: &BTreeMap<usize, Vec<[f64; 4]>>) -> Result<BTreeMap<usize, Feet>> {
    let pdf = open(flat)?;
    let mut out = BTreeMap::new();
    for (page, rects) in boxes.iter().filter(|(_, r)| !r.is_empty()) {
        let sheet = sheet(&page_of(&pdf, *page)?)?;
        let mut feet = Feet::default();
        for l in &sheet.letters {
            let under: Vec<usize> = (0..rects.len()).filter(|k| covers(&rects[*k], l, sheet.size)).collect();
            if let Some(at) = l.foot.filter(|_| !under.is_empty()) {
                feet.add(at, under);
            }
        }
        out.insert(*page, feet);
    }
    Ok(out)
}

#[derive(Default, Clone)]
pub struct Feet(HashMap<(i64, i64), Vec<Foot>>);

type Foot = ((f64, f64), Vec<usize>);

impl Feet {
    const CELL: f64 = 0.25;
    const NEAR: f64 = 0.12;

    fn cell(p: (f64, f64)) -> (i64, i64) {
        ((p.0 / Self::CELL).round() as i64, (p.1 / Self::CELL).round() as i64)
    }

    fn add(&mut self, at: (f64, f64), under: Vec<usize>) {
        let (x, y) = Self::cell(at);
        for c in [(0, 0), (-1, 0), (1, 0), (0, -1), (0, 1), (-1, -1), (-1, 1), (1, -1), (1, 1)] {
            self.0.entry((x + c.0, y + c.1)).or_default().push((at, under.clone()));
        }
    }

    pub fn at(&self, p: (f64, f64)) -> impl Iterator<Item = usize> + '_ {
        let near = self.0.get(&Self::cell(p)).into_iter().flatten().filter(move |f| (f.0 .0 - p.0).abs() <= Self::NEAR && (f.0 .1 - p.1).abs() <= Self::NEAR);
        near.flat_map(|f| f.1.iter().copied())
    }
}

fn crosses(a: &Rect, b: &Rect) -> bool {
    a[0] < b[2] && a[2] > b[0] && a[1] < b[3] && a[3] > b[1]
}

fn countable(c: char) -> bool {
    c.is_alphanumeric()
}

struct Region {
    x0: i64,
    y0: i64,
    w: i64,
    h: i64,
    px: Vec<[u8; 3]>,
}

impl Region {
    fn at(&self, x: i64, y: i64) -> Option<[u8; 3]> {
        let (u, v) = (x - self.x0, y - self.y0);
        (u >= 0 && v >= 0 && u < self.w && v < self.h).then(|| self.px[(v * self.w + u) as usize])
    }
}

fn target(size: (f64, f64), boxes: &[[f64; 4]]) -> (i32, i32) {
    let side = boxes.iter().map(|b| (b[2] * size.0).min(b[3] * size.1)).fold(f64::MAX, f64::min).max(0.01);
    let mut scale = (LEAST_DPI / 72.0).max(LEAST_BOX_PIXELS / side);
    scale = scale.min((MOST_PIXELS / (size.0 * size.1)).sqrt()).min(LONGEST_SIDE / size.0.max(size.1));
    (((size.0 * scale).round() as i32).max(1), ((size.1 * scale).round() as i32).max(1))
}

fn drawn(page: &PdfPage, to: (i32, i32)) -> Result<image::RgbImage> {
    let bmp = page.render_with_config(&PdfRenderConfig::new().set_target_size(to.0, to.1)).map_err(|_| anyhow!(super::UNREAD))?;
    let img = bmp.as_image().map_err(|_| anyhow!(super::UNREAD))?.to_rgb8();
    if (img.width() as i32, img.height() as i32) != to {
        bail!("a page could not be drawn in the size that was asked for");
    }
    Ok(img)
}

fn cut_out(img: &image::RgbImage, x0: i64, y0: i64, x1: i64, y1: i64) -> Region {
    let (x0, y0, x1, y1) = (x0.max(0), y0.max(0), x1.min(img.width() as i64), y1.min(img.height() as i64));
    let (w, h) = ((x1 - x0).max(0), (y1 - y0).max(0));
    let mut px = Vec::with_capacity((w * h) as usize);
    for y in y0..y0 + h {
        for x in x0..x0 + w {
            px.push(img.get_pixel(x as u32, y as u32).0);
        }
    }
    Region { x0, y0, w, h, px }
}

fn apart(a: [u8; 3], b: [u8; 3]) -> i32 {
    (0..3).map(|k| (a[k] as i32 - b[k] as i32).abs()).max().unwrap_or(0)
}

fn black(c: [u8; 3]) -> bool {
    c.iter().all(|v| *v <= NEAR_BLACK)
}

fn grounds(r: &Region, inner: (i64, i64, i64, i64), ring: i64, window: i64) -> Vec<[u8; 3]> {
    let half = (window / 2).max(2);
    let step = (half / 6).max(1);
    let mut seen: BTreeMap<[u8; 3], (usize, [u64; 3])> = BTreeMap::new();
    let mut count = 0;
    let (x0, y0, x1, y1) = inner;
    let stride = (((x1 - x0 + 2 * ring) * ring / 400).max(1) as f64).sqrt().ceil().min(6.0) as usize;
    for y in (y0 - ring..y1 + ring).step_by(stride) {
        for x in (x0 - ring..x1 + ring).step_by(stride) {
            if (x >= x0 - 1 && x <= x1 && y >= y0 - 1 && y <= y1) || r.at(x, y).is_none() {
                continue;
            }
            let mut near: [Vec<u8>; 3] = Default::default();
            for v in (y - half..=y + half).step_by(step as usize) {
                for u in (x - half..=x + half).step_by(step as usize) {
                    if let Some(c) = r.at(u, v) {
                        (0..3).for_each(|k| near[k].push(c[k]));
                    }
                }
            }
            let c = near.map(|mut v| {
                v.sort_unstable();
                v[v.len() / 2]
            });
            let e = seen.entry(c.map(|v| v / 24)).or_default();
            e.0 += 1;
            (0..3).for_each(|k| e.1[k] += c[k] as u64);
            count += 1;
        }
    }
    if count == 0 {
        return vec![[255; 3]];
    }
    seen.values().filter(|(n, _)| n * 50 >= count).map(|(n, s)| s.map(|v| (v / *n as u64) as u8)).collect()
}

fn opened(mask: &[bool], w: i64, h: i64, k: i64) -> Vec<bool> {
    let at = |x: i64, y: i64| (y * (w + 1) + x) as usize;
    let sums = |m: &dyn Fn(i64, i64) -> i64| {
        let mut t = vec![0i64; ((w + 1) * (h + 1)) as usize];
        for y in 0..h {
            let mut row = 0;
            for x in 0..w {
                row += m(x, y);
                t[at(x + 1, y + 1)] = t[at(x + 1, y)] + row;
            }
        }
        t
    };
    let full = sums(&|x, y| mask[(y * w + x) as usize] as i64);
    let mut marks = vec![0i64; ((w + 1) * (h + 1)) as usize];
    for y in 0..=(h - k) {
        for x in 0..=(w - k) {
            if full[at(x + k, y + k)] - full[at(x, y + k)] - full[at(x + k, y)] + full[at(x, y)] == k * k {
                let (a, b, c, d) = ((x - 1).max(0), (y - 1).max(0), (x + k + 1).min(w), (y + k + 1).min(h));
                marks[at(a, b)] += 1;
                marks[at(c, b)] -= 1;
                marks[at(a, d)] -= 1;
                marks[at(c, d)] += 1;
            }
        }
    }
    let mut out = vec![false; (w * h) as usize];
    let mut line = vec![0i64; (w + 1) as usize];
    for y in 0..h {
        let mut row = 0;
        for x in 0..w {
            line[x as usize] += marks[at(x, y)];
            row += line[x as usize];
            out[(y * w + x) as usize] = row > 0;
        }
    }
    out
}

struct Spot {
    at: Rect,
    inner: (i64, i64, i64, i64),
    letters: Vec<Letter>,
    own: usize,
    letter: f64,
    bar: i64,
    papers: Vec<[u8; 3]>,
    region: Region,
}

pub struct Before {
    to: (i32, i32),
    size: (f64, f64),
    may_stay: BTreeMap<char, usize>,
    outlines: bool,
    marks: Marks,
    spots: Vec<Spot>,
}

#[derive(Default, Clone, Copy)]
struct Uses {
    away: usize,
    across: usize,
    covered: usize,
}

impl Uses {
    fn most(self, o: Uses) -> Uses {
        Uses { away: self.away.max(o.away), across: self.across.max(o.across), covered: self.covered.max(o.covered) }
    }
}

type Marks = BTreeMap<Mark, Uses>;

fn marks_of(pdf: &PdfDocument, page: &PdfPage, sheet: &Sheet, spots: &[Spot]) -> Marks {
    let back = inverse_place(&sheet.to_shown);
    let mut marks = Marks::new();
    each_thing(page, &mut |o, m| {
        if let Some(p) = picture(o, m) {
            let at = bounds_of(&mul(&p.matrix, &sheet.to_shown), 0.0, 0.0, 1.0, 1.0);
            let u = marks.entry(p.mark()).or_default();
            let near: Vec<&Spot> = spots.iter().filter(|s| crosses(&at, &s.at)).collect();
            if near.is_empty() {
                u.away += 1;
            } else if back.is_none_or(|b| near.iter().any(|s| picture_shows(&p, &|| veil_of(pdf, o), &b, s, sheet.size))) {
                u.covered += 1;
            } else {
                u.across += 1;
            }
        } else if let Some((mark, at)) = outline(o, m, &sheet.to_shown) {
            let u = marks.entry(mark).or_default();
            if spots.iter().any(|s| at[0] >= s.at[0] && at[1] >= s.at[1] && at[2] <= s.at[2] && at[3] <= s.at[3]) {
                u.covered += 1;
            } else {
                u.away += 1;
            }
        }
        true
    });
    marks
}

fn before(source: (&PdfDocument, &PdfPage), flat: (&PdfDocument, &PdfPage), boxes: &[[f64; 4]]) -> Result<Before> {
    let page = source.1;
    let (own, more) = (sheet(page)?, sheet(flat.1)?);
    let to = target(own.size, boxes);
    let img = drawn(page, to)?;
    let covered = |l: &Letter| boxes.iter().any(|b| covers(b, l, own.size));
    let mut may_stay = BTreeMap::new();
    for c in more.letters.iter().filter(|l| !covered(l)).filter_map(|l| l.sign).filter(|c| countable(*c)) {
        *may_stay.entry(c).or_insert(0) += 1;
    }
    let (w, h) = (to.0 as f64, to.1 as f64);
    let spots: Vec<Spot> = boxes
        .iter()
        .map(|b| {
            let at = corners(b);
            let letters: Vec<Letter> = own.letters.iter().chain(&more.letters).filter(|l| covers(b, l, own.size)).cloned().collect();
            let high = letters.iter().map(|l| ((l.ink[3] - l.ink[1]) * h).min((l.ink[2] - l.ink[0]) * w * 2.0)).fold(0.0, f64::max);
            let inner = ((at[0] * w).floor() as i64, (at[1] * h).floor() as i64, (at[2] * w).ceil() as i64, (at[3] * h).ceil() as i64);
            let bar = ((high * 0.35) as i64).clamp(4, 60);
            let ring = ((high * 0.6) as i64).clamp(6, 40);
            let window = ((high * 1.2) as i64).clamp(9, 61);
            let far = ring + window;
            let region = cut_out(&img, inner.0 - far, inner.1 - far, inner.2 + far, inner.3 + far);
            let papers = grounds(&region, inner, ring, window);
            let first = own.letters.iter().filter(|l| covers(b, l, own.size)).count();
            Spot { at, inner, own: first, letters, letter: high * own.size.1 / h, bar, papers, region }
        })
        .collect();
    let mut marks = marks_of(source.0, page, &own, &spots);
    for (mark, uses) in marks_of(flat.0, flat.1, &more, &spots) {
        let u = marks.entry(mark).or_default();
        *u = u.most(uses);
    }
    let outlines = marks.iter().any(|(m, u)| m.1 == 0 && u.covered > 0);
    Ok(Before { to, size: own.size, may_stay, outlines, marks, spots })
}

fn letters_left(b: &Before, now: &Sheet) -> bool {
    let mut count: BTreeMap<char, usize> = BTreeMap::new();
    for c in now.letters.iter().filter_map(|l| l.sign).filter(|c| countable(*c)) {
        *count.entry(c).or_insert(0) += 1;
    }
    if count.iter().any(|(c, n)| *n > b.may_stay.get(c).copied().unwrap_or(0)) {
        return true;
    }
    let near = |p: &Letter, q: &Letter| {
        (0..4).all(|k| (p.ink[k] - q.ink[k]).abs() * if k % 2 == 0 { b.size.0 } else { b.size.1 } <= SAME_PLACE) && (p.sign == q.sign || p.sign.is_none() || q.sign.is_none())
    };
    b.spots.iter().any(|s| {
        let (own, more) = s.letters.split_at(s.own);
        [own, more].iter().any(|v| {
            let words = v.iter().any(|l| l.sign.is_some_and(countable));
            v.len() >= if words { 3 } else { 1 } && v.iter().all(|l| now.letters.iter().any(|n| near(l, n)))
        })
    })
}

fn ink_left(b: &Before, now: &Sheet, img: &image::RgbImage, kept: &[Kept], moved: &[Rect]) -> Option<&'static str> {
    let (w, h) = (b.to.0 as f64, b.to.1 as f64);
    for s in &b.spots {
        let r = &s.region;
        let new = cut_out(img, r.x0, r.y0, r.x0 + r.w, r.y0 + r.h);
        let dark: Vec<bool> = new.px.iter().map(|c| black(*c)).collect();
        let inside = |x: i64, y: i64| x > s.inner.0 && y > s.inner.1 && x < s.inner.2 - 1 && y < s.inner.3 - 1;
        let bare_box = s.letters.is_empty();
        let bars = opened(&dark, r.w, r.h, s.bar);
        let mut told = vec![false; new.px.len()];
        let mut tell = |q: &Rect, slack: f64, flat: Option<[u8; 3]>| {
            let (x0, y0) = (((q[0] * w - slack).floor() as i64).max(r.x0), ((q[1] * h - slack).floor() as i64).max(r.y0));
            let (x1, y1) = (((q[2] * w + slack).ceil() as i64).min(r.x0 + r.w), ((q[3] * h + slack).ceil() as i64).min(r.y0 + r.h));
            for y in y0..y1 {
                for x in x0..x1 {
                    let k = ((y - r.y0) * r.w + x - r.x0) as usize;
                    told[k] |= flat.is_none_or(|c| apart(c, new.px[k]) <= NEAR_COLOUR);
                }
            }
        };
        let near = |q: &Rect| q[0] * w <= s.inner.2 as f64 + 2.0 && q[2] * w >= s.inner.0 as f64 - 2.0 && q[1] * h <= s.inner.3 as f64 + 2.0 && q[3] * h >= s.inner.1 as f64 - 2.0;
        now.letters.iter().map(|l| &l.ink).chain(&now.gaps).filter(|q| crosses(q, &s.at)).for_each(|q| tell(q, 1.5, None));
        moved.iter().for_each(|q| tell(q, 1.0, None));
        for (q, moved) in kept.iter().map(|k| (corners(&k.at), k.moved)).filter(|k| near(&k.0)) {
            let thin = ((q[2] - q[0]) * w).min((q[3] - q[1]) * h) <= 4.0;
            tell(&q, 1.0, if thin || moved { None } else { Some(most_common(&new, &q, w, h)) });
        }
        let mut strays = 0;
        for y in s.inner.1..s.inner.3 {
            for x in s.inner.0..s.inner.2 {
                let (Some(old), Some(now)) = (r.at(x, y), new.at(x, y)) else { continue };
                if !inside(x, y) {
                    continue;
                }
                let k = ((y - r.y0) * r.w + x - r.x0) as usize;
                if bare_box {
                    strays += usize::from(!dark[k] && !told[k]);
                    continue;
                }
                let paper = |c: [u8; 3]| s.papers.iter().any(|p| apart(*p, c) <= NEAR_COLOUR);
                strays += usize::from(!paper(old) && !paper(now) && !bars[k] && !told[k]);
            }
        }
        if strays >= STRAY_PIXELS {
            return Some(if bare_box { BARE_BOX } else { INK });
        }
    }
    None
}

fn most_common(r: &Region, q: &Rect, w: f64, h: f64) -> [u8; 3] {
    let mut seen: BTreeMap<[u8; 3], (usize, [u8; 3])> = BTreeMap::new();
    for y in ((q[1] * h).floor() as i64).max(r.y0)..((q[3] * h).ceil() as i64).min(r.y0 + r.h) {
        for x in ((q[0] * w).floor() as i64).max(r.x0)..((q[2] * w).ceil() as i64).min(r.x0 + r.w) {
            if let Some(c) = r.at(x, y).filter(|c| !black(*c)) {
                seen.entry(c.map(|v| v / 16)).or_insert((0, c)).0 += 1;
            }
        }
    }
    seen.values().max_by_key(|v| v.0).map_or([255; 3], |v| v.1)
}

type Mark = (u32, u32, u64);

fn mark(w: u32, h: u32, d: &[u8]) -> Mark {
    use std::hash::{Hash, Hasher};
    let mut to = std::collections::hash_map::DefaultHasher::new();
    d.hash(&mut to);
    (w, h, to.finish())
}

struct Drawn {
    matrix: Mat,
    dots: Option<image::DynamicImage>,
}

impl Drawn {
    fn mark(&self) -> Mark {
        self.dots.as_ref().map_or((0, 0, 0), |d| mark(d.width(), d.height(), d.as_bytes()))
    }
}

fn matrix_of(m: &PdfMatrix) -> Mat {
    [m.a(), m.b(), m.c(), m.d(), m.e(), m.f()].map(|v| v as f64)
}

pub fn each_thing(page: &PdfPage, see: &mut dyn FnMut(&PdfPageObject, &Mat) -> bool) -> bool {
    fn inside(o: &PdfPageObject, outer: &Mat, deep: usize, see: &mut dyn FnMut(&PdfPageObject, &Mat) -> bool) -> bool {
        let Some(f) = o.as_x_object_form_object() else { return see(o, outer) };
        let Ok(m) = f.matrix() else { return false };
        let m = mul(&matrix_of(&m), outer);
        deep < FORMS_DEEP && (0..f.len()).all(|k| f.get(k).is_ok_and(|c| inside(&c, &m, deep + 1, see)))
    }
    page.objects().iter().all(|o| inside(&o, &super::content::ID, 0, see))
}

fn veil_of(pdf: &PdfDocument, o: &PdfPageObject) -> Option<image::DynamicImage> {
    o.as_image_object()?.get_processed_image(pdf).ok().filter(|v| v.color().has_alpha())
}

fn picture(o: &PdfPageObject, outer: &Mat) -> Option<Drawn> {
    let i = o.as_image_object()?;
    let matrix = i.matrix().map_or([f64::NAN; 6], |m| mul(&matrix_of(&m), outer));
    Some(Drawn { matrix, dots: i.get_raw_image().ok() })
}

fn outline(o: &PdfPageObject, outer: &Mat, to_shown: &Mat) -> Option<(Mark, Rect)> {
    const LEAST: usize = 6;
    const STEP: f64 = 0.05;
    let p = o.as_path_object()?;
    let segments = p.segments();
    if (segments.len() as usize) < LEAST {
        return None;
    }
    let m = mul(&matrix_of(&p.matrix().ok()?), outer);
    let points: Vec<(f64, f64)> =
        segments.iter().map(|s| (s.x().value as f64, s.y().value as f64)).map(|(x, y)| (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])).collect();
    let r = points.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |r, p| [r[0].min(p.0), r[1].min(p.1), r[2].max(p.0), r[3].max(p.1)]);
    let shape: Vec<u8> = points.iter().flat_map(|p| [((p.0 - r[0]) / STEP).round() as i32, ((p.1 - r[1]) / STEP).round() as i32]).flat_map(i32::to_le_bytes).collect();
    Some((mark(points.len() as u32, 0, &shape), bounds_of(to_shown, r[0], r[1], r[2], r[3])))
}

fn even(v: &[u8]) -> bool {
    let mut v = v.to_vec();
    v.sort_unstable();
    let mid = v.get(v.len() / 2).copied().unwrap_or(0);
    v.iter().filter(|p| p.abs_diff(mid) > 40).count() * 200 <= v.len()
}

fn picture_shows(p: &Drawn, veil: &dyn Fn() -> Option<image::DynamicImage>, back: &Mat, s: &Spot, size: (f64, f64)) -> bool {
    const EDGE: f64 = 0.05;
    let (ex, ey) = (EDGE / size.0, EDGE / size.1);
    let user = bounds_of(back, s.at[0] + ex, s.at[1] + ey, s.at[2] - ex, s.at[3] - ey);
    let Some(dots) = &p.dots else { return true };
    let g = dots.to_rgb8();
    let (w, h) = (g.width() as usize, g.height() as usize);
    let Ok((under, _)) = pixels::under(w, h, &p.matrix, &[user]) else { return false };
    if !under.contains(&true) {
        return false;
    }
    let dark: Vec<bool> = g.pixels().map(|c| black(c.0)).collect();
    let bars = if s.letters.is_empty() {
        dark.clone()
    } else {
        let tall = p.matrix[2].hypot(p.matrix[3]).max(1e-6);
        let letter = s.letter / tall * h as f64;
        opened(&dark, w as i64, h as i64, ((letter * 0.22) as i64).max(3).min(w.min(h) as i64))
    };
    let rest: Vec<usize> = (0..w * h).filter(|k| under[*k] && !(dark[*k] && bars[*k])).collect();
    let shows = |c: usize| !even(&rest.iter().map(|k| g.as_raw()[k * 3 + c]).collect::<Vec<_>>());
    if (0..3).any(shows) {
        return true;
    }
    let upright = (p.matrix[1].abs() < 1e-6 && p.matrix[2].abs() < 1e-6) || (p.matrix[0].abs() < 1e-6 && p.matrix[3].abs() < 1e-6);
    let Some(veil) = upright.then(veil).flatten() else { return false };
    let a = veil.to_rgba8();
    let whole = bounds_of(&p.matrix, 0.0, 0.0, 1.0, 1.0);
    let (vw, vh) = (a.width() as f64, a.height() as f64);
    let (sx, sy) = (vw / (whole[2] - whole[0]).max(1e-9), vh / (whole[3] - whole[1]).max(1e-9));
    let col = |x: f64| ((x - whole[0]) * sx).clamp(0.0, vw);
    let row = |y: f64| ((whole[3] - y) * sy).clamp(0.0, vh);
    let (x0, x1, y0, y1) = (col(user[0]).ceil() as u32, col(user[2]).floor() as u32, row(user[3]).ceil() as u32, row(user[1]).floor() as u32);
    let alpha: Vec<u8> = (y0..y1).flat_map(|y| (x0..x1).map(move |x| (x, y))).map(|(x, y)| a.get_pixel(x, y).0[3]).collect();
    !even(&alpha)
}

fn text_page(b: &Before, pdf: &PdfDocument, page: &PdfPage, kept: &[Kept]) -> Result<Option<&'static str>> {
    let now = sheet(page)?;
    if letters_left(b, &now) {
        return Ok(Some(LETTER));
    }
    let Some(back) = inverse_place(&now.to_shown) else { return Ok(Some(PICTURE)) };
    let (mut moved, mut count) = (Vec::new(), BTreeMap::<Mark, usize>::new());
    let readable = each_thing(page, &mut |o, m| {
        let Some(p) = picture(o, m) else {
            if let Some((mark, _)) = outline(o, m, &now.to_shown).filter(|_| b.outlines) {
                *count.entry(mark).or_insert(0) += 1;
            }
            return true;
        };
        let at = bounds_of(&mul(&p.matrix, &now.to_shown), 0.0, 0.0, 1.0, 1.0);
        let uses = b.marks.get(&p.mark()).copied().unwrap_or_default();
        *count.entry(p.mark()).or_insert(0) += 1;
        if uses.away > 0 && uses.across + uses.covered == 0 {
            moved.push(at);
            return true;
        }
        p.matrix.iter().all(|v| v.is_finite()) && !b.spots.iter().any(|s| crosses(&at, &s.at) && picture_shows(&p, &|| veil_of(pdf, o), &back, s, b.size))
    });
    let too_many = |(m, n): (&Mark, &usize)| b.marks.get(m).is_some_and(|u| u.covered > 0 && *n > u.away + u.across);
    if !readable || count.iter().any(too_many) {
        return Ok(Some(PICTURE));
    }
    Ok(ink_left(b, &now, &drawn(page, b.to)?, kept, &moved))
}

fn inverse_place(m: &Mat) -> Option<Mat> {
    const LARGE: f64 = 1e4;
    let big = inverse(&m.map(|v| v * LARGE))?;
    Some([big[0] * LARGE, big[1] * LARGE, big[2] * LARGE, big[3] * LARGE, big[4], big[5]])
}

fn picture_page(page: &PdfPage, boxes: &[[f64; 4]], bars: &[[f64; 4]], source: Option<&PdfPage>) -> Result<Option<&'static str>> {
    let objects = page.objects();
    let Some(first) = objects.iter().next().filter(|_| objects.len() == 1) else { return Ok(Some(NOT_ALONE)) };
    let Some(dots) = first.as_image_object().and_then(|i| i.get_raw_image().ok()) else { return Ok(Some(NOT_ALONE)) };
    let Some(source) = source else { return Ok(None) };
    let rgb = dots.to_rgb8();
    let (w, h) = (rgb.width(), rgb.height());
    let black = |x0: u32, y0: u32, x1: u32, y1: u32| (y0..y1.min(h)).all(|y| (x0..x1.min(w)).all(|x| rgb.get_pixel(x, y).0 == [0; 3]));
    for b in boxes.iter().chain(bars) {
        let (x0, y0, x1, y1) = crate::engines::image::pixel_box(b, w as f64, h as f64);
        if !black(x0, y0, x1, y1) {
            return Ok(Some(BARE_BOX));
        }
    }
    let sheet = sheet(source)?;
    let asked: Vec<Rect> = boxes.iter().map(|b| [b[0], b[1], b[0] + b[2], b[1] + b[3]]).collect();
    for l in sheet.letters.iter().filter(|l| asked.iter().any(|b| ink_touched(&l.ink, b, sheet.size))) {
        let inner = |v: f64, most: u32, more: f64| (v * most as f64 + more).clamp(0.0, most as f64) as u32;
        if !black(inner(l.ink[0], w, 2.0), inner(l.ink[1], h, 2.0), inner(l.ink[2], w, -1.0), inner(l.ink[3], h, -1.0)) {
            return Ok(Some(TIPS));
        }
    }
    Ok(None)
}

pub struct Gate<'a> {
    source: &'a [u8],
    flat: &'a [u8],
    clock: Clock,
    seen: BTreeMap<usize, Before>,
}

impl<'a> Gate<'a> {
    pub fn new(source: &'a [u8], flat: &'a [u8], clock: Clock) -> Self {
        Gate { source, flat, clock, seen: BTreeMap::new() }
    }

    pub fn look(&mut self, copy: &[u8], pages: &[Page]) -> Result<Vec<(usize, &'static str)>> {
        let pdf = open(copy)?;
        let (source, flat) = (open(self.source)?, open(self.flat)?);
        let mut out = Vec::new();
        for p in pages.iter().filter(|p| !p.boxes.is_empty() || matches!(p.way, Way::Picture { .. })) {
            self.clock.check()?;
            let page = page_of(&pdf, p.index)?;
            let wrong = match &p.way {
                Way::Picture { burnt, bars } => {
                    let own = if *burnt { Some(page_of(&source, p.index)?) } else { None };
                    picture_page(&page, &p.boxes, bars, own.as_ref())?
                }
                Way::Text { kept } => {
                    if let std::collections::btree_map::Entry::Vacant(e) = self.seen.entry(p.index) {
                        let (own, written) = (page_of(&source, p.index)?, page_of(&flat, p.index)?);
                        let b = before((&source, &own), (&flat, &written), &p.boxes)?;
                        e.insert(b);
                    }
                    text_page(&self.seen[&p.index], &pdf, &page, kept)?
                }
            };
            out.extend(wrong.map(|w| (p.index, w)));
        }
        Ok(out)
    }
}
