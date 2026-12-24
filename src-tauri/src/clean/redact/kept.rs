use super::beside::{try_way, Copy, Maker, NAME};
use super::shared::{all_right, form_of, four, look_of, over_word, say, xobject, Look, OTHER};
use super::tests::{hw, pdfium_text};
use super::*;
use crate::clean::CoverPage;
use lopdf::dictionary;

fn covered(tag: &str, pdf: &[u8], rects: Vec<[f64; 4]>) -> anyhow::Result<Copy> {
    static RUN: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let run = RUN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    try_way(&format!("{tag}-{run}"), pdf, vec![CoverPage { page: 0, rects }], false, false)
}

fn with_table(d: &[u8], tag: &[u8; 4], table: &[u8]) -> Vec<u8> {
    let n = u16::from_be_bytes([d[4], d[5]]) as usize;
    let mut tables: Vec<([u8; 4], Vec<u8>)> = (0..n)
        .map(|i| {
            let tag: [u8; 4] = d[12 + i * 16..16 + i * 16].try_into().unwrap();
            (tag, fontcut::sfnt_table(d, &tag).unwrap().to_vec())
        })
        .collect();
    tables.push((*tag, table.to_vec()));
    tables.sort_by_key(|t| t.0);
    let mut head = [&d[..4], &(tables.len() as u16).to_be_bytes(), &[0; 6]].concat();
    let mut body = Vec::new();
    for (tag, t) in &tables {
        head.extend([&tag[..], &[0; 4], &((12 + tables.len() * 16 + body.len()) as u32).to_be_bytes(), &(t.len() as u32).to_be_bytes()].concat());
        body.extend(t);
        body.resize(body.len().next_multiple_of(4), 0);
    }
    [head, body].concat()
}

fn name_table(id: u16, text: &str) -> Vec<u8> {
    let text: Vec<u8> = text.encode_utf16().flat_map(u16::to_be_bytes).collect();
    let numbers = [0u16, 1, 18, 3, 1, 1033, id, text.len() as u16, 0];
    [numbers.iter().flat_map(|v| v.to_be_bytes()).collect(), text].concat()
}

fn embedded(m: &mut Maker, program: Vec<u8>, letters: u32) -> ObjectId {
    let file = m.add(Stream::new(dictionary! {"Length1" => program.len() as i64}, program));
    let about = m.add(dictionary! {"Type" => "FontDescriptor", "FontName" => "Plain", "Flags" => 32, "FontBBox" => vec![0.into(), 0.into(), 1000.into(), 1000.into()], "ItalicAngle" => 0, "Ascent" => 800, "Descent" => -200, "CapHeight" => 700, "StemV" => 80, "FontFile2" => file});
    let widths = vec![Object::Integer(600); letters as usize - 31];
    m.add(dictionary! {"Type" => "Font", "Subtype" => "TrueType", "BaseFont" => "Plain", "Encoding" => "WinAnsiEncoding", "FontDescriptor" => about, "FirstChar" => 32, "LastChar" => letters as i64, "Widths" => widths})
}

fn with_font(m: &mut Maker, body: &str, font: ObjectId) {
    let page = m.page("", Dictionary::new());
    let body = m.stream(Dictionary::new(), body);
    let own = m.font;
    let d = m.doc.get_dictionary_mut(page).unwrap();
    d.set("Resources", dictionary! {"Font" => dictionary! {"G" => font, "F1" => own}});
    d.set("Contents", body);
}

#[test]
fn amounts_in_a_whole_font_do_not_stop_the_copy() {
    for amount in ["$10,000", "$1,000,000", "20000", "11111", "12/31/2026", "AAAAA"] {
        let mut m = Maker::new();
        let loose: Vec<u8> = amount.bytes().filter(u8::is_ascii_alphanumeric).flat_map(|b| [0, b, 7]).collect();
        let program = with_table(&with_table(&wordlike::program(), b"kern", &loose), b"name", &name_table(5, "Version 1.10000 11111"));
        let font = embedded(&mut m, program, 126);
        with_font(&mut m, &format!("BT /G 12 Tf 100 400 Td ({amount}) Tj ET"), font);
        with_font(&mut m, "BT /G 12 Tf 72 140 Td (Karl) Tj ET", font);
        let c = covered("amounts", &m.save(Dictionary::new()), over_word("WWWWWWWWWW")).unwrap_or_else(|e| panic!("{amount}: {e}"));
        assert_eq!(look_of(&c, 2), Look::Text, "{amount}: {:?}", c.kinds());
        assert!(pdfium_text(&c.pdf).contains("Karl"));
    }
}

