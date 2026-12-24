use super::beside::{try_whole_way, Maker, NAME};
use super::gate::{self, Gate, Page, Way};
use super::tests::{frac, hw, raw_has, W};
use super::*;
use crate::clean::CoverPage;
use lopdf::dictionary;

const LINE: &str = "BT /F1 12 Tf 72 700 Td (The witness Zanzibarov came late) Tj ET";
const PHOTO: &str = "q 60 0 0 40 200 300 cm /I Do Q";

fn name_box() -> [f64; 4] {
    let x = 72.0 + hw("The witness ", 12.0);
    frac(x, 697.0, x + hw(NAME, 12.0), 710.0)
}

fn photo_box() -> [f64; 4] {
    frac(198.0, 298.0, 262.0, 342.0)
}

fn made(content: &str) -> Vec<u8> {
    let mut m = Maker::new();
    let p = m.photo();
    m.page(content, dictionary! {"XObject" => dictionary! {"I" => p}});
    m.save(Dictionary::new())
}

fn look(source: &[u8], copy: &[u8], b: [f64; 4], way: Way) -> Option<&'static str> {
    Gate::new(source, source, Default::default()).look(copy, &[Page { index: 0, boxes: vec![b], way }]).unwrap().first().map(|w| w.1)
}

fn as_text() -> Way {
    Way::Text { kept: Vec::new() }
}

#[test]
fn the_last_look_finds_a_letter_that_was_not_covered() {
    let src = made(LINE);
    assert_eq!(look(&src, &src, name_box(), as_text()), Some(gate::LETTER));
    let elsewhere = made(&LINE.replace("72 700", "72 400"));
    assert_eq!(look(&src, &elsewhere, name_box(), as_text()), Some(gate::LETTER));
    let bar = |x1: f64| {
        format!("BT /F1 12 Tf 72 700 Td (The witness ) Tj ET 0 g {} 697 {} 13 re f BT /F1 12 Tf {x1} 700 Td ( came late) Tj ET", 72.0 + hw("The witness ", 12.0), hw(NAME, 12.0))
    };
    let good = made(&bar(72.0 + hw("The witness Zanzibarov", 12.0)));
    assert_eq!(look(&src, &good, name_box(), as_text()), None);
}

#[test]
fn the_last_look_finds_a_covered_letter_under_its_black_bar() {
    let src = made(LINE);
    let x = 72.0 + hw("The witness ", 12.0);
    let copy = made(&format!("{LINE} 0 g {x} 697 {} 13 re f", hw(NAME, 12.0)));
    assert_eq!(look(&src, &copy, name_box(), as_text()), Some(gate::LETTER));
}

#[test]
fn the_last_look_finds_a_picture_that_was_not_covered() {
    let src = made(PHOTO);
    assert_eq!(look(&src, &src, photo_box(), as_text()), Some(gate::PICTURE));
    for hidden in [format!("{PHOTO} 0 g 198 298 64 44 re f"), "q 60 0 0 40 400 200 cm /I Do Q".into(), "q 60 0 0 40 9000 300 cm /I Do Q 0 g 198 298 64 44 re f".into()] {
        assert_eq!(look(&src, &made(&hidden), photo_box(), as_text()), Some(gate::PICTURE), "{hidden}");
    }
    assert_eq!(look(&src, &made("0 g 198 298 64 44 re f"), photo_box(), as_text()), None);
}

#[test]
fn the_last_look_finds_a_drawing_that_was_not_covered() {
    let signature = "2 w 205 310 m 215 335 225 300 240 330 c 245 335 250 310 255 320 c S";
    let src = made(signature);
    assert!(look(&src, &src, photo_box(), as_text()).is_some());
    assert_eq!(look(&src, &made("0 g 198 298 64 44 re f"), photo_box(), as_text()), None);
}

fn as_picture(pdf: &[u8], burnt: &[[f64; 4]]) -> Document {
    let mut doc = Document::load_mem(pdf).unwrap();
    let id = doc.get_pages()[&1];
    to_picture(&mut doc, id, pdf, 0, burnt).unwrap();
    doc
}

fn saved(mut doc: Document) -> Vec<u8> {
    let mut out = Vec::new();
    doc.save_to(&mut out).unwrap();
    out
}

