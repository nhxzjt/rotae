use super::*;
use crate::testdir::TestDir;
use std::path::{Path, PathBuf};
use std::process::Command;

fn place(name: &str) -> TestDir {
    tools::set_bin_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("resources").join("bin"));
    TestDir::new(name)
}

fn film(p: &Path, how: &[&str]) {
    let ok = Command::new("ffmpeg").args(["-v", "error", "-y"]).args(how).arg(p).status().unwrap().success();
    assert!(ok);
}

fn noisy(w: u32, h: u32) -> ::image::RgbImage {
    let mut seed = 7u32;
    ::image::RgbImage::from_fn(w, h, |x, y| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let grain = (seed >> 27) as u8;
        ::image::Rgb([(x * 255 / w) as u8 / 2 + grain, (y * 255 / h) as u8 / 2 + grain, 60 + grain])
    })
}

fn made(paths: &[PathBuf], action: Action) -> PathBuf {
    run(paths, &action, &|_| {}).unwrap_or_else(|e| panic!("{action:?}: {e}")).last().unwrap().clone()
}

fn refused(p: &Path, action: Action) -> String {
    run(&[p.to_path_buf()], &action, &|_| {}).expect_err("this had to be refused").to_string()
}

fn weight(p: &Path) -> u64 {
    std::fs::metadata(p).unwrap().len()
}

fn sides(p: &Path) -> (u32, u32) {
    ::image::image_dimensions(p).unwrap()
}

#[test]
fn a_picture_lands_under_the_limit_in_its_own_format() {
    let d = place("limit-picture");
    let pic = noisy(1200, 900);
    for name in ["a.jpg", "a.png", "a.webp"] {
        let src = d.join(name);
        pic.save(&src).unwrap();
        for mb in [0.12, 0.02] {
            let out = made(std::slice::from_ref(&src), Action::TargetSize { mb });
            assert!(weight(&out) <= (mb * 1e6) as u64, "{name} {mb}: {}", weight(&out));
            assert!(weight(&out) > (mb * 4e5) as u64, "{name} {mb}: much smaller than allowed, {}", weight(&out));
            assert_eq!(out.extension(), src.extension());
            let (w, h) = sides(&out);
            assert!((w as f64 / h as f64 - 4.0 / 3.0).abs() < 0.03, "{w}x{h}");
        }
        assert!(weight(&src) > 0);
    }
}

#[test]
fn a_limit_that_is_met_already_or_makes_no_sense_is_refused() {
    let d = place("limit-refused");
    let src = d.join("a.jpg");
    noisy(200, 100).save(&src).unwrap();
    assert!(refused(&src, Action::TargetSize { mb: 5.0 }).contains("already small"));
    assert!(refused(&src, Action::Fit { width: 200, height: 0 }).contains("already small"));
    for mb in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        refused(&src, Action::TargetSize { mb });
    }
    assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1);
}

#[test]
fn fitting_never_stretches_or_enlarges() {
    assert_eq!(image::fitted((4000, 3000), (1600, 0)), Some((1600, 1200)));
    assert_eq!(image::fitted((4000, 3000), (0, 300)), Some((400, 300)));
    assert_eq!(image::fitted((3000, 4000), (1000, 1000)), Some((750, 1000)));
    assert_eq!(image::fitted((10_000, 3), (100, 0)), Some((100, 1)));
    assert_eq!(image::fitted((800, 600), (1600, 0)), None);
    assert_eq!(image::fitted((800, 600), (0, 0)), None);
    let d = place("fit");
    let src = d.join("a.png");
    noisy(400, 300).save(&src).unwrap();
    assert_eq!(sides(&made(&[src], Action::Fit { width: 100, height: 100 })), (100, 75));
}

#[test]
fn films_fit_and_are_cut_from_the_end() {
    let d = place("fit-film");
    let src = d.join("a.mp4");
    film(&src, &["-f", "lavfi", "-i", "testsrc2=size=640x360:rate=25:duration=6", "-c:v", "libx264", "-pix_fmt", "yuv420p"]);
    let one = [src.clone()];
    assert_eq!(tools::video_size(&made(&one, Action::Fit { width: 321, height: 0 })), Some((320, 180)));
    assert!(refused(&src, Action::Fit { width: 640, height: 0 }).contains("already small"));
    for (start, end, left) in [(-2.0, 1e9, 2.0), (0.0, -1.0, 5.0), (4.0, 1e9, 2.0), (-60.0, 1e9, 6.0), (1.0, 3.0, 2.0)] {
        let out = made(&one, Action::Trim { start, end });
        assert!((tools::duration(&out) - left).abs() < 0.25, "{start} to {end}: {}", tools::duration(&out));
    }
    refused(&src, Action::Trim { start: 0.0, end: -10.0 });
    refused(&src, Action::Trim { start: 9.0, end: 1e9 });
}