#[test]
fn a_font_that_stays_whole_is_searched_where_names_stand() {
    let glyphs = |name: &str| [&[0, 2, 0, 0][..], &[0; 28], &[0, 1, 1, 2, name.len() as u8], name.as_bytes()].concat();
    for (tag, table, word, look) in [
        (b"name", name_table(4, &format!("{NAME} Sans")), NAME, Look::Picture),
        (b"name", name_table(0, &format!("Drawn by {NAME}")), NAME, Look::Picture),
        (b"post", glyphs(NAME), NAME, Look::Picture),
        (b"name", name_table(4, "Sans 10000"), "10,000", Look::Picture),
        (b"name", name_table(5, "Version 1.10000"), "10,000", Look::Text),
        (b"post", glyphs("glyph10000"), "10,000", Look::Text),
        (b"kern", b"1.0.0.0.0".to_vec(), "10,000", Look::Text),
    ] {
        let mut m = Maker::new();
        m.page(&say(word), Dictionary::new());
        let font = embedded(&mut m, with_table(&wordlike::program(), tag, &table), 255);
        with_font(&mut m, "BT /G 12 Tf 72 140 Td (Karl\\351) Tj ET", font);
        let c = covered("whole-font", &m.save(Dictionary::new()), over_word(word)).unwrap();
        assert_eq!(look_of(&c, 2), look, "{word} in {}: {:?}", String::from_utf8_lossy(tag), c.kinds());
    }
}

#[test]
fn a_stamp_that_draws_without_end_is_refused_with_a_sentence() {
    for on in [0, 1] {
        let mut m = Maker::new();
        let mut look = form_of(&mut m, "0 0 m 1 1 l S", Dictionary::new());
        for _ in 0..7 {
            look = form_of(&mut m, &"/X Do ".repeat(12), xobject(look));
        }
        let pages = [m.page(&say(NAME), Dictionary::new()), m.page(OTHER, Dictionary::new())];
        let stamp = m.add(dictionary! {"Type" => "Annot", "Subtype" => "Stamp", "Rect" => four([10, 10, 60, 60]), "F" => 4, "AP" => dictionary! {"N" => look}});
        m.doc.get_dictionary_mut(pages[on]).unwrap().set("Annots", vec![stamp.into()]);
        let said = covered("endless-stamp", &m.save(Dictionary::new()), over_word(NAME)).err().map(|e| e.to_string()).unwrap_or_default();
        assert!(said.contains("too many drawing instructions"), "{on}: {said}");
    }
}

struct Own {
    order: Vec<char>,
    font: ObjectId,
}

impl Own {
    fn new(m: &mut Maker, letters: &str, named: impl Fn(usize, char) -> String, told: bool) -> Own {
        let mut order: Vec<char> = Vec::new();
        letters.chars().for_each(|c| {
            if !order.contains(&c) {
                order.push(c)
            }
        });
        let names = order.iter().enumerate().map(|(k, c)| Object::Name(named(k, *c).into_bytes()));
        let names: Vec<Object> = std::iter::once(Object::Integer(1)).chain(names).collect();
        let mut font = dictionary! {"Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica", "Encoding" => dictionary! {"Type" => "Encoding", "Differences" => names}};
        if told {
            let table: std::collections::BTreeMap<u32, String> = order.iter().enumerate().map(|(k, c)| (k as u32 + 1, format!("<{:04X}>", *c as u32))).collect();
            font.set("ToUnicode", m.stream(Dictionary::new(), fontcut::write_to_unicode(&table, 2)));
            font.set("FirstChar", 1);
            font.set("LastChar", order.len() as i64);
            font.set("Widths", order.iter().map(|c| Object::Real((hw(&c.to_string(), 1000.0) + 20.0) as _)).collect::<Vec<_>>());
            font.set("BaseFont", "OfficeSans");
            font.set("FontDescriptor", m.add(dictionary! {"Type" => "FontDescriptor", "FontName" => "OfficeSans", "Flags" => 32, "ItalicAngle" => 0, "Ascent" => 718, "Descent" => -207, "CapHeight" => 718, "StemV" => 88, "FontBBox" => four([-166, -225, 1000, 931])}));
        }
        let font = m.add(font);
        Own { order, font }
    }

