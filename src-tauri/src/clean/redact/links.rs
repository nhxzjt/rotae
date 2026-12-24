use super::hidden::Wanted;
use super::lists::dict_of;
use super::numbers;
use lopdf::{Dictionary, Document, Object, ObjectId, StringFormat};
use std::collections::{BTreeMap, BTreeSet, HashMap};

const DEEPEST: usize = 40;
const MOVES: [&[u8]; 4] = [b"NextPage", b"PrevPage", b"FirstPage", b"LastPage"];

#[derive(Clone)]
enum Target {
    Address(Vec<u8>),
    Place(usize, Vec<Object>),
    Move(Vec<u8>),
}

#[derive(Clone)]
struct Link {
    look: Dictionary,
    to: Target,
}

#[derive(Default)]
pub struct Links {
    on: BTreeMap<usize, Vec<Link>>,
    pub odd: BTreeMap<usize, usize>,
    pub telling: BTreeMap<usize, usize>,
}

struct Places<'a> {
    doc: &'a Document,
    pages: HashMap<ObjectId, usize>,
    names: HashMap<Vec<u8>, Object>,
}

fn value<'a>(doc: &'a Document, d: &'a Dictionary, k: &[u8]) -> Option<&'a Object> {
    d.get(k).ok().and_then(|o| doc.dereference(o).ok()).map(|(_, o)| o)
}

fn leaves(doc: &Document, node: &Dictionary, deep: usize, seen: &mut BTreeSet<ObjectId>, out: &mut HashMap<Vec<u8>, Object>) {
    if let Some(Object::Array(a)) = value(doc, node, b"Names") {
        for p in a.as_chunks::<2>().0 {
            if let Ok((_, Object::String(k, _))) = doc.dereference(&p[0]) {
                out.insert(k.clone(), p[1].clone());
            }
        }
    }
    let Some(Object::Array(kids)) = value(doc, node, b"Kids") else { return };
    for k in kids.iter().filter(|_| deep < DEEPEST) {
        if k.as_reference().is_ok_and(|id| !seen.insert(id)) {
            continue;
        }
        if let Some(d) = dict_of(doc, k) {
            leaves(doc, d, deep + 1, seen, out);
        }
    }
}

impl<'a> Places<'a> {
    fn new(doc: &'a Document) -> Self {
        let mut names = HashMap::new();
        if let Ok(cat) = doc.catalog() {
            if let Some(d) = cat.get(b"Dests").ok().and_then(|o| dict_of(doc, o)) {
                names.extend(d.iter().map(|(k, v)| (k.clone(), v.clone())));
            }
            if let Some(d) = cat.get(b"Names").ok().and_then(|o| dict_of(doc, o)).and_then(|d| d.get(b"Dests").ok()).and_then(|o| dict_of(doc, o)) {
                leaves(doc, d, 0, &mut BTreeSet::new(), &mut names);
            }
        }
        Places { doc, pages: doc.get_pages().into_iter().map(|(no, id)| (id, no as usize - 1)).collect(), names }
    }

    fn find(&self, o: &Object, deep: usize) -> Option<Target> {
        let o = self.doc.dereference(o).ok()?.1;
        match o {
            Object::Name(n) | Object::String(n, _) if deep < 4 => self.find(self.names.get(n)?, deep + 1),
            Object::Dictionary(d) if deep < 4 => self.find(d.get(b"D").ok()?, deep + 1),
            Object::Array(a) => {
                let page = match a.first()? {
                    Object::Reference(id) => *self.pages.get(id)?,
                    Object::Integer(n) => usize::try_from(*n).ok().filter(|n| *n < self.pages.len())?,
                    _ => return None,
                };
                let how: Option<Vec<Object>> = a[1..]
                    .iter()
                    .map(|o| match self.doc.dereference(o).ok()?.1 {
                        o @ (Object::Name(_) | Object::Integer(_) | Object::Real(_) | Object::Null) => Some(o.clone()),
                        _ => None,
                    })
                    .collect();
                Some(Target::Place(page, how?))
            }
            _ => None,
        }
    }

    fn target(&self, link: &Dictionary) -> Option<Target> {
        if let Ok(to) = link.get(b"Dest") {
            return self.find(to, 0);
        }
        let a = link.get(b"A").ok().and_then(|o| dict_of(self.doc, o))?;
        match value(self.doc, a, b"S")?.as_name().ok()? {
            b"URI" => Some(Target::Address(value(self.doc, a, b"URI")?.as_str().ok()?.to_vec())),
            b"GoTo" => self.find(a.get(b"D").ok()?, 0),
            b"Named" => Some(value(self.doc, a, b"N")?.as_name().ok()?).filter(|n| MOVES.contains(n)).map(|n| Target::Move(n.to_vec())),
            _ => None,
        }
    }
}

