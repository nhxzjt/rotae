use super::content::num;
use super::{gate, Rect, PAGE_DPI, UNREAD};
use crate::engines::image::pixel_box;
use anyhow::{anyhow, Result};
use lopdf::{Dictionary, Document, Object, ObjectId, Stream};
use pdfium_render::prelude::*;
use std::io::Write;

const LONGEST: i32 = 9000;
const NO_COLOUR: u8 = 2;

pub struct Shot {
    pub picture: Stream,
    size: (f64, f64),
    turn: i64,
}

fn put(d: &mut Dictionary, k: &str, v: impl Into<Object>) {
    d.set(k, v);
}

fn nearest(left: u8, up: u8, corner: u8) -> u8 {
    let (a, b, c) = (left as i32, up as i32, corner as i32);
    let p = a + b - c;
    let (pa, pb, pc) = ((p - a).abs(), (p - b).abs(), (p - c).abs());
    if pa <= pb && pa <= pc {
        left
    } else if pb <= pc {
        up
    } else {
        corner
    }
}

fn foretold(dots: &[u8], row: usize, step: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(dots.len() + dots.len() / row);
    let blank = vec![0u8; row];
    let mut tries: [Vec<u8>; 4] = std::array::from_fn(|_| vec![0u8; row]);
    let mut up = &blank[..];
    for line in dots.chunks_exact(row) {
        for i in 0..row {
            let left = if i >= step { line[i - step] } else { 0 };
            let corner = if i >= step { up[i - step] } else { 0 };
            tries[0][i] = line[i];
            tries[1][i] = line[i].wrapping_sub(left);
            tries[2][i] = line[i].wrapping_sub(up[i]);
            tries[3][i] = line[i].wrapping_sub(nearest(left, up[i], corner));
        }
        let cost = |v: &[u8]| v.iter().map(|b| (*b as i8).unsigned_abs() as u64).sum::<u64>();
        let best = (0..4).min_by_key(|k| cost(&tries[*k])).unwrap_or(0);
        out.push([0, 1, 2, 4][best]);
        out.extend(&tries[best]);
        up = line;
    }
    out
}

fn packed(d: &[u8]) -> Result<Vec<u8>> {
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::new(6));
    z.write_all(d)?;
    Ok(z.finish()?)
}

fn one_bit(grey: &[u8], w: usize) -> Vec<u8> {
    grey.chunks_exact(w).flat_map(|row| row.chunks(8).map(|c| c.iter().enumerate().fold(0u8, |a, (k, v)| a | ((*v >> 7) << (7 - k))))).collect()
}

fn stored(rgb: &image::RgbImage) -> Result<Stream> {
    let (w, h) = (rgb.width() as usize, rgb.height() as usize);
    let dots = rgb.as_raw();
    let plain = dots.as_chunks::<3>().0.iter().all(|p| p[0].abs_diff(p[1]) <= NO_COLOUR && p[1].abs_diff(p[2]) <= NO_COLOUR && p[0].abs_diff(p[2]) <= NO_COLOUR);
    let grey: Vec<u8> = if plain { dots.as_chunks::<3>().0.iter().map(|p| p[1]).collect() } else { Vec::new() };
    let (space, bits, channels, data) = if plain && grey.iter().all(|v| matches!(v, 0 | 255)) {
        ("DeviceGray", 1, 1, one_bit(&grey, w))
    } else if plain {
        ("DeviceGray", 8, 1, grey)
    } else {
        ("DeviceRGB", 8, 3, dots.clone())
    };
    let row = (w * channels * bits).div_ceil(8);
    let (raw, told) = (packed(&data)?, packed(&foretold(&data, row, channels))?);
    let mut d = Dictionary::new();
    put(&mut d, "Type", "XObject");
    put(&mut d, "Subtype", "Image");
    put(&mut d, "Width", w as i64);
    put(&mut d, "Height", h as i64);
    put(&mut d, "ColorSpace", space);
    put(&mut d, "BitsPerComponent", bits as i64);
    put(&mut d, "Filter", "FlateDecode");
    if told.len() < raw.len() {
        let mut p = Dictionary::new();
        put(&mut p, "Predictor", 15);
        put(&mut p, "Colors", channels as i64);
        put(&mut p, "BitsPerComponent", bits as i64);
        put(&mut p, "Columns", w as i64);
        put(&mut d, "DecodeParms", Object::Dictionary(p));
    }
    Ok(Stream::new(d, if told.len() < raw.len() { told } else { raw }))
}

pub fn take(source: &PdfDocument, index: usize, black: &[[f64; 4]]) -> Result<Shot> {
    let page = gate::page_of(source, index)?;
    let size = (page.width().value as f64, page.height().value as f64);
    let config = PdfRenderConfig::new().scale_page_by_factor(PAGE_DPI / 72.0).set_maximum_width(LONGEST).set_maximum_height(LONGEST);
    let mut rgb = page.render_with_config(&config).map_err(|_| anyhow!(UNREAD))?.as_image()?.to_rgb8();
    let (w, h) = (rgb.width(), rgb.height());
    for b in black {
        let (x0, y0, x1, y1) = pixel_box(b, w as f64, h as f64);
        for y in y0..y1 {
            for x in x0..x1 {
                rgb.put_pixel(x, y, image::Rgb([0, 0, 0]));
            }
        }
    }
    Ok(Shot { picture: stored(&rgb)?, size, turn: gate::quarter_turns(&page) })
}

impl Shot {
    pub fn place(&self) -> (Rect, [f64; 6]) {
        let (w, h) = if self.turn % 180 == 0 { self.size } else { (self.size.1, self.size.0) };
        let m = match self.turn {
            90 => [0.0, h, -w, 0.0, w, 0.0],
            180 => [-w, 0.0, 0.0, -h, w, h],
            270 => [0.0, -h, w, 0.0, 0.0, h],
            _ => [w, 0.0, 0.0, h, 0.0, 0.0],
        };
        ([0.0, 0.0, w, h], m)
    }

    pub fn put(&self, doc: &mut Document, page: ObjectId) -> Result<()> {
        let (whole, m) = self.place();
        let m: Vec<String> = m.iter().map(|v| format!("{v:.3}")).collect();
        let body = format!("q {} cm /Pg Do Q", m.join(" "));
        let old = doc.get_dictionary(page)?;
        let parent = old.get(b"Parent")?.clone();
        let unit = old.get(b"UserUnit").ok().and_then(num);
        let picture = doc.add_object(Object::Stream(self.picture.clone()));
        let body = doc.add_object(Object::Stream(Stream::new(Dictionary::new(), body.into_bytes())));
        let mut own = Dictionary::new();
        put(&mut own, "Pg", picture);
        let mut lists = Dictionary::new();
        put(&mut lists, "XObject", Object::Dictionary(own));
        let mut p = Dictionary::new();
        put(&mut p, "Type", "Page");
        put(&mut p, "Parent", parent);
        let whole: Vec<Object> = whole.iter().map(|v| Object::Real(*v)).collect();
        put(&mut p, "MediaBox", whole.clone());
        put(&mut p, "CropBox", whole);
        put(&mut p, "Rotate", self.turn);
        if let Some(u) = unit {
            put(&mut p, "UserUnit", Object::Real(u));
        }
        put(&mut p, "Resources", Object::Dictionary(lists));
        put(&mut p, "Contents", body);
        *doc.get_object_mut(page)? = Object::Dictionary(p);
        Ok(())
    }
}
