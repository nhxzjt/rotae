use super::beside::{try_way, Copy, Maker, NAME};
use super::shared::{look_of, over_word, rest_of, say, second_page, told, Look, OTHER, WORDS};
use super::tests::{engine, hw, pdfium_text, raw_has, H, W};
use super::*;
use crate::clean::CoverPage;
use lopdf::dictionary;

fn covered(tag: &str, pdf: &[u8], rects: Vec<[f64; 4]>, whole: bool) -> anyhow::Result<Copy> {
    try_way(tag, pdf, vec![CoverPage { page: 0, rects }], whole, false)
}

fn addresses(pdf: &[u8]) -> Vec<Vec<String>> {
    let doc = Document::load_mem(pdf).unwrap();
    let pages: Vec<ObjectId> = doc.get_pages().into_values().collect();
    let one = |a: &Object| {
        let d = lists::dict_of(&doc, a).unwrap();
        if let Ok(Object::Array(to)) = d.get(b"Dest") {
            return format!("page {} {:?}", pages.iter().position(|p| *p == to[0].as_reference().unwrap()).unwrap() + 1, &to[1..]);
        }
        String::from_utf8_lossy(d.get(b"A").unwrap().as_dict().unwrap().get(b"URI").unwrap().as_str().unwrap()).into_owned()
    };
    pages.iter().map(|p| doc.get_dictionary(*p).unwrap().get(b"Annots").map(|o| o.as_array().unwrap().iter().map(one).collect()).unwrap_or_default()).collect()
}

fn with_links(word: &str) -> (Vec<u8>, Vec<[f64; 4]>) {
    let mut m = Maker::new();
    let one = m.page(&say(word), Dictionary::new());
    let two = m.page(OTHER, Dictionary::new());
    let three = m.page(OTHER, Dictionary::new());
    let go = |s: &str, k: &str, v: Object| dictionary! {"S" => s, k => v};
    let text = |t: String| Object::String(t.into_bytes(), lopdf::StringFormat::Literal);
    let place = |p: ObjectId, y: f64| Object::Array(vec![p.into(), "XYZ".into(), 72.into(), Object::Real(y), Object::Null]);
    let mut link = |k: &str, v: Object, y: i64| {
        m.add(dictionary! {"Type" => "Annot", "Subtype" => "Link", "Rect" => vec![72.into(), y.into(), 200.into(), (y + 10).into()], "Border" => vec![0.into(), 0.into(), 0.into()], k => v}).into()
    };
    let coded: String = word.bytes().map(|b| format!("%{b:02X}")).collect();
    let on_two: Vec<Object> = vec![
        link("A", go("URI", "URI", text("https://example.org/report".into())).into(), 100),
        link("A", go("URI", "URI", text(format!("https://example.org/{coded}"))).into(), 120),
        link("A", go("GoTo", "D", text("third".into())).into(), 140),
        link("Dest", place(one, 400.0 + hw(word, 12.0)), 160),
    ];
    let on_one: Vec<Object> = vec![link("A", go("URI", "URI", text(format!("https://example.org/{word}"))).into(), 400)];
    let on_three: Vec<Object> = vec![link("Dest", place(two, 300.0), 100)];
    for (p, list) in [(one, on_one), (two, on_two), (three, on_three)] {
        m.doc.get_dictionary_mut(p).unwrap().set("Annots", list);
    }
    let names = dictionary! {"Dests" => dictionary! {"Names" => vec![text("third".into()), dictionary! {"D" => place(three, 500.0)}.into(), text(word.into()), place(one, 1.0)]}};
    (m.save(dictionary! {"Names" => names}), over_word(word))
}

#[test]
fn links_stay_on_the_pages_that_stay_text_and_say_nothing_of_the_word() {
    let mut rests = Vec::new();
    for word in WORDS {
        let (pdf, rects) = with_links(word);
        let c = covered("links", &pdf, rects, false).unwrap();
        let found = addresses(&c.pdf);
        assert_eq!(found[0], Vec::<String>::new());
        assert_eq!(found[1], ["https://example.org/report", "page 3 [/XYZ, 72, 500, Null]", "page 1 [/XYZ, Null, Null, Null]"], "{word}");
        assert_eq!(found[2], ["page 2 [/XYZ, 72, 300, Null]"]);
        let said = told(&c);
        assert!(said.contains("Page(s) 1: the links are gone") && said.contains("Page(s) 2: a link with a covered word in its address is gone"), "{said}");
        rests.push(rest_of(&c.pdf));
    }
    assert!(rests.windows(2).all(|w| w[0] == w[1]));
}

