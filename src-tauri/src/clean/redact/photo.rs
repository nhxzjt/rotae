use super::beside::{try_whole_way, Maker};
use super::tests::{frac, has, unpack};
use super::*;
use crate::clean::{clean, CoverPage, Options};
use crate::testdir::TestDir;
use lopdf::dictionary;

const PLACE: &str = "PlaceOfTheWitness";

fn jpeg() -> Vec<u8> {
    let mut out = Vec::new();
    let pic = ::image::RgbImage::from_fn(64, 64, |x, y| ::image::Rgb([(x * 4) as u8, (y * 4) as u8, 90]));
    ::image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 90).encode_image(&pic).unwrap();
    let note = PLACE.as_bytes();
    let mut with = vec![0xFF, 0xD8, 0xFF, 0xFE];
    with.extend_from_slice(&((note.len() + 2) as u16).to_be_bytes());
    with.extend_from_slice(note);
    with.extend_from_slice(&out[2..]);
    with
}

fn hex(d: &[u8]) -> Vec<u8> {
    let mut out: Vec<u8> = d.iter().flat_map(|b| format!("{b:02x}").into_bytes()).collect();
    out.push(b'>');
    out
}

fn a85(d: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    for c in d.chunks(4) {
        let mut four = [0u8; 4];
        four[..c.len()].copy_from_slice(c);
        let mut v = u32::from_be_bytes(four);
        if v == 0 && c.len() == 4 {
            out.push(b'z');
            continue;
        }
        let mut five = [0u8; 5];
        for x in five.iter_mut().rev() {
            *x = b'!' + (v % 85) as u8;
            v /= 85;
        }
        out.extend_from_slice(&five[..c.len() + 1]);
    }
    out.extend_from_slice(b"~>");
    out
}

fn flate(d: &[u8]) -> Vec<u8> {
    let mut s = Stream::new(Dictionary::new(), [d, &[0u8; 4096]].concat());
    s.compress().unwrap();
    assert!(s.dict.has(b"Filter"));
    s.content
}

fn with_picture(filter: &[&str], apart: bool, data: Vec<u8>) -> Vec<u8> {
    let mut m = Maker::new();
    let list = Object::Array(filter.iter().map(|n| Object::Name(n.as_bytes().to_vec())).collect());
    let list = if apart { m.add(list).into() } else { list };
    let p = m.stream(
        dictionary! {"Type" => "XObject", "Subtype" => "Image", "Width" => 64, "Height" => 64, "ColorSpace" => "DeviceRGB", "BitsPerComponent" => 8, "Filter" => list},
        data,
    );
    m.page("BT /F1 12 Tf 72 700 Td (Zanzibarov) Tj ET q 200 0 0 200 100 300 cm /I Do Q", dictionary! {"XObject" => dictionary! {"I" => p}});
    m.save(Dictionary::new())
}

fn packings() -> Vec<(&'static str, Vec<u8>)> {
    let j = jpeg();
    vec![
        ("plain", with_picture(&["DCTDecode"], false, j.clone())),
        ("apart", with_picture(&["DCTDecode"], true, j.clone())),
        ("a85", with_picture(&["ASCII85Decode", "DCTDecode"], false, a85(&j))),
        ("flate", with_picture(&["FlateDecode", "DCTDecode"], false, flate(&j))),
        ("three", with_picture(&["ASCIIHexDecode", "FlateDecode", "DCTDecode"], true, hex(&flate(&j)))),
    ]
}

#[test]
fn a_photo_behind_other_filters_loses_its_details_in_a_covered_copy() {
    let boxes = [("word", frac(70.0, 696.0, 140.0, 712.0)), ("photo", frac(120.0, 320.0, 200.0, 400.0))];
    for (place, b) in boxes {
        let mut first: Option<Vec<u8>> = None;
        for (name, src) in packings() {
            let o = try_whole_way(&format!("photo-{name}-{place}"), &src, vec![CoverPage { page: 0, rects: vec![b] }], false).unwrap();
            assert!(o.is_text(), "{name}, {place}: {:?}", o.kinds());
            for all in [&o.pdf, &unpack(&o.pdf)] {
                assert!(!has(all, PLACE.as_bytes()), "{name}, {place}: the note in the photo is still there");
                assert!(!has(all, &hex(PLACE.as_bytes())[..30]), "{name}, {place}");
            }
            match &first {
                None => first = Some(o.pdf),
                Some(f) => assert!(*f == o.pdf, "{name}, {place}: the copy is not the one of the plain picture"),
            }
        }
    }
}

#[test]
fn a_photo_behind_other_filters_loses_its_details_without_a_box() {
    for (name, src) in packings() {
        let d = TestDir::new(&format!("photo-clean-{name}"));
        let p = d.join("a.pdf");
        std::fs::write(&p, &src).unwrap();
        let done = clean(&p, &Options::default()).unwrap();
        assert!(done.before.findings.iter().any(|x| x.label.starts_with("Photo inside")), "{name}: {:?}", done.before.findings.iter().map(|x| &x.label).collect::<Vec<_>>());
        assert!(!done.after.findings.iter().any(|x| x.label.starts_with("Photo inside")), "{name}");
        let out = std::fs::read(&done.output).unwrap();
        let doc = Document::load_mem(&out).unwrap();
        let photo = doc.objects.values().filter_map(|o| o.as_stream().ok()).find(|s| s.dict.get(b"Subtype").is_ok_and(|n| n.as_name().is_ok_and(|n| n == b"Image"))).unwrap();
        assert!(photo.content.starts_with(&[0xFF, 0xD8]) && !has(&photo.content, PLACE.as_bytes()), "{name}");
        assert!(::image::load_from_memory(&photo.content).is_ok(), "{name}");
    }
}

#[test]
fn a_photo_that_is_packed_in_an_unknown_way_is_refused_with_a_sentence() {
    for filter in [&["JBIG2Decode", "DCTDecode"][..], &["DCTDecode", "FlateDecode"], &["Unheard", "DCTDecode"]] {
        let src = with_picture(filter, false, jpeg());
        for pages in [vec![], vec![CoverPage { page: 0, rects: vec![frac(70.0, 696.0, 140.0, 712.0)] }]] {
            let d = TestDir::new(&format!("photo-odd-{}-{}", filter[0], pages.len()));
            let p = d.join("a.pdf");
            std::fs::write(&p, &src).unwrap();
            let said = clean(&p, &Options { pages, ..Default::default() }).err().map(|e| format!("{e:#}")).unwrap_or_default();
            assert!(said.contains("packed in a way that Clean cannot read"), "{filter:?}: {said}");
            assert_eq!(std::fs::read_dir(&*d).unwrap().count(), 1, "{filter:?}: something was written");
        }
    }
}
