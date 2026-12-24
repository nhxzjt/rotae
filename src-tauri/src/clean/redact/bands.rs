use super::content::{bounds_of, covers_enough, mul, Rect, ID};
use super::{gate, Way};
use anyhow::Result;
use pdfium_render::prelude::*;

const MARGIN: f64 = 0.1;
const SMALL: f64 = 3.0;
const SHARED: f64 = 0.2;
const RULE: f64 = 1.5;

struct Shown {
    letters: Vec<(Rect, Rect)>,
    things: Vec<Rect>,
    size: (f64, f64),
}

fn joined(a: &Rect, b: &Rect) -> Rect {
    [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]
}

fn shown(pdf: &[u8], index: usize) -> Result<Shown> {
    let doc = gate::open(pdf)?;
    let page = gate::page_of(&doc, index)?;
    let sheet = gate::sheet(&page)?;
    let size = sheet.size;
    let points = |r: &Rect| [r[0] * size.0, r[1] * size.1, r[2] * size.0, r[3] * size.1];
    let user = |r: PdfRect| [r.left().value as f64, r.bottom().value as f64, r.right().value as f64, r.top().value as f64];
    let placed = |m: &super::content::Mat, r: &Rect| points(&bounds_of(&mul(m, &sheet.to_shown), r[0], r[1], r[2], r[3]));
    let mut things = Vec::new();
    gate::each_thing(&page, &mut |o, m| {
        if o.as_text_object().is_none() {
            things.extend(o.bounds().ok().map(|q| placed(m, &user(q.to_rect()))));
        }
        true
    });
    things.extend(page.annotations().iter().filter_map(|a| a.bounds().ok()).map(|r| placed(&ID, &user(r))));
    let letters = sheet.letters.iter().map(|l| (points(&l.ink), points(&joined(&l.ink, &l.cell)))).collect();
    Ok(Shown { letters, things, size })
}

fn is_touched(b: &Rect, (ink, whole): &(Rect, Rect)) -> bool {
    gate::ink_touched(ink, b, (1.0, 1.0)) || covers_enough(whole, b)
}

fn grown(s: &Shown, b: &Rect, upright: bool) -> (f64, f64) {
    let (lo, hi) = if upright { (0, 2) } else { (1, 3) };
    let mut range = (b[lo], b[hi]);
    let mut em: f64 = 0.0;
    for (_, w) in s.letters.iter().filter(|l| is_touched(b, l)) {
        range = (range.0.min(w[lo]), range.1.max(w[hi]));
        em = em.max(w[hi] - w[lo]);
    }
    let line = range;
    for (_, w) in &s.letters {
        let middle = (w[lo] + w[hi]) / 2.0;
        if middle > line.0 && middle < line.1 {
            range = (range.0.min(w[lo]), range.1.max(w[hi]));
            em = em.max(w[hi] - w[lo]);
        }
    }
    let most = SMALL * if em > 0.0 { em } else { b[hi] - b[lo] };
    let text = range;
    for t in &s.things {
        let high = t[hi] - t[lo];
        let shared = t[hi].min(text.1) - t[lo].max(text.0);
        if high <= most && (shared > SHARED * high.min(text.1 - text.0) || high <= RULE && shared >= 0.0) {
            range = (range.0.min(t[lo]), range.1.max(t[hi]));
        }
    }
    (range.0 - MARGIN * em, range.1 + MARGIN * em)
}

fn share(r: &Rect, size: (f64, f64)) -> [f64; 4] {
    let (x0, y0, x1, y1) = (r[0].max(0.0) / size.0, r[1].max(0.0) / size.1, r[2].min(size.0) / size.0, r[3].min(size.1) / size.1);
    [x0, y0, (x1 - x0).max(0.0), (y1 - y0).max(0.0)]
}

pub fn over_lines(pdf: &[u8], index: usize, asked: &[[f64; 4]], bands: &[[f64; 4]], ways: &[Way]) -> Result<Vec<[f64; 4]>> {
    let s = shown(pdf, index)?;
    let points = |b: &[f64; 4]| [b[0] * s.size.0, b[1] * s.size.1, (b[0] + b[2]) * s.size.0, (b[1] + b[3]) * s.size.1];
    let mut out = asked.to_vec();
    for ((b, band), way) in asked.iter().zip(bands).zip(ways) {
        let upright = *way == Way::Upright;
        if *way == Way::Mixed {
            out.push(*band);
            continue;
        }
        let (lo, hi) = grown(&s, &points(b), upright);
        let r = points(band);
        out.push(share(&if upright { [lo, r[1], hi, r[3]] } else { [r[0], lo, r[2], hi] }, s.size));
    }
    Ok(out)
}

pub fn over_letters(pdf: &[u8], index: usize, asked: &[[f64; 4]]) -> Result<Vec<[f64; 4]>> {
    let s = shown(pdf, index)?;
    let mut out = asked.to_vec();
    for b in asked {
        let b = [b[0] * s.size.0, b[1] * s.size.1, (b[0] + b[2]) * s.size.0, (b[1] + b[3]) * s.size.1];
        for (_, w) in s.letters.iter().filter(|l| is_touched(&b, l)) {
            let more = MARGIN * (w[3] - w[1]).max(w[2] - w[0]);
            out.push(share(&[w[0] - more, w[1] - more, w[2] + more, w[3] + more], s.size));
        }
    }
    Ok(out)
}
