use super::beside::{try_way, Copy, Maker, NAME};
use super::shared::{form_of, four, over_word, say, xobject, OTHER};
use super::*;
use crate::clean::CoverPage;
use lopdf::dictionary;

fn covered(tag: &str, pdf: &[u8], rects: Vec<[f64; 4]>) -> anyhow::Result<Copy> {
    try_way(tag, pdf, vec![CoverPage { page: 0, rects }], false, false)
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
