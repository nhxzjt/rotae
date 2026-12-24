use super::content::{Gl, Rect, Unsure};
use super::font::Sign;
use super::layout::{along_range, frame_to_page, unsure, Plan, KERN, P};
use crate::clean::limits::LETTERS_COMPARED;
use std::collections::HashMap;

const BESIDE_A_RUN: f64 = 3.0;
const BESIDE_A_WORD: f64 = 0.5;
const SHARED_HEIGHT: f64 = 0.35;
const CELLS: f64 = 200.0;
const FILLERS: usize = 2;
const EQUAL_SIGNS: usize = 4;
const SPACES: usize = 2;

struct Zone {
    line: usize,
    ang: i64,
    way: (f64, f64),
    along: (f64, f64),
    over: (f64, f64),
}

fn end(objs: &[Vec<Gl>], p: &P) -> f64 {
    let g = &objs[p.o][p.k];
    p.along + g.w / 1000.0 * g.st.fs * g.st.th * p.n
}

fn body(objs: &[Vec<Gl>], p: &P) -> (f64, f64) {
    let foot = p.perp + objs[p.o][p.k].st.rise * p.v;
    (foot - 0.2 * p.fsp, foot + 0.75 * p.fsp)
}

fn corners(dx: f64, dy: f64, along: (f64, f64), over: (f64, f64)) -> Rect {
    let c = [(along.0, over.0), (along.1, over.0), (along.1, over.1), (along.0, over.1)].map(|(x, q)| frame_to_page(dx, dy, x, q));
    c.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |r, p| [r[0].min(p.0), r[1].min(p.1), r[2].max(p.0), r[3].max(p.1)])
}

fn zone(objs: &[Vec<Gl>], line: usize, letters: &[&P], beside: f64) -> Zone {
    let em = letters.iter().map(|p| p.fsp).fold(0.0, f64::max) * beside;
    let start = letters.iter().map(|p| p.along).fold(f64::MAX, f64::min) - em;
    let stop = letters.iter().map(|p| end(objs, p)).fold(f64::MIN, f64::max) + em;
    let over = letters.iter().map(|p| body(objs, p)).fold((f64::MAX, f64::MIN), |a, b| (a.0.min(b.0), a.1.max(b.1)));
    Zone { line, ang: letters[0].ang, way: (letters[0].dx, letters[0].dy), along: (start, stop), over }
}

fn zones_of(objs: &[Vec<Gl>], no: usize, line: &[P], out: &mut Vec<Zone>) {
    let seen: Vec<&P> = line.iter().filter(|p| !objs[p.o][p.k].blank).collect();
    let covered = |p: &P| objs[p.o][p.k].hit;
    let mut from = 0;
    for i in 1..=seen.len() {
        let apart = i == seen.len() || covered(seen[i]) != covered(seen[i - 1]) || seen[i].along - end(objs, seen[i - 1]) > KERN * seen[i].fsp;
        if apart {
            out.push(zone(objs, no, &seen[from..i], if covered(seen[from]) { BESIDE_A_RUN } else { BESIDE_A_WORD }));
            from = i;
        }
    }
}

struct Grid {
    page: Rect,
    size: f64,
    cells: HashMap<(i64, i64), Vec<usize>>,
}

impl Grid {
    fn cells_of(&self, r: &Rect) -> impl Iterator<Item = (i64, i64)> {
        let at = |v: f64, from: f64| ((v - from) / self.size).floor().clamp(-1.0, CELLS + 1.0) as i64;
        let (x0, x1, y0, y1) = (at(r[0], self.page[0]), at(r[2], self.page[0]), at(r[1], self.page[1]), at(r[3], self.page[1]));
        (x0..=x1).flat_map(move |x| (y0..=y1).map(move |y| (x, y)))
    }
}

fn root(up: &mut [usize], mut at: usize) -> usize {
    while up[at] != at {
        up[at] = up[up[at]];
        at = up[at];
    }
    at
}

