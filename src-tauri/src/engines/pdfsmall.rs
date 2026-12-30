use super::{addons, limit_bytes, note, size_label, tools, Progress};
use crate::naming::{out_path, temp_file};
use anyhow::{anyhow, bail, Result};
use image::{imageops::FilterType, DynamicImage, GrayImage, RgbImage};
use lopdf::{Dictionary, Document, Object, Stream};
use std::path::Path;

const LADDER: [(u8, f64); 6] = [(80, 1.0), (72, 0.8), (65, 0.6), (55, 0.45), (45, 0.33), (35, 0.22)];
const SMALLEST_PICTURE: usize = 8_000;
const LARGEST_PICTURE: usize = 400 << 20;

pub fn pack(from: &Path, to: &Path) -> Result<()> {
    let qpdf = addons::tool_path("qpdf").ok_or_else(|| anyhow!(addons::missing("qpdf", "Compressing a PDF needs the qpdf add-on: Settings › Add-ons")))?;
    let mut cmd = std::process::Command::new(qpdf);
    cmd.args(["--object-streams=generate", "--compress-streams=y", "--recompress-flate", "--compression-level=9", "--remove-unreferenced-resources=yes", "--"]).arg(from).arg(to);
    let o = tools::output_within(&mut cmd, std::time::Duration::from_secs(300))?;
    let done_or_warned = matches!(o.status.code(), Some(0 | 3));
    if !done_or_warned {
        let _ = std::fs::remove_file(to);
        bail!("couldn't compress this PDF: {}", String::from_utf8_lossy(&o.stderr).lines().next().unwrap_or("qpdf failed"));
    }
    Ok(())
}

pub fn under(src: &Path, mb: f64, progress: Progress) -> Result<std::path::PathBuf> {
    let limit = limit_bytes(mb)?;
    let label = size_label(mb);
    let size = |p: &Path| std::fs::metadata(p).map(|m| m.len());
    let had = size(src)?;
    if had <= limit {
        bail!("this PDF is already small enough ({})", size_label(had as f64 / 1e6));
    }
    let tight = temp_file("pdf");
    let keep = |from: &Path, how: &str| -> Result<std::path::PathBuf> {
        let made = size(from)?;
        let out = out_path(src, Some(&label), "pdf");
        std::fs::copy(from, &out)?;
        let _ = std::fs::remove_file(from);
        note(&format!("{} (limit {label}); {how}", size_label(made as f64 / 1e6)));
        Ok(out)
    };
    pack(src, &tight)?;
    if size(&tight)? <= limit {
        return keep(&tight, "nothing was lost");
    }
    let whole = Document::load(src).map_err(|e| anyhow!("{e}"))?;
    if whole.is_encrypted() {
        let _ = std::fs::remove_file(&tight);
        bail!("take the password off this PDF first");
    }
    let mut smallest = size(&tight)?;
    for (step, (quality, scale)) in LADDER.into_iter().enumerate() {
        progress(0.1 + 0.14 * step as f32);
        let mut doc = whole.clone();
        if lighten(&mut doc, quality, scale) == 0 {
            continue;
        }
        let loose = temp_file("pdf");
        let made = doc.save(&loose).map(drop).map_err(|e| anyhow!("{e}")).and_then(|()| pack(&loose, &tight));
        let _ = std::fs::remove_file(&loose);
        made?;
        smallest = smallest.min(size(&tight)?);
        if size(&tight)? <= limit {
            return keep(&tight, "text stays text, the pictures inside are simpler now");
        }
    }
    let _ = std::fs::remove_file(&tight);
    bail!("couldn't get it under {label}; the smallest this PDF gets is {}", size_label(smallest as f64 / 1e6))
}

