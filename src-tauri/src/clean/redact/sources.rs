use super::beside::{whole_way, Copy, Maker, NAME};
use super::tests::{frac, raw_has};
use super::*;
use lopdf::dictionary;

const UNDER: [f64; 4] = [95.0, 395.0, 345.0, 525.0];
const AWAY: [f64; 4] = [70.0, 135.0, 200.0, 155.0];

fn at(b: [f64; 4]) -> Vec<[f64; 4]> {
    vec![frac(b[0], b[1], b[2], b[3])]
}

fn tile(m: &mut Maker, body: &str) -> ObjectId {
    let (photo, font) = (m.photo(), m.font);
    m.stream(
        dictionary! {
            "Type" => "Pattern", "PatternType" => 1, "PaintType" => 1, "TilingType" => 1, "XStep" => 240, "YStep" => 120,
            "BBox" => vec![0.into(), 0.into(), 240.into(), 120.into()],
            "Matrix" => vec![1.into(), 0.into(), 0.into(), 1.into(), 100.into(), 400.into()],
            "Resources" => dictionary! {"Font" => dictionary! {"F1" => font}, "XObject" => dictionary! {"I" => photo}},
        },
        body,
    )
}

const TEXT_TILE: &str = "BT /F1 20 Tf 10 40 Td (Zanzibarov) Tj ET";
const PHOTO_TILE: &str = "q 240 0 0 120 0 0 cm /I Do Q";
const LINE_TILE: &str = "0 0 m 60 90 l 120 10 l S";
const OTHER: &str = "BT /F1 12 Tf 72 140 Td (Karl) Tj ET";

fn with_tile(body: &str, content: &str) -> Vec<u8> {
    let mut m = Maker::new();
    let p = tile(&mut m, body);
    m.page(&format!("{content} {OTHER}"), dictionary! {"Pattern" => dictionary! {"P1" => p}});
    m.save(Dictionary::new())
}

fn is_a_picture_without_the_name(o: &Copy, what: &str) {
    assert!(o.is_picture(), "{what}: {:?}", o.kinds());
    assert!(!raw_has(&o.pdf, NAME), "{what}");
}

#[test]
fn a_pattern_with_text_or_a_picture_makes_a_page_with_a_box_a_picture() {
    for (k, body) in [TEXT_TILE, PHOTO_TILE].into_iter().enumerate() {
        for (n, content) in
            ["q /Pattern cs /P1 scn 100 400 240 120 re f Q", "q /Pattern CS /P1 SCN 30 w 100 450 m 340 450 l S Q", "q BT /Pattern cs /P1 scn /F1 90 Tf 100 420 Td (MMM) Tj ET Q"]
                .into_iter()
                .enumerate()
        {
            let src = with_tile(body, content);
            for (place, b) in [("under", UNDER), ("away", AWAY)] {
                let what = format!("tile-{k}-{n}-{place}");
                is_a_picture_without_the_name(&whole_way(&what, &src, at(b)), &what);
            }
        }
    }
}

#[test]
fn a_pattern_of_drawings_makes_a_picture_only_under_a_box() {
    for (n, content) in
        ["q /Pattern cs /P1 scn 100 400 240 120 re f Q", "q /Pattern CS /P1 SCN 30 w 100 450 m 340 450 l S Q", "q BT /Pattern cs /P1 scn /F1 90 Tf 100 420 Td (MMM) Tj ET Q"]
            .into_iter()
            .enumerate()
    {
        let src = with_tile(LINE_TILE, content);
        let o = whole_way(&format!("lines-{n}-under"), &src, at(UNDER));
        assert!(o.is_picture(), "{n}: {:?}", o.kinds());
        let o = whole_way(&format!("lines-{n}-away"), &src, at(AWAY));
        assert!(o.is_text(), "{n}: {:?}", o.kinds());
    }
}