fn turned(rot: i64, along: bool) -> (Vec<u8>, [f64; 4]) {
    let quarter = if along { rot } else { (rot + 90) % 360 };
    let (m, at) = match quarter {
        90 => ([0, 1, -1, 0], [300.0 - 9.0, 300.0, 300.0 + 3.0, 300.0 + hw(NAME, 12.0)]),
        180 => ([-1, 0, 0, -1], [300.0 - hw(NAME, 12.0), 300.0 - 9.0, 300.0, 300.0 + 3.0]),
        270 => ([0, -1, 1, 0], [300.0 - 3.0, 300.0 - hw(NAME, 12.0), 300.0 + 9.0, 300.0]),
        _ => ([1, 0, 0, 1], [300.0, 300.0 - 3.0, 300.0 + hw(NAME, 12.0), 300.0 + 9.0]),
    };
    let mut doc = Maker::new();
    let p = doc.page(&format!("BT /F1 12 Tf {} {} {} {} 300 300 Tm ({NAME}) Tj ET 20 20 100 50 re f", m[0], m[1], m[2], m[3]), Dictionary::new());
    doc.doc.get_dictionary_mut(p).unwrap().set("Rotate", rot);
    let q = [[at[0], at[1]], [at[2], at[3]]].map(|[x, y]| match rot {
        90 => (y / H, x / W),
        180 => (1.0 - x / W, y / H),
        270 => (1.0 - y / H, 1.0 - x / W),
        _ => (x / W, 1.0 - y / H),
    });
    let (x0, y0, x1, y1) = (q[0].0.min(q[1].0), q[0].1.min(q[1].1), q[0].0.max(q[1].0), q[0].1.max(q[1].1));
    (doc.save(Dictionary::new()), [x0, y0, x1 - x0, y1 - y0])
}

#[test]
fn whole_lines_go_over_the_full_page_on_turned_pages_too() {
    engine();
    for rot in [0, 90, 180, 270] {
        for along in [true, false] {
            let (pdf, b) = turned(rot, along);
            let c = covered("turned", &pdf, vec![b], true).unwrap();
            let doc = Document::load_mem(&c.pdf).unwrap();
            let page = *doc.get_pages().values().next().unwrap();
            assert_eq!(rotation(&doc, page), Some(rot));
            let (was, now) = (render_grey(&pdf, 0).unwrap(), render_grey(&c.pdf, 0).unwrap());
            assert_eq!((was.0, was.1), (now.0, now.1));
            let (w, h) = (now.0 as usize, now.1 as usize);
            let (x, y) = (((b[0] + b[2] / 2.0) * w as f64) as usize, ((b[1] + b[3] / 2.0) * h as f64) as usize);
            let line: Vec<u8> = if along { now.2[y * w..(y + 1) * w].to_vec() } else { (0..h).map(|k| now.2[k * w + x]).collect() };
            assert!(line[1..line.len() - 1].iter().all(|v| *v < 40), "turn {rot}, along {along}: the bar does not go from edge to edge");
            let bar = if along { [0.0, b[1], 1.0, b[3]] } else { [b[0], 0.0, b[2], 1.0] };
            assert!(same_outside(&was, &now, &[bar]), "turn {rot}, along {along}: the rest looks different");
            assert!(!told(&c).contains("as wide as"));
        }
    }
}

