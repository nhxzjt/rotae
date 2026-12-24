use super::beside::{try_whole_way, Maker, NAME};
use super::tests::{frac, raw_has};
use super::*;
use crate::clean::CoverPage;
use lopdf::dictionary;

const LINE: &str = "BT /F1 12 Tf 72 700 Td (Zanzibarov) Tj ET";

fn covered(name: &str, pdf: &[u8]) -> Result<super::beside::Copy> {
    try_whole_way(name, pdf, vec![CoverPage { page: 0, rects: vec![frac(70.0, 696.0, 140.0, 712.0)] }], false)
}

fn said(r: Result<super::beside::Copy>) -> String {
    r.err().map(|e| format!("{e:#}")).unwrap_or_default()
}

fn one_page(content: &str) -> (Document, ObjectId, ObjectId) {
    let mut m = Maker::new();
    let page = m.page(&format!("{LINE} {content}"), Dictionary::new());
    let doc = Document::load_mem(&m.save(Dictionary::new())).unwrap();
    let tree = doc.get_dictionary(page).unwrap().get(b"Parent").unwrap().as_reference().unwrap();
    (doc, page, tree)
}

fn saved(mut doc: Document) -> Vec<u8> {
    let mut out = Vec::new();
    doc.save_to(&mut out).unwrap();
    out
}

fn with_groups(count: usize, kids_of: &dyn Fn(usize, u32) -> Vec<u32>) -> Vec<u8> {
    let (mut doc, page, tree) = one_page("");
    let first = doc.max_id + 1;
    for k in 0..count {
        let kids: Vec<Object> = kids_of(k, first).into_iter().map(|n| Object::Reference((n, 0))).collect();
        doc.objects.insert((first + k as u32, 0), Object::Dictionary(dictionary! {"Type" => "Pages", "Count" => 0, "Kids" => kids}));
    }
    doc.max_id += count as u32;
    let root = doc.get_object_mut(tree).unwrap().as_dict_mut().unwrap();
    root.set("Kids", vec![Object::Reference(page), Object::Reference((first, 0))]);
    saved(doc)
}

#[test]
fn groups_of_pages_nested_without_end_are_refused_with_a_sentence() {
    const DEEP: usize = 60_000;
    let chain = with_groups(DEEP, &|k, first| if k + 1 < DEEP { vec![first + k as u32 + 1] } else { vec![] });
    let circle = with_groups(2, &|k, first| vec![first + 1 - k as u32]);
    let twice = with_groups(50, &|k, first| if k < 49 { vec![first + k as u32 + 1; 2] } else { vec![] });
    for (name, src) in [("chain", chain), ("circle", circle), ("twice", twice)] {
        assert!(said(covered(&format!("groups-{name}"), &src)).contains("groups of pages"), "{name}");
        assert!(said(try_whole_way(&format!("groups-open-{name}"), &src, vec![], false)).contains("groups of pages"), "{name}");
    }
}

#[test]
fn lists_nested_very_deep_do_not_stop_the_app() {
    let deep = 60_000;
    let src = String::from_utf8_lossy(&saved(one_page("").0)).replace("/MediaBox", &format!("/Deep {}{} /MediaBox", "[".repeat(deep), "]".repeat(deep)));
    let r = covered("deep-list", src.as_bytes());
    assert!(r.is_err() || !raw_has(&r.unwrap().pdf, NAME));
}

#[test]
fn many_open_states_do_not_stop_the_app() {
    let n = 100_000;
    let o = covered("deep-q", &saved(one_page(&format!("{} {}", "q 1 0 0 1 0 0 cm ".repeat(n), "Q ".repeat(n))).0)).unwrap();
    assert!(!raw_has(&o.pdf, NAME));
}

