use super::beside::{try_whole_way, whole_way, Copy, Maker};
use super::tests::{frac, hw, pdfium_text, unpack};
use super::*;
use lopdf::dictionary;

const NAMES: [&str; 3] = ["Wu", "Nguyen", "Montgomery"];
const LEAD: &str = "The report by ";

fn name_box(name: &str) -> [f64; 4] {
    let x = 72.0 + hw(LEAD, 12.0);
    frac(x, 697.5, x + hw(name, 12.0), 709.0)
}

fn end_of(name: &str) -> f64 {
    72.0 + hw(LEAD, 12.0) + hw(name, 12.0)
}

fn same_for_every_name(tag: &str, made: impl Fn(&str) -> (Vec<u8>, [f64; 4])) -> Vec<Copy> {
    let all: Vec<Copy> = NAMES
        .iter()
        .map(|n| {
            let (pdf, at) = made(n);
            whole_way(&format!("{tag}-{n}"), &pdf, vec![at])
        })
        .collect();
    for (n, o) in NAMES.iter().zip(&all).skip(1) {
        assert!(o.pdf == all[0].pdf, "{tag}: the copy for {n} is not the copy for {}: {:?} {:?}", NAMES[0], all[0].kinds(), o.kinds());
    }
    all
}

fn page_of(content: &str) -> Vec<u8> {
    let mut m = Maker::new();
    m.page(content, Dictionary::new());
    m.save(Dictionary::new())
}

#[test]
fn a_number_that_readers_take_in_two_ways_makes_a_picture() {
    for number in ["4294967396", "-4294967196", "20000000"] {
        let mut m = Maker::new();
        let p = m.photo();
        let back: f64 = 100.0 - number.parse::<f64>().unwrap();
        let content = format!("BT /F1 12 Tf 72 700 Td (The Philby paper) Tj ET q 1 0 0 1 {number} 400 cm 1 0 0 1 {back} 0 cm 100 0 0 100 0 0 cm /I Do Q");
        m.page(&content, dictionary! {"XObject" => dictionary! {"I" => p}});
        let x = 72.0 + hw("The ", 12.0);
        let page = crate::clean::CoverPage { page: 0, rects: vec![frac(x, 697.5, x + hw("Philby", 12.0), 709.0)] };
        if let Ok(o) = try_whole_way("two-ways", &m.save(Dictionary::new()), vec![page], false) {
            assert!(o.is_picture(), "{number}: {:?}", o.kinds());
        }
    }
}

#[test]
fn a_place_that_cannot_be_worked_out_makes_a_picture() {
    let all = same_for_every_name("flat-place", |n| {
        let words = [("The", 0.0), ("report", hw("The ", 12.0)), ("by", hw("The report ", 12.0)), (n, hw(LEAD, 12.0)), ("was", hw(LEAD, 12.0) + hw(&format!("{n} "), 12.0))];
        let placed: String = words.iter().map(|(w, x)| format!("q 1 0 0 1 {:.3} 700 cm BT /F1 12 Tf 0 0 Td ({w}) Tj ET Q ", 72.0 + x)).collect();
        (page_of(&format!("q 0 0 0 0 100 100 cm Q {placed}")), name_box(n))
    });
    assert!(all.iter().all(Copy::is_picture), "{:?}", all[0].kinds());
}

#[test]
fn letters_that_are_stretched_sideways_make_a_picture() {
    let made = |n: &str, wide: f64| {
        let text = format!("{LEAD}{n} was sent to the bank");
        let t = wide / hw(&text, 12.0);
        let x = 72.0 + hw(LEAD, 12.0) * t;
        (page_of(&format!("BT /F1 12 Tf {t:.4} 0 0 1 72 700 Tm ({text}) Tj ET")), frac(x, 697.5, x + hw(n, 12.0) * t, 709.0))
    };
    let all = same_for_every_name("stretched", |n| made(n, 440.0));
    assert!(all.iter().all(Copy::is_picture), "{:?}", all[0].kinds());
    let (pdf, at) = made("Wu", hw(&format!("{LEAD}Wu was sent to the bank"), 12.0) * 1.002);
    assert!(whole_way("hardly-stretched", &pdf, vec![at]).is_text());
}