#[test]
fn the_person_is_told_what_became_of_the_pages() {
    let (pdf, rects) = second_page(NAME, &format!("{OTHER} q 3 Tr BT /F1 10 Tf 72 500 Td (Copy of {NAME}) Tj ET Q"), &|_, _| {});
    let mut doc = Document::load_mem(&pdf).unwrap();
    doc.trailer.set("ID", vec![Object::string_literal("0123456789abcdef"), Object::string_literal("0123456789abcdef")]);
    let how = lopdf::EncryptionVersion::V1 { document: &doc, owner_password: "owner", user_password: "", permissions: lopdf::Permissions::empty() };
    let state = lopdf::EncryptionState::try_from(how).unwrap();
    doc.encrypt(&state).unwrap();
    doc.reference_table.cross_reference_type = lopdf::xref::XrefType::CrossReferenceTable;
    let mut locked = Vec::new();
    doc.save_to(&mut locked).unwrap();
    let c = covered("told", &locked, rects.clone(), false).unwrap();
    let said = told(&c);
    for part in [
        "Page(s) 1 became a picture: there is a box on it",
        "Page(s) 2 became a picture: a covered word stands on it where nobody can see it",
        "The words on a page that is a picture cannot be searched or copied any more",
        "A black bar is as wide as what it covers, so the space it takes shows; \"Cover whole lines\" hides that too",
        "The password against printing or copying is not in the copy",
    ] {
        assert!(said.contains(part), "{part} is missing in\n{said}");
    }
    let c = covered("told-open", &pdf, rects, true).unwrap();
    assert!(!told(&c).contains("password") && !told(&c).contains("as wide as"));
}

#[test]
fn a_page_without_colour_is_stored_small_and_without_loss() {
    engine();
    let mut m = Maker::new();
    m.page(&say(NAME), Dictionary::new());
    let grey = covered("grey", &m.save(Dictionary::new()), over_word(NAME), false).unwrap();
    let mut m = Maker::new();
    m.page(&format!("{} 1 0 0 rg 300 300 50 50 re f", say(NAME)), Dictionary::new());
    let colour = covered("colour", &m.save(Dictionary::new()), over_word(NAME), false).unwrap();
    let space = |c: &Copy| {
        let doc = Document::load_mem(&c.pdf).unwrap();
        let s = doc.objects.values().filter_map(|o| o.as_stream().ok()).find(|s| s.dict.has(b"Width")).unwrap().clone();
        assert_eq!(s.dict.get(b"Filter").unwrap().as_name().unwrap(), b"FlateDecode");
        String::from_utf8_lossy(s.dict.get(b"ColorSpace").unwrap().as_name().unwrap()).into_owned()
    };
    assert_eq!((space(&grey).as_str(), space(&colour).as_str()), ("DeviceGray", "DeviceRGB"));
    assert!(grey.pdf.len() < 40_000, "{}", grey.pdf.len());
}

#[test]
fn a_font_named_like_the_covered_word_loses_its_name() {
    let mut m = Maker::new();
    let name = format!("ABCDEF+{NAME}Sans");
    let (program, own) = (wordlike::program(), m.doc.new_object_id());
    let file = m.add(Stream::new(dictionary! {"Length1" => program.len() as i64}, program));
    m.doc.objects.insert(own, dictionary! {"Type" => "FontDescriptor", "FontName" => name.as_str(), "Flags" => 32, "FontBBox" => vec![0.into(), 0.into(), 1000.into(), 1000.into()], "ItalicAngle" => 0, "Ascent" => 800, "Descent" => -200, "CapHeight" => 700, "StemV" => 80, "FontFile2" => file}.into());
    let f = m.add(dictionary! {"Type" => "Font", "Subtype" => "TrueType", "BaseFont" => name.as_str(), "Encoding" => "WinAnsiEncoding", "FontDescriptor" => own, "FirstChar" => 32, "LastChar" => 126, "Widths" => vec![Object::Integer(600); 95]});
    m.page(&say(NAME), Dictionary::new());
    let p = m.page("", Dictionary::new());
    let body = m.stream(Dictionary::new(), "BT /G 12 Tf 72 140 Td (Karl) Tj ET");
    let d = m.doc.get_dictionary_mut(p).unwrap();
    d.set("Resources", dictionary! {"Font" => dictionary! {"G" => f}});
    d.set("Contents", body);
    let c = covered("named-font", &m.save(Dictionary::new()), over_word(NAME), false).unwrap();
    assert_eq!(look_of(&c, 2), Look::Text, "{:?}", c.kinds());
    assert!(!raw_has(&c.pdf, NAME) && pdfium_text(&c.pdf).contains("Karl"));
}