    fn codes(&self, text: &str) -> String {
        text.chars().map(|c| format!("{:02X}", self.order.iter().position(|o| *o == c).unwrap() + 1)).collect()
    }
}

#[test]
fn a_font_outside_the_file_does_not_count_the_covered_letters() {
    const LINE: &str = "Karl met Mira on a hill";
    let made = |w: &str, named: fn(usize, char) -> String, told: bool| {
        let mut m = Maker::new();
        let own = Own::new(&mut m, &format!("{w}{LINE}"), named, told);
        with_font(&mut m, &format!("BT /G 12 Tf 100 400 Td <{}> Tj ET", own.codes(w)), own.font);
        with_font(&mut m, &format!("BT /G 12 Tf 5 Tw 72 140 Td <{}> Tj ET", own.codes(LINE)), own.font);
        (m.save(Dictionary::new()), over_word("WWWWWWWWWWWWWWW"))
    };
    all_right(&[
        ("outside-plain", Look::Text, &|w| made(w, plain_name_of, false)),
        ("outside-told", Look::Text, &|w| made(w, plain_name_of, true)),
        ("outside-counted", Look::Picture, &|w| made(w, |k, _| format!("g{k}"), true)),
    ]);
}

#[test]
fn a_font_outside_the_file_in_new_order_reads_and_looks_as_before() {
    let before: String = ('A'..='Z').chain('0'..='4').collect();
    let text = "wide words, wide spaces";
    let mut m = Maker::new();
    let own = Own::new(&mut m, &format!("{before} {text}"), plain_name_of, true);
    assert_eq!(own.codes(" "), "20");
    with_font(&mut m, &format!("BT /G 12 Tf 100 400 Td <{}> Tj ET", own.codes("SECRETS")), own.font);
    with_font(&mut m, &format!("BT /G 12 Tf 9 Tw 72 140 Td <{}> Tj ET", own.codes(text)), own.font);
    let src = m.save(Dictionary::new());
    let c = covered("outside-spaces", &src, over_word("WWWWWWWW")).unwrap();
    assert_eq!(look_of(&c, 2), Look::Text, "{:?}", c.kinds());
    assert!(pdfium_text(&c.pdf).contains(text), "{}", pdfium_text(&c.pdf));
    assert!(render_grey(&src, 1).unwrap().2 == render_grey(&c.pdf, 1).unwrap().2);
}

fn plain_name_of(_: usize, c: char) -> String {
    match c {
        ' ' => "space".into(),
        ',' => "comma".into(),
        '0'..='4' => ["zero", "one", "two", "three", "four"][c as usize - '0' as usize].into(),
        c => c.into(),
    }
}

