use super::tests::{engine, frac, full_content, has, hw, pdfium_text, raw_has, unpack, FILLERS, H, W};
use super::*;
use crate::clean::{clean, clean_as, CoverPage, Options};
use crate::testdir::TestDir;
use lopdf::dictionary;

pub(super) const NAME: &str = "Zanzibarov";

pub(super) struct Maker {
    pub doc: Document,
    pub font: ObjectId,
    pub other: Option<ObjectId>,
    tree: ObjectId,
    pages: Vec<ObjectId>,
}

impl Maker {
    pub fn new() -> Maker {
        engine();
        let mut doc = Document::with_version("1.7");
        let tree = doc.new_object_id();
        let font = doc.add_object(dictionary! {"Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica"});
        Maker { doc, font, other: None, tree, pages: Vec::new() }
    }

    pub fn stream(&mut self, d: Dictionary, data: impl Into<Vec<u8>>) -> ObjectId {
        self.doc.add_object(Stream::new(d, data.into()))
    }

    pub fn add(&mut self, o: impl Into<Object>) -> ObjectId {
        self.doc.add_object(o)
    }

    pub fn photo(&mut self) -> ObjectId {
        let mut s = Stream::new(
            dictionary! {"Type" => "XObject", "Subtype" => "Image", "Width" => SIDE as i64, "Height" => SIDE as i64, "ColorSpace" => "DeviceGray", "BitsPerComponent" => 8},
            dots(),
        );
        s.compress().unwrap();
        self.doc.add_object(s)
    }

    pub fn page(&mut self, content: &str, lists: Dictionary) -> ObjectId {
        let c = self.stream(Dictionary::new(), format!("{FILLERS} {content}"));
        let mut res = lists;
        let mut fonts = dictionary! {"F1" => self.font};
        if let Some(f) = self.other {
            fonts.set("T3", f);
        }
        res.set("Font", fonts);
        let id = self.doc.add_object(dictionary! {
            "Type" => "Page", "Parent" => self.tree, "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()], "Contents" => c, "Resources" => res,
        });
        self.pages.push(id);
        id
    }

    pub fn save(self, catalog: Dictionary) -> Vec<u8> {
        self.save_with(catalog, Dictionary::new())
    }

    pub fn save_with(mut self, catalog: Dictionary, mut tree: Dictionary) -> Vec<u8> {
        let kids: Vec<Object> = self.pages.iter().map(|p| (*p).into()).collect();
        tree.set("Type", "Pages");
        tree.set("Count", kids.len() as i64);
        tree.set("Kids", kids);
        self.doc.objects.insert(self.tree, Object::Dictionary(tree));
        let mut cat = catalog;
        cat.set("Type", "Catalog");
        cat.set("Pages", self.tree);
        let cat = self.doc.add_object(cat);
        self.doc.trailer.set("Root", cat);
        let mut out = Vec::new();
        self.doc.save_to(&mut out).unwrap();
        out
    }
}

const SIDE: usize = 64;

fn dots() -> Vec<u8> {
    (0..SIDE * SIDE).map(|k| (40 + (k * 7919 + k / SIDE * 104_729) % 180) as u8).collect()
}

fn photo_rows_left(pdf: &[u8]) -> usize {
    let all = unpack(pdf);
    dots().chunks(SIDE).filter(|r| has(&all, &r[8..SIDE - 8])).count()
}

pub(super) struct Copy {
    pub pdf: Vec<u8>,
    pub done: crate::clean::Done,
}

impl Copy {
    pub fn kinds(&self) -> &[PageOutcome] {
        &self.done.covered.as_ref().unwrap().pages
    }

    pub fn is_text(&self) -> bool {
        matches!(self.kinds()[0].kind, Kind::Text { .. })
    }

    pub fn is_picture(&self) -> bool {
        matches!(self.kinds()[0].kind, Kind::Picture { .. })
    }
}

pub(super) fn try_whole_way(name: &str, pdf: &[u8], pages: Vec<CoverPage>, whole_lines: bool) -> anyhow::Result<Copy> {
    try_way(name, pdf, pages, whole_lines, true)
}

