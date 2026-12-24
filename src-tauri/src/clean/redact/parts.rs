use super::beside::{whole_way, NAME};
use super::tests::{engine, found_by, frac, raw_has, unpack};
use super::*;
use lopdf::dictionary;
use std::collections::BTreeMap;

const SENTENCE: &str = "The witness Zanzibarov came late";
const OTHERS: [&str; 3] = ["Dana sent the paper back", "Mira signed it on Monday", "after lunch today"];

#[derive(Clone, Copy, PartialEq, Debug)]
enum Sort {
    Named,
    Program,
    Composite,
}

fn letter_name(c: u8) -> Object {
    Object::Name(if c == b' ' { b"space".to_vec() } else { vec![c] })
}

fn wide(c: u8) -> i64 {
    std14::HELVETICA[c as usize - 32] as i64
}

fn made_with(kind: Sort) -> (Vec<u8>, [f64; 4]) {
    engine();
    let mut doc = Document::with_version("1.7");
    let tree = doc.new_object_id();
    let mut code: BTreeMap<u8, u8> = BTreeMap::from([(b' ', 32)]);
    let mut order = vec![b' '];
    for c in NAME.bytes().chain(SENTENCE.bytes()).chain(OTHERS.iter().flat_map(|t| t.bytes())) {
        if let std::collections::btree_map::Entry::Vacant(e) = code.entry(c) {
            e.insert(if kind == Sort::Named { 128 + order.len() as u8 } else { c });
            order.push(c);
        }
    }
    let back: BTreeMap<u8, u8> = code.iter().map(|(a, b)| (*b, *a)).collect();
    let widths: Vec<Object> = (32..=255u8).map(|k| Object::Integer(back.get(&k).map_or(0, |c| wide(*c)))).collect();
    let mut differences: Vec<Object> = Vec::new();
    for c in &order {
        differences.push(Object::Integer(code[c] as i64));
        differences.push(letter_name(*c));
    }
    let program = doc.add_object(Stream::new(Dictionary::new(), super::wordlike::program()));
    let description = doc.add_object(dictionary! {
        "Type" => "FontDescriptor", "FontName" => "ABCDEF+Foo", "Flags" => if kind == Sort::Composite { 4 } else { 32 }, "FontBBox" => vec![0.into(), 0.into(), 1000.into(), 1000.into()],
        "ItalicAngle" => 0, "Ascent" => 800, "Descent" => -200, "CapHeight" => 700, "StemV" => 80, "FontFile2" => program,
    });
    let encoding = dictionary! {"Type" => "Encoding", "BaseEncoding" => "WinAnsiEncoding", "Differences" => differences};
    let font = match kind {
        Sort::Named => {
            dictionary! {"Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica", "FirstChar" => 32, "LastChar" => 255, "Widths" => widths, "Encoding" => encoding}
        }
        Sort::Program => {
            dictionary! {"Type" => "Font", "Subtype" => "TrueType", "BaseFont" => "ABCDEF+Foo", "FirstChar" => 32, "LastChar" => 255, "Widths" => widths, "Encoding" => encoding, "FontDescriptor" => description}
        }
        Sort::Composite => {
            let each: Vec<Object> = (32..127u8).map(|c| Object::Integer(wide(c))).collect();
            let inner = dictionary! {
                "Type" => "Font", "Subtype" => "CIDFontType2", "BaseFont" => "ABCDEF+Foo", "CIDToGIDMap" => "Identity", "FontDescriptor" => description, "DW" => 1000,
                "CIDSystemInfo" => dictionary! {"Registry" => Object::string_literal("Adobe"), "Ordering" => Object::string_literal("Identity"), "Supplement" => 0},
                "W" => vec![Object::Integer(32), Object::Array(each)],
            };
            let table = b"begincmap\n1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n1 beginbfrange\n<0020> <007E> <0020>\nendbfrange\nendcmap\n".to_vec();
            let table = doc.add_object(Stream::new(Dictionary::new(), table));
            let inner = doc.add_object(inner);
            dictionary! {"Type" => "Font", "Subtype" => "Type0", "BaseFont" => "ABCDEF+Foo", "Encoding" => "Identity-H", "DescendantFonts" => vec![inner.into()], "ToUnicode" => table}
        }
    };
    let font = doc.add_object(font);
    let hex = |t: &str| t.bytes().map(|c| if kind == Sort::Composite { format!("{:04X}", code[&c]) } else { format!("{:02X}", code[&c]) }).collect::<String>();
    let mut lines = format!("BT /F1 12 Tf 72 700 Td <{}> Tj ET ", hex(SENTENCE));
    for (k, t) in OTHERS.iter().enumerate() {
        lines += &format!("BT /F1 12 Tf 72 {} Td <{}> Tj ET ", 100 - 20 * k, hex(t));
    }
    let content = doc.add_object(Stream::new(Dictionary::new(), lines.into_bytes()));
    let page = doc.add_object(dictionary! {
        "Type" => "Page", "Parent" => tree, "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()], "Contents" => content, "Resources" => dictionary! {"Font" => dictionary! {"F1" => font}},
    });
    doc.objects.insert(tree, Object::Dictionary(dictionary! {"Type" => "Pages", "Count" => 1, "Kids" => vec![page.into()]}));
    let cat = doc.add_object(dictionary! {"Type" => "Catalog", "Pages" => tree});
    doc.trailer.set("Root", cat);
    let mut out = Vec::new();
    doc.save_to(&mut out).unwrap();
    let long = |t: &str| t.bytes().map(|c| wide(c) as f64 * 0.012).sum::<f64>();
    let x = 72.0 + long("The witness ");
    (out, frac(x + 0.3, 697.0, x + long(NAME) - 0.3, 711.0))
}

