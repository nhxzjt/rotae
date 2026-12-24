use super::{lists, pixels, ties};
use crate::clean::limits::Clock;
use anyhow::Result;
use lopdf::{Document, Object, ObjectId, Stream};
use std::collections::{BTreeMap, BTreeSet};

const LARGEST: usize = 64 << 20;

fn list_of(doc: &Document, s: &Stream) -> Option<ObjectId> {
    let (_, parms) = doc.dereference(s.dict.get(b"DecodeParms").or_else(|_| s.dict.get(b"DP")).ok()?).ok()?;
    let one = |o: &Object| lists::dict_of(doc, o)?.get(b"JBIG2Globals").ok()?.as_reference().ok();
    match parms {
        Object::Array(a) => a.iter().find_map(one),
        o => one(o),
    }
}

fn users(doc: &Document) -> BTreeMap<ObjectId, u64> {
    let key =
        |id: ObjectId| doc.get_object(id).and_then(Object::as_stream).ok().map(|s| ties::key_of(&s.decompressed_content_with_limit(LARGEST).unwrap_or_else(|_| s.content.clone())));
    doc.objects.iter().filter_map(|(id, o)| Some((*id, key(list_of(doc, o.as_stream().ok()?)?)?))).collect()
}

fn near(doc: &Document, pages: &[ObjectId]) -> BTreeSet<ObjectId> {
    pages.iter().flat_map(|p| lists::reach(doc, *p).into_iter().chain(lists::reach_of(doc, &Object::Dictionary(lists::page_lists(doc, *p))))).collect()
}

pub fn shared_by(doc: &Document, covered: &[ObjectId]) -> BTreeSet<u64> {
    let users = users(doc);
    if users.is_empty() || super::planted("shared_shapes") {
        return BTreeSet::new();
    }
    let near = near(doc, covered);
    let held = users.iter().filter(|(u, _)| near.contains(u)).map(|(_, k)| *k);
    held.filter(|k| users.values().filter(|l| *l == k).count() > 1).collect()
}

pub fn part(doc: &mut Document, held: &BTreeSet<u64>, rest: &[ObjectId], clock: Clock) -> Result<BTreeSet<ObjectId>> {
    let mut stuck = BTreeSet::new();
    if held.is_empty() {
        return Ok(stuck);
    }
    let near = near(doc, rest);
    for id in users(doc).into_iter().filter(|(u, k)| held.contains(k) && near.contains(u)).map(|(u, _)| u) {
        clock.check()?;
        match pixels::plain_bits(doc, id) {
            Ok(new) => drop(doc.objects.insert(id, Object::Stream(new))),
            Err(_) => drop(stuck.insert(id)),
        }
    }
    Ok(stuck)
}