#[test]
fn a_subtitle_file_goes_into_the_picture_whatever_its_name_and_coding() {
    let d = place("burn-file");
    let src = d.join("Phim đẹp.mp4");
    film(&src, &["-f", "lavfi", "-i", "color=c=black:size=640x360:rate=10:duration=2", "-c:v", "libx264", "-pix_fmt", "yuv420p"]);
    let words = "1\n00:00:00,000 --> 00:00:02,000\nXin chào, đây là phụ đề\n";
    let plain = d.join("it's, [odd];name.srt");
    std::fs::write(&plain, words).unwrap();
    let wide = d.join("wide.srt");
    std::fs::write(&wide, [0xFF, 0xFE].into_iter().chain(words.encode_utf16().flat_map(u16::to_le_bytes)).collect::<Vec<u8>>()).unwrap();
    for (n, pair) in [[src.clone(), plain.clone()], [wide, src.clone()]].iter().enumerate() {
        let out = made(pair, Action::BurnFile);
        let still = d.join(format!("still {n}.png"));
        film(&still, &["-ss", "1", "-i", out.to_str().unwrap(), "-frames:v", "1"]);
        let bright = ::image::open(&still).unwrap().to_luma8().pixels().filter(|p| p.0[0] > 180).count();
        assert!(bright > 200, "no words in the picture: {bright}");
    }
    let old = d.join("old.srt");
    std::fs::write(&old, [b'1', b'\n', 0xE9, 0xFF]).unwrap();
    assert!(run(&[src.clone(), old], &Action::BurnFile, &|_| {}).unwrap_err().to_string().contains("UTF-8"));
    assert!(run(&[plain], &Action::BurnFile, &|_| {}).is_err());
}

fn pages_of(p: &Path) -> usize {
    lopdf::Document::load(p).unwrap().get_pages().len()
}

#[test]
fn pages_are_picked_and_dropped_by_number() {
    let d = place("pick-pages");
    let pictures: Vec<PathBuf> = (0..5)
        .map(|i| {
            let p = d.join(format!("{i}.png"));
            ::image::RgbImage::from_pixel(60 + i * 20, 90, ::image::Rgb([i as u8 * 40; 3])).save(&p).unwrap();
            p
        })
        .collect();
    let pdf = made(&pictures, Action::Merge);
    let pick = |list: &str, drop| Action::PickPages { list: list.into(), drop };
    for (list, drop, left) in [("1-3,5", false, 4), ("-1", false, 1), ("-2--1", true, 3), ("2", true, 4), ("3--1", false, 3), ("1, 1", true, 4)] {
        assert_eq!(pages_of(&made(std::slice::from_ref(&pdf), pick(list, drop))), left, "{list} {drop}");
    }
    for (list, drop) in [("6", false), ("0", false), ("x", false), ("1-9", true), ("1-5", true), ("", false)] {
        refused(&pdf, pick(list, drop));
    }
}

#[test]
fn a_pdf_gets_under_the_limit_and_keeps_its_words() {
    crate::testdir::need_add_on("qpdf", None);
    let d = place("limit-pdf");
    let scan = d.join("scan.jpg");
    ::image::codecs::jpeg::JpegEncoder::new_with_quality(std::fs::File::create(&scan).unwrap(), 97).encode_image(&noisy(800, 600)).unwrap();
    let pdf = made(&[scan.clone(), scan.clone(), scan], Action::Merge);
    let had = weight(&pdf);
    let marked = made(&[pdf], Action::PageNumbers);
    for share in [0.5, 0.15] {
        let mb = had as f64 / 1e6 * share;
        let out = made(std::slice::from_ref(&marked), Action::TargetSize { mb });
        assert!(weight(&out) <= (mb * 1e6) as u64, "{} of {had}", weight(&out));
        assert_eq!(pages_of(&out), 3);
        let words = std::fs::read_to_string(made(&[out], Action::PdfText)).unwrap();
        assert!(words.contains('1') && words.contains('3'), "{words:?}");
    }
    assert!(refused(&marked, Action::TargetSize { mb: 0.001 }).contains("smallest"));
}

fn frames_in(p: &Path) -> usize {
    use ::image::AnimationDecoder;
    let file = std::io::BufReader::new(std::fs::File::open(p).unwrap());
    ::image::codecs::gif::GifDecoder::new(file).unwrap().into_frames().count()
}

#[test]
fn a_moving_gif_keeps_moving() {
    let d = place("moving-gif");
    let src = d.join("a.gif");
    film(&src, &["-f", "lavfi", "-i", "testsrc2=size=320x240:rate=10:duration=2"]);
    let one = std::slice::from_ref(&src);
    let (had, count) = (weight(&src), frames_in(&src));
    assert_eq!(count, 20);
    let limit = had as f64 / 1e6 * 0.3;
    let small = made(one, Action::TargetSize { mb: limit });
    assert!(weight(&small) <= (limit * 1e6) as u64, "{} of {had}", weight(&small));
    let half = made(one, Action::Resize { value: 50 });
    let narrow = made(one, Action::Fit { width: 100, height: 0 });
    assert_eq!((sides(&half), sides(&narrow)), ((160, 120), (100, 75)));
    let light = made(one, Action::Compress { level: Level::High });
    assert!(weight(&light) < had);
    for p in [&small, &half, &narrow, &light] {
        assert_eq!(frames_in(p), count, "{p:?}");
    }
    let clip = made(one, Action::Convert { to: "mp4".into() });
    assert!((tools::duration(&clip) - 2.0).abs() < 0.2);
    assert!(refused(&src, Action::Flip { dir: "h".into() }).contains("animated"));
}
