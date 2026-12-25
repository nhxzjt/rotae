use super::line::Line;
use super::ocr;
use crate::engines::{addons, ai};
use anyhow::Result;
use image::{DynamicImage, RgbImage};

pub const NO_READER: &str = "Text in the picture is not read: the AI add-on is not installed (Settings, Add-ons).";
pub const NO_FACES: &str = "Faces are not looked for: the AI add-on is not installed (Settings, Add-ons).";

pub fn can_read() -> bool {
    addons::tool_path("ai").is_some() && [ocr::DET, ocr::REC].iter().all(|m| addons::tool_file("ai", m).is_some())
}

pub fn can_find_faces() -> bool {
    addons::tool_path("ai").is_some() && addons::tool_file("ai", ai::YUNET).is_some()
}

pub fn lines(img: &RgbImage) -> Result<Vec<Line>> {
    ocr::read(img)
}

pub fn faces(img: &DynamicImage) -> Result<Vec<[f32; 4]>> {
    ai::faces(img)
}

#[cfg(test)]
pub fn need() {
    crate::testdir::need_add_on("ai", Some(ocr::REC));
    crate::testdir::need_add_on("ai", Some(ocr::DET));
    crate::testdir::need_add_on("ai", Some(ai::YUNET));
}
