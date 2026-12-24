use super::content::{bounds_of, covers_enough, mul, Rect, ID};
use super::{gate, Way};
use anyhow::Result;
use pdfium_render::prelude::*;

const MARGIN: f64 = 0.1;
const SMALL: f64 = 3.0;
const SHARED: f64 = 0.2;
const RULE: f64 = 1.5;
const LETTER_GAP: f64 = 0.5;
const TURNED_LETTERS: usize = 200;
const ON_LINE: f64 = 0.5;

struct Seen {
    ink: Rect,
    whole: Rect,
    turn: i32,
}

struct Shown {
    letters: Vec<Seen>,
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
    let letters = sheet.letters.iter().map(|l| Seen { ink: points(&l.ink), whole: points(&joined(&l.ink, &l.cell)), turn: l.turn }).collect();
    Ok(Shown { letters, things, size })
}

fn shown_in_all(pdfs: &[&[u8]], index: usize) -> Result<Shown> {
    let mut all: Option<Shown> = None;
    for pdf in pdfs {
        let s = shown(pdf, index)?;
        match &mut all {
            None => all = Some(s),
            Some(a) => {
                a.letters.extend(s.letters);
                a.things.extend(s.things);
            }
        }
    }
    all.ok_or_else(|| anyhow::anyhow!(super::UNREAD))
}

pub fn is_over(b: &Rect, ink: &Rect, cell: &Rect, size: (f64, f64)) -> bool {
    gate::ink_touched(ink, b, size) || covers_enough(&joined(ink, cell), b)
}

fn is_touched(b: &Rect, l: &Seen) -> bool {
    is_over(b, &l.ink, &l.whole, (1.0, 1.0))
}

fn turned_beside(s: &Shown, line: &Rect, turns: &[i32], most: f64) -> Option<Rect> {
    let meet = |a: &Rect, b: &Rect, x: f64, y: f64| a[0] <= b[2] + x && a[2] >= b[0] - x && a[1] <= b[3] + y && a[3] >= b[1] - y;
    let others: Vec<&Rect> = s.letters.iter().filter(|l| !turns.contains(&l.turn)).map(|l| &l.whole).collect();
    let mut found: Vec<&Rect> = others.iter().copied().filter(|r| meet(r, line, most, 0.0)).collect();
    let mut at = 0;
    while at < found.len() && found.len() <= TURNED_LETTERS {
        let from = found[at];
        let slack = LETTER_GAP * (from[2] - from[0]).min(from[3] - from[1]);
        let more: Vec<&Rect> = others.iter().copied().filter(|r| meet(r, from, slack, slack) && !found.iter().any(|f| std::ptr::eq(*f, *r))).collect();
        found.extend(more);
        at += 1;
    }
    found.into_iter().copied().reduce(|a, b| joined(&a, &b))
}

fn grown(s: &Shown, b: &Rect, upright: bool) -> (f64, f64) {
    let (lo, hi) = if upright { (0, 2) } else { (1, 3) };
    let mut range = (b[lo], b[hi]);
    let mut em: f64 = 0.0;
    let mut turns = Vec::new();
    let mut covered = *b;
    for l in s.letters.iter().filter(|l| is_touched(b, l)) {
        let w = &l.whole;
        range = (range.0.min(w[lo]), range.1.max(w[hi]));
        em = em.max(w[hi] - w[lo]);
        covered = joined(&covered, w);
        turns.push(l.turn);
    }
    let line = range;
    for w in s.letters.iter().map(|l| &l.whole) {
        let middle = (w[lo] + w[hi]) / 2.0;
        if middle > line.0 && middle < line.1 {
            range = (range.0.min(w[lo]), range.1.max(w[hi]));
            em = em.max(w[hi] - w[lo]);
        }
    }
    let most = SMALL * if em > 0.0 { em } else { b[hi] - b[lo] };
    turns.sort_unstable();
    turns.dedup();
    if let Some(t) = Some(turns).filter(|t| !t.is_empty()).and_then(|t| turned_beside(s, &covered, &t, most)).filter(|t| t[hi] - t[lo] <= most) {
        range = (range.0.min(t[lo]), range.1.max(t[hi]));
    }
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

pub fn over_lines(pdfs: &[&[u8]], index: usize, asked: &[[f64; 4]], bands: &[[f64; 4]], ways: &[Way]) -> Result<Vec<[f64; 4]>> {
    let s = shown_in_all(pdfs, index)?;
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

fn lines_of<'a>(letters: impl Iterator<Item = &'a Seen>) -> Vec<Rect> {
    let mut lines: Vec<(Option<usize>, Rect)> = Vec::new();
    for l in letters {
        let w = &l.whole;
        let more = MARGIN * (w[3] - w[1]).max(w[2] - w[0]);
        let mut r = [w[0] - more, w[1] - more, w[2] + more, w[3] + more];
        let across = match l.turn.rem_euclid(180) {
            0 => Some(1),
            90 => Some(0),
            _ => None,
        };
        if let Some(k) = across {
            let is_beside = |o: &Rect| r[k + 2].min(o[k + 2]) - r[k].max(o[k]) > ON_LINE * (r[k + 2] - r[k]).min(o[k + 2] - o[k]);
            let (same, rest): (Vec<_>, Vec<_>) = lines.into_iter().partition(|(way, o)| *way == across && is_beside(o));
            r = same.iter().fold(r, |a, (_, o)| joined(&a, o));
            lines = rest;
        }
        lines.push((across, r));
    }
    lines.into_iter().map(|(_, r)| r).collect()
}

pub fn over_letters(pdfs: &[&[u8]], index: usize, asked: &[[f64; 4]]) -> Result<Vec<[f64; 4]>> {
    let s = shown_in_all(pdfs, index)?;
    let mut out = asked.to_vec();
    for b in asked {
        let b = [b[0] * s.size.0, b[1] * s.size.1, (b[0] + b[2]) * s.size.0, (b[1] + b[3]) * s.size.1];
        out.extend(lines_of(s.letters.iter().filter(|l| is_touched(&b, l))).iter().map(|r| share(r, s.size)));
    }
    Ok(out)
}

pub type SizeInPoints = (f64, f64);

pub fn things_under(pdf: &[u8], index: usize, bars: &[[f64; 4]]) -> Result<(Vec<[f64; 4]>, SizeInPoints)> {
    let s = shown(pdf, index)?;
    let (w, h) = s.size;
    let share = |r: &Rect| [r[0] / w, r[1] / h, r[2] / w, r[3] / h];
    let meets = |r: &[f64; 4]| bars.iter().any(|b| r[0] < b[0] + b[2] && r[2] > b[0] && r[1] < b[1] + b[3] && r[3] > b[1]);
    Ok((s.letters.iter().map(|l| &l.ink).chain(&s.things).map(share).filter(meets).collect(), s.size))
}
