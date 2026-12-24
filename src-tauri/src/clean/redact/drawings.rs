use super::content::num;
use lopdf::content::Operation;
use std::hash::{Hash, Hasher};

const LONG_SHAPE: usize = 64;
const LETTER_SHAPE: usize = 6;
const RUN: usize = 5;
const LETTERS_IN_RUN: usize = 3;
const FREE_LINES: usize = 9;
const BARS: usize = 4;
const LENGTHS: usize = 3;
const SLIM: f64 = 40.0;
const LEVEL: f64 = 0.01;
const GRID: f64 = 0.01;
const OFF: f64 = 0.0037;

type Block = [f64; 4];

struct Piece {
    key: u64,
    points: usize,
    free: usize,
    hit: bool,
}

#[derive(Default)]
pub struct Shapes {
    points: Vec<(f64, f64)>,
    begin: usize,
    free: usize,
    free_before: usize,
    blocks: Vec<Block>,
    last: Vec<Piece>,
    bars: Vec<(Block, bool)>,
}

#[derive(Clone, Copy)]
pub struct Paint {
    pub fills: bool,
    pub strokes: bool,
}

impl Paint {
    pub fn of(operator: &str) -> Paint {
        Paint { fills: !matches!(operator, "S" | "s" | "n"), strokes: !matches!(operator, "f" | "F" | "f*" | "n") }
    }
}

fn step(v: f64) -> i64 {
    ((v + OFF) / GRID).floor() as i64
}

fn key_of(v: &impl Hash) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    v.hash(&mut h);
    h.finish()
}

fn is_same(a: f64, b: f64) -> bool {
    (a - b).abs() <= GRID
}

fn is_slanted(x: f64, y: f64) -> bool {
    let (x, y) = (x.abs(), y.abs());
    x.min(y) > GRID.max(LEVEL * x.max(y))
}

fn chart_key(bars: &[(Block, bool)]) -> Option<u64> {
    let runs = |along: usize| {
        let across = 1 - along;
        let thick = |b: &Block| b[across + 2] - b[across];
        let long = |b: &Block| b[along + 2] - b[along];
        let first = &bars.first()?.0;
        let all = |f: &dyn Fn(&Block) -> bool| bars.iter().all(|(b, _)| f(b));
        let on_line = all(&|b| is_same(b[along], first[along])) || all(&|b| is_same(b[along + 2], first[along + 2]));
        let mut lengths: Vec<i64> = bars.iter().map(|(b, _)| step(long(b))).collect();
        let mut places: Vec<i64> = bars.iter().map(|(b, _)| step(b[across] - first[across])).collect();
        let kept: Vec<(i64, i64)> = places.iter().copied().zip(lengths.iter().copied()).collect();
        [&mut lengths, &mut places].into_iter().for_each(|v| {
            v.sort_unstable();
            v.dedup();
        });
        let is_chart = on_line
            && bars.len() == BARS
            && lengths.len() >= LENGTHS
            && places.len() == BARS
            && all(&|b| is_same(thick(b), thick(first)) && long(b) > GRID && long(b) <= SLIM * thick(b));
        is_chart.then(|| key_of(&(along, step(thick(first)), kept)))
    };
    runs(1).or_else(|| runs(0))
}

impl Shapes {
    pub fn add(&mut self, op: &Operation) {
        let v: Vec<f64> = op.operands.iter().filter_map(num).collect();
        match (op.operator.as_str(), v.as_slice()) {
            ("re", &[x, y, w, h]) => {
                self.close();
                self.points.extend([(x, y), (x + w, y), (x + w, y + h), (x, y + h)]);
                self.close();
            }
            ("m", &[x, y]) => {
                self.close();
                self.points.push((x, y));
            }
            ("l", &[x, y]) => {
                self.free += self.points.last().is_some_and(|p| is_slanted(x - p.0, y - p.1)) as usize;
                self.points.push((x, y));
            }
            ("c" | "v" | "y", v) => {
                self.free += (v.len() / 6).max(1);
                self.points.extend(v.as_chunks::<2>().0.iter().map(|p| (p[0], p[1])));
            }
            _ => {}
        }
    }

    fn close(&mut self) {
        let mut one = &self.points[self.begin..];
        if one.len() == 5 && one.first() == one.last() {
            one = &one[..4];
        }
        if let ([a, b, c, d], true) = (one, self.free == self.free_before) {
            let turns = |p: &(f64, f64), q: &(f64, f64)| is_same(p.0, q.0) != is_same(p.1, q.1);
            if turns(a, b) && turns(b, c) && turns(c, d) && turns(d, a) {
                self.blocks.push([a.0.min(c.0), a.1.min(c.1), a.0.max(c.0), a.1.max(c.1)]);
            }
        }
        (self.begin, self.free_before) = (self.points.len(), self.free);
    }

    pub fn end(&mut self, how: Paint, hit: bool) -> Vec<u64> {
        self.close();
        let points = std::mem::take(&mut self.points);
        let blocks = std::mem::take(&mut self.blocks);
        let free = std::mem::take(&mut self.free);
        (self.begin, self.free_before) = (0, 0);
        let Some(first) = points.first() else { return Vec::new() };
        let key = key_of(&points.iter().map(|p| (step(p.0 - first.0), step(p.1 - first.1))).collect::<Vec<_>>());
        let mut out = Vec::new();
        if hit && (points.len() >= LONG_SHAPE || how.strokes && !how.fills && free >= FREE_LINES) {
            out.push(key);
        }
        if !how.fills && !how.strokes {
            return out;
        }
        self.last.push(Piece { key, points: points.len(), free, hit });
        self.last.drain(..self.last.len().saturating_sub(RUN));
        out.extend(self.run());
        if how.fills {
            for b in blocks {
                self.bars.push((b, hit));
                self.bars.drain(..self.bars.len().saturating_sub(BARS));
                out.extend(chart_key(&self.bars).filter(|_| self.bars.iter().any(|b| b.1)));
            }
        }
        out
    }

    fn run(&self) -> Option<u64> {
        let l = &self.last;
        let letters = l.iter().filter(|p| p.points >= LETTER_SHAPE).count();
        let is_free = l.iter().map(|p| p.free).sum::<usize>() >= FREE_LINES;
        let tells = letters == RUN || letters >= LETTERS_IN_RUN && is_free;
        let is_run = l.len() == RUN && tells && l.iter().any(|p| p.hit) && l.iter().any(|p| p.key != l[0].key);
        is_run.then(|| key_of(&l.iter().map(|p| p.key).collect::<Vec<_>>()))
    }
}