#[test]
fn a_state_that_is_set_for_every_covered_letter_leaves_no_count() {
    let all = same_for_every_name("states", |n| {
        let mut m = Maker::new();
        let state = m.add(dictionary! {"Type" => "ExtGState", "LW" => 1, "SA" => true});
        let mut x = 72.0 + hw(LEAD, 12.0);
        let mut content = format!("BT /F1 12 Tf 72 700 Td ({LEAD}) Tj ET ");
        for c in n.chars() {
            content += &format!("/G1 gs BT /F1 12 Tf {x:.3} 700 Td ({c}) Tj ET ");
            x += hw(&c.to_string(), 12.0);
        }
        content += &format!("BT /F1 12 Tf {x:.3} 700 Td ( was sent) Tj ET 72 500 m 300 500 l S");
        m.page(&content, dictionary! {"ExtGState" => dictionary! {"G1" => state}});
        (m.save(Dictionary::new()), name_box(n))
    });
    assert!(all.iter().all(Copy::is_text), "{:?}", all[0].kinds());
}

#[test]
fn a_mixed_state_and_the_instructions_around_it_draw_what_they_drew() {
    let mut m = Maker::new();
    let state = m.add(dictionary! {"Type" => "ExtGState", "LW" => 9, "LC" => 1, "D" => vec![vec![20.into(), 14.into()].into(), 0.into()], "SA" => true});
    let content = "BT /F1 12 Tf 72 700 Td (The Philby paper) Tj ET 2 w 72 600 m 300 600 l S q /G1 gs 72 560 m 300 560 l S 3 w 72 520 m 300 520 l S /G1 gs 72 480 m 300 480 l S Q 72 440 m 300 440 l S";
    m.page(content, dictionary! {"ExtGState" => dictionary! {"G1" => state}});
    let src = m.save(Dictionary::new());
    let x = 72.0 + hw("The ", 12.0);
    let o = whole_way("mixed-state", &src, vec![frac(x, 697.5, x + hw("Philby", 12.0), 709.0)]);
    assert!(o.is_text(), "{:?}", o.kinds());
    let (a, b) = (render_grey(&src, 0).unwrap(), render_grey(&o.pdf, 0).unwrap());
    let from = (a.0 * a.1 / 5) as usize;
    assert!(a.2[from..] == b.2[from..]);
}

#[test]
fn small_letters_beside_a_covered_name_move_with_its_line() {
    for (tag, size, up, gap) in [("raised", 7.0, 4.0, 0.0), ("lowered", 12.0, -7.0, 20.0)] {
        same_for_every_name(tag, |n| {
            let (a, x) = (format!("{LEAD}{n}"), end_of(n) + gap);
            let small = format!("BT /F1 {size} Tf {x:.3} {:.3} Td (1a) Tj ET", 700.0 + up);
            (page_of(&format!("BT /F1 12 Tf 72 700 Td ({a}) Tj ET {small}")), name_box(n))
        });
    }
    same_for_every_name("turned", |n| {
        let x = end_of(n) + 14.0;
        (page_of(&format!("BT /F1 12 Tf 72 700 Td ({LEAD}{n}) Tj 0 1 -1 0 {x:.3} 700 Tm (side) Tj ET")), name_box(n))
    });
}

#[test]
fn a_line_below_with_the_usual_distance_stays_a_line_of_its_own() {
    let src = page_of("BT /F1 12 Tf 72 700 Td (The Philby paper) Tj 0 -11 Td (and the line below it) Tj 0 -11 Td (and one more) Tj ET");
    let x = 72.0 + hw("The ", 12.0);
    let o = whole_way("close-lines", &src, vec![frac(x, 699.0, x + hw("Philby", 12.0), 707.0)]);
    assert!(o.is_text(), "{:?}", o.kinds());
    let text = pdfium_text(&o.pdf);
    assert!(text.contains("and the line below it") && text.contains("paper"), "{text}");
}