pub(super) fn try_way(name: &str, pdf: &[u8], pages: Vec<CoverPage>, whole_lines: bool, text: bool) -> anyhow::Result<Copy> {
    engine();
    let d = TestDir::new(&format!("beside-{name}"));
    let src = d.join("a.pdf");
    std::fs::write(&src, pdf).unwrap();
    let options = Options { pages, whole_lines, ..Default::default() };
    let done = if text { clean_as(&src, &options, true) } else { clean(&src, &options) }?;
    let pdf = std::fs::read(&done.output).unwrap();
    Ok(Copy { pdf, done })
}

pub(super) fn whole_way(name: &str, pdf: &[u8], boxes: Vec<[f64; 4]>) -> Copy {
    try_whole_way(name, pdf, vec![CoverPage { page: 0, rects: boxes }], false).unwrap()
}

fn darkest_and_lightest(pdf: &[u8], x0: f64, y0: f64, x1: f64, y1: f64) -> (u8, u8) {
    let g = render_grey(pdf, 0).unwrap();
    let at = |x: f64, y: f64| g.2[(((H - y) / H * g.1 as f64) as u32 * g.0 + (x / W * g.0 as f64) as u32) as usize];
    let v: Vec<u8> = (1..20).flat_map(|i| (1..20).map(move |j| (i, j))).map(|(i, j)| at(x0 + (x1 - x0) * i as f64 / 20.0, y0 + (y1 - y0) * j as f64 / 20.0)).collect();
    (*v.iter().min().unwrap(), *v.iter().max().unwrap())
}

fn with_photo(content: &str) -> Vec<u8> {
    let mut m = Maker::new();
    let p = m.photo();
    m.page(content, dictionary! {"XObject" => dictionary! {"I" => p}});
    m.save(Dictionary::new())
}

const PHOTO: &str = "q 240 0 0 120 100 400 cm /I Do Q";

fn photo_and_name() -> Vec<u8> {
    with_photo(&format!("{PHOTO} BT /F1 12 Tf 100 380 Td ({NAME}) Tj ET"))
}

#[test]
fn a_photo_above_a_covered_name_goes_with_it() {
    let src = photo_and_name();
    assert_eq!(photo_rows_left(&src), SIDE);
    let o = whole_way("photo-and-name", &src, vec![frac(95.0, 372.0, 345.0, 525.0)]);
    assert!(o.is_text(), "{:?}", o.kinds());
    assert_eq!(photo_rows_left(&o.pdf), 0);
    assert!(!raw_has(&o.pdf, NAME));
    assert!(pdfium_text(&o.pdf).contains("Mira"));
    assert!(darkest_and_lightest(&o.pdf, 100.0, 400.0, 340.0, 520.0).1 < 40, "the place of the photo is black");
}

#[test]
fn a_photo_above_a_covered_name_goes_with_whole_lines_too() {
    let o = try_whole_way("photo-and-name-whole", &photo_and_name(), vec![CoverPage { page: 0, rects: vec![frac(95.0, 372.0, 345.0, 525.0)] }], true).unwrap();
    assert_eq!(photo_rows_left(&o.pdf), 0);
    assert!(!raw_has(&o.pdf, NAME));
    assert!(darkest_and_lightest(&o.pdf, 100.0, 400.0, 340.0, 520.0).1 < 40);
}

#[test]
fn the_part_of_a_photo_under_a_box_with_a_name_is_black_and_the_rest_stays() {
    let o = whole_way("photo-half", &photo_and_name(), vec![frac(95.0, 372.0, 220.0, 460.0)]);
    assert!(o.is_text(), "{:?}", o.kinds());
    assert!(darkest_and_lightest(&o.pdf, 100.0, 400.0, 218.0, 458.0).1 < 40);
    assert!(darkest_and_lightest(&o.pdf, 230.0, 470.0, 340.0, 520.0).1 > 90);
    assert!(darkest_and_lightest(&o.pdf, 230.0, 405.0, 340.0, 455.0).1 > 90);
}

fn bars(from: f64, low: f64, high: f64, unit: f64) -> (String, f64) {
    let (mut s, mut x) = (String::new(), from);
    for (i, w) in "31211321123122113211231211312213".bytes().map(|b| (b - b'0') as f64 * unit).enumerate() {
        if i % 2 == 0 {
            s += &format!("{x} {low} {w} {} re ", high - low);
        }
        x += w;
    }
    (s + "f", x)
}

