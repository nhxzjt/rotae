use super::beside::{whole_way, Maker};
use super::tests::{frac, hw, pdfium_text, H, W};
use super::*;
use lopdf::dictionary;

fn line(text: &str) -> Vec<u8> {
    let mut m = Maker::new();
    m.page(&format!("BT /F1 12 Tf 72 700 Td ({text}) Tj ET"), Dictionary::new());
    m.save(Dictionary::new())
}

#[test]
fn a_box_that_touches_only_the_ink_of_a_small_letter_covers_it() {
    for (sign, low, high) in [(".", 699.4, 701.8), ("-", 702.2, 704.4), ("_", 697.8, 699.6)] {
        let src = line(&format!("Total 12{sign}50 paid"));
        let x = 72.0 + hw("Total 12", 12.0);
        let o = whole_way("small-ink", &src, vec![frac(x + 0.4, low, x + hw(sign, 12.0) - 0.4, high)]);
        assert!(pdfium_text(&src).contains(sign));
        assert!(!pdfium_text(&o.pdf).contains(sign), "{sign}: {:?}", o.kinds());
        assert!(pdfium_text(&o.pdf).contains("Total"), "{sign}: {:?}", o.kinds());
    }
}

#[test]
fn the_tail_of_a_letter_on_the_line_above_goes_when_a_box_touches_it() {
    let mut m = Maker::new();
    m.page("BT /F1 12 Tf 72 700 Td (Dyana) Tj 0 -11 Td (Omega) Tj ET", Dictionary::new());
    let src = m.save(Dictionary::new());
    let o = whole_way("tail-above", &src, vec![frac(72.0, 687.0, 72.0 + hw("Omega", 12.0), 698.8)]);
    let text = pdfium_text(&o.pdf);
    assert!(o.is_text() && !text.contains("Dy"), "{text}");
    assert!(!text.contains("Omega"), "{text}");
}

#[test]
fn a_letter_that_paints_far_from_its_place_makes_a_picture_in_every_font_format() {
    let made = |start: i16| {
        let mut m = Maker::new();
        let program = m.stream(Dictionary::new(), super::wordlike::program_of(super::fontcut::synthetic_from(128, start)));
        let about = m.add(dictionary! {
            "Type" => "FontDescriptor", "FontName" => "ABCDEF+Foo", "Flags" => 32, "FontBBox" => vec![0.into(), 0.into(), 4000.into(), 1000.into()],
            "ItalicAngle" => 0, "Ascent" => 800, "Descent" => -200, "CapHeight" => 700, "StemV" => 80, "FontFile2" => program,
        });
        let widths: Vec<Object> = (32..127).map(|_| 600.into()).collect();
        let font = m.add(dictionary! {
            "Type" => "Font", "Subtype" => "TrueType", "BaseFont" => "ABCDEF+Foo", "Encoding" => "WinAnsiEncoding", "FirstChar" => 32, "LastChar" => 126, "Widths" => widths, "FontDescriptor" => about,
        });
        m.other = Some(font);
        m.page("BT /T3 12 Tf 72 700 Td (Q) Tj ET", Dictionary::new());
        m.save(Dictionary::new())
    };
    let ink = 72.0 + (3000.0 + 81.0) / 1000.0 * 12.0;
    let o = whole_way("far-ink", &made(3000), vec![frac(ink - 2.0, 698.0, ink + 4.0, 710.0)]);
    assert!(o.is_picture(), "{:?}", o.kinds());
    let near = whole_way("near-ink", &made(20), vec![frac(72.0, 698.0, 79.0, 710.0)]);
    assert!(near.is_text(), "{:?}", near.kinds());
}

const CURVE: &str = "150 690 m 300 740 320 660 500 715 c S";