#[test]
fn a_row_of_equal_signs_beside_a_covered_name_goes_with_it() {
    let dots = |n: &str, sign: &str, from: f64, to: f64| sign.repeat(((to - from - hw(n, 12.0) - 6.0) / hw(sign, 12.0)) as usize);
    same_for_every_name("leader", |n| {
        let row = dots(n, ".", 72.0, 470.0);
        let other = ".".repeat(90);
        let content = format!(
            "BT /F1 12 Tf 72 700 Td ({n}) Tj {:.3} 0 Td ({row}) Tj {:.3} 0 Td (12) Tj ET BT /F1 12 Tf 72 680 Td (Introduction) Tj {:.3} 0 Td ({other}) Tj {:.3} 0 Td (14) Tj ET",
            398.0 - hw(&row, 12.0),
            hw(&row, 12.0),
            398.0 - hw(&other, 12.0),
            hw(&other, 12.0)
        );
        (page_of(&content), frac(72.0, 697.5, 72.0 + hw(n, 12.0), 709.0))
    });
    same_for_every_name("underscores", |n| {
        let row = dots(n, "_", 72.0 + hw("Name:  ", 12.0), 470.0);
        let x = 72.0 + hw("Name: ", 12.0);
        (page_of(&format!("BT /F1 12 Tf 72 700 Td (Name: {n} {row}) Tj ET")), frac(x, 697.5, x + hw(n, 12.0), 709.0))
    });
    same_for_every_name("spaces", |n| {
        let mut m = Maker::new();
        m.other = Some(m.doc.add_object(dictionary! {"Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Courier"}));
        let rows = [(680, "Dana            1200.00".to_string()), (660, "Mira            3400.00".to_string()), (700, format!("{n:16}5600.00"))];
        let content: String = rows.iter().map(|(y, t)| format!("BT /T3 10 Tf 72 {y} Td ({t}) Tj ET ")).collect();
        m.page(&content, Dictionary::new());
        (m.save(Dictionary::new()), frac(72.0, 697.5, 72.0 + 6.0 * n.len() as f64, 709.0))
    });
}

fn composite(m: &mut Maker, more: Dictionary, table: &str) -> ObjectId {
    let program = m.stream(Dictionary::new(), super::wordlike::program_of(super::fontcut::synthetic(128)));
    let about = m.add(dictionary! {
        "Type" => "FontDescriptor", "FontName" => "ABCDEF+Foo", "Flags" => 32, "FontBBox" => vec![0.into(), 0.into(), 1000.into(), 1000.into()],
        "ItalicAngle" => 0, "Ascent" => 800, "Descent" => -200, "CapHeight" => 700, "StemV" => 80, "FontFile2" => program,
    });
    let mut inner = dictionary! {"Type" => "Font", "Subtype" => "CIDFontType2", "BaseFont" => "ABCDEF+Foo", "CIDToGIDMap" => "Identity", "FontDescriptor" => about, "DW" => 600};
    inner.extend(&more);
    let inner = m.add(inner);
    let names = m.stream(Dictionary::new(), format!("begincmap\n{table}endcmap\n"));
    m.add(dictionary! {"Type" => "Font", "Subtype" => "Type0", "BaseFont" => "ABCDEF+Foo", "Encoding" => "Identity-H", "DescendantFonts" => vec![Object::Reference(inner)], "ToUnicode" => names})
}

fn codes(text: &str) -> String {
    text.bytes().map(|b| format!("{b:04X}")).collect()
}

const PLAIN: &str = "1 beginbfrange\n<0020> <007E> <0020>\nendbfrange\n";

