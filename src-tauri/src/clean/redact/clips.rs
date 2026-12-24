use super::content::{holds, Rect};

const ANYWHERE: Rect = [f64::MIN, f64::MIN, f64::MAX, f64::MAX];

struct Node {
    id: usize,
    up: usize,
    own: Option<Rect>,
    open: Rect,
    kept: Option<Rect>,
}

pub struct Clips(Vec<Node>);

fn both(a: &Rect, b: &Rect) -> Rect {
    [a[0].max(b[0]), a[1].max(b[1]), a[2].min(b[2]), a[3].min(b[3])]
}

impl Default for Clips {
    fn default() -> Self {
        Clips(vec![Node { id: usize::MAX, up: 0, own: None, open: ANYWHERE, kept: Some(ANYWHERE) }])
    }
}

impl Clips {
    pub fn add(&mut self, up: usize, id: usize, own: Option<Rect>, dropped: bool) -> usize {
        let last = &self.0[up];
        let open = own.map_or(last.open, |r| both(&last.open, &r));
        let kept = if dropped { last.kept } else { last.kept.zip(own).map(|(a, b)| both(&a, &b)) };
        self.0.push(Node { id, up, own, open, kept });
        self.0.len() - 1
    }

    pub fn open(&self, at: usize) -> &Rect {
        &self.0[at].open
    }

    pub fn holds_what_stays(&self, at: usize, b: &Rect) -> bool {
        self.0[at].kept.is_some_and(|r| holds(&r, b, 0.0))
    }

    pub fn walk(&self, passed: impl Fn(usize, Option<&Rect>) -> bool) -> Walk<'_> {
        let to = self.0.iter().enumerate().map(|(k, n)| if k > 0 && passed(n.id, n.own.as_ref()) { n.up } else { k }).collect();
        Walk { clips: self, to, steps: 0 }
    }
}

pub struct Walk<'a> {
    clips: &'a Clips,
    to: Vec<usize>,
    pub steps: usize,
}

impl Walk<'_> {
    fn next(&mut self, mut at: usize) -> usize {
        while self.to[at] != at {
            self.to[at] = self.to[self.to[at]];
            at = self.to[at];
            self.steps += 1;
        }
        at
    }

    pub fn each(&mut self, from: usize, mut done: impl FnMut(usize, &Rect) -> bool, enough: impl Fn(&Rect) -> bool) {
        let mut at = self.next(from);
        while at != 0 && !enough(&self.clips.0[at].open) {
            let node = &self.clips.0[at];
            if node.own.is_none_or(|r| done(node.id, &r)) {
                self.to[at] = node.up;
            }
            self.steps += 1;
            at = self.next(node.up);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shared_list_of_clips_answers_like_a_list_for_every_letter() {
        let mut seed = 7u64;
        let mut next = |n: u64| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (seed >> 33) % n
        };
        for _ in 0..200 {
            let mut clips = Clips::default();
            let mut lists: Vec<Vec<(usize, Option<Rect>)>> = vec![Vec::new()];
            for id in 0..40 {
                let up = next(lists.len() as u64) as usize;
                let own = (next(5) > 0).then(|| [next(30) as f64, next(30) as f64, 40.0 + next(30) as f64, 40.0 + next(30) as f64]);
                let mut list = lists[up].clone();
                list.push((id, own));
                assert_eq!(clips.add(up, id, own, false), lists.len());
                lists.push(list);
            }
            let (mut slow, mut fast) = (vec![false; 40], vec![false; 40]);
            let mut walk = clips.walk(|_, own| own.is_none());
            for _ in 0..30 {
                let at = next(lists.len() as u64) as usize;
                let b = [next(40) as f64, next(40) as f64, 41.0 + next(29) as f64, 41.0 + next(29) as f64];
                lists[at].iter().filter(|(_, r)| r.is_some_and(|r| !holds(&r, &b, 0.0))).for_each(|(id, _)| slow[*id] = true);
                let cut = |id: usize, r: &Rect| {
                    fast[id] |= !holds(r, &b, 0.0);
                    !holds(r, &b, 0.0)
                };
                walk.each(at, cut, |open| holds(open, &b, 0.0));
                assert_eq!(clips.holds_what_stays(at, &b), lists[at].iter().all(|(_, r)| r.is_some_and(|r| holds(&r, &b, 0.0))));
            }
            assert_eq!(slow, fast);
        }
    }
}