fn lighten(doc: &mut Document, quality: u8, scale: f64) -> usize {
    let photos: Vec<&mut Stream> = doc
        .objects
        .values_mut()
        .filter_map(|o| if let Object::Stream(s) = o { Some(s) } else { None })
        .filter(|s| s.content.len() >= SMALLEST_PICTURE && is_photo(&s.dict))
        .collect();
    let hands = std::thread::available_parallelism().map_or(2, |n| n.get()).clamp(1, 8);
    let line = std::sync::Mutex::new(photos.into_iter());
    let next = || line.lock().unwrap_or_else(|e| e.into_inner()).next();
    std::thread::scope(|all| {
        let work = || {
            let mut changed = 0;
            while let Some(s) = next() {
                if let Some(made) = lighter(s, quality, scale) {
                    *s = made;
                    changed += 1;
                }
            }
            changed
        };
        let busy: Vec<_> = (0..hands).map(|_| all.spawn(work)).collect();
        busy.into_iter().map(|b| b.join().unwrap_or(0)).sum()
    })
}

fn number(d: &Dictionary, key: &[u8]) -> Option<usize> {
    d.get(key).ok()?.as_i64().ok().and_then(|v| usize::try_from(v).ok())
}

fn channels(d: &Dictionary) -> Option<usize> {
    match d.get(b"ColorSpace").ok()? {
        Object::Name(n) if n == b"DeviceRGB" => Some(3),
        Object::Name(n) if n == b"DeviceGray" => Some(1),
        _ => None,
    }
}

fn is_photo(d: &Dictionary) -> bool {
    let image = d.get(b"Subtype").and_then(Object::as_name).is_ok_and(|n| n == b"Image");
    let mask = d.get(b"ImageMask").and_then(Object::as_bool).unwrap_or(false);
    image && !mask && !d.has(b"Decode") && !d.has(b"Mask")
}

fn filter(d: &Dictionary) -> Option<Vec<u8>> {
    match d.get(b"Filter").ok()? {
        Object::Name(n) => Some(n.clone()),
        Object::Array(a) if a.len() == 1 => a[0].as_name().ok().map(<[u8]>::to_vec),
        _ => None,
    }
}

fn picture(s: &Stream) -> Option<DynamicImage> {
    let (w, h) = (number(&s.dict, b"Width")?, number(&s.dict, b"Height")?);
    if w == 0 || h == 0 || w.checked_mul(h)?.checked_mul(3)? > LARGEST_PICTURE || number(&s.dict, b"BitsPerComponent")? != 8 {
        return None;
    }
    match filter(&s.dict)?.as_slice() {
        b"DCTDecode" => {
            let img = image::load_from_memory_with_format(&s.content, image::ImageFormat::Jpeg).ok()?;
            let told = channels(&s.dict);
            let fits = matches!((&img, told), (DynamicImage::ImageRgb8(_), Some(3) | None) | (DynamicImage::ImageLuma8(_), Some(1) | None));
            let four_inks = s.content.windows(5).take(4096).any(|x| x == b"Adobe") && told.is_none();
            (fits && !four_inks && (img.width() as usize, img.height() as usize) == (w, h)).then_some(img)
        }
        b"FlateDecode" => {
            let n = channels(&s.dict)?;
            let raw = s.decompressed_content_with_limit(LARGEST_PICTURE).ok().filter(|r| r.len() == w * h * n)?;
            if n == 3 {
                RgbImage::from_raw(w as u32, h as u32, raw).map(DynamicImage::ImageRgb8)
            } else {
                GrayImage::from_raw(w as u32, h as u32, raw).map(DynamicImage::ImageLuma8)
            }
        }
        _ => None,
    }
}

fn lighter(s: &Stream, quality: u8, scale: f64) -> Option<Stream> {
    let img = picture(s)?;
    let side = |v: u32| ((v as f64 * scale).round() as u32).max(1);
    let small = if scale < 1.0 { img.resize_exact(side(img.width()), side(img.height()), FilterType::Lanczos3) } else { img };
    let mut jpeg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, quality).encode_image(&small).ok()?;
    if jpeg.len() >= s.content.len() {
        return None;
    }
    let mut made = s.clone();
    made.dict.remove(b"DecodeParms");
    made.dict.set("Filter", Object::Name(b"DCTDecode".to_vec()));
    made.dict.set("Width", small.width() as i64);
    made.dict.set("Height", small.height() as i64);
    made.set_content(jpeg);
    made.allows_compression = false;
    Some(made)
}