#[test]
fn too_many_instructions_are_refused_with_a_sentence() {
    let (mut doc, page, _) = one_page("");
    let mut busy = Stream::new(Dictionary::new(), "q Q ".repeat(250_000).into_bytes());
    busy.compress().unwrap();
    let busy = doc.add_object(busy);
    let first = doc.get_dictionary(page).unwrap().get(b"Contents").unwrap().clone();
    let mut all = vec![first.clone()];
    all.extend(std::iter::repeat_n(Object::Reference(busy), 4));
    doc.get_object_mut(page).unwrap().as_dict_mut().unwrap().set("Contents", all);
    assert!(said(covered("many-ops", &saved(doc.clone()))).contains("too many drawing instructions"));

    doc.get_object_mut(page).unwrap().as_dict_mut().unwrap().set("Contents", vec![first, Object::Reference(busy)]);
    let tree = doc.get_dictionary(page).unwrap().get(b"Parent").unwrap().as_reference().unwrap();
    let copies: Vec<Object> = (0..25)
        .map(|_| {
            let d = doc.get_dictionary(page).unwrap().clone();
            Object::Reference(doc.add_object(d))
        })
        .collect();
    let root = doc.get_object_mut(tree).unwrap().as_dict_mut().unwrap();
    root.set("Count", copies.len() as i64);
    root.set("Kids", copies);
    assert!(said(covered("many-ops-pages", &saved(doc))).contains("too many drawing instructions"));
}

#[test]
fn a_file_that_unpacks_to_too_much_is_refused_with_a_sentence() {
    let (mut doc, page, _) = one_page("");
    let mut large = Stream::new(dictionary! {"Type" => "XObject", "Subtype" => "Form", "BBox" => vec![0.into(), 0.into(), 1.into(), 1.into()]}, vec![b' '; 60 << 20]);
    large.compress().unwrap();
    let mut list = Dictionary::new();
    for k in 0..20 {
        let id = doc.add_object(large.clone());
        list.set(format!("X{k}"), id);
    }
    let d = doc.get_object_mut(page).unwrap().as_dict_mut().unwrap();
    d.get_mut(b"Resources").unwrap().as_dict_mut().unwrap().set("XObject", list);
    assert!(said(covered("large", &saved(doc))).contains("unpacks to more"));
}

#[test]
fn a_table_of_letters_without_end_does_not_fill_the_memory() {
    let (mut doc, page, _) = one_page("");
    let ranges: String = (0..500u64).map(|k| format!("<{:08X}> <{:08X}> <0041>\n", k * 70_000, k * 70_000 + 69_999)).collect();
    let table = doc.add_object(Stream::new(Dictionary::new(), format!("begincmap\n500 beginbfrange\n{ranges}endbfrange\nendcmap").into_bytes()));
    let font = doc.get_dictionary(page).unwrap().get(b"Resources").unwrap().as_dict().unwrap().get(b"Font").unwrap().as_dict().unwrap().get(b"F1").unwrap().as_reference().unwrap();
    doc.get_object_mut(font).unwrap().as_dict_mut().unwrap().set("ToUnicode", table);
    let begun = std::time::Instant::now();
    let o = covered("table", &saved(doc)).unwrap();
    assert!(!raw_has(&o.pdf, NAME));
    assert!(begun.elapsed().as_secs() < 60);
}

#[test]
#[ignore = "needs a PDF in ROTAE_FILE, its boxes in a file with the ending box beside it, and a folder in ROTAE_OUT"]
fn one_file_with_its_boxes_goes_the_whole_way() {
    let file = std::path::PathBuf::from(std::env::var("ROTAE_FILE").unwrap());
    let out = std::path::PathBuf::from(std::env::var("ROTAE_OUT").unwrap()).join(file.file_name().unwrap());
    let boxes = std::fs::read_to_string(file.with_extension("box")).unwrap_or_default();
    let mut pages: Vec<CoverPage> = Vec::new();
    for v in boxes.lines().map(|l| l.split_whitespace().filter_map(|n| n.parse::<f64>().ok()).collect::<Vec<_>>()) {
        let &[page, x, y, w, h] = v.as_slice() else { continue };
        match pages.iter_mut().find(|p| p.page == page as usize) {
            Some(p) => p.rects.push([x, y, w, h]),
            None => pages.push(CoverPage { page: page as usize, rects: vec![[x, y, w, h]] }),
        }
    }
    let begun = std::time::Instant::now();
    match try_whole_way("one-file", &std::fs::read(&file).unwrap(), pages, boxes.starts_with("whole")) {
        Ok(o) => {
            std::fs::write(&out, &o.pdf).unwrap();
            let after: Vec<&String> = o.done.after.findings.iter().map(|f| &f.detail).collect();
            println!("RESULT kept, name in the copy: {}, {:?}, after: {after:?}", raw_has(&o.pdf, NAME), o.done.covered.as_ref().map(|c| c.notes()));
        }
        Err(e) => println!("RESULT refused: {e:#}"),
    }
    println!("SECONDS {:.1}", begun.elapsed().as_secs_f64());
}