fn rects_of(pdf: &[u8]) -> Vec<Vec<f64>> {
    let c = lopdf::content::Content::decode(full_content(pdf).as_bytes()).unwrap();
    c.operations.iter().filter(|o| o.operator == "re").map(|o| o.operands.iter().filter_map(content::num).collect()).collect()
}

#[test]
fn the_bars_above_a_covered_number_go_with_it() {
    let mut m = Maker::new();
    let (b, _) = bars(74.0, 415.0, 445.0, 2.0);
    m.page(&format!("0 g {b} BT /F1 12 Tf 72 385 Td (Code 4006381333931 paid) Tj ET"), Dictionary::new());
    let x = 72.0 + hw("Code ", 12.0);
    let right = x + hw("4006381333931", 12.0);
    let src = m.save(Dictionary::new());
    let inside = |v: &Vec<f64>| v[0] > x && v[0] + v[2] < right && (v[1] - 415.0).abs() < 0.01;
    assert!(rects_of(&src).iter().filter(|v| inside(v)).count() > 5);
    let o = whole_way("bars", &src, vec![frac(x, 378.0, right, 455.0)]);
    assert!(o.is_text(), "{:?}", o.kinds());
    assert_eq!(rects_of(&o.pdf).iter().filter(|v| inside(v)).count(), 0, "{:?}", rects_of(&o.pdf));
    assert!(!raw_has(&o.pdf, "4006381333931"));
    assert!(rects_of(&o.pdf).iter().any(|v| v[0] + v[2] < x && (v[3] - 30.0).abs() < 0.01), "the bars beside the box stay");
    assert!(darkest_and_lightest(&o.pdf, x + 2.0, 418.0, right - 2.0, 442.0).1 < 40);
}

#[test]
fn thin_bars_beside_a_covered_number_make_a_picture() {
    let mut m = Maker::new();
    let x = 72.0 + hw("Code 4006381", 12.0) + 14.0;
    let (b, end) = bars(x, 384.0, 396.0, 0.7);
    m.page(&format!("0 g {b} BT /F1 12 Tf 72 385 Td (Code 4006381) Tj ET"), Dictionary::new());
    let o = whole_way("thin-bars", &m.save(Dictionary::new()), vec![frac(72.0 + hw("Code ", 12.0), 381.0, end + 3.0, 399.0)]);
    assert!(o.is_picture(), "{:?}", o.kinds());
}

#[test]
fn a_signature_beside_a_covered_name_makes_a_picture() {
    let line = format!("BT /F1 12 Tf 72 500 Td ({NAME}) Tj ET");
    let end = 72.0 + hw(NAME, 12.0);
    let covered = vec![frac(71.0, 492.0, end + 100.0, 516.0)];
    let picture = with_photo(&format!("{line} q 60 0 0 18 {} 495 cm /I Do Q", end + 25.0));
    let o = whole_way("signature-picture", &picture, covered.clone());
    assert!(o.is_picture(), "{:?}", o.kinds());
    assert_eq!(photo_rows_left(&o.pdf), 0);
    let mut m = Maker::new();
    let s = end + 25.0;
    m.page(&format!("{line} 1 w {s} 498 m {} 512 {} 490 {} 508 c S", s + 20.0, s + 40.0, s + 60.0), Dictionary::new());
    let o = whole_way("signature-curve", &m.save(Dictionary::new()), covered);
    assert!(o.is_picture(), "{:?}", o.kinds());
}

#[test]
fn a_caption_inside_a_covered_photo_makes_a_picture() {
    let src = with_photo(&format!("{PHOTO} 1 g BT /F1 12 Tf 110 410 Td (Mr Z) Tj ET 0 g"));
    let o = whole_way("caption", &src, vec![frac(98.0, 398.0, 342.0, 522.0)]);
    assert!(o.is_picture(), "{:?}", o.kinds());
    assert_eq!(photo_rows_left(&o.pdf), 0);
    assert!(darkest_and_lightest(&o.pdf, 100.0, 400.0, 340.0, 520.0).1 < 40);
}

