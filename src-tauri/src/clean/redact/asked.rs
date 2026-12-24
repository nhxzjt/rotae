use super::beside::{try_way, Maker, NAME};
use super::find::{elsewhere, Found, Search};
use super::shared::{look_of, over_word, say, told, Look, OTHER};
use super::tests::{frac, hw};
use super::*;
use crate::clean::CoverPage;
use lopdf::dictionary;
use Look::{Picture, Text};

type Boxes = Vec<[f64; 4]>;

fn cover(pdf: &[u8], rects: Boxes) -> super::beside::Copy {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let name = format!("asked-{}", NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst));
    try_way(&name, pdf, vec![CoverPage { page: 0, rects }], false, false).unwrap()
}

fn wanted(pdf: &[u8], rects: Boxes) -> Found {
    let never = || false;
    elsewhere(pdf, &[CoverPage { page: 0, rects }], "a", &Search::new(&never)).unwrap()
}

fn offered(first: &str, rects: Boxes, second: &str) -> Vec<(String, usize)> {
    let mut m = Maker::new();
    m.page(first, Dictionary::new());
    m.page(second, Dictionary::new());
    let found = wanted(&m.save(Dictionary::new()), rects);
    found.groups.iter().map(|g| (g.word.clone(), g.places.iter().map(|p| p.rects.len()).sum())).collect()
}

fn line(text: &str) -> String {
    format!("BT /F1 12 Tf 72 500 Td ({text}) Tj ET")
}

fn two_lines(a: &str, b: &str) -> String {
    format!("BT /F1 12 Tf 72 500 Td ({a}) Tj 0 -14 Td ({b}) Tj ET")
}

fn one(word: &str, n: usize) -> Vec<(String, usize)> {
    vec![(word.to_string(), n)]
}

fn box_between(from: f64, low: f64, to: f64, high: f64) -> Boxes {
    vec![frac(from, low, to, high)]
}

