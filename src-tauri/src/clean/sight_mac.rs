use super::line::Line;
use crate::native;
use anyhow::{Context, Result};
use image::{DynamicImage, RgbImage};
use serde::Deserialize;

pub const NO_READER: &str = "Text in the picture is not read: a part of Rotae is missing. Install Rotae again.";
pub const NO_FACES: &str = "Faces are not looked for: a part of Rotae is missing. Install Rotae again.";

pub const IN_PICTURE: &str = "faces, QR codes and private details in the text of the picture";
pub const NOT_IN_PICTURE: &str = "what else is written or shown in the picture itself";
pub const HOW_WELL: &str = "Reading can miss text.";

const EDGE: f32 = 0.1;

#[derive(Deserialize)]
struct Seen {
    text: String,
    score: f32,
    quad: [[f32; 2]; 4],
    cells: Vec<[f32; 2]>,
    other: Option<String>,
}

pub fn can_read() -> bool {
    native::path().is_some()
}

pub fn can_find_faces() -> bool {
    native::path().is_some()
}

pub fn lines(img: &RgbImage) -> Result<Vec<Line>> {
    let (w, h) = (img.width() as f32, img.height() as f32);
    let seen: Vec<Seen> = serde_json::from_slice(&native::look("lines", &DynamicImage::ImageRgb8(img.clone()))?).context("the text found could not be read")?;
    Ok(seen
        .into_iter()
        .map(|s| {
            let quad = s.quad.map(|p| [p[0] * w, p[1] * h]);
            let side = |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
            let step = EDGE * side(quad[0], quad[3]) / side(quad[0], quad[1]).max(1.0);
            let cells = if s.cells.len() == s.text.chars().count() { s.cells } else { Vec::new() };
            Line { text: s.text, quad, score: s.score, xs: Vec::new(), step, alt: s.other.map(|t| (t, Vec::new(), 0.0)), cells }
        })
        .collect())
}

pub fn faces(img: &DynamicImage) -> Result<Vec<[f32; 4]>> {
    serde_json::from_slice(&native::look("faceboxes", img)?).context("the faces found could not be read")
}

#[cfg(test)]
pub fn need() {
    assert!(native::path().is_some(), "SD_NATIVE must name the sd-native program");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(name: &str) -> Vec<Line> {
        need();
        lines(&image::open(crate::testdir::fixtures().join(name)).unwrap().to_rgb8()).unwrap()
    }

    #[test]
    fn vietnamese_letters_with_tone_marks_are_read() {
        let all: String = read("ocr-vi.png").iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join(" ");
        assert!(all.contains("Nguyễn Văn") && all.contains("phường Tân Định"), "{all}");
        assert!(all.contains("Hóa đơn số 20418") && all.contains("ba mươi ngày"), "{all}");
    }

    #[test]
    fn every_character_has_its_place_on_the_line() {
        let all = read("ocr-private.png");
        assert!(all.len() >= 3, "{all:?}");
        for l in &all {
            assert_eq!(l.cells.len(), l.text.chars().count(), "{l:?}");
            assert!(l.cells.iter().all(|c| 0.0 <= c[0] && c[0] <= c[1] && c[1] <= 1.0), "{l:?}");
            assert!(l.cells.windows(2).all(|w| w[0][0] <= w[1][0]), "{l:?}");
        }
        assert!(all.iter().any(|l| l.text.contains(' ') && l.cells[0][1] < 0.9), "words have places of their own: {all:?}");
    }

    #[test]
    fn a_face_is_found_where_it_is() {
        need();
        let all = faces(&image::open(crate::testdir::fixtures().join("portrait.jpg")).unwrap()).unwrap();
        assert_eq!(all.len(), 1, "{all:?}");
        let [l, t, r, b] = all[0];
        assert!(0.0 <= l && l < r && r <= 1.0 && 0.0 <= t && t < b && b <= 1.0 && t < 0.5, "{all:?}");
    }
}