fn put_apart(doc: &mut Document, o: Object) -> Object {
    let o = match o {
        Object::Array(a) => Object::Array(a.into_iter().map(|x| put_apart(doc, x)).collect()),
        Object::Dictionary(d) => {
            let mut new = Dictionary::new();
            for (k, v) in d.iter() {
                let v = put_apart(doc, v.clone());
                new.set(k.clone(), v);
            }
            Object::Dictionary(new)
        }
        Object::Reference(_) => return o,
        o => o,
    };
    doc.add_object(o).into()
}

fn apart(pdf: &[u8]) -> Vec<u8> {
    let mut doc = Document::load_mem(pdf).unwrap();
    let is = |o: &Object| o.as_dict().is_ok_and(|d| d.get(b"Type").and_then(|t| t.as_name()).is_ok_and(|n| n == b"Font" || n == b"FontDescriptor"));
    let fonts: Vec<ObjectId> = doc.objects.iter().filter(|(_, o)| is(o)).map(|(id, _)| *id).collect();
    for id in fonts {
        let mut d = doc.get_dictionary(id).unwrap().clone();
        for (k, v) in doc.get_dictionary(id).unwrap().clone().iter() {
            let v = put_apart(&mut doc, v.clone());
            d.set(k.clone(), v);
        }
        doc.objects.insert(id, Object::Dictionary(d));
    }
    let mut out = Vec::new();
    doc.save_to(&mut out).unwrap();
    out
}

#[test]
fn parts_of_a_font_that_are_objects_of_their_own_are_cut_like_the_others() {
    for kind in [Sort::Named, Sort::Program, Sort::Composite] {
        let (src, b) = made_with(kind);
        let inline = whole_way(&format!("inline-{kind:?}"), &src, vec![b]);
        assert!(inline.is_text(), "{kind:?}: {:?}", inline.kinds());
        let refs = whole_way(&format!("refs-{kind:?}"), &apart(&src), vec![b]);
        assert!(refs.is_text(), "{kind:?}: {:?}", refs.kinds());
        for o in [&inline, &refs] {
            assert!(!raw_has(&o.pdf, NAME) && found_by(&o.pdf, NAME).is_empty(), "{kind:?}");
            let all = String::from_utf8_lossy(&unpack(&o.pdf)).into_owned();
            for gone in ["/Z", "/z", "/v"] {
                let left = all.match_indices(gone).any(|(k, _)| !all[k + 2..].starts_with(|c: char| c.is_ascii_alphanumeric()));
                assert!(!left, "{kind:?}: the name of a letter that is not shown any more is still in the copy ({gone})");
            }
        }
        assert!(refs.pdf == inline.pdf, "{kind:?}: the two copies are not the same");
    }
}
