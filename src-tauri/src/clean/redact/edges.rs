use super::beside::{whole_way, Maker};
use super::tests::{frac, hw, pdfium_text};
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