#[test]
fn a_page_that_is_a_picture_holds_one_picture_with_black_boxes() {
    let src = made(LINE);
    let b = name_box();
    assert_eq!(look(&src, &saved(as_picture(&src, &[b])), b, Way::Picture { burnt: true, bars: Vec::new() }), None);
    assert_eq!(look(&src, &saved(as_picture(&src, &[])), b, Way::Picture { burnt: true, bars: Vec::new() }), Some(gate::BARE_BOX));
    assert_eq!(look(&src, &src, b, Way::Picture { burnt: true, bars: Vec::new() }), Some(gate::NOT_ALONE));
    let half = [b[0], b[1], b[2] * 0.5, b[3]];
    assert_eq!(look(&src, &saved(as_picture(&src, &[half])), b, Way::Picture { burnt: true, bars: Vec::new() }), Some(gate::BARE_BOX));
}

fn pages_of(n: usize) -> Vec<u8> {
    let mut m = Maker::new();
    for _ in 0..n {
        m.page(LINE, Dictionary::new());
    }
    m.save(Dictionary::new())
}

#[test]
fn a_copy_has_the_pages_and_the_sizes_of_the_original() {
    assert!(gate::same_pages(&pages_of(2), &pages_of(2)).is_ok());
    assert!(gate::same_pages(&pages_of(2), &pages_of(1)).is_err());
    assert!(gate::same_pages(&pages_of(1), &pages_of(2)).is_err());
    assert!(gate::same_pages(&pages_of(1), b"%PDF-1.7").is_err());
    let mut wide = Document::load_mem(&pages_of(1)).unwrap();
    let id = wide.get_pages()[&1];
    wide.get_dictionary_mut(id).unwrap().set("MediaBox", vec![0.into(), 0.into(), 612.into(), 794.into()]);
    assert!(gate::same_pages(&pages_of(1), &saved(wide)).is_err());
}

fn changed(name: &str, pdf: &[u8], page: usize, b: [f64; 4]) -> anyhow::Result<Vec<u8>> {
    let page = CoverPage { page, rects: vec![b] };
    try_whole_way(name, pdf, vec![page], false).map(|c| c.pdf)
}

fn replaced(pdf: &[u8], old: &str, new: &str) -> Vec<u8> {
    let at = pdf.windows(old.len()).position(|w| w == old.as_bytes()).unwrap();
    [&pdf[..at], new.as_bytes(), &pdf[at + old.len()..]].concat()
}

#[test]
fn a_page_size_that_cannot_be_read_surely_is_refused_or_makes_a_picture() {
    let src = made(LINE);
    for size in ["[0 0 612 4294967296]", "[0 0 4294967296 792]", "[-4294967296 0 612 792]"] {
        let odd = replaced(&src, "[0 0 612 792]", size);
        match changed("odd-size", &odd, 0, name_box()) {
            Err(e) => assert!(e.to_string().contains("read in two ways"), "{size}: {e}"),
            Ok(pdf) => {
                assert_eq!(super::tests::pdfium_text(&pdf).trim(), "", "{size}");
                let page = gate::Page { index: 0, boxes: vec![name_box()], way: gate::Way::Picture { burnt: true, bars: Vec::new() } };
                assert!(gate::Gate::new(&odd, &odd, Default::default()).look(&pdf, &[page]).unwrap().is_empty(), "{size}");
            }
        }
    }
    assert!(!raw_has(&changed("plain-size", &src, 0, name_box()).unwrap(), NAME));
}

#[test]
fn pages_that_two_readers_count_differently_are_refused() {
    let mut m = Maker::new();
    let ids = [m.page("", Dictionary::new()), m.page(LINE, Dictionary::new()), m.page("", Dictionary::new())];
    let mut doc = Document::load_mem(&m.save(Dictionary::new())).unwrap();
    let tree = doc.catalog().unwrap().get(b"Pages").unwrap().as_reference().unwrap();
    let node = doc.add_object(dictionary! {"Type" => "Page", "Parent" => tree, "Count" => 2, "Kids" => vec![ids[0].into(), ids[1].into()]});
    let whole = doc.get_dictionary_mut(tree).unwrap();
    whole.set("Kids", vec![node.into(), ids[2].into()]);
    whole.set("Count", 3);
    let said = changed("odd-tree", &saved(doc), 1, name_box()).unwrap_err().to_string();
    assert!(said.contains("two ways"), "{said}");
}

#[test]
fn a_page_far_larger_than_the_paper_is_still_looked_at() {
    let src = replaced(&made(LINE), "[0 0 612 792]", "[0 0 612 9792]");
    let x = 72.0 + hw("The witness ", 12.0);
    let b = [x / W, (9792.0 - 710.0) / 9792.0, hw(NAME, 12.0) / W, 13.0 / 9792.0];
    assert!(!raw_has(&changed("tall", &src, 0, b).unwrap(), NAME));
    assert_eq!(look(&src, &src, b, as_text()), Some(gate::LETTER));
}
