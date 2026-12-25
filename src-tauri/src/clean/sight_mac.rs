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