fn wrong_boxes(word: &str) -> [(&'static str, Boxes); 5] {
    let end = 100.0 + hw(word, 12.0);
    [
        ("whole", box_between(99.0, 396.0, end + 1.0, 412.0)),
        ("low", box_between(99.0, 398.0, end + 1.0, 402.0)),
        ("high", box_between(99.0, 405.5, end + 1.0, 410.0)),
        ("late", box_between(100.0 + 0.6 * hw(&word[..1], 12.0), 396.0, end + 1.0, 412.0)),
        ("early", box_between(99.0, 396.0, end - 0.6 * hw(&word[word.len() - 1..], 12.0), 412.0)),
    ]
}

#[test]
fn a_box_that_sits_a_little_wrong_still_asks_for_the_whole_word() {
    for (how, rects) in wrong_boxes(NAME) {
        assert_eq!(offered(&say(NAME), rects, &line(&format!("Then {NAME} went home"))), one(NAME, 1), "{how}");
    }
}

#[test]
fn a_box_that_sits_a_little_wrong_still_finds_the_word_that_nobody_can_see() {
    for (how, rects) in wrong_boxes(NAME) {
        let mut m = Maker::new();
        m.page(&say(NAME), Dictionary::new());
        m.page(&format!("{OTHER} BT /F1 12 Tf -300 500 Td (Then {NAME} went home) Tj ET"), Dictionary::new());
        let c = cover(&m.save(Dictionary::new()), rects);
        assert_eq!(look_of(&c, 2), Picture, "{how}");
    }
}

fn second_looks(word: &str, second: &str) -> Look {
    let mut m = Maker::new();
    m.page(&say(word), Dictionary::new());
    m.page(&format!("{OTHER} {second}"), Dictionary::new());
    let c = cover(&m.save(Dictionary::new()), over_word(word));
    look_of(&c, 2)
}

#[test]
fn a_short_or_common_covered_word_that_nobody_can_see_makes_its_page_a_picture() {
    let off = |text: &str| format!("BT /F1 12 Tf -300 500 Td ({text}) Tj ET");
    let unpainted = |text: &str| format!("BT 3 Tr /F1 12 Tf 72 500 Td ({text}) Tj ET");
    let under_a_bar = |text: &str| format!("{} 0 g 60 490 300 24 re f", line(text));
    for (word, text) in [("cancer", "he has cancer now"), ("Li", "we met Li there"), ("95", "he gets 95 a day"), ("ab", "type ab here")] {
        assert_eq!(second_looks(word, &off(text)), Picture, "{word} off the page");
        assert_eq!(second_looks(word, &unpainted(text)), Picture, "{word} unpainted");
        assert_eq!(second_looks(word, &under_a_bar(text)), Picture, "{word} under a bar");
        assert_eq!(second_looks(word, &line(text)), Text, "{word} can be seen");
    }
}

#[test]
fn a_covered_word_split_at_a_line_end_is_found_where_nobody_can_see_it() {
    let split = "BT /F1 12 Tf -300 500 Td (then Zanzi-) Tj 0 -14 Td (barov went home) Tj ET";
    assert_eq!(second_looks(NAME, split), Picture);
}

#[test]
fn little_words_do_not_make_a_scan_with_a_text_layer_a_picture() {
    let layer = "BT 3 Tr /F1 12 Tf 72 500 Td (the end of the page and what the others said) Tj ET";
    for word in ["the", "of", "The", "and"] {
        assert_eq!(second_looks(word, layer), Text, "{word}");
    }
    assert_eq!(second_looks("others", layer), Picture);
}

fn with_inner_text(word: &str, inner: &str, masked: bool, fonts: impl Fn(&mut Maker) -> Object) -> Look {
    let mut m = Maker::new();
    m.page(&say(word), Dictionary::new());
    let font = fonts(&mut m);
    let mut inside = dictionary! {"BBox" => vec![0.into(), 0.into(), 612.into(), 792.into()], "Resources" => dictionary! {"Font" => dictionary! {"F1" => font}}};
    let write = format!("1 g BT /F1 12 Tf 80 330 Td ({inner}) Tj ET");
    if masked {
        inside.set("Type", "XObject");
        inside.set("Subtype", "Form");
        inside.set("Group", dictionary! {"S" => "Transparency", "CS" => "DeviceGray"});
        let g = m.stream(inside, write);
        let state = dictionary! {"SMask" => dictionary! {"S" => "Luminosity", "G" => g}};
        m.page(&format!("{OTHER} q /G gs 0 0 1 rg 72 300 400 100 re f Q"), dictionary! {"ExtGState" => dictionary! {"G" => state}});
    } else {
        for (k, v) in [("PatternType", 1), ("PaintType", 1), ("TilingType", 1), ("XStep", 612), ("YStep", 792)] {
            inside.set(k, v);
        }
        let p = m.stream(inside, write);
        m.page(&format!("{OTHER} /Pattern cs /P scn 72 300 400 100 re f"), dictionary! {"Pattern" => dictionary! {"P" => p}});
    }
    let c = cover(&m.save(Dictionary::new()), over_word(word));
    look_of(&c, 2)
}

#[test]
fn a_covered_word_inside_a_pattern_or_a_mask_makes_its_page_a_picture() {
    let known = |m: &mut Maker| Object::Reference(m.font);
    for masked in [false, true] {
        assert_eq!(with_inner_text(NAME, &format!("from {NAME} with"), masked, known), Picture, "mask {masked}");
        assert_eq!(with_inner_text(NAME, "from nobody with", masked, known), Text, "mask {masked}");
    }
}

#[test]
fn text_inside_a_pattern_or_a_mask_that_cannot_be_read_makes_its_page_a_picture() {
    let nameless = |m: &mut Maker| {
        let codes: Vec<Object> = std::iter::once(65.into()).chain((0..26).map(|k| Object::Name(format!("q{k}").into_bytes()))).collect();
        Object::Dictionary(dictionary! {"Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Nameless", "FirstChar" => 65, "LastChar" => 90,
        "Widths" => vec![Object::Integer(600); 26], "Encoding" => dictionary! {"Type" => "Encoding", "Differences" => codes},
        "FontDescriptor" => { let d = dictionary! {"Type" => "FontDescriptor", "FontName" => "Nameless", "Flags" => 4, "FontBBox" => vec![0.into(), 0.into(), 1000.into(), 1000.into()], "ItalicAngle" => 0, "Ascent" => 700, "Descent" => -200, "CapHeight" => 700, "StemV" => 80}; m.add(d) }})
    };
    for masked in [false, true] {
        assert_eq!(with_inner_text(NAME, "QWERTZ", masked, nameless), Picture, "mask {masked}");
    }
}

#[test]
fn the_offer_finds_a_covered_word_however_it_is_written() {
    type Case = (&'static str, String, Vec<(String, usize)>);
    let cases: [Case; 14] = [
        (NAME, line("Page two names ZANZIBAROV and Zanzibarov"), one(NAME, 2)),
        ("cancer", line("he has cancer, said the doctor"), one("cancer", 1)),
        ("Li", line("we met Li there, in lithium light, li"), one("Li", 1)),
        ("95", line("he gets 95 a day, not 195 or 9500"), one("95", 1)),
        ("ab", line("type ab here"), vec![]),
        ("the", line("the end of the page"), vec![]),
        (NAME, two_lines("we met the old Mr. Zanzi-", "barov there and went home"), one(NAME, 2)),
        (NAME, line("The Zanzibarovs came, MrZanzibarov too, in Zanzibarov's car"), one(NAME, 3)),
        ("Zanzibarovs", line("Then Zanzibarov came"), one("Zanzibarovs", 1)),
        (NAME, line("write to helenzanzibarov@example.com"), one(NAME, 1)),
        ("Alpha", line("the alphabet and Alpha"), one("Alpha", 1)),
        ("$10,000", line("in all 10,000 or 10.000 or 10000, but not 1,000 or 100,000"), one("10,000", 3)),
        ("Helen Q. Ray", line("signed by Helen Q. Ray, with Helen"), vec![("Helen Q. Ray".into(), 1), ("Helen".into(), 1)]),
        ("123-45-6789", line("number 123-45-6789 or 123456789 and 6789"), one("123-45-6789", 2)),
    ];
    for (word, second, found) in cases {
        assert_eq!(offered(&say(word), over_word(word), &second), found, "{word} in {second}");
    }
}

#[test]
fn a_little_word_that_is_a_name_is_asked_for_as_a_name() {
    let first = |before: &str, word: &str| (format!("BT /F1 12 Tf {} 400 Td ({before}) Tj ({word}) Tj ET", 100.0 - hw(before, 12.0)), over_word(word));
    let (name, rects) = first("Dear Mrs. ", "An");
    assert_eq!(offered(&name, rects, &line("We met An on an island")), one("An", 1));
    let (article, rects) = first("It ended. ", "An");
    assert_eq!(offered(&article, rects, &line("We met An on an island")), vec![]);
}

fn in_any_script(first: &str, covered: std::ops::Range<usize>, second: &str) -> Found {
    let mut m = Maker::new();
    let signs: Vec<char> = first.chars().chain(second.chars()).collect::<std::collections::BTreeSet<_>>().into_iter().collect();
    let code = |c: char| 33 + signs.iter().position(|s| *s == c).unwrap();
    let meaning: String = signs.iter().map(|c| format!("<{:02X}> <{:04X}>\n", code(*c), *c as u32)).collect();
    let map = format!("/CIDInit /ProcSet findresource begin 12 dict begin begincmap /CMapName /M def /CMapType 2 def 1 begincodespacerange <00> <FF> endcodespacerange {} beginbfchar\n{meaning}endbfchar endcmap end end", signs.len());
    let map = m.stream(Dictionary::new(), map);
    m.font = m.add(dictionary! {"Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica", "FirstChar" => 33, "LastChar" => 126, "Widths" => vec![Object::Integer(600); 94], "ToUnicode" => map});
    let shown = |text: &str| format!("BT /F1 10 Tf 100 400 Td <{}> Tj ET", text.chars().map(|c| format!("{:02X}", code(c))).collect::<String>());
    m.page(&shown(first), Dictionary::new());
    m.page(&shown(second), Dictionary::new());
    wanted(&m.save(Dictionary::new()), box_between(100.5 + 6.0 * covered.start as f64, 396.0, 99.5 + 6.0 * covered.end as f64, 410.0))
}

#[test]
fn chinese_in_running_text_and_every_way_of_writing_vietnamese_marks_are_found() {
    let cases = [
        (
            "\u{6211}\u{6628}\u{5929}\u{89c1}\u{5230}\u{738b}\u{5c0f}\u{660e}\u{5148}\u{751f}",
            5..8,
            "\u{738b}\u{5c0f}\u{660e}\u{5df2}\u{7ecf}\u{79bb}\u{5f00}\u{516c}\u{53f8}",
            "\u{738b}\u{5c0f}\u{660e}",
        ),
        ("g\u{1eb7}p \u{f4}ng Nguy\u{1ec5}n h\u{f4}m nay", 8..14, "g\u{1eb7}p \u{f4}ng Nguye\u{302}\u{303}n, kh\u{f4}ng ph\u{1ea3}i Nguyen", "Nguy\u{1ec5}n"),
        ("b\u{e0} Ho\u{e0} \u{111}\u{1ebf}n", 3..6, "ch\u{1ecb} H\u{f2}a v\u{e0} Ho\u{e1}", "Ho\u{e0}"),
    ];
    for (first, covered, second, word) in cases {
        let found = in_any_script(first, covered, second);
        assert_eq!((found.count(), &found.words[..]), (1, &[word.to_string()][..]), "{first}: {found:?}");
    }
}

fn four(v: [i64; 4]) -> Object {
    v.iter().map(|v| Object::Integer(*v)).collect::<Vec<_>>().into()
}

fn with_look(m: &mut Maker, page: ObjectId, kind: &str, text: &str, low: i64) {
    let font = m.font;
    let look = m.stream(
        dictionary! {"Type" => "XObject", "Subtype" => "Form", "BBox" => four([0, 0, 300, 22]), "Resources" => dictionary! {"Font" => dictionary! {"F1" => font}}},
        format!("/Tx BMC q BT /F1 12 Tf 2 6 Td ({text}) Tj ET Q EMC"),
    );
    let mut note = dictionary! {"Type" => "Annot", "Subtype" => kind, "Rect" => four([72, low, 372, low + 22]), "F" => 4, "Contents" => Object::string_literal(text), "AP" => dictionary! {"N" => look}};
    if kind == "Widget" {
        note.set("FT", "Tx");
        note.set("V", Object::string_literal(text));
    }
    let note = m.add(note);
    m.doc.get_dictionary_mut(page).unwrap().set("Annots", vec![Object::Reference(note)]);
}

#[test]
fn fields_notes_and_stamps_are_looked_through_and_asked_about() {
    for kind in ["Widget", "FreeText", "Stamp"] {
        let mut m = Maker::new();
        let first = m.page(OTHER, Dictionary::new());
        with_look(&mut m, first, "Widget", &format!("Helen {NAME}"), 600);
        let second = m.page(OTHER, Dictionary::new());
        with_look(&mut m, second, kind, &format!("Helen {NAME}"), 500);
        m.page(&line(&format!("The applicant Helen {NAME} agrees")), Dictionary::new());
        let found = wanted(&m.save(Dictionary::new()), box_between(72.0, 600.0, 372.0, 622.0));
        assert_eq!(found.words, ["Helen", NAME], "{kind}");
        assert_eq!(found.groups.len(), 1, "{kind}: {found:?}");
        assert_eq!(found.groups[0].places.iter().map(|p| (p.page, p.rects.len())).collect::<Vec<_>>(), [(1, 1), (2, 1)], "{kind}");
    }
}

#[test]
fn a_place_that_is_offered_can_be_covered_as_it_is() {
    let mut m = Maker::new();
    m.page(&say(NAME), Dictionary::new());
    m.page(
        &format!(
            "{} {}",
            line(&format!("Then {NAME} went home")),
            "BT /F1 12 Tf 72 486 Td (and slept, tired of travelling) Tj ET BT /F1 12 Tf 72 514 Td (jumping, playing gently) Tj ET"
        ),
        Dictionary::new(),
    );
    let pdf = m.save(Dictionary::new());
    let place = wanted(&pdf, over_word(NAME)).groups[0].places[0].clone();
    assert_eq!(place.page, 1);
    let covered = words::covered(&[&pdf], &[(1, place.rects.clone())].into()).unwrap();
    assert_eq!(covered.labels, [NAME], "only the word itself lies under the place");
    let never = || false;
    let both = [CoverPage { page: 0, rects: over_word(NAME) }, place];
    assert_eq!(elsewhere(&pdf, &both, "a", &Search::new(&never)).unwrap().groups, vec![]);
}

#[test]
fn the_search_says_how_far_it_came() {
    let mut m = Maker::new();
    m.page(&say(NAME), Dictionary::new());
    m.page(OTHER, Dictionary::new());
    m.page("BT ET", Dictionary::new());
    let pdf = m.save(Dictionary::new());
    let found = wanted(&pdf, over_word(NAME));
    assert_eq!((found.count(), found.words.len(), found.read, found.pages, found.more), (0, 1, 3, 3, false));
    let asked = [CoverPage { page: 0, rects: over_word(NAME) }];
    let (never, always) = (|| false, || true);
    let late = elsewhere(&pdf, &asked, "a", &Search { clock: Clock::over(), stopped: &never }).unwrap_err().to_string();
    assert_eq!(late, "the search took longer than Clean allows");
    let stopped = elsewhere(&pdf, &asked, "a", &Search::new(&always)).unwrap_err().to_string();
    assert_eq!(stopped, "the search was stopped, because the areas changed");
}

#[test]
fn a_long_list_ends_and_says_so() {
    let mut m = Maker::new();
    m.page(&say(NAME), Dictionary::new());
    let many: String = (0..60).map(|k| format!("BT /F1 8 Tf 72 {} Td ({}) Tj ET ", 60 + 11 * k, [NAME; 10].join(" "))).collect();
    m.page(&many, Dictionary::new());
    m.page(&line(NAME), Dictionary::new());
    let found = wanted(&m.save(Dictionary::new()), over_word(NAME));
    assert!(found.more && found.count() >= 500 && found.read == 2, "{} {} {}", found.count(), found.more, found.read);
}

#[test]
fn a_file_name_that_holds_a_covered_word_is_told() {
    let mut m = Maker::new();
    m.page(&say(NAME), Dictionary::new());
    let pdf = m.save(Dictionary::new());
    let never = || false;
    let told = |name: &str| elsewhere(&pdf, &[CoverPage { page: 0, rects: over_word(NAME) }], name, &Search::new(&never)).unwrap().in_name;
    assert_eq!(told("contract_Zanzibarov_2024").as_deref(), Some(NAME));
    assert_eq!(told("ZANZIBAROV-contract").as_deref(), Some(NAME));
    assert_eq!(told("contract 2024"), None);
}

#[test]
fn the_same_drawn_thing_on_another_page_is_offered_where_it_shows() {
    let mut m = Maker::new();
    let photo = m.photo();
    let lists = || dictionary! {"XObject" => dictionary! {"I" => photo}};
    m.page("q 200 0 0 100 100 400 cm /I Do Q", lists());
    m.page("q 100 0 0 50 300 200 cm /I Do Q", lists());
    m.page(OTHER, Dictionary::new());
    m.page("q 200 0 0 100 100 400 cm /I Do Q 1 g 90 390 220 120 re f", lists());
    let found = wanted(&m.save(Dictionary::new()), box_between(150.0, 425.0, 200.0, 450.0));
    assert_eq!(found.words, Vec::<String>::new());
    assert_eq!(found.groups.len(), 1, "{found:?}");
    assert!(found.groups[0].again);
    let [place] = &found.groups[0].places[..] else { panic!("{found:?}") };
    let (is, should) = (place.rects[0], frac(325.0, 212.5, 350.0, 225.0));
    assert!(place.page == 1 && is.iter().zip(should).all(|(a, b)| (a - b).abs() < 0.002), "{is:?} {should:?}");
}

#[test]
fn a_file_that_covering_refuses_is_refused_by_the_search_at_once() {
    let mut m = Maker::new();
    let mut last = m.stream(dictionary! {"Type" => "XObject", "Subtype" => "Form", "BBox" => four([0, 0, 612, 792])}, "0 0 1 1 re f");
    for _ in 0..12 {
        let lists = dictionary! {"XObject" => dictionary! {"X" => last}};
        last = m.stream(dictionary! {"Type" => "XObject", "Subtype" => "Form", "BBox" => four([0, 0, 612, 792]), "Resources" => lists}, "/X Do ".repeat(10));
    }
    m.page("/X Do", dictionary! {"XObject" => dictionary! {"X" => last}});
    let pdf = m.save(Dictionary::new());
    let never = || false;
    let start = std::time::Instant::now();
    let refused = elsewhere(&pdf, &[CoverPage { page: 0, rects: over_word(NAME) }], "a", &Search::new(&never)).unwrap_err().to_string();
    assert!(start.elapsed().as_secs() < 20, "{:?}", start.elapsed());
    assert_eq!(refused, "this PDF has too many drawing instructions for Clean to cover parts of it safely, so no copy was made");
}

fn made_whole(pdf: &[u8], pages: Vec<CoverPage>) -> super::beside::Copy {
    let d = crate::testdir::TestDir::new(&format!("asked-every-{}", pages.len()));
    let src = d.join("a.pdf");
    std::fs::write(&src, pdf).unwrap();
    let done = crate::clean::clean(&src, &crate::clean::Options { pages, every_page: true, ..Default::default() }).unwrap();
    super::beside::Copy { pdf: std::fs::read(&done.output).unwrap(), done }
}

#[test]
fn every_page_becomes_a_picture_when_it_is_chosen() {
    let mut m = Maker::new();
    m.page(&say(NAME), Dictionary::new());
    m.page(&line("nothing private"), Dictionary::new());
    m.page(&line("nothing at all"), Dictionary::new());
    let pdf = m.save(Dictionary::new());
    for pages in [vec![CoverPage { page: 0, rects: over_word(NAME) }], vec![]] {
        let n = pages.len();
        let c = made_whole(&pdf, pages);
        assert!((1..=3).all(|p| look_of(&c, p) == Picture), "{:?}", c.kinds());
        assert_eq!(super::tests::pdfium_text(&c.pdf).trim(), "", "{n}");
        assert!(!super::tests::has(&super::tests::unpack(&c.pdf), b"/Font"), "{n}");
        let said = told(&c);
        assert!(said.contains(if n > 0 { "Page(s) 2, 3 became a picture: you chose" } else { "Page(s) 1, 2, 3 became a picture: you chose" }), "{said}");
    }
}

#[test]
fn a_page_that_shares_something_is_named_as_one_to_look_at() {
    let mut m = Maker::new();
    let photo = m.photo();
    let lists = || dictionary! {"XObject" => dictionary! {"I" => photo}};
    m.page("q 200 0 0 100 100 400 cm /I Do Q", lists());
    m.page("q 100 0 0 50 300 200 cm /I Do Q", lists());
    m.page(OTHER, Dictionary::new());
    let said = told(&cover(&m.save(Dictionary::new()), box_between(150.0, 425.0, 200.0, 450.0)));
    assert!(said.contains("Page(s) 2: what you covered may still be seen here, so look at this page in the copy and cover it there too"), "{said}");
    assert!(said.contains("so look at the other pages before you pass the copy on"), "{said}");
    let mut m = Maker::new();
    m.page(&say(NAME), Dictionary::new());
    let said = told(&cover(&m.save(Dictionary::new()), over_word(NAME)));
    assert!(!said.contains("may still be seen") && !said.contains("other pages"), "{said}");
}

#[test]
fn halves_of_a_word_that_are_read_apart_are_put_together() {
    let columns = "BT /F1 12 Tf 72 500 Td (Then Zanzi-) Tj 200 0 Td (another column) Tj -200 -14 Td (barov went home) Tj ET";
    assert_eq!(offered(&say(NAME), over_word(NAME), columns), one(NAME, 2));
    assert_eq!(second_looks(NAME, columns), Text);
    assert_eq!(second_looks(NAME, &columns.replace("72 500 Td", "-500 500 Td")), Picture);
    let apart = columns.replace("barov", "bar");
    assert_eq!(offered(&say(NAME), over_word(NAME), &apart), []);
    assert_eq!(second_looks(NAME, &apart.replace("72 500 Td", "-500 500 Td")), Text);
}

#[test]
fn a_place_off_the_page_is_not_offered_but_its_page_becomes_a_picture() {
    let off = format!("BT /F1 12 Tf -300 500 Td ({NAME}) Tj ET");
    assert_eq!(offered(&say(NAME), over_word(NAME), &off), []);
    assert_eq!(second_looks(NAME, &off), Picture);
}

#[test]
fn a_field_without_a_look_is_read_by_its_value() {
    let mut m = Maker::new();
    let mut fields = Vec::new();
    for low in [600, 500] {
        let page = m.page(OTHER, Dictionary::new());
        let field = m.add(dictionary! {"Type" => "Annot", "Subtype" => "Widget", "FT" => "Tx", "T" => Object::string_literal(format!("n{low}")), "V" => Object::string_literal(format!("Helen {NAME}")), "Rect" => four([72, low, 372, low + 22]), "F" => 4, "DA" => Object::string_literal("/F1 12 Tf 0 g")});
        m.doc.get_dictionary_mut(page).unwrap().set("Annots", vec![Object::Reference(field)]);
        fields.push(Object::Reference(field));
    }
    m.page(&line(&format!("The applicant Helen {NAME} agrees")), Dictionary::new());
    let font = m.font;
    let form =
        dictionary! {"Fields" => fields, "NeedAppearances" => true, "DA" => Object::string_literal("/F1 12 Tf 0 g"), "DR" => dictionary! {"Font" => dictionary! {"F1" => font}}};
    let found = wanted(&m.save(dictionary! {"AcroForm" => form}), box_between(72.0, 600.0, 372.0, 622.0));
    assert_eq!(found.words, ["Helen", NAME]);
    assert_eq!(found.groups.iter().flat_map(|g| &g.places).map(|p| (p.page, p.rects.len())).collect::<Vec<_>>(), [(1, 1), (2, 1)], "{found:?}");
}