#[test]
fn a_picture_between_two_covered_lines_goes_with_them() {
    let src = with_photo(&format!("BT /F1 12 Tf 72 500 Td ({NAME}) Tj ET q 80 0 0 40 80 445 cm /I Do Q BT /F1 12 Tf 72 420 Td (Street 14) Tj ET"));
    let o = whole_way("between", &src, vec![frac(70.0, 412.0, 170.0, 514.0)]);
    assert!(o.is_text(), "{:?}", o.kinds());
    assert_eq!(photo_rows_left(&o.pdf), 0);
    assert!(!raw_has(&o.pdf, NAME) && !raw_has(&o.pdf, "Street"));
    assert!(darkest_and_lightest(&o.pdf, 80.0, 445.0, 160.0, 485.0).1 < 40);
}

#[test]
fn a_small_picture_close_to_a_covered_name_is_not_left() {
    let end = 72.0 + hw(NAME, 12.0);
    let src = with_photo(&format!("BT /F1 12 Tf 72 500 Td ({NAME}) Tj ET q 8 0 0 8 {} 500 cm /I Do Q", end + 2.0));
    let o = whole_way("icon", &src, vec![frac(71.0, 495.0, end + 11.5, 512.0)]);
    assert_eq!(photo_rows_left(&o.pdf), 0, "{:?}", o.kinds());
}

#[test]
fn a_covered_cell_with_its_rules_stays_text() {
    let mut m = Maker::new();
    let mut c = String::from("0.5 w ");
    for (i, (a, b)) in [("Name", "City"), (NAME, "Rome"), ("Dana", "Oslo"), ("Mira", "Bern")].iter().enumerate() {
        let y = 720.0 - 22.0 * i as f64;
        c += &format!("BT /F1 12 Tf 76 {y} Td ({a}) Tj ET BT /F1 12 Tf 204 {y} Td ({b}) Tj ET 72 {0} m 330 {0} l S ", y - 6.0);
        for x in [72.0, 200.0, 330.0] {
            c += &format!("{x} {} m {x} {} l S ", y - 6.0, y + 16.0);
        }
    }
    m.page(&c, Dictionary::new());
    let src = m.save(Dictionary::new());
    for (k, b) in [frac(70.0, 690.0, 202.0, 716.0), frac(74.0, 694.0, 198.0, 712.0)].into_iter().enumerate() {
        let o = whole_way(&format!("cell-{k}"), &src, vec![b]);
        assert!(o.is_text(), "box {k}: {:?}", o.kinds());
        assert!(!raw_has(&o.pdf, NAME));
        assert!(pdfium_text(&o.pdf).contains("Oslo"));
    }
}

#[test]
fn a_tight_box_over_a_word_on_a_shaded_row_stays_text() {
    let mut m = Maker::new();
    m.page(&format!("0.9 g 72 494 300 20 re f 0 g BT /F1 12 Tf 76 500 Td ({NAME}) Tj ET"), Dictionary::new());
    let src = m.save(Dictionary::new());
    let end = 76.0 + hw(NAME, 12.0);
    for (k, b) in [frac(76.3, 497.0, end - 0.3, 509.5), frac(74.0, 490.0, end + 40.0, 518.0)].into_iter().enumerate() {
        let o = whole_way(&format!("shaded-{k}"), &src, vec![b]);
        assert!(o.is_text(), "box {k}: {:?}", o.kinds());
        assert!(!raw_has(&o.pdf, NAME));
    }
}

#[test]
fn what_is_left_of_a_photo_and_its_name_says_nothing_about_the_name() {
    let copy = |name: &str, b: [f64; 4]| {
        let src = with_photo(&format!("{PHOTO} BT /F1 12 Tf 100 380 Td ({name}) Tj ET BT /F1 12 Tf 100 352 Td (Dana) Tj ET BT /F1 12 Tf 100 338 Td (Mira) Tj ET"));
        let o = whole_way(&format!("same-{name}-{}", b[2]), &src, vec![b]);
        assert!(o.is_text(), "{name}: {:?}", o.kinds());
        o.pdf
    };
    for b in [frac(95.0, 372.0, 345.0, 525.0), frac(95.0, 372.0, 220.0, 460.0)] {
        let first = copy("Li", b);
        for name in ["Zanzibarov", "Mimmi", "Wolfgang Amadeus", "Ann"] {
            assert!(copy(name, b) == first, "the copy for {name} is another one");
        }
    }
}
