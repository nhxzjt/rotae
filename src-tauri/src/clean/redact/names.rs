use super::beside::{try_whole_way, whole_way, Maker, NAME};
use super::tests::{frac, raw_has};
use super::*;
use crate::clean::{clean, CoverPage, Options};
use crate::testdir::TestDir;
use lopdf::dictionary;

const LINE: &str = "BT /F1 12 Tf 72 700 Td (Zanzibarov) Tj ET";

fn boxed() -> Vec<[f64; 4]> {
    vec![frac(70.0, 696.0, 140.0, 712.0)]
}

#[test]
fn descriptions_on_pages_without_a_box_go_too() {
    let mut m = Maker::new();
    m.page(LINE, Dictionary::new());
    let photo = m.photo();
    let list = m.add(dictionary! {"ActualText" => Object::string_literal("Zanzibarov once more")});
    let font = m.font;
    let form = m.stream(
        dictionary! {"Type" => "XObject", "Subtype" => "Form", "BBox" => vec![0.into(), 0.into(), 612.into(), 792.into()], "Resources" => dictionary! {"Font" => dictionary! {"F1" => font}}},
        "/Span << /E (Zanzibarov in a form) >> BDC BT /F1 12 Tf 72 250 Td (Mr Z.) Tj ET EMC",
    );
    m.page(
        "/Figure << /MCID 0 /Alt (Portrait of Zanzibarov) >> BDC q 240 0 0 120 100 400 cm /I Do Q EMC /Span /P1 BDC BT /F1 12 Tf 72 300 Td (The judge) Tj ET EMC /X1 Do",
        dictionary! {"XObject" => dictionary! {"I" => photo, "X1" => form}, "Properties" => dictionary! {"P1" => list}},
    );
    let src = m.save(Dictionary::new());
    let o = whole_way("descriptions", &src, boxed());
    assert!(o.is_text(), "{:?}", o.kinds());
    assert!(!raw_has(&o.pdf, NAME));
    assert!(super::tests::pdfium_text(&o.pdf).contains("The judge"));
    assert!(!o.done.covered.as_ref().unwrap().notes().iter().any(|n| n.contains("could be read")));
}

#[test]
fn a_page_that_cannot_be_read_is_named_in_the_result() {
    let mut m = Maker::new();
    m.page(LINE, Dictionary::new());
    let odd = m.page("BT /F1 12 Tf 72 300 Td (Dark) Tj ET", Dictionary::new());
    let mut doc = Document::load_mem(&m.save(Dictionary::new())).unwrap();
    let id = doc.get_dictionary(odd).unwrap().get(b"Contents").unwrap().as_reference().unwrap();
    doc.get_object_mut(odd).unwrap().as_dict_mut().unwrap().remove(b"Resources");
    let s = doc.get_object_mut(id).unwrap().as_stream_mut().unwrap();
    s.dict.set("Filter", "Unheard");
    s.set_content(b"/Figure << /Alt (Someone) >> BDC EMC".to_vec());
    let mut src = Vec::new();
    doc.save_to(&mut src).unwrap();
    let o = whole_way("dark-page", &src, boxed());
    let notes = o.done.covered.as_ref().unwrap().notes();
    assert!(notes.iter().any(|n| n.starts_with("Not everything on page(s) 2 could be read")), "{notes:?}");
}

#[test]
fn names_of_layers_do_not_stay() {
    for listed in [false, true] {
        let mut m = Maker::new();
        m.page(LINE, Dictionary::new());
        let layer = |m: &mut Maker, n: &str| {
            m.add(dictionary! {"Type" => "OCG", "Name" => Object::string_literal(n), "Usage" => dictionary! {"CreatorInfo" => dictionary! {"Creator" => Object::string_literal("Zanzibarov Ltd")}}})
        };
        let (a, b, unused) = (layer(&mut m, "Layer Zanzibarov"), layer(&mut m, "Notes on Zanzibarov"), layer(&mut m, "Old Zanzibarov"));
        let set = m.add(dictionary! {"Type" => "OCMD", "OCGs" => vec![b.into()]});
        m.page(
            "/OC /M1 BDC BT /F1 12 Tf 72 300 Td (seen) Tj ET EMC /OC /M2 BDC BT /F1 12 Tf 72 280 Td (also seen) Tj ET EMC",
            dictionary! {"Properties" => dictionary! {"M1" => a, "M2" => set, "M3" => unused}},
        );
        let all: Vec<Object> = vec![a.into(), b.into(), unused.into()];
        let cat = if listed {
            dictionary! {"OCProperties" => dictionary! {"OCGs" => all.clone(), "D" => dictionary! {"ON" => all}}}
        } else {
            Dictionary::new()
        };
        let o = whole_way(&format!("layers-{listed}"), &m.save(cat), boxed());
        assert!(!raw_has(&o.pdf, NAME), "listed: {listed}");
        let text = super::tests::pdfium_text(&o.pdf);
        assert!(text.contains("seen") && text.contains("also seen"), "{text}");
    }
}