fn spoiled(fault: &'static str) -> Result<Copy> {
    let (pdf, rects) = with_links(NAME);
    FAULT.with(|f| f.set(fault));
    let c = covered("spoiled", &pdf, rects, false);
    FAULT.with(|f| f.set(""));
    c
}

#[test]
fn the_last_gate_refuses_a_copy_that_was_spoiled() {
    for (fault, why) in [
        ("spoil_text", "was not one picture"),
        ("spoil_more", "was not one picture"),
        ("spoil_old", "something that no page shows"),
        ("spoil_turn", "turned in another way"),
        ("spoil_size", "did not have the size"),
        ("spoil_bare", "a box"),
        ("spoil_note", "more than it should"),
        ("spoil_catalog", "more about itself"),
    ] {
        let said = spoiled(fault).err().map(|e| e.to_string()).unwrap_or_default();
        assert!(said.contains(why), "{fault} was not seen: {said}");
    }
    for fault in ["spoil_look", "spoil_links"] {
        let c = spoiled(fault).unwrap();
        assert_eq!(look_of(&c, 2), Look::Picture, "{fault} was not seen");
    }
    let c = spoiled("").unwrap();
    assert_eq!((look_of(&c, 1), look_of(&c, 2), look_of(&c, 3)), (Look::Picture, Look::Text, Look::Text));
}

pub(super) fn spoil(doc: &mut Document) {
    let fault = FAULT.with(|f| f.get());
    if !fault.starts_with("spoil_") || fault == "spoil_bare" {
        return;
    }
    let pages: Vec<ObjectId> = doc.get_pages().into_values().collect();
    let text = pages.iter().copied().find(|p| !lists::fonts_of(doc, *p).is_empty());
    if text.is_none() {
        return;
    }
    let nothing = doc.add_object(Stream::new(Dictionary::new(), if fault == "spoil_text" { b"0 0 m 9 9 l S".to_vec() } else { Vec::new() }));
    let first = doc.get_dictionary(pages[0]).unwrap().get(b"Contents").unwrap().clone();
    let note = Object::Dictionary(
        dictionary! {"Type" => "Annot", "Subtype" => "Text", "Rect" => vec![1.into(), 1.into(), 9.into(), 9.into()], "Contents" => Object::string_literal("a note")},
    );
    if matches!(fault, "spoil_turn" | "spoil_size" | "spoil_note" | "spoil_links") {
        doc.objects.remove(&nothing);
    }
    let links = text.and_then(|p| doc.get_dictionary(p).ok()?.get(b"Annots").ok()?.as_array().ok().cloned()).unwrap_or_default();
    if fault == "spoil_links" {
        links.iter().for_each(|l| drop(doc.objects.remove(&l.as_reference().unwrap())));
    }
    if fault == "spoil_look" {
        let old = text.and_then(|p| doc.get_dictionary(p).ok()?.get(b"Contents").ok()?.as_reference().ok()).unwrap();
        doc.objects.remove(&old);
    }
    let mut set = |p: Option<ObjectId>, k: &str, v: Object| {
        if let Some(p) = p {
            doc.get_dictionary_mut(p).unwrap().set(k, v);
        }
    };
    match fault {
        "spoil_text" => set(Some(pages[0]), "Contents", vec![first, nothing.into()].into()),
        "spoil_more" => set(Some(pages[0]), "Old", nothing.into()),
        "spoil_turn" => set(text, "Rotate", 180.into()),
        "spoil_size" => set(text, "MediaBox", vec![0.into(), 0.into(), 612.into(), 700.into()].into()),
        "spoil_note" => set(text, "Annots", links.into_iter().chain([note]).collect::<Vec<_>>().into()),
        "spoil_look" => set(text, "Contents", nothing.into()),
        "spoil_links" => set(text, "Annots", Object::Array(Vec::new())),
        "spoil_catalog" => doc.catalog_mut().unwrap().set("Outlines", nothing),
        _ => {}
    }
}