#[test]
fn a_pattern_with_text_inside_a_form_or_another_pattern_makes_a_picture() {
    let mut m = Maker::new();
    let p = tile(&mut m, TEXT_TILE);
    let form = m.stream(
        dictionary! {"Type" => "XObject", "Subtype" => "Form", "BBox" => vec![0.into(), 0.into(), 612.into(), 792.into()], "Group" => dictionary! {"S" => "Transparency"}, "Resources" => dictionary! {"Pattern" => dictionary! {"P1" => p}}},
        "/Pattern cs /P1 scn 100 400 240 120 re f",
    );
    let see = m.add(dictionary! {"Type" => "ExtGState", "ca" => 0.5});
    m.page(&format!("q /G1 gs /X1 Do Q {OTHER}"), dictionary! {"XObject" => dictionary! {"X1" => form}, "ExtGState" => dictionary! {"G1" => see}});
    let src = m.save(Dictionary::new());
    for (place, b) in [("under", UNDER), ("away", AWAY)] {
        is_a_picture_without_the_name(&whole_way(&format!("tile-form-{place}"), &src, at(b)), place);
    }
    let mut m = Maker::new();
    let p = tile(&mut m, TEXT_TILE);
    let outer = m.stream(
        dictionary! {
            "Type" => "Pattern", "PatternType" => 1, "PaintType" => 1, "TilingType" => 1, "XStep" => 240, "YStep" => 120,
            "BBox" => vec![0.into(), 0.into(), 240.into(), 120.into()], "Resources" => dictionary! {"Pattern" => dictionary! {"P1" => p}},
        },
        "/Pattern cs /P1 scn 0 0 240 120 re f",
    );
    m.page(&format!("q /Pattern cs /P1 scn 100 400 240 120 re f Q {OTHER}"), dictionary! {"Pattern" => dictionary! {"P1" => outer}});
    is_a_picture_without_the_name(&whole_way("tile-tile", &m.save(Dictionary::new()), at(AWAY)), "a pattern in a pattern");
}

fn with_mask(body: &str, in_form: bool) -> Vec<u8> {
    let mut m = Maker::new();
    let (photo, font) = (m.photo(), m.font);
    let group = m.stream(
        dictionary! {
            "Type" => "XObject", "Subtype" => "Form", "BBox" => vec![100.into(), 400.into(), 340.into(), 520.into()],
            "Group" => dictionary! {"S" => "Transparency", "CS" => "DeviceGray"},
            "Resources" => dictionary! {"Font" => dictionary! {"F1" => font}, "XObject" => dictionary! {"I" => photo}},
        },
        body,
    );
    let state = m.add(dictionary! {"Type" => "ExtGState", "SMask" => dictionary! {"Type" => "Mask", "S" => "Luminosity", "G" => group}});
    let paint = "q /G1 gs 0 g 100 400 240 120 re f Q";
    if in_form {
        let form = m.stream(
            dictionary! {"Type" => "XObject", "Subtype" => "Form", "BBox" => vec![0.into(), 0.into(), 612.into(), 792.into()], "Resources" => dictionary! {"ExtGState" => dictionary! {"G1" => state}}},
            paint,
        );
        m.page(&format!("/X1 Do {OTHER}"), dictionary! {"XObject" => dictionary! {"X1" => form}});
    } else {
        m.page(&format!("{paint} {OTHER}"), dictionary! {"ExtGState" => dictionary! {"G1" => state}});
    }
    m.save(Dictionary::new())
}

#[test]
fn a_mask_with_text_or_a_picture_makes_a_page_with_a_box_a_picture() {
    for (k, body) in ["1 g BT /F1 20 Tf 110 420 Td (Zanzibarov) Tj ET", "q 240 0 0 120 100 400 cm /I Do Q"].into_iter().enumerate() {
        for in_form in [false, true] {
            let src = with_mask(body, in_form);
            for (place, b) in [("under", UNDER), ("away", AWAY)] {
                let what = format!("mask-{k}-{in_form}-{place}");
                is_a_picture_without_the_name(&whole_way(&what, &src, at(b)), &what);
            }
        }
    }
}