#[test]
fn a_page_without_its_type_is_trimmed_like_the_others() {
    let mut m = Maker::new();
    m.page(LINE, Dictionary::new());
    let bare = m.page("BT /F1 12 Tf 72 300 Td (seen) Tj ET", Dictionary::new());
    let mut doc = Document::load_mem(&m.save(Dictionary::new())).unwrap();
    let note = doc.add_object(dictionary! {"Type" => "Annot", "Subtype" => "Text", "Rect" => vec![500.into(), 700.into(), 520.into(), 720.into()], "Contents" => Object::string_literal("Zanzibarov lied")});
    let d = doc.get_object_mut(bare).unwrap().as_dict_mut().unwrap();
    d.remove(b"Type");
    d.set("Annots", vec![note.into()]);
    let mut src = Vec::new();
    doc.save_to(&mut src).unwrap();
    match try_whole_way("untyped", &src, vec![CoverPage { page: 0, rects: boxed() }], false) {
        Ok(o) => {
            assert!(!raw_has(&o.pdf, NAME));
            assert_eq!(Document::load_mem(&o.pdf).unwrap().get_pages().len(), 2, "a page was lost");
        }
        Err(e) => assert!(format!("{e:#}").contains("page"), "{e:#}"),
    }
}

fn warns(pdf: &[u8], name: &str) -> bool {
    let d = TestDir::new(&format!("warns-{name}"));
    let p = d.join("a.pdf");
    std::fs::write(&p, pdf).unwrap();
    let done = clean(&p, &Options::default()).unwrap();
    let has = |r: &crate::clean::Report| r.findings.iter().any(|x| x.label == "Text under drawn shapes");
    assert_eq!(has(&done.before), has(&done.after), "{name}");
    has(&done.before)
}

#[test]
fn a_covered_copy_is_not_said_to_hold_text_under_its_covers() {
    let mut m = Maker::new();
    m.page(LINE, Dictionary::new());
    let src = m.save(Dictionary::new());
    for (name, b) in [("word", boxed()), ("empty", vec![frac(300.0, 300.0, 400.0, 340.0)])] {
        let o = whole_way(&format!("said-{name}"), &src, b);
        assert!(o.is_text());
        assert!(!o.done.after.findings.iter().any(|x| x.label == "Text under drawn shapes"), "{name}: {:?}", o.done.after.findings.iter().map(|x| &x.detail).collect::<Vec<_>>());
    }
}

#[test]
fn text_that_lies_under_a_shape_is_still_named() {
    let page = |content: &str, res: Dictionary| {
        let mut m = Maker::new();
        m.page(content, res);
        m.save(Dictionary::new())
    };
    let half = || dictionary! {"ExtGState" => dictionary! {"G1" => dictionary! {"Type" => "ExtGState", "ca" => 0.4}}};
    assert!(warns(&page(&format!("{LINE} 0 g 70 696 70 16 re f"), Dictionary::new()), "bar"));
    assert!(warns(&page(&format!("{LINE} 1 g 60 690 m 160 690 l 160 716 l 60 716 l f"), Dictionary::new()), "white"));
    assert!(!warns(&page(&format!("{LINE} 0 g 70 600 70 16 re f"), Dictionary::new()), "below"));
    assert!(!warns(&page(&format!("{LINE} 0 g 60 690 300 1 re 60 716 300 1 re 60 690 1 26 re 359 690 1 26 re f"), Dictionary::new()), "frame"));
    assert!(!warns(&page(&format!("{LINE} q 1 1 0 rg /G1 gs 70 696 70 16 re f Q"), half()), "marker"));
    assert!(!warns(&page(&format!("0 g 70 696 70 16 re f 1 g {LINE}"), Dictionary::new()), "header"));
}
