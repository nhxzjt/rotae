use super::beside::{try_way, Copy, Maker, NAME};
use super::tests::{frac, hw, raw_has};
use super::wordlike::{file, holds_outline, Kind2};
use super::*;
use crate::clean::CoverPage;
use lopdf::dictionary;

pub(super) const WORDS: [&str; 3] = ["Al", NAME, "Wolfgang Amadeus Q"];
pub(super) const OTHER: &str = "BT /F1 12 Tf 72 140 Td (Karl) Tj ET";
const SIDE: usize = 48;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Look {
    Text,
    Picture,
}
use Look::{Picture, Text};

pub(super) fn over_word(word: &str) -> Vec<[f64; 4]> {
    vec![frac(99.0, 396.0, 101.0 + hw(word, 12.0), 412.0)]
}

pub(super) fn over_picture() -> Vec<[f64; 4]> {
    vec![frac(95.0, 395.0, 345.0, 525.0)]
}

pub(super) fn say(word: &str) -> String {
    format!("BT /F1 12 Tf 100 400 Td ({word}) Tj ET")
}

fn away(drawn: &str) -> String {
    format!("q 10 10 20 20 re W n {drawn} Q {OTHER}")
}

fn dots(word: &str) -> Vec<u8> {
    let seed = word.bytes().fold(17usize, |a, b| a.wrapping_mul(31).wrapping_add(b as usize));
    (0..SIDE * SIDE).map(|k| (30 + seed.wrapping_mul((k / 5 + 1) * 13).wrapping_add(k * 7919) % 200) as u8).collect()
}

fn dots_left(pdf: &[u8], word: &str) -> usize {
    let all = super::tests::unpack(pdf);
    dots(word).chunks(SIDE).filter(|r| super::tests::has(&all, &r[4..SIDE - 4])).count()
}

pub(super) fn image(word: &str) -> Stream {
    Stream::new(
        dictionary! {"Type" => "XObject", "Subtype" => "Image", "Width" => SIDE as i64, "Height" => SIDE as i64, "ColorSpace" => "DeviceGray", "BitsPerComponent" => 8},
        dots(word),
    )
}

pub(super) fn four(v: [i64; 4]) -> Object {
    v.iter().map(|v| Object::Integer(*v)).collect::<Vec<_>>().into()
}

pub(super) fn form_of(m: &mut Maker, body: &str, lists: Dictionary) -> ObjectId {
    let mut res = lists;
    res.set("Font", dictionary! {"F1" => m.font});
    m.stream(dictionary! {"Type" => "XObject", "Subtype" => "Form", "BBox" => four([0, 0, 612, 792]), "Resources" => res}, body)
}

pub(super) fn xobject(id: ObjectId) -> Dictionary {
    dictionary! {"XObject" => dictionary! {"X" => id}}
}

fn contents(m: &mut Maker, page: ObjectId, parts: &[ObjectId]) {
    let parts: Vec<Object> = parts.iter().map(|p| (*p).into()).collect();
    m.doc.get_dictionary_mut(page).unwrap().set("Contents", parts);
}

pub(super) type Made = (Vec<u8>, Vec<[f64; 4]>);

pub(super) fn rest_of(pdf: &[u8]) -> Vec<u8> {
    let doc = Document::load_mem(pdf).unwrap();
    let mut out = Vec::new();
    for (id, o) in &doc.objects {
        let index = o.as_stream().is_ok_and(|s| s.dict.has(b"Type") && s.dict.get(b"Type").is_ok_and(|n| matches!(n.as_name(), Ok(b"XRef" | b"ObjStm"))));
        let burnt = o
            .as_stream()
            .is_ok_and(|s| s.dict.get(b"Subtype").is_ok_and(|n| n.as_name().ok() == Some(b"Image")) && s.dict.get(b"Width").and_then(|w| w.as_i64()).is_ok_and(|w| w > 1000));
        if index {
            continue;
        }
        if burnt {
            out.extend(format!("{id:?} the picture of a page\n").bytes());
            continue;
        }
        out.extend(format!("{id:?} {o:?}\n").bytes());
        if let Object::Stream(s) = o {
            out.extend(&s.content);
        }
    }
    out
}

pub(super) fn look_of(c: &Copy, page: usize) -> Look {
    match c.kinds().iter().find(|p| p.page == page).map(|p| &p.kind) {
        Some(Kind::Picture { .. }) => Picture,
        _ => Text,
    }
}