#[test]
fn a_mask_of_drawings_makes_a_picture_only_under_a_box() {
    let src = with_mask("1 g 110 410 m 200 500 l 300 420 l f", false);
    assert!(whole_way("mask-lines-under", &src, at(UNDER)).is_picture());
    let o = whole_way("mask-lines-away", &src, at(AWAY));
    assert!(o.is_text(), "{:?}", o.kinds());
}

#[test]
fn a_gradient_that_can_hold_a_picture_makes_one_under_a_box() {
    for kind in [1, 4] {
        let mut m = Maker::new();
        let mesh: Vec<u8> = (0..30u8).flat_map(|k| [0, k.wrapping_mul(37), k.wrapping_mul(91), k.wrapping_mul(53)]).collect();
        let sampled = m.stream(
            dictionary! {"FunctionType" => 0, "Domain" => vec![0.into(), 1.into(), 0.into(), 1.into()], "Range" => vec![0.into(), 1.into()], "Size" => vec![4.into(), 4.into()], "BitsPerSample" => 8},
            (0..16u8).map(|k| k.wrapping_mul(61)).collect::<Vec<u8>>(),
        );
        let s = if kind == 1 {
            m.add(dictionary! {"ShadingType" => 1, "ColorSpace" => "DeviceGray", "Matrix" => vec![240.into(), 0.into(), 0.into(), 120.into(), 100.into(), 400.into()], "Function" => sampled})
        } else {
            m.stream(
                dictionary! {
                    "ShadingType" => 4, "ColorSpace" => "DeviceGray", "BitsPerCoordinate" => 8, "BitsPerComponent" => 8, "BitsPerFlag" => 8,
                    "Decode" => vec![100.into(), 340.into(), 400.into(), 520.into(), 0.into(), 1.into()],
                },
                mesh,
            )
        };
        let p = m.add(dictionary! {"Type" => "Pattern", "PatternType" => 2, "Shading" => s});
        m.page(&format!("q 20 380 500 160 re W n /S1 sh Q {OTHER}"), dictionary! {"Shading" => dictionary! {"S1" => s}});
        m.page(&format!("q /Pattern cs /P1 scn 20 380 500 160 re f Q {OTHER}"), dictionary! {"Pattern" => dictionary! {"P1" => p}});
        let src = m.save(Dictionary::new());
        for page in [0, 1] {
            let o = super::beside::try_whole_way(&format!("mesh-{kind}-{page}"), &src, vec![crate::clean::CoverPage { page, rects: at(UNDER) }], false).unwrap();
            assert!(matches!(o.kinds()[0].kind, Kind::Picture { .. }), "kind {kind}, page {page}: {:?}", o.kinds());
        }
    }
}

#[test]
fn a_drawn_letter_that_paints_far_from_its_place_makes_a_picture_under_a_box() {
    let mut m = Maker::new();
    let near = m.stream(Dictionary::new(), "600 0 d0 50 0 500 700 re f");
    let far = m.stream(Dictionary::new(), "600 0 d0 2000 0 m 9000 700 l 16000 100 l f");
    let font = m.add(dictionary! {
        "Type" => "Font", "Subtype" => "Type3", "FontBBox" => vec![0.into(), 0.into(), 0.into(), 0.into()],
        "FontMatrix" => vec![0.001.into(), 0.into(), 0.into(), 0.001.into(), 0.into(), 0.into()],
        "FirstChar" => 97, "LastChar" => 98, "Widths" => vec![600.into(), 600.into()],
        "Encoding" => dictionary! {"Type" => "Encoding", "Differences" => vec![97.into(), "a".into(), "b".into()]},
        "CharProcs" => dictionary! {"a" => near, "b" => far},
    });
    m.other = Some(font);
    m.page(&format!("BT /T3 12 Tf 72 460 Td (b) Tj ET BT /T3 12 Tf 72 300 Td (a) Tj ET {OTHER}"), Dictionary::new());
    let src = m.save(Dictionary::new());
    let o = whole_way("far-under", &src, vec![frac(110.0, 450.0, 280.0, 475.0)]);
    assert!(o.is_picture(), "{:?}", o.kinds());
    let o = whole_way("far-away", &src, at(AWAY));
    assert!(o.is_text(), "{:?}", o.kinds());
}