#[test]
fn the_measures_for_writing_downwards_go_from_a_font_that_is_cut() {
    let mut m = Maker::new();
    let list: Vec<Object> =
        b"Philby".iter().flat_map(|b| [Object::Integer(*b as i64), vec![Object::Integer(-1000), Object::Integer(*b as i64), Object::Integer(880)].into()]).collect();
    m.other = Some(composite(&mut m, dictionary! {"DW2" => vec![880.into(), Object::Integer(-1000)], "W2" => list}, PLAIN));
    m.page(&format!("BT /T3 12 Tf 72 700 Td <{}> Tj ET", codes("the Philby paper")), Dictionary::new());
    let src = m.save(Dictionary::new());
    let o = whole_way("downwards", &src, vec![frac(72.0 + 4.0 * 7.2, 697.5, 72.0 + 10.0 * 7.2, 709.0)]);
    assert!(o.is_text(), "{:?}", o.kinds());
    for key in [&b"/W2"[..], b"/DW2"] {
        assert!(unpack(&src).windows(key.len()).any(|w| w == key));
        assert!(!unpack(&o.pdf).windows(key.len()).any(|w| w == key));
    }
}

#[test]
fn an_accent_goes_with_its_letter() {
    let mut m = Maker::new();
    m.other = Some(composite(&mut m, Dictionary::new(), "1 beginbfrange\n<0020> <007D> <0020>\nendbfrange\n1 beginbfchar\n<007E> <0301>\nendbfchar\n"));
    m.page(&format!("BT /T3 12 Tf 72 700 Td <{}> Tj ET", codes("the Jose~ paper")), Dictionary::new());
    let src = m.save(Dictionary::new());
    assert!(pdfium_text(&src).contains('\u{301}'));
    let o = whole_way("accent", &src, vec![frac(72.0 + 4.0 * 7.2, 697.5, 72.0 + 8.0 * 7.2 - 0.4, 709.0)]);
    let text = pdfium_text(&o.pdf);
    assert!(o.is_text() && text.contains("paper") && !text.contains('\u{301}'), "{text}");
}

fn bytes(hex: &str) -> Vec<u8> {
    (0..hex.len() / 2).map(|k| u8::from_str_radix(&hex[2 * k..2 * k + 2], 16).unwrap()).collect()
}

const SHAPES: &str = "000000000000000000002e000003fffdff02fefefe00000003000000034a7d8291f7559140f254b69a5a8b54b29e6b7da6d4aeca72397fffac";
const FIRST: &str = "00000001300001000000130000004000000020000000000000000000000000000002062000010000001f00000040000000200000000000000000000010000000039eff6b63379fffac";
const SECOND: &str = "00000001300001000000130000004000000020000000000000000000000000000002062000010000001f00000040000000200000000000000000000010000000039eff6608a07fffac";

#[test]
fn a_list_of_letter_shapes_that_scans_share_goes_when_one_of_them_is_cut() {
    let mut m = Maker::new();
    let shapes = m.stream(Dictionary::new(), bytes(SHAPES));
    for data in [FIRST, SECOND] {
        let scan = m.stream(
            dictionary! {
                "Type" => "XObject", "Subtype" => "Image", "Width" => 64, "Height" => 32, "BitsPerComponent" => 1, "ColorSpace" => "DeviceGray",
                "Filter" => "JBIG2Decode", "DecodeParms" => dictionary! {"JBIG2Globals" => shapes},
            },
            bytes(data),
        );
        m.page("q 256 0 0 128 100 400 cm /I Do Q", dictionary! {"XObject" => dictionary! {"I" => scan}});
    }
    let src = m.save(Dictionary::new());
    let left = |pdf: &[u8]| Document::load_mem(pdf).unwrap().objects.values().filter(|o| o.as_stream().is_ok_and(|s| s.content == bytes(SHAPES))).count();
    assert_eq!(left(&src), 1);
    let o = whole_way("shared-shapes", &src, vec![frac(128.0, 440.0, 168.0, 490.0)]);
    assert!(o.is_text(), "{:?}", o.kinds());
    assert_eq!(left(&o.pdf), 0);
    assert!(render_grey(&src, 1).unwrap().2 == render_grey(&o.pdf, 1).unwrap().2);
    let pages = vec![crate::clean::CoverPage { page: 0, rects: vec![frac(128.0, 440.0, 168.0, 490.0)] }];
    let c = super::beside::try_way("shared-shapes-picture", &src, pages, false, false).unwrap();
    assert_eq!(c.kinds().len(), 1, "{:?}", c.kinds());
    assert_eq!(left(&c.pdf), 0);
    assert!(render_grey(&src, 1).unwrap().2 == render_grey(&c.pdf, 1).unwrap().2);
}