fn greys(pdf: &[u8], x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<u8> {
    let g = render_grey(pdf, 0).unwrap();
    let (sx, sy) = (g.0 as f64 / W, g.1 as f64 / H);
    let (c0, c1) = ((x0 * sx).ceil() as usize, (x1 * sx).floor() as usize);
    let (r0, r1) = (((H - y1) * sy).ceil() as usize, ((H - y0) * sy).floor() as usize);
    (r0..r1).flat_map(|y| g.2[y * g.0 as usize + c0..y * g.0 as usize + c1].to_vec()).collect()
}

#[test]
fn a_low_box_on_a_page_that_becomes_a_picture_hides_the_tops_and_the_tails_too() {
    let made = |content: String| {
        let mut m = Maker::new();
        m.page(&content, Dictionary::new());
        m.save(Dictionary::new())
    };
    let plain = made(format!("BT /F1 24 Tf 72 700 Td (The Philby paper) Tj ET {CURVE}"));
    let mut no_length = made("BT /F1 24 Tf 72 700 Td (The Philby paper) Tj ET".into());
    while let Some(at) = no_length.windows(7).position(|w| w == b"/Length") {
        no_length[at + 1..at + 7].copy_from_slice(b"Lentgh");
    }
    let x = 72.0 + hw("The ", 24.0);
    let right = x + hw("Philby", 24.0);
    for (src, whole) in [(&plain, false), (&plain, true), (&no_length, false), (&no_length, true)] {
        let page = crate::clean::CoverPage { page: 0, rects: vec![frac(x, 700.0, right, 712.0)] };
        let o = super::beside::try_whole_way("low-box", src, vec![page], whole).unwrap();
        assert!(o.is_picture(), "{:?}", o.kinds());
        assert!(greys(src, x, 695.0, right, 717.0).iter().any(|v| *v > 200));
        assert_eq!(greys(&o.pdf, x, 695.0, right, 717.0).iter().max(), Some(&0));
    }
}

#[test]
fn a_small_picture_that_stands_higher_than_the_line_goes_under_the_bar() {
    let made = |name: &str| {
        let mut m = Maker::new();
        let p = m.photo();
        let end = 72.0 + hw(name, 12.0);
        m.page(&format!("BT /F1 12 Tf 72 700 Td ({name}) Tj ET q 20 0 0 22 {end:.2} 696 cm /I Do Q {CURVE}"), dictionary! {"XObject" => dictionary! {"I" => p}});
        whole_way("tall-icon", &m.save(Dictionary::new()), vec![frac(72.0, 698.0, end, 709.0)])
    };
    let (a, b) = (made("Wu"), made("Montgomery"));
    assert!(a.is_picture() && b.is_picture(), "{:?} {:?}", a.kinds(), b.kinds());
    assert_eq!(greys(&a.pdf, 40.0, 697.0, 560.0, 717.0).iter().max(), Some(&0));
    assert!(a.pdf == b.pdf, "the picture shows where the name ended");
}

#[test]
fn a_picture_page_takes_no_turn_and_no_cut_from_the_group_of_pages() {
    for (key, value) in [("Rotate", Object::Integer(90)), ("CropBox", vec![60.into(), 600.into(), 460.into(), 780.into()].into())] {
        let mut m = Maker::new();
        m.page(&format!("BT /F1 12 Tf 72 700 Td (The Philby paper) Tj ET {CURVE}"), Dictionary::new());
        let mut doc = Document::load_mem(&m.save(Dictionary::new())).unwrap();
        let tree = doc.catalog().unwrap().get(b"Pages").unwrap().as_reference().unwrap();
        doc.get_dictionary_mut(tree).unwrap().set(key, value);
        let mut src = Vec::new();
        doc.save_to(&mut src).unwrap();
        let o = whole_way("inherited", &src, vec![[0.1, 0.1, 0.8, 0.8]]);
        assert!(o.is_picture(), "{key}: {:?}", o.kinds());
        assert!(super::gate::same_pages(&src, &o.pdf).is_ok(), "{key}");
    }
}

#[test]
fn a_form_that_draws_its_letters_again_and_again_is_refused_before_it_is_unfolded() {
    let made = |times: usize| {
        let mut m = Maker::new();
        let font = m.font;
        let words = format!("BT /F1 12 Tf 72 300 Td ({}) Tj ET", "a".repeat(20_000));
        let form = m.stream(
            dictionary! {"Type" => "XObject", "Subtype" => "Form", "BBox" => vec![0.into(), 0.into(), 612.into(), 792.into()], "Resources" => dictionary! {"Font" => dictionary! {"F1" => font}}},
            words,
        );
        m.page(&format!("BT /F1 12 Tf 72 700 Td (The Philby paper) Tj ET {}", "/X Do ".repeat(times)), dictionary! {"XObject" => dictionary! {"X" => form}});
        let x = 72.0 + hw("The ", 12.0);
        let page = crate::clean::CoverPage { page: 0, rects: vec![frac(x, 697.0, x + hw("Philby", 12.0), 710.0)] };
        super::beside::try_whole_way("many-letters", &m.save(Dictionary::new()), vec![page], false)
    };
    assert!(made(1).is_ok());
    let said = made(100).err().unwrap().to_string();
    assert!(said.contains("more text on a page"), "{said}");
}
