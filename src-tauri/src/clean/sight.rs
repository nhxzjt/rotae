use super::line::Line;
use super::ocr;
use crate::engines::{addons, ai};
use anyhow::Result;
use image::{DynamicImage, RgbImage};

pub const NO_READER: &str = "Text in the picture is not read: the AI add-on is not installed (Settings, Add-ons).";
pub const NO_FACES: &str = "Faces are not looked for: the AI add-on is not installed (Settings, Add-ons).";

pub const IN_PICTURE: &str = "faces and QR codes in the picture (with the AI add-on for faces)";
pub const NOT_IN_PICTURE: &str = "what is written or shown in the picture itself, except faces and QR codes";
pub const HOW_WELL: &str = "Reading can miss text, and it reads English and most Latin writing well and Vietnamese less well.";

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