#[test]
fn what_a_stopped_run_left_is_cleared_and_nothing_else() {
    const ENDED: u32 = 4_294_967_292;
    assert!(crate::naming::is_program_running(std::process::id()) && !crate::naming::is_program_running(ENDED));
    let root = crate::naming::temp_root();
    std::fs::create_dir_all(&root).unwrap();
    let mine = root.join(format!("{}-999999999.part", std::process::id()));
    let (old, other) = (root.join(format!("{ENDED}-7.part")), root.join("notes 7.part"));
    [&mine, &old, &other].iter().for_each(|p| std::fs::write(p, b"%PDF").unwrap());
    crate::naming::clear_left_behind();
    assert!(mine.exists() && other.exists() && !old.exists());
    [&mine, &other].iter().for_each(|p| std::fs::remove_file(p).unwrap());

    super::tests::engine();
    let dir = crate::testdir::TestDir::new("left-parts");
    let mut m = Maker::new();
    m.page(&say(NAME), Dictionary::new());
    let src = dir.join("a.pdf");
    std::fs::write(&src, m.save(Dictionary::new())).unwrap();
    let out = dir.join("b.pdf");
    let left = [format!(".b.pdf.{ENDED}-0.part"), format!(".b.pdf.{}-9.part", std::process::id()), ".b.pdf.mine.part".into(), format!(".c.pdf.{ENDED}-0.part")];
    left.iter().for_each(|n| std::fs::write(dir.join(n), b"%PDF").unwrap());
    redact_to_file(&src, &out, &[Request { page: 0, rects: over_word(NAME), whole_lines: false }], false).unwrap();
    let mut there: Vec<String> = std::fs::read_dir(&*dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    there.sort();
    let mut wanted = vec![left[1].clone(), left[2].clone(), left[3].clone(), "a.pdf".into(), "b.pdf".into()];
    wanted.sort();
    assert_eq!(there, wanted);
}

fn locked(pdf: &[u8]) -> Vec<u8> {
    let mut doc = Document::load_mem(pdf).unwrap();
    doc.trailer.set("ID", vec![Object::string_literal("0123456789abcdef"), Object::string_literal("0123456789abcdef")]);
    let how = lopdf::EncryptionVersion::V1 { document: &doc, owner_password: "owner", user_password: "", permissions: lopdf::Permissions::empty() };
    let state = lopdf::EncryptionState::try_from(how).unwrap();
    doc.encrypt(&state).unwrap();
    doc.reference_table.cross_reference_type = lopdf::xref::XrefType::CrossReferenceTable;
    let mut out = Vec::new();
    doc.save_to(&mut out).unwrap();
    out
}

#[test]
fn a_stamp_in_a_layer_that_is_switched_off_is_drawn_nowhere() {
    for (on_look, shut) in [(false, false), (true, false), (false, true)] {
        let mut m = Maker::new();
        let layer = m.add(dictionary! {"Type" => "OCG", "Name" => Object::string_literal("Draft")});
        let look = form_of(&mut m, "0 g 0 0 100 100 re f", Dictionary::new());
        let stamp = |m: &mut Maker, on: ObjectId, off: bool| {
            let look = if off && on_look {
                let mut s = m.doc.get_object(look).unwrap().as_stream().unwrap().clone();
                s.dict.set("OC", layer);
                m.add(s)
            } else {
                look
            };
            let mut d = dictionary! {"Type" => "Annot", "Subtype" => "Stamp", "Rect" => four([300, if off { 200 } else { 500 }, 912, if off { 992 } else { 1292 }]), "F" => 4, "AP" => dictionary! {"N" => look}};
            if off && !on_look {
                d.set("OC", layer);
            }
            let id = m.add(d);
            let list = m.doc.get_dictionary_mut(on).unwrap();
            let mut all = list.get(b"Annots").and_then(Object::as_array).cloned().unwrap_or_default();
            all.push(id.into());
            list.set("Annots", all);
        };
        let pages = [m.page(&say(NAME), Dictionary::new()), m.page(OTHER, Dictionary::new())];
        for p in pages {
            stamp(&mut m, p, true);
            stamp(&mut m, p, false);
        }
        let plan = dictionary! {"OCGs" => vec![layer.into()], "D" => dictionary! {"OFF" => vec![layer.into()]}};
        let src = m.save(dictionary! {"OCProperties" => plan});
        let c = covered("layer-stamp", &if shut { locked(&src) } else { src }, over_word(NAME)).unwrap();
        assert_eq!(look_of(&c, 2), Look::Text, "{:?}", c.kinds());
        for page in [0, 1] {
            let g = render_grey(&c.pdf, page).unwrap();
            let at = |x: f64, y: f64| g.2[((super::tests::H - y) / super::tests::H * g.1 as f64) as usize * g.0 as usize + (x / super::tests::W * g.0 as f64) as usize];
            assert_eq!((at(350.0, 250.0) > 200, at(350.0, 550.0) < 60), (true, true), "page {page}, layer on the look: {on_look}, locked: {shut}");
        }
        assert!(super::shared::told(&c).contains("layers that are switched off"));
    }
}

const INK: (usize, usize) = (480, 160);

fn ink(turn: f64, size: (usize, usize)) -> Vec<u8> {
    let mut wide = vec![255u8; INK.0 * INK.1];
    for k in 0..6000 {
        let t = k as f64 / 6000.0;
        let x = 20.0 + t * 430.0 + 18.0 * (t * 41.0 * turn).sin();
        let y = 80.0 + 34.0 * (t * 57.0 * turn).cos() + 24.0 * (t * 23.0 + turn).sin();
        for (dx, dy) in (0..36).map(|d| (d % 6, d / 6)) {
            wide[(y as usize + dy) * INK.0 + x as usize + dx] = 20;
        }
    }
    let part = |k: usize, to: usize, of: usize| (k * of / to)..((k + 1) * of / to).max(k * of / to + 1);
    (0..size.1)
        .flat_map(|y| (0..size.0).map(move |x| (x, y)))
        .map(|(x, y)| {
            let all: Vec<u32> = part(y, size.1, INK.1).flat_map(|v| part(x, size.0, INK.0).map(move |u| (u, v))).map(|(u, v)| wide[v * INK.0 + u] as u32).collect();
            (all.iter().sum::<u32>() / all.len() as u32) as u8
        })
        .collect()
}

fn grey(dots: Vec<u8>, size: (usize, usize)) -> Stream {
    let d = dictionary! {"Type" => "XObject", "Subtype" => "Image", "Width" => size.0 as i64, "Height" => size.1 as i64, "ColorSpace" => "DeviceGray", "BitsPerComponent" => 8};
    Stream::new(d, dots)
}

fn packed(mut s: Stream) -> Stream {
    s.compress().unwrap();
    s
}

const SIGNED: &str = "q 240 0 0 80 100 420 cm /X Do Q";

type Second<'a> = &'a dyn Fn(&mut Maker, ObjectId);

fn signed_twice(first: Stream, second: Second) -> Look {
    let mut m = Maker::new();
    let a = m.add(first);
    m.page(SIGNED, xobject(a));
    let p = m.page(OTHER, Dictionary::new());
    second(&mut m, p);
    look_of(&covered("signed-twice", &m.save(Dictionary::new()), vec![[100.0 / 612.0, 1.0 - 500.0 / 792.0, 240.0 / 612.0, 80.0 / 792.0]]).unwrap(), 2)
}

fn drawn_with(m: &mut Maker, page: ObjectId, text: &str, list: &str, lists: Dictionary) {
    let body = m.stream(Dictionary::new(), format!("{OTHER} {text}"));
    let d = m.doc.get_dictionary_mut(page).unwrap();
    d.set("Contents", body);
    d.get_mut(b"Resources").unwrap().as_dict_mut().unwrap().set(list, lists);
}

fn transparent(m: &mut Maker, mask: Stream) -> ObjectId {
    let mask = m.add(mask);
    let size = (30usize, 10usize);
    let mut base = grey(vec![40; size.0 * size.1], size);
    base.dict.set("SMask", mask);
    m.add(base)
}

fn turned(dots: Vec<u8>) -> Vec<u8> {
    dots.into_iter().map(|v| 255 - v).collect()
}

fn stencil(dots: &[u8]) -> Stream {
    let bits: Vec<u8> = dots.chunks(8).map(|c| c.iter().enumerate().fold(0, |a, (k, v)| a | (u8::from(*v > 128) << (7 - k)))).collect();
    Stream::new(dictionary! {"Type" => "XObject", "Subtype" => "Image", "Width" => INK.0 as i64, "Height" => INK.1 as i64, "ImageMask" => true, "BitsPerComponent" => 1}, bits)
}

#[test]
fn the_same_dots_packed_again_tie_a_page_wherever_they_stand() {
    let first = || grey(ink(1.0, INK), INK);
    let again = || packed(first());
    let ways: [(&str, Second); 7] = [
        ("page", &|m, p| {
            let b = m.add(again());
            drawn_with(m, p, SIGNED, "XObject", xobject(b).get(b"XObject").unwrap().as_dict().unwrap().clone());
        }),
        ("form", &|m, p| {
            let b = m.add(again());
            let f = form_of(m, SIGNED, xobject(b));
            drawn_with(m, p, "/F Do", "XObject", dictionary! {"F" => f});
        }),
        ("stamp", &|m, p| {
            let b = m.add(again());
            let f = form_of(m, "q 612 0 0 792 0 0 cm /B Do Q", dictionary! {"XObject" => dictionary! {"B" => b}});
            let a = m.add(dictionary! {"Type" => "Annot", "Subtype" => "Stamp", "Rect" => four([300, 500, 540, 580]), "F" => 4, "AP" => dictionary! {"N" => f}});
            m.doc.get_dictionary_mut(p).unwrap().set("Annots", vec![a.into()]);
        }),
        ("pattern", &|m, p| {
            let b = m.add(again());
            let d = dictionary! {"Type" => "Pattern", "PatternType" => 1, "PaintType" => 1, "TilingType" => 1, "BBox" => four([0, 0, 240, 80]), "XStep" => 240, "YStep" => 80, "Resources" => xobject(b)};
            let t = m.stream(d, "q 240 0 0 80 0 0 cm /X Do Q");
            drawn_with(m, p, "/Pattern cs /P scn 0 200 480 160 re f", "Pattern", dictionary! {"P" => t});
        }),
        ("soft-mask", &|m, p| {
            let b = m.add(again());
            let f = form_of(m, SIGNED, xobject(b));
            m.doc.get_object_mut(f).unwrap().as_stream_mut().unwrap().dict.set("Group", dictionary! {"S" => "Transparency", "CS" => "DeviceGray"});
            let g = dictionary! {"SMask" => dictionary! {"S" => "Luminosity", "G" => f}};
            drawn_with(m, p, "q /G gs 0 0 1 rg 100 420 240 80 re f Q", "ExtGState", dictionary! {"G" => g});
        }),
        ("mask", &|m, p| {
            let b = transparent(m, packed(grey(turned(ink(1.0, INK)), INK)));
            drawn_with(m, p, SIGNED, "XObject", dictionary! {"X" => b});
        }),
        ("letter", &|m, p| {
            let b = m.add(again());
            let one = m.stream(Dictionary::new(), "1000 0 0 0 1000 1000 d0 q 1000 0 0 333 0 0 cm /X Do Q");
            let font = m.add(dictionary! {
                "Type" => "Font", "Subtype" => "Type3", "FontBBox" => four([0, 0, 1000, 1000]), "FontMatrix" => vec![Object::Real(0.001), 0.into(), 0.into(), Object::Real(0.001), 0.into(), 0.into()],
                "FirstChar" => 65, "LastChar" => 65, "Widths" => vec![Object::Integer(1000)], "CharProcs" => dictionary! {"a" => one}, "Resources" => xobject(b),
                "Encoding" => dictionary! {"Type" => "Encoding", "Differences" => vec![Object::Integer(65), "a".into()]},
            });
            let body = m.stream(Dictionary::new(), "BT /T3 240 Tf 100 420 Td (A) Tj ET");
            let d = m.doc.get_dictionary_mut(p).unwrap();
            d.set("Contents", body);
            d.get_mut(b"Resources").unwrap().as_dict_mut().unwrap().set("Font", dictionary! {"T3" => font});
        }),
    ];
    let free: Vec<&str> = ways.iter().filter(|(_, second)| signed_twice(first(), second) != Look::Picture).map(|w| w.0).collect();
    assert!(free.is_empty(), "not recognised: {free:?}");
    let on_stencil = signed_twice(stencil(&ink(1.0, INK)), &|m, p| {
        let b = m.add(packed(stencil(&ink(1.0, INK))));
        drawn_with(m, p, SIGNED, "XObject", dictionary! {"X" => b});
    });
    assert_eq!(on_stencil, Look::Picture);
}

#[test]
fn a_covered_picture_ties_its_smaller_copies_and_no_other_picture() {
    let show = |second: Stream| {
        signed_twice(grey(ink(1.0, INK), INK), &|m, p| {
            let b = m.add(second.clone());
            drawn_with(m, p, SIGNED, "XObject", dictionary! {"X" => b});
        })
    };
    for size in [(432, 144), (240, 80), (173, 58), (120, 40)] {
        assert_eq!(show(grey(ink(1.0, size), size)), Look::Picture, "{size:?}");
        assert_eq!(show(grey(ink(1.0, size).into_iter().map(|v| 40 + v / 2).collect(), size)), Look::Picture, "{size:?}, paler");
    }
    for turn in [1.3, 0.7, 2.1] {
        for size in [INK, (240, 80)] {
            assert_eq!(show(grey(ink(turn, size), size)), Look::Text, "{turn} {size:?}");
        }
    }
    let small = (240, 80);
    let masked = signed_twice(grey(ink(1.0, INK), INK), &|m, p| {
        let b = transparent(m, grey(turned(ink(1.0, small)), small));
        drawn_with(m, p, SIGNED, "XObject", dictionary! {"X" => b});
    });
    assert_eq!(masked, Look::Picture);
}

fn pen(strokes: usize, bows: usize) -> String {
    let point = |k: usize, i: usize| (20.0 + k as f64 * 50.0 + 11.0 * ((k * 7 + i * 5) as f64).sin(), 40.0 + 24.0 * ((k * 3 + i * 11) as f64).cos());
    (0..strokes)
        .map(|k| {
            let curves: String = (0..bows)
                .map(|b| {
                    let p: Vec<String> = (1..4).map(|i| point(k, b * 3 + i)).map(|(x, y)| format!("{x:.3} {y:.3}")).collect();
                    format!("{} c ", p.join(" "))
                })
                .collect();
            let (x, y) = point(k, 0);
            format!("{x:.3} {y:.3} m {curves}S\n")
        })
        .collect()
}

fn outlines(word: &str) -> String {
    let shape = |c: char, x: i64| match c {
        'l' => format!("{x} 0 m {} 0 l {} 14 l {x} 14 l {x} 0 l f\n", x + 2, x + 2),
        'i' => format!("{x} 0 m {} 0 l {} 10 l {x} 10 l {x} 0 l {x} 12 m {} 12 l {} 14 l {x} 14 l {x} 12 l f\n", x + 2, x + 2, x + 2, x + 2),
        ' ' => "f\n".into(),
        c => {
            let k = c as i64 % 7;
            format!("{x} 0 m {} 0 l {} 6 {} 9 {} 10 c {} 12 {} 13 {x} {} c {} 9 {} 5 {x} 0 c f\n", x + 2, x + 2 + k, x + 3, x + 6, x + 5, x + k, 14 - k % 3, x + 1, x + k)
        }
    };
    word.chars().enumerate().map(|(k, c)| shape(c, k as i64 * 10)).collect()
}

fn chart(values: &[i64]) -> String {
    values.iter().enumerate().map(|(k, v)| format!("0.2 0.4 0.8 rg {} 0 30 {v} re f\n", k * 40)).collect()
}

fn drawing_twice(drawing: &str, other: &str) -> Look {
    let mut m = Maker::new();
    m.page(&format!("q 1 0 0 1 100 420 cm {drawing} Q {OTHER}"), Dictionary::new());
    m.page(&format!("{OTHER} q 1 0 0 1 100 200 cm {other} Q"), Dictionary::new());
    let c = covered("drawing-twice", &m.save(Dictionary::new()), vec![[95.0 / 612.0, 1.0 - 525.0 / 792.0, 250.0 / 612.0, 110.0 / 792.0]]).unwrap();
    look_of(&c, 2)
}

#[test]
fn a_covered_drawing_ties_the_pages_that_draw_it_again() {
    let drawings =
        [("four strokes", pen(4, 13)), ("three strokes", pen(3, 20)), ("one stroke", pen(1, 21)), ("letters", outlines("Phil Hill")), ("chart", chart(&[40, 95, 60, 90, 20, 77]))];
    let free: Vec<&str> = drawings.iter().filter(|(_, d)| drawing_twice(d, d) != Look::Picture).map(|d| d.0).collect();
    assert!(free.is_empty(), "not recognised: {free:?}");
    let other = [(pen(4, 13), pen(3, 20)), (outlines("Phil Hill"), outlines("Hilary Lil")), (chart(&[40, 95, 60, 90, 20, 77]), chart(&[50, 95, 61, 90, 21, 77]))];
    for (k, (a, b)) in other.iter().enumerate() {
        assert_eq!(drawing_twice(a, b), Look::Text, "{k}");
    }
}

#[test]
fn table_lines_frames_and_underlines_tie_nothing() {
    let level = |y: i64| format!("72 {y} m 540 {y} l ");
    let grid: String = (0..20).map(|k| level(300 + k * 20)).chain((0..14).map(|k| format!("{} 300 m {} 680 l ", 72 + k * 36, 72 + k * 36))).collect::<String>() + "S\n";
    let rows: String = (0..7).map(|k| format!("{}{}{}S\n", level(700 - k * 60), level(690 - k * 60), level(690 - k * 61))).collect();
    let cells: String =
        [90, 120, 60, 150].iter().scan(80, |x, w| Some((std::mem::replace(x, *x + w), w))).map(|(x, w)| format!("{x} 390 {w} 30 re S {x} 390 {w} 30 re S\n")).collect();
    let shades: String = [90, 120, 60, 150].iter().enumerate().map(|(k, w)| format!("0.9 g 80 {} {w} 30 re f 0 g\n", 390 + k * 30)).collect();
    let under: String = [60, 90, 40, 120, 77].iter().enumerate().map(|(k, w)| format!("100 {} {w} 0.6 re f\n", 398 + k * 30)).collect();
    let frame = "80 380 m 300 380 l 310 380 310 390 310 390 c 310 430 l 310 440 300 440 300 440 c 80 440 l 70 440 70 430 70 430 c 70 390 l 70 380 80 380 80 380 c S\n";
    for (name, drawn) in [("grid", grid.as_str()), ("rows", &rows), ("cells", &cells), ("shades", &shades), ("underlines", &under), ("frame", frame)] {
        let mut m = Maker::new();
        m.page(&format!("{drawn} {}", say(NAME)), Dictionary::new());
        m.page(&format!("{drawn} {OTHER}"), Dictionary::new());
        let c = covered("table-lines", &m.save(Dictionary::new()), over_word(NAME)).unwrap();
        assert_eq!(look_of(&c, 2), Look::Text, "{name}");
    }
}

#[test]
fn two_covered_words_of_one_box_have_one_bar() {
    let text = "Rosenberg Hill";
    for (way, set, side) in [("level", "1 0 0 1 100 400 Tm", 1usize), ("upright", "0 1 -1 0 300 300 Tm", 0)] {
        let mut m = Maker::new();
        m.page(&format!("BT /F1 12 Tf {set} ({text}) Tj ET"), Dictionary::new());
        let wide = hw(text, 12.0);
        let r = if side == 1 { [99.0, 402.0, 101.0 + wide, 406.0] } else { [294.0, 299.0, 298.0, 301.0 + wide] };
        let c = covered("one-bar", &m.save(Dictionary::new()), vec![frac_of(r)]).unwrap();
        let (w, _, dots) = render_grey(&c.pdf, 0).unwrap();
        let w = w as usize;
        let scale = w as f64 / 612.0;
        let from = (if side == 1 { r[0] } else { 792.0 - r[3] } * scale) as usize + 4;
        let to = (if side == 1 { r[2] } else { 792.0 - r[1] } * scale) as usize - 4;
        let near = if side == 1 { [792.0 - r[3] - 12.0, 792.0 - r[1] + 12.0] } else { [r[0] - 12.0, r[2] + 12.0] }.map(|v| (v * scale) as usize);
        let count = |k: usize| (near[0]..near[1]).filter(|j| dots[if side == 1 { j * w + k } else { k * w + j }] < 60).count();
        let all: std::collections::BTreeSet<usize> = (from..to).map(count).collect();
        assert_eq!(all.len(), 1, "{way}: the bar is not equally thick everywhere: {all:?}");
    }
}

fn frac_of(r: [f64; 4]) -> [f64; 4] {
    [r[0] / 612.0, 1.0 - r[3] / 792.0, (r[2] - r[0]) / 612.0, (r[3] - r[1]) / 792.0]
}