#[test]
fn a_refusal_is_a_sentence_without_the_words_of_a_program() {
    let page = || vec![crate::clean::CoverPage { page: 0, rects: vec![[0.1, 0.1, 0.2, 0.1]] }];
    let whole = page_of("BT /F1 12 Tf 72 700 Td (The Philby paper) Tj ET");
    let mut torn = whole.clone();
    torn.truncate(60);
    let mut lost = Document::load_mem(&whole).unwrap();
    let id = *lost.get_pages().values().next().unwrap();
    lost.get_dictionary_mut(id).unwrap().set("Type", "Template");
    let mut other = Vec::new();
    lost.save_to(&mut other).unwrap();
    let mut thin = Document::load_mem(&whole).unwrap();
    let id = *thin.get_pages().values().next().unwrap();
    thin.get_dictionary_mut(id).unwrap().set("CropBox", vec![700.into(), 900.into(), 900.into(), 1000.into()]);
    let mut flat = Vec::new();
    thin.save_to(&mut flat).unwrap();
    for pdf in [torn, other, flat, b"no such file".to_vec()] {
        let Err(e) = try_whole_way("sentence", &pdf, page(), false) else { continue };
        let said = format!("{e:#}");
        assert!(!["Pdfium", "Error", "(", "::", "{"].iter().any(|w| said.contains(w)) || said.contains("(its index of objects is incomplete)"), "{said}");
    }
}

#[test]
fn a_list_of_pages_that_calls_itself_a_page_is_refused() {
    let whole = page_of("BT /F1 12 Tf 72 700 Td (The Philby paper) Tj ET");
    let read = |kind: Option<&str>| {
        let mut doc = Document::load_mem(&whole).unwrap();
        let root = doc.catalog().unwrap().get(b"Pages").unwrap().as_reference().unwrap();
        let list = doc.get_dictionary_mut(root).unwrap();
        list.remove(b"Type");
        kind.into_iter().for_each(|k| list.set("Type", k));
        let mut pdf = Vec::new();
        doc.save_to(&mut pdf).unwrap();
        super::gate::same_reading(&pdf, &Document::load_mem(&pdf).unwrap()).is_ok()
    };
    assert_eq!([Some("Pages"), None, Some("Page"), Some("Foo")].map(read), [true, true, false, false]);
}

#[test]
fn the_notes_inside_a_jpeg_2000_picture_go() {
    let part = |kind: &str, data: &[u8]| [&(8 + data.len() as u32).to_be_bytes()[..], kind.as_bytes(), data].concat();
    let head = [part("jP  ", &[13, 10, 0x87, 10]), part("ftyp", b"jp2 \0\0\0\0jp2 ")].concat();
    let pixels = part("jp2c", b"the dots of the picture");
    let mut m = Maker::new();
    let photo = m.stream(
        dictionary! {"Type" => "XObject", "Subtype" => "Image", "Width" => 8, "Height" => 8, "Filter" => "JPXDecode"},
        [&head[..], &part("xml ", b"<a>Zanzibarov</a>"), &pixels].concat(),
    );
    m.page("BT /F1 12 Tf 72 700 Td (The Zanzibarov paper) Tj ET", Dictionary::new());
    m.page("q 90 0 0 90 100 400 cm /I Do Q", dictionary! {"XObject" => dictionary! {"I" => photo}});
    let x = 72.0 + hw("The ", 12.0);
    let o = whole_way("notes-in-picture", &m.save(Dictionary::new()), vec![frac(x, 697.5, x + hw("Zanzibarov", 12.0), 709.0)]);
    let left: Vec<Vec<u8>> =
        Document::load_mem(&o.pdf).unwrap().objects.values().filter_map(|o| o.as_stream().ok()).filter(|s| s.content.starts_with(&head[..8])).map(|s| s.content.clone()).collect();
    assert_eq!(left, vec![[&head[..], &pixels].concat()]);
}
