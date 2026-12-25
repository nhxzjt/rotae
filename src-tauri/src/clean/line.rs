/// One line of text found in a picture.
#[derive(Clone, Debug)]
pub struct Line {
    pub text: String,
    /// Corners in pixels of the picture: top left, top right, bottom right, bottom left.
    pub quad: [[f32; 2]; 4],
    /// Mean probability of the characters read, 0 to 1.
    pub score: f32,
    /// Where each character stands along the line, as a fraction of its length (0 to 1); empty when the line was read turned.
    pub xs: Vec<f32>,
    /// How much of the line one step of the reader covers (a fraction of its length).
    pub step: f32,
    /// The line as the other reader wrote it (text, positions, step): both readings are searched, so a letter one of them gets
    /// wrong in a number does not lose the number.
    pub alt: Option<(String, Vec<f32>, f32)>,
    pub cells: Vec<[f32; 2]>,
}

impl Line {
    /// The box round characters `from..to` of the line (as character numbers), with `margin` steps of the reader (a third
    /// of a letter each) on both sides, as fractions of the picture: [left, top, width, height]. A line that was read
    /// turned, or a range outside it, gives the whole line.
    pub fn span(&self, from: usize, to: usize, margin: f32, w: u32, h: u32) -> [f64; 4] {
        if let Some(cells) = self.cells.get(from..to).filter(|c| !c.is_empty()) {
            let begin = cells.iter().map(|c| c[0]).fold(f32::MAX, f32::min) - self.step * margin;
            let end = cells.iter().map(|c| c[1]).fold(f32::MIN, f32::max) + self.step * margin;
            return self.between(begin, end, w, h);
        }
        self.span_in(&self.xs, self.step, from, to, margin, w, h)
    }

    /// Like `span`, for the characters of the other reading (`alt`).
    pub fn span_alt(&self, from: usize, to: usize, margin: f32, w: u32, h: u32) -> [f64; 4] {
        match &self.alt {
            Some((_, xs, step)) => self.span_in(xs, *step, from, to, margin, w, h),
            None => self.rect(w, h),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn span_in(&self, xs: &[f32], step: f32, from: usize, to: usize, margin: f32, w: u32, h: u32) -> [f64; 4] {
        if xs.is_empty() || from >= to || to > xs.len() {
            return self.rect(w, h);
        }
        self.between(xs[from] - step * (margin + 1.0), xs[to - 1] + step * (margin + 2.0), w, h)
    }

    fn between(&self, begin: f32, end: f32, w: u32, h: u32) -> [f64; 4] {
        let (a, b) = (begin.clamp(0.0, 1.0), end.clamp(0.0, 1.0));
        let at = |t: f32| {
            let top = [self.quad[0][0] + (self.quad[1][0] - self.quad[0][0]) * t, self.quad[0][1] + (self.quad[1][1] - self.quad[0][1]) * t];
            let bot = [self.quad[3][0] + (self.quad[2][0] - self.quad[3][0]) * t, self.quad[3][1] + (self.quad[2][1] - self.quad[3][1]) * t];
            [top, bot]
        };
        let pts: Vec<[f32; 2]> = at(a).into_iter().chain(at(b)).collect();
        let (x0, x1) = (pts.iter().map(|p| p[0]).fold(f32::MAX, f32::min), pts.iter().map(|p| p[0]).fold(f32::MIN, f32::max));
        let (y0, y1) = (pts.iter().map(|p| p[1]).fold(f32::MAX, f32::min), pts.iter().map(|p| p[1]).fold(f32::MIN, f32::max));
        [x0 as f64 / w as f64, y0 as f64 / h as f64, (x1 - x0) as f64 / w as f64, (y1 - y0) as f64 / h as f64]
    }

    /// The box around the line as fractions of the picture: [left, top, width, height].
    pub fn rect(&self, w: u32, h: u32) -> [f64; 4] {
        let xs = self.quad.iter().map(|p| p[0]);
        let ys = self.quad.iter().map(|p| p[1]);
        let (x0, x1) = (xs.clone().fold(f32::MAX, f32::min), xs.fold(f32::MIN, f32::max));
        let (y0, y1) = (ys.clone().fold(f32::MAX, f32::min), ys.fold(f32::MIN, f32::max));
        [x0 as f64 / w as f64, y0 as f64 / h as f64, (x1 - x0) as f64 / w as f64, (y1 - y0) as f64 / h as f64]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(cells: Vec<[f32; 2]>) -> Line {
        Line { text: "ab cd".into(), quad: [[100.0, 50.0], [300.0, 50.0], [300.0, 70.0], [100.0, 70.0]], score: 1.0, xs: Vec::new(), step: 0.01, alt: None, cells }
    }

    #[test]
    fn the_box_runs_from_the_first_character_to_the_end_of_the_last() {
        let l = line(vec![[0.0, 0.2], [0.2, 0.4], [0.4, 0.5], [0.5, 0.75], [0.75, 1.0]]);
        let r = l.span(3, 4, 2.0, 1000, 100);
        assert!((r[0] - 0.196).abs() < 1e-6 && (r[2] - 0.058).abs() < 1e-6 && (r[1] - 0.5).abs() < 1e-6 && (r[3] - 0.2).abs() < 1e-6, "{r:?}");
        assert_eq!(l.span(0, 5, 2.0, 1000, 100), l.rect(1000, 100));
    }

    #[test]
    fn a_range_that_is_not_known_covers_the_whole_line() {
        let l = line(vec![[0.0, 0.2]]);
        assert_eq!(l.span(0, 3, 2.0, 1000, 100), l.rect(1000, 100));
        assert_eq!(line(Vec::new()).span(1, 2, 2.0, 1000, 100), l.rect(1000, 100));
        assert_eq!(l.span(1, 1, 2.0, 1000, 100), l.rect(1000, 100));
    }
}