fn wrong_with(tag: &str, second: Look, make: &dyn Fn(&str) -> Made) -> Vec<String> {
    let mut wrong = Vec::new();
    let mut rests = Vec::new();
    for word in WORDS {
        let (pdf, rects) = make(word);
        let c = match try_way(&format!("{tag}-{}", word.len()), &pdf, vec![CoverPage { page: 0, rects }], false, false) {
            Ok(c) => c,
            Err(e) => {
                wrong.push(format!("{tag} {word}: refused, {e}"));
                continue;
            }
        };
        if look_of(&c, 1) != Picture {
            wrong.push(format!("{tag} {word}: the page with the box is not a picture"));
        }
        if look_of(&c, 2) != second {
            wrong.push(format!("{tag} {word}: page 2 should be {second:?}, {:?}", c.kinds()));
        }
        if word.len() > 4 && raw_has(&c.pdf, word) {
            wrong.push(format!("{tag} {word}: the word is in the file"));
        }
        if dots_left(&c.pdf, word) > 0 {
            wrong.push(format!("{tag} {word}: the picture is in the file"));
        }
        rests.push(rest_of(&c.pdf));
    }
    if rests.windows(2).any(|w| w[0] != w[1]) {
        wrong.push(format!("{tag}: the rest of the copies is not equal"));
    }
    wrong
}

pub(super) type Proof<'a> = (&'a str, Look, &'a dyn Fn(&str) -> Made);