pub fn joined(objs: &[Vec<Gl>], lines: Vec<Vec<P>>, page: &Rect) -> Result<Vec<Vec<P>>, Unsure> {
    let mut zones: Vec<Zone> = Vec::new();
    for (no, line) in lines.iter().enumerate().filter(|(_, l)| l.iter().any(|p| objs[p.o][p.k].hit)) {
        zones_of(objs, no, line, &mut zones);
    }
    if zones.is_empty() || super::planted("lines_alone") {
        return Ok(lines);
    }
    let size = ((page[2] - page[0]).max(page[3] - page[1]) / CELLS).max(20.0);
    let mut grid = Grid { page: *page, size, cells: HashMap::new() };
    for (k, z) in zones.iter().enumerate() {
        for c in grid.cells_of(&corners(z.way.0, z.way.1, z.along, z.over)) {
            grid.cells.entry(c).or_default().push(k);
        }
    }
    let mut up: Vec<usize> = (0..lines.len()).collect();
    let mut compared = 0;
    for (no, line) in lines.iter().enumerate() {
        for p in line.iter().filter(|p| !objs[p.o][p.k].blank) {
            let own = body(objs, p);
            let at = corners(p.dx, p.dy, (p.along, end(objs, p)), own);
            for z in grid.cells_of(&at).filter_map(|c| grid.cells.get(&c)).flatten().map(|k| &zones[*k]).filter(|z| z.line != no) {
                compared += 1;
                let (a, b) = (along_range(&at, z.way.0, z.way.1), along_range(&at, -z.way.1, z.way.0));
                let b = if p.ang == z.ang { own } else { b };
                let shared = b.1.min(z.over.1) - b.0.max(z.over.0);
                if a.1 < z.along.0 || a.0 > z.along.1 || shared <= SHARED_HEIGHT * (b.1 - b.0).min(z.over.1 - z.over.0) {
                    continue;
                }
                if (p.ang - z.ang).abs() > 1 {
                    return unsure("letters that run in another way beside a covered text");
                }
                let (i, j) = (root(&mut up, no), root(&mut up, z.line));
                up[i.max(j)] = i.min(j);
            }
        }
        if compared > LETTERS_COMPARED {
            return unsure("more letters beside covered texts than can be compared");
        }
    }
    let mut out: Vec<Vec<P>> = lines.iter().map(|_| Vec::new()).collect();
    let mut mixed = vec![false; lines.len()];
    for (no, line) in lines.into_iter().enumerate() {
        let to = root(&mut up, no);
        mixed[to] |= to != no;
        out[to].extend(line);
    }
    for (line, _) in out.iter_mut().zip(&mixed).filter(|(_, m)| **m) {
        super::layout::in_order(line);
    }
    out.retain(|l| !l.is_empty());
    Ok(out)
}

fn cover(objs: &mut [Vec<Gl>], plan: &mut Plan, to: &P, from: &P) {
    let boxes = objs[from.o][from.k].boxes.clone();
    let g = &mut objs[to.o][to.k];
    g.hit = true;
    g.boxes = boxes;
    plan.drop[to.o][to.k] = true;
}

pub fn take_marks(objs: &mut [Vec<Gl>], line: &[P], plan: &mut Plan) {
    let mut base: Option<usize> = None;
    let mut group = 0..0;
    for i in 0..=line.len() {
        let mark = line.get(i).is_some_and(|p| objs[p.o][p.k].sign == Sign::Mark);
        if mark {
            continue;
        }
        if let Some(b) = base {
            group = b..i;
        }
        if let Some(from) = group.clone().find(|k| objs[line[*k].o][line[*k].k].hit) {
            for k in group.clone().filter(|k| *k != from) {
                if !objs[line[k].o][line[k].k].hit {
                    cover(objs, plan, &line[k], &line[from]);
                }
            }
        }
        base = Some(i).filter(|i| line.get(*i).is_some_and(|p| !objs[p.o][p.k].blank));
        group = 0..0;
    }
}

pub fn take_fillers(objs: &mut [Vec<Gl>], line: &mut Vec<P>, plan: &mut Plan) {
    let n = line.len() as isize;
    let mut gone: Vec<bool> = vec![false; line.len()];
    let edges: Vec<(isize, isize)> = {
        let of = |i: isize| Some(i).filter(|i| *i >= 0 && *i < n).map(|i| &objs[line[i as usize].o][line[i as usize].k]);
        let hit = |i: isize| of(i).is_some_and(|g| g.hit && !g.blank);
        let next = |mut i: isize, way: isize| {
            while of(i).is_some_and(|g| g.blank && g.hit) {
                i += way;
            }
            i
        };
        (0..n).filter(|i| hit(*i)).flat_map(|i| [(i, -1), (i, 1)]).filter(|(i, way)| !hit(next(i + way, *way))).collect()
    };
    for (edge, way) in edges {
        let of = |i: isize| Some(i).filter(|i| *i >= 0 && *i < n).map(|i| &objs[line[i as usize].o][line[i as usize].k]);
        let (mut i, mut last, mut count) = (edge + way, edge, 0);
        let mut first: Option<&Gl> = None;
        while let Some(g) = of(i) {
            if !g.blank {
                let same = first.is_none_or(|f| f.bytes == g.bytes && f.st.font == g.st.font);
                if g.hit || g.sign == Sign::Letter || !same {
                    break;
                }
                first = Some(g);
                (last, count) = (i, count + 1);
            }
            i += way;
        }
        let least = if first.is_some_and(|f| f.sign == Sign::Filler) { FILLERS } else { EQUAL_SIGNS };
        if count < least {
            last = edge;
        }
        let mut free = Vec::new();
        let mut i = last + way;
        while of(i).is_some_and(|g| g.blank) {
            free.push(i as usize);
            i += way;
        }
        let mut i = edge;
        while i != last {
            i += way;
            cover(objs, plan, &line[i as usize], &line[edge as usize]);
        }
        if free.len() >= SPACES {
            free.iter().for_each(|i| gone[*i] = true);
        }
    }
    if super::planted("fillers_stay") || !gone.contains(&true) {
        return;
    }
    for (p, _) in line.iter().zip(&gone).filter(|(_, g)| **g) {
        let g = &mut objs[p.o][p.k];
        g.hit = false;
        g.boxes.clear();
        plan.drop[p.o][p.k] = true;
        plan.touched[p.o] = true;
    }
    let mut stays = gone.iter().map(|g| !g);
    line.retain(|_| stays.next().unwrap_or(true));
}