fn look_of(doc: &Document, d: &Dictionary) -> Option<Dictionary> {
    let mut out = Dictionary::new();
    out.set("Type", "Annot");
    out.set("Subtype", "Link");
    let list = |k: &[u8]| d.get(k).ok().and_then(|o| numbers(doc, o)).map(|v| v.into_iter().map(Object::Real).collect::<Vec<_>>());
    out.set("Rect", list(b"Rect").filter(|v| v.len() == 4)?);
    for k in [b"QuadPoints".as_slice(), b"C"] {
        if let Some(v) = list(k) {
            out.set(k, v);
        }
    }
    if let Some(Object::Integer(f)) = value(doc, d, b"F") {
        out.set("F", *f);
    }
    if let Some(Object::Name(h)) = value(doc, d, b"H").filter(|h| h.as_name().is_ok_and(|h| matches!(h, b"N" | b"I" | b"O" | b"P"))) {
        out.set("H", Object::Name(h.clone()));
    }
    if let Some(Object::Array(b)) = value(doc, d, b"Border") {
        let plain = b.iter().all(|o| super::content::num(o).is_some() || o.as_array().is_ok_and(|a| a.iter().all(|o| super::content::num(o).is_some())));
        if plain {
            out.set("Border", b.clone());
        }
    }
    if let Some(b) = d.get(b"BS").ok().and_then(|o| dict_of(doc, o)) {
        let mut own = Dictionary::new();
        for k in [b"W".as_slice(), b"S"] {
            if let Some(v @ (Object::Integer(_) | Object::Real(_) | Object::Name(_))) = value(doc, b, k) {
                own.set(k, v.clone());
            }
        }
        out.set("BS", own);
    }
    Some(out)
}

fn unescaped(address: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(address.len());
    let mut at = 0;
    while at < address.len() {
        let coded = address.get(at + 1..at + 3).filter(|_| address[at] == b'%').and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok());
        out.push(coded.unwrap_or(address[at]));
        at += if coded.is_some() { 3 } else { 1 };
    }
    out
}

pub fn read(doc: &Document, wanted: &Wanted) -> Links {
    let places = Places::new(doc);
    let mut out = Links::default();
    for (no, page) in doc.get_pages() {
        let index = no as usize - 1;
        let Some(Object::Array(list)) = doc.get_dictionary(page).ok().and_then(|d| value(doc, d, b"Annots")) else { continue };
        for d in list.iter().filter_map(|a| dict_of(doc, a)).filter(|d| value(doc, d, b"Subtype").is_some_and(|n| n.as_name().ok() == Some(b"Link"))) {
            match look_of(doc, d).zip(places.target(d)) {
                Some((_, Target::Address(a))) if wanted.is_in(&String::from_utf8_lossy(&unescaped(&a))) && !super::planted("links_tell") => {
                    *out.telling.entry(index).or_default() += 1;
                }
                Some((look, to)) => out.on.entry(index).or_default().push(Link { look, to }),
                None => {
                    *out.odd.entry(index).or_default() += 1;
                }
            }
        }
    }
    out
}

impl Links {
    pub fn pages(&self) -> impl Iterator<Item = usize> + '_ {
        self.on.keys().chain(self.odd.keys()).chain(self.telling.keys()).copied()
    }

    pub fn kept(&self, index: usize) -> usize {
        self.on.get(&index).map_or(0, Vec::len)
    }

    pub fn left_out(&self, index: usize) -> usize {
        [&self.odd, &self.telling].iter().filter_map(|m| m.get(&index)).sum()
    }

    pub fn put(&self, doc: &mut Document, is_picture: impl Fn(usize) -> bool) -> anyhow::Result<()> {
        let pages: Vec<ObjectId> = doc.get_pages().into_values().collect();
        for (index, links) in self.on.iter().filter(|(i, _)| !is_picture(**i)) {
            let mut list: Vec<Object> = Vec::new();
            for l in links {
                let mut d = l.look.clone();
                match &l.to {
                    Target::Address(a) => {
                        let mut go = Dictionary::new();
                        go.set("S", "URI");
                        go.set("URI", Object::String(a.clone(), StringFormat::Literal));
                        d.set("A", go);
                    }
                    Target::Move(n) => {
                        let mut go = Dictionary::new();
                        go.set("S", "Named");
                        go.set("N", Object::Name(n.clone()));
                        d.set("A", go);
                    }
                    Target::Place(to, how) => {
                        let mut dest = vec![Object::Reference(pages[*to])];
                        if is_picture(*to) {
                            dest.extend(["XYZ".into(), Object::Null, Object::Null, Object::Null]);
                        } else {
                            dest.extend(how.iter().cloned());
                        }
                        d.set("Dest", dest);
                    }
                }
                list.push(Object::Reference(doc.add_object(d)));
            }
            doc.get_dictionary_mut(pages[*index])?.set("Annots", list);
        }
        Ok(())
    }
}