pub(super) fn all_right(proofs: &[Proof]) {
    let wrong: Vec<String> = proofs.iter().flat_map(|(tag, second, make)| wrong_with(tag, *second, *make)).collect();
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

fn form_twice(word: &str, second: &str, same: bool, nested: bool) -> Made {
    let mut m = Maker::new();
    let form = |m: &mut Maker| {
        let f = form_of(m, &say(word), Dictionary::new());
        if nested {
            form_of(m, "q /X Do Q", xobject(f))
        } else {
            f
        }
    };
    let a = form(&mut m);
    let b = if same { a } else { form(&mut m) };
    m.page("/X Do", xobject(a));
    m.page(second, xobject(b));
    (m.save(Dictionary::new()), over_word(word))
}

#[test]
fn a_form_under_a_box_ties_the_pages_that_draw_it() {
    all_right(&[
        ("form-object", Picture, &|w| form_twice(w, &away("/X Do"), true, false)),
        ("form-bytes", Picture, &|w| form_twice(w, &away("/X Do"), false, false)),
        ("form-nested", Picture, &|w| form_twice(w, &away("/X Do"), true, true)),
        ("form-nested-bytes", Picture, &|w| form_twice(w, &away("/X Do"), false, true)),
        ("form-seen", Picture, &|w| form_twice(w, &format!("q 1 0 0 1 0 150 cm /X Do Q {OTHER}"), true, false)),
    ]);
}

#[test]
fn a_form_that_no_box_touches_ties_nothing() {
    all_right(&[
        ("form-header", Text, &|w| {
            let mut m = Maker::new();
            let logo = m.add(image("emblem"));
            let head = form_of(&mut m, "BT /F1 12 Tf 72 760 Td (The house of Mira) Tj ET q 40 0 0 40 500 740 cm /X Do Q 72 750 m 540 750 l S", xobject(logo));
            m.page(&format!("/X Do {}", say(w)), xobject(head));
            m.page(&format!("/X Do {OTHER}"), xobject(head));
            (m.save(Dictionary::new()), over_word(w))
        }),
        ("form-ground", Text, &|w| {
            let mut m = Maker::new();
            let head = form_of(&mut m, "0.9 g 0 0 612 792 re f 0 g 40 405 540 0.5 re f 72 750 m 540 750 l S BT /F1 12 Tf 72 760 Td (The house of Mira) Tj ET", Dictionary::new());
            m.page(&format!("/X Do {}", say(w)), xobject(head));
            m.page(&format!("/X Do {OTHER}"), xobject(head));
            (m.save(Dictionary::new()), over_word(w))
        }),
        ("form-bar", Picture, &|w| {
            let mut m = Maker::new();
            let body = format!("0 g 100 400 {} 8 re f", hw(w, 12.0));
            let (a, b) = (form_of(&mut m, &body, Dictionary::new()), form_of(&mut m, &body, Dictionary::new()));
            m.page("/X Do", xobject(a));
            m.page(&away("/X Do"), xobject(b));
            (m.save(Dictionary::new()), over_word(w))
        }),
    ]);
}

fn content_twice(word: &str, same: bool) -> Made {
    let mut m = Maker::new();
    let body = format!("{} {} {OTHER}", super::tests::FILLERS, say(word));
    let a = m.stream(Dictionary::new(), body.clone());
    let b = if same { a } else { m.stream(Dictionary::new(), body) };
    let (one, two) = (m.page("", Dictionary::new()), m.page("", Dictionary::new()));
    contents(&mut m, one, &[a]);
    contents(&mut m, two, &[b]);
    m.doc.get_dictionary_mut(two).unwrap().set("CropBox", four([0, 0, 612, 300]));
    (m.save(Dictionary::new()), over_word(word))
}

fn content_in_parts(word: &str, shared: &str, first: &str) -> Made {
    let mut m = Maker::new();
    let (start, all, end) = (m.stream(Dictionary::new(), "q"), m.stream(Dictionary::new(), shared), m.stream(Dictionary::new(), "Q"));
    let own = [m.stream(Dictionary::new(), first), m.stream(Dictionary::new(), OTHER)];
    for (k, o) in own.into_iter().enumerate() {
        let p = m.page("", Dictionary::new());
        contents(&mut m, p, &[start, all, end, o]);
        if k == 1 {
            m.doc.get_dictionary_mut(p).unwrap().set("CropBox", four([0, 0, 612, 300]));
        }
    }
    (m.save(Dictionary::new()), over_word(word))
}

#[test]
fn instructions_under_a_box_tie_the_pages_that_use_them() {
    all_right(&[
        ("content-object", Picture, &|w| content_twice(w, true)),
        ("content-bytes", Picture, &|w| content_twice(w, false)),
        ("content-part", Picture, &|w| content_in_parts(w, &say(w), "BT /F1 12 Tf 72 200 Td (Here) Tj ET")),
        ("content-head", Text, &|w| content_in_parts(w, "BT /F1 12 Tf 72 240 Td (The house of Mira) Tj ET", &say(w))),
    ]);
}

fn picture_twice(word: &str, second: &str, change: &dyn Fn(&mut Maker, ObjectId) -> ObjectId) -> Made {
    let mut m = Maker::new();
    let a = m.add(image(word));
    let b = change(&mut m, a);
    m.page("q 240 0 0 120 100 400 cm /X Do Q", xobject(a));
    m.page(second, xobject(b));
    (m.save(Dictionary::new()), over_picture())
}

fn again(m: &mut Maker, a: ObjectId) -> ObjectId {
    let o = m.doc.get_object(a).unwrap().clone();
    m.add(o)
}

fn packed_again(m: &mut Maker, a: ObjectId) -> ObjectId {
    let mut s = m.doc.get_object(a).unwrap().as_stream().unwrap().clone();
    s.compress().unwrap();
    m.add(s)
}

fn as_colour(m: &mut Maker, a: ObjectId) -> ObjectId {
    let mut s = m.doc.get_object(a).unwrap().as_stream().unwrap().clone();
    let rgb: Vec<u8> = s.content.iter().flat_map(|v| [*v; 3]).collect();
    s.set_content(rgb);
    s.dict.set("ColorSpace", "DeviceRGB");
    m.add(s)
}

const PLACED: &str = "q 240 0 0 120 100 400 cm /X Do Q";

#[test]
fn a_picture_under_a_box_ties_the_pages_that_draw_it() {
    all_right(&[
        ("picture-object", Picture, &|w| picture_twice(w, &away(PLACED), &|_, a| a)),
        ("picture-bytes", Picture, &|w| picture_twice(w, &away(PLACED), &again)),
        ("picture-packed", Picture, &|w| picture_twice(w, &away(PLACED), &packed_again)),
        ("picture-colour", Picture, &|w| picture_twice(w, &away(PLACED), &as_colour)),
        ("picture-sheet", Picture, &|w| picture_twice(w, &format!("{PLACED} 1 g 90 390 270 140 re f 0 g {OTHER}"), &|_, a| a)),
        ("picture-partly", Picture, &|w| {
            let made = picture_twice(w, &away(PLACED), &|_, a| a);
            (made.0, vec![frac(330.0, 500.0, 360.0, 530.0)])
        }),
    ]);
}

#[test]
fn a_picture_that_no_box_touches_or_no_other_page_draws_ties_nothing() {
    let with_logo = |w: &str, inherited: bool| {
        let mut m = Maker::new();
        let (logo, secret) = (m.add(image("emblem")), m.add(image(w)));
        let lists = dictionary! {"XObject" => dictionary! {"L" => logo, "X" => secret}};
        let head = "q 40 0 0 40 500 740 cm /L Do Q";
        let pages = [m.page(&format!("{head} {PLACED}"), lists.clone()), m.page(&format!("{head} {OTHER}"), lists)];
        if inherited {
            let res = m.doc.get_dictionary(pages[0]).unwrap().get(b"Resources").unwrap().clone();
            for p in pages {
                m.doc.get_dictionary_mut(p).unwrap().remove(b"Resources");
            }
            return (m.save_with(Dictionary::new(), dictionary! {"Resources" => res}), over_picture());
        }
        (m.save(Dictionary::new()), over_picture())
    };
    let sheets = |w: &str| {
        let mut m = Maker::new();
        let body = "q 612 0 0 792 0 0 cm /X Do Q";
        let scans = [m.add(image(w)), m.add(image("emblem"))];
        for s in scans {
            m.page(body, xobject(s));
        }
        (m.save(Dictionary::new()), over_picture())
    };
    all_right(&[("picture-sheets", Text, &sheets), ("picture-logo", Text, &|w| with_logo(w, false)), ("picture-inherited", Text, &|w| with_logo(w, true))]);
}

#[test]
fn a_mask_under_a_box_ties_the_pages_that_use_it() {
    all_right(&[
        ("mask-of-picture", Picture, &|w| {
            let mut m = Maker::new();
            let mask = m.add(image(w));
            let mut pictures = ["one", "two"].map(|t| {
                let mut s = image(t);
                s.dict.set("SMask", mask);
                m.add(s)
            });
            m.page(PLACED, xobject(pictures[0]));
            pictures.reverse();
            m.page(&away(PLACED), xobject(pictures[0]));
            (m.save(Dictionary::new()), over_picture())
        }),
        ("mask-group", Picture, &|w| {
            let mut m = Maker::new();
            let f1 = m.font;
            let state = |m: &mut Maker| {
                let g = m.stream(
                    dictionary! {"Type" => "XObject", "Subtype" => "Form", "BBox" => four([0, 0, 612, 792]), "Group" => dictionary! {"S" => "Transparency", "CS" => "DeviceGray"}, "Resources" => dictionary! {"Font" => dictionary! {"F1" => f1}}},
                    format!("1 g {}", say(w)),
                );
                dictionary! {"ExtGState" => dictionary! {"G" => dictionary! {"Type" => "ExtGState", "SMask" => dictionary! {"Type" => "Mask", "S" => "Luminosity", "G" => g}}}}
            };
            let (a, b) = (state(&mut m), state(&mut m));
            m.page("q /G gs 0 g 90 390 300 40 re f Q", a);
            m.page(&away("/G gs 0 g 90 390 300 40 re f"), b);
            (m.save(Dictionary::new()), over_word(w))
        }),
    ]);
}

fn mesh(word: &str) -> Vec<u8> {
    let w = hw(word, 12.0).min(200.0) as u16;
    let mut out = Vec::new();
    for (x, y) in [(100, 400), (100 + w, 400), (100, 412), (100 + w, 400), (100, 412), (100 + w, 412)] {
        out.push(0);
        out.extend(x.to_be_bytes());
        out.extend((y as u16).to_be_bytes());
        out.extend([(w % 200) as u8, 0, 0]);
    }
    out
}

#[test]
fn a_pattern_or_a_gradient_under_a_box_ties_the_pages_that_use_it() {
    all_right(&[
        ("pattern", Picture, &|w| {
            let mut m = Maker::new();
            let f1 = m.font;
            let tile = m.stream(
                dictionary! {"Type" => "Pattern", "PatternType" => 1, "PaintType" => 1, "TilingType" => 1, "XStep" => 612, "YStep" => 792, "BBox" => four([0, 0, 612, 792]), "Resources" => dictionary! {"Font" => dictionary! {"F1" => f1}}},
                say(w),
            );
            let lists = || dictionary! {"Pattern" => dictionary! {"P" => tile}};
            m.page("q /Pattern cs /P scn 90 390 300 40 re f Q", lists());
            m.page(&away("/Pattern cs /P scn 90 390 300 40 re f"), lists());
            (m.save(Dictionary::new()), over_word(w))
        }),
        ("mesh", Picture, &|w| {
            let mut m = Maker::new();
            let list = |m: &mut Maker| {
                let decode: Vec<Object> = [0, 65535, 0, 65535, 0, 1, 0, 1, 0, 1].iter().map(|v| Object::Integer(*v)).collect();
                let s = m.stream(
                    dictionary! {"ShadingType" => 4, "ColorSpace" => "DeviceRGB", "BitsPerCoordinate" => 16, "BitsPerComponent" => 8, "BitsPerFlag" => 8, "Decode" => decode},
                    mesh(w),
                );
                dictionary! {"Shading" => dictionary! {"S" => s}}
            };
            let (a, b) = (list(&mut m), list(&mut m));
            m.page("q 90 390 300 40 re W n /S sh Q", a);
            m.page(&away("/S sh"), b);
            (m.save(Dictionary::new()), over_word(w))
        }),
    ]);
}

fn stamps(word: &str, same: bool, second: [i64; 4]) -> Made {
    let mut m = Maker::new();
    let a = form_of(&mut m, &say(word), Dictionary::new());
    let b = if same { a } else { form_of(&mut m, &say(word), Dictionary::new()) };
    for (look, rect) in [(a, [0, 0, 612, 792]), (b, second)] {
        let p = m.page(OTHER, Dictionary::new());
        let stamp = m.add(dictionary! {"Type" => "Annot", "Subtype" => "Stamp", "F" => 4, "Rect" => four(rect), "AP" => dictionary! {"N" => look}});
        m.doc.get_dictionary_mut(p).unwrap().set("Annots", vec![Object::Reference(stamp)]);
    }
    (m.save(Dictionary::new()), over_word(word))
}

#[test]
fn the_look_of_a_stamp_under_a_box_ties_the_pages_that_carry_it() {
    all_right(&[
        ("stamp-object", Picture, &|w| stamps(w, true, [700, 0, 1312, 792])),
        ("stamp-bytes", Picture, &|w| stamps(w, false, [700, 0, 1312, 792])),
        ("stamp-hidden", Picture, &|w| stamps(w, true, [10, 10, 11, 11])),
    ]);
}

fn drawn_word(word: &str) -> String {
    let mut out = String::from("0 g ");
    for (k, b) in word.bytes().enumerate() {
        let x = 100.0 + k as f64 * 8.0;
        out += &format!("{x} 400 m ");
        for j in 0..7 {
            out += &format!("{} {} l ", x + ((b as usize * (j + 3)) % 7) as f64, 400.0 + ((b as usize * (j + 5)) % 11) as f64);
        }
        out += "h f ";
    }
    out
}

#[test]
fn what_stands_in_the_instructions_themselves_ties_the_pages_that_repeat_it() {
    all_right(&[
        ("inline", Picture, &|w| {
            let mut m = Maker::new();
            let hex: String = dots(w)[..256].iter().map(|b| format!("{b:02x}")).collect();
            let one = format!("q 200 0 0 12 100 400 cm BI /W 16 /H 16 /CS /G /BPC 8 /F /AHx ID {hex}> EI Q");
            m.page(&one, Dictionary::new());
            m.page(&away(&one), Dictionary::new());
            (m.save(Dictionary::new()), vec![frac(99.0, 396.0, 301.0, 414.0)])
        }),
        ("outlines", Picture, &|w| {
            let mut m = Maker::new();
            let long = w.repeat(3);
            m.page(&drawn_word(&long), Dictionary::new());
            m.page(&away(&drawn_word(&long)), Dictionary::new());
            (m.save(Dictionary::new()), vec![frac(99.0, 396.0, 101.0 + 8.0 * long.len() as f64, 414.0)])
        }),
    ]);
}

#[test]
fn a_letter_that_draws_a_covered_picture_ties_the_pages_that_show_it() {
    all_right(&[("letter-picture", Picture, &|w| {
        let mut m = Maker::new();
        let secret = m.add(image(w));
        let one = m.stream(Dictionary::new(), "1000 0 0 0 1000 1000 d1 q 1000 0 0 1000 0 0 cm /X Do Q");
        m.other = Some(m.add(dictionary! {
            "Type" => "Font", "Subtype" => "Type3", "FontBBox" => four([0, 0, 1000, 1000]), "FontMatrix" => vec![Object::Real(0.001), 0.into(), 0.into(), Object::Real(0.001), 0.into(), 0.into()],
            "FirstChar" => 65, "LastChar" => 65, "Widths" => vec![Object::Integer(1000)], "CharProcs" => dictionary! {"a" => one}, "Resources" => xobject(secret),
            "Encoding" => dictionary! {"Type" => "Encoding", "Differences" => vec![Object::Integer(65), "a".into()]},
        }));
        let show = "BT /T3 100 Tf 100 400 Td (A) Tj ET";
        m.page(show, Dictionary::new());
        m.page(&away(show), Dictionary::new());
        (m.save(Dictionary::new()), over_picture())
    })]);
}

pub(super) fn told(c: &Copy) -> String {
    c.done.covered.as_ref().unwrap().notes().join("\n")
}

pub(super) fn second_page(word: &str, second: &str, more: &dyn Fn(&mut Maker, ObjectId)) -> Made {
    let mut m = Maker::new();
    m.page(&say(word), Dictionary::new());
    let p = m.page(second, Dictionary::new());
    more(&mut m, p);
    (m.save(Dictionary::new()), over_word(word))
}

#[test]
fn a_covered_word_that_nobody_can_see_makes_its_page_a_picture() {
    let nothing = |_: &mut Maker, _: ObjectId| {};
    let copy_of = |w: &str, y: i64| format!("BT /F1 10 Tf 72 {y} Td (Copy of {w} for the file) Tj ET");
    all_right(&[
        ("hidden-below", Picture, &|w| second_page(w, &format!("{OTHER} {}", copy_of(w, -40)), &nothing)),
        ("hidden-crop", Picture, &|w| second_page(w, &format!("{OTHER} {}", copy_of(w, 700)), &|m, p| m.doc.get_dictionary_mut(p).unwrap().set("CropBox", four([0, 0, 612, 300])))),
        ("hidden-clip", Picture, &|w| second_page(w, &format!("{OTHER} q 0 0 40 40 re W n {} Q", copy_of(w, 500)), &nothing)),
        ("hidden-crossed", Picture, &|w| second_page(w, &format!("BT /F1 12 Tf 98 500 Td (A quiet page about rivers) Tj ET q 0 0 40 40 re W n {} Q", copy_of(w, 500)), &nothing)),
        ("hidden-sheet", Picture, &|w| second_page(w, &format!("{OTHER} {} 1 g 60 480 400 40 re f", copy_of(w, 500)), &nothing)),
        ("hidden-unpainted", Picture, &|w| second_page(w, &format!("{OTHER} q 3 Tr {} Q", copy_of(w, 500)), &nothing)),
        ("hidden-white", Picture, &|w| second_page(w, &format!("{OTHER} q 1 g {} Q", copy_of(w, 500)), &nothing)),
    ]);
}

#[test]
fn a_covered_word_that_can_be_seen_on_another_page_is_offered_and_stays() {
    let (pdf, rects) = second_page(NAME, &format!("{OTHER} BT /F1 10 Tf 72 500 Td (Copy of {NAME} for the file) Tj ET"), &|_, _| {});
    let pages = vec![CoverPage { page: 0, rects }];
    assert_eq!(elsewhere(&pdf, &pages, "a", &Search::new(&|| false)).unwrap().count(), 1);
    let c = try_way("seen", &pdf, pages, false, false).unwrap();
    assert_eq!((look_of(&c, 1), look_of(&c, 2)), (Picture, Text), "{:?}", c.kinds());
    assert!(super::tests::pdfium_text(&c.pdf).contains(NAME));
}

#[test]
fn names_that_hold_a_covered_word_do_not_stay() {
    all_right(&[("spot-colour", Text, &|w| {
        let name = format!("{}Ink", w.replace(' ', "_"));
        let mut m = Maker::new();
        let tint = m.add(dictionary! {"FunctionType" => 2, "Domain" => vec![0.into(), 1.into()], "C0" => vec![0.into(), 0.into(), 0.into()], "C1" => vec![1.into(), 0.into(), 0.into()], "N" => 1});
        let list = |m: &mut Maker| {
            let space = m.add(vec!["Separation".into(), Object::Name(name.clone().into_bytes()), "DeviceRGB".into(), tint.into()]);
            let many = m.add(vec![
                "DeviceN".into(),
                vec![Object::Name(name.clone().into_bytes())].into(),
                "DeviceRGB".into(),
                tint.into(),
                dictionary! {"Colorants" => dictionary! {name.clone() => space}}.into(),
            ]);
            dictionary! {"ColorSpace" => dictionary! {"C" => space, "D" => many}}
        };
        let (a, b) = (list(&mut m), list(&mut m));
        m.page(&say(w), a);
        m.page(&format!("q /C cs 1 scn 72 200 100 20 re f /D cs 1 scn 72 230 100 20 re f Q {OTHER}"), b);
        (m.save(Dictionary::new()), over_word(w))
    })]);
}

#[test]
fn what_hangs_around_the_pages_does_not_stay() {
    all_right(&[("around", Text, &|w| {
        let mut m = Maker::new();
        let one = m.page(&say(w), Dictionary::new());
        let two = m.page(OTHER, Dictionary::new());
        let text = |t: &str| Object::string_literal(t);
        let small = m.add(image(w));
        let file = m.stream(dictionary! {"Type" => "EmbeddedFile"}, format!("a file about {w}"));
        let spec = m.add(dictionary! {"Type" => "Filespec", "F" => text(w), "EF" => dictionary! {"F" => file}});
        let data = m.stream(Dictionary::new(), format!("data about {w}"));
        let note = m.add(dictionary! {"Type" => "Annot", "Subtype" => "Text", "Rect" => four([20, 700, 40, 720]), "Contents" => text(w)});
        for p in [one, two] {
            let d = m.doc.get_dictionary_mut(p).unwrap();
            d.set("Thumb", small);
            d.set("AF", vec![Object::Reference(spec)]);
            d.set("PieceInfo", dictionary! {"Maker" => dictionary! {"Private" => data}});
            d.set("Metadata", data);
            d.set("Annots", vec![Object::Reference(note)]);
        }
        let part = m.add(dictionary! {"Type" => "StructElem", "S" => "P", "Alt" => text(w), "Pg" => two});
        let tree = m.add(dictionary! {"Type" => "StructTreeRoot", "K" => part});
        let line = m.add(dictionary! {"Title" => text(w), "Dest" => vec![two.into(), "Fit".into()]});
        let names = dictionary! {"Dests" => dictionary! {"Names" => vec![text(w), vec![Object::Reference(two), "Fit".into()].into()]}, "EmbeddedFiles" => dictionary! {"Names" => vec![text(w), spec.into()]}};
        let labels = dictionary! {"Nums" => vec![0.into(), dictionary! {"P" => text(w)}.into()]};
        let first = m.save(dictionary! {"StructTreeRoot" => tree, "Outlines" => dictionary! {"First" => line, "Last" => line}, "Names" => names, "PageLabels" => labels});
        (older_version_before(&first, w), over_word(w))
    })]);
}

fn older_version_before(pdf: &[u8], word: &str) -> Vec<u8> {
    let start: usize = {
        let at = pdf.windows(9).rposition(|w| w == b"startxref").unwrap();
        String::from_utf8_lossy(&pdf[at + 9..]).split_whitespace().next().unwrap().parse().unwrap()
    };
    let doc = Document::load_mem(pdf).unwrap();
    let id = doc.max_id + 1;
    let root = doc.trailer.get(b"Root").unwrap().as_reference().unwrap().0;
    let mut out = pdf.to_vec();
    let mut at = Vec::new();
    for text in [format!("(an older {word})"), "(newer)".to_string()] {
        let from = if at.is_empty() { start } else { at[at.len() - 1] };
        let here = out.len();
        out.extend(format!("{id} 0 obj\n{text}\nendobj\n").bytes());
        let table = out.len();
        out.extend(format!("xref\n{id} 1\n{here:010} 00000 n \ntrailer\n<</Size {} /Root {root} 0 R /Prev {from}>>\nstartxref\n{table}\n%%EOF\n", id + 1).bytes());
        at.push(table);
    }
    out
}

const SHORT: [&str; 3] = ["dana", "QX", "maximiliane"];

fn fonts_wrong(tag: &str, second: Look, kind: Kind2, make: &dyn Fn(&str, Kind2) -> Made) -> Vec<String> {
    let mut wrong = Vec::new();
    let mut rests = Vec::new();
    for word in SHORT {
        let (pdf, at) = make(word, kind);
        let rects = at.iter().map(|b| frac(b[0], b[1], b[2], b[3])).collect();
        let c = try_way(&format!("{tag}-{word}"), &pdf, vec![CoverPage { page: 0, rects }], false, false).unwrap_or_else(|e| panic!("{tag} {word}: {e}"));
        if (look_of(&c, 1), look_of(&c, 2)) != (Picture, second) {
            wrong.push(format!("{tag} {word}: {:?}", c.kinds()));
        }
        if word == "QX" && b"QX".iter().any(|l| holds_outline(&c.pdf, *l)) {
            wrong.push(format!("{tag} {word}: a letter of the word is in a font"));
        }
        rests.push(rest_of(&c.pdf));
    }
    if rests.windows(2).any(|w| w[0] != w[1]) {
        wrong.push(format!("{tag}: the rest of the copies is not equal"));
    }
    wrong
}

fn with_two_programs(word: &str, kind: Kind2) -> (Vec<u8>, Vec<[f64; 4]>) {
    let (pdf, at) = file(word, kind);
    let mut doc = Document::load_mem(&pdf).unwrap();
    let is_file = |s: &Stream| s.dict.has(b"Length1");
    let program = doc.objects.iter().find(|(_, o)| o.as_stream().is_ok_and(is_file)).map(|(id, o)| (*id, o.clone())).unwrap();
    let again = doc.add_object(program.1);
    let odd: Vec<ObjectId> =
        doc.objects.iter().filter(|(_, o)| o.as_dict().is_ok_and(|d| d.get(b"Subtype").is_ok_and(|n| n.as_name().ok() == Some(b"CIDFontType2")))).map(|(id, _)| *id).collect();
    for f in odd {
        let own = doc.get_dictionary(f).unwrap().get(b"FontDescriptor").unwrap().as_reference().unwrap();
        doc.get_dictionary_mut(own).unwrap().set("FontFile2", again);
        doc.get_dictionary_mut(own).unwrap().set("FontName", "QQQQQQ+Bar");
        doc.get_dictionary_mut(f).unwrap().set("BaseFont", "QQQQQQ+Bar");
    }
    for o in doc.objects.values_mut() {
        if let Object::Dictionary(d) = o {
            if d.get(b"Subtype").is_ok_and(|n| n.as_name().ok() == Some(b"Type0")) {
                d.set("BaseFont", "QQQQQQ+Bar");
            }
        }
    }
    let mut out = Vec::new();
    doc.save_to(&mut out).unwrap();
    (out, at)
}

#[test]
fn a_font_that_a_covered_page_uses_too_does_not_tell_the_letters_of_the_word() {
    let k = Kind2::default();
    let whole = |w: &str, k: Kind2| file(w, k);
    let mut wrong = Vec::new();
    for (tag, second, kind) in [
        ("font-truetype", Text, k),
        ("font-again", Text, Kind2 { again: true, ..k }),
        ("font-loose", Text, Kind2 { loose: true, ..k }),
        ("font-outside", Text, Kind2 { outside: true, ..k }),
        ("font-type1", Text, Kind2 { tex: true, ..k }),
        ("font-unfit", Picture, Kind2 { type1: true, ..k }),
        ("font-unfit-program", Picture, Kind2 { again: true, odd: true, ..k }),
    ] {
        wrong.extend(fonts_wrong(tag, second, kind, &whole));
    }
    wrong.extend(fonts_wrong("font-bytes", Picture, Kind2 { again: true, odd: true, ..k }, &with_two_programs));
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

fn with_note(w: &str, on_state: bool) -> Made {
    let mut m = Maker::new();
    let mut state = dictionary! {"CA" => 1};
    let mut described = dictionary! {"Type" => "FontDescriptor", "FontName" => "Helvetica", "Flags" => 32};
    let mut font = dictionary! {"Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica"};
    if on_state {
        state.set("Note", Object::string_literal(w));
    } else {
        described.set("FontFamily", Object::string_literal(w));
        described.set("CharSet", Object::string_literal(format!("/{}", w.replace(' ', ""))));
        font.set("Name", Object::Name(w.as_bytes().to_vec()));
    }
    let described = m.add(described);
    font.set("FontDescriptor", described);
    let (font, state) = (m.add(font), m.add(state));
    m.page(&say(w), Dictionary::new());
    m.font = font;
    m.page(&format!("/G gs {OTHER}"), dictionary! {"ExtGState" => dictionary! {"G" => state}});
    (m.save(Dictionary::new()), over_word(w))
}

#[test]
fn notes_beside_what_a_page_uses_are_not_in_the_copy() {
    let proofs: [Proof; 2] = [("note-state", Text, &|w| with_note(w, true)), ("note-font", Text, &|w| with_note(w, false))];
    all_right(&proofs);
    FAULT.with(|f| f.set("notes_stay"));
    let seen = proofs.iter().all(|(tag, second, make)| !wrong_with(tag, *second, *make).is_empty());
    FAULT.with(|f| f.set(""));
    assert!(seen, "the planted fault must be seen");
}

#[test]
fn a_covered_word_behind_the_dots_of_a_picture_makes_that_page_a_picture() {
    let made = |w: &str, behind: &str, between: bool| {
        let mut m = Maker::new();
        let mut plain = image("emblem");
        plain.content.extend(behind.bytes());
        let picture = m.add(plain);
        m.page(&say(w), Dictionary::new());
        if between {
            let dots: String = behind.chars().cycle().take(64).collect();
            m.page(&format!("q 90 0 0 90 72 500 cm BI /W 8 /H 8 /BPC 8 /CS /G ID {dots} EI Q"), Dictionary::new());
        } else {
            m.page("q 90 0 0 90 72 500 cm /X Do Q", xobject(picture));
        }
        try_way("behind", &m.save(Dictionary::new()), vec![CoverPage { page: 0, rects: over_word(w) }], false, false).unwrap()
    };
    for w in &WORDS[1..] {
        for between in [false, true] {
            assert!(made(w, "river", between).kinds().iter().all(|p| p.page == 1), "{w} {between}");
            assert!(made(w, w, between).kinds().iter().any(|p| p.page == 2), "{w} {between}");
        }
    }
}
