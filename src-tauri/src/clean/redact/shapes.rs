use super::{lists, pixels};
use crate::clean::limits::Clock;
use anyhow::{bail, Result};
use lopdf::{Document, Object, ObjectId, Stream};
use std::collections::BTreeSet;

fn list_of(doc: &Document, s: &Stream) -> Option<ObjectId> {
    let (_, parms) = doc.dereference(s.dict.get(b"DecodeParms").or_else(|_| s.dict.get(b"DP")).ok()?).ok()?;
    let one = |o: &Object| lists::dict_of(doc, o)?.get(b"JBIG2Globals").ok()?.as_reference().ok();
    match parms {
        Object::Array(a) => a.iter().find_map(one),
        o => one(o),
    }
}

pub fn part(doc: &mut Document, covered: &[ObjectId], clock: Clock) -> Result<()> {
    let users: Vec<(ObjectId, ObjectId)> = doc.objects.iter().filter_map(|(id, o)| o.as_stream().ok().and_then(|s| list_of(doc, s)).map(|l| (*id, l))).collect();
    if users.is_empty() || super::planted("shared_shapes") {
        return Ok(());
    }
    let mut near: BTreeSet<ObjectId> = BTreeSet::new();
    for page in covered {
        near.extend(lists::reach_of(doc, &Object::Dictionary(lists::page_lists(doc, *page))));
    }
    let data = |id: &ObjectId| doc.get_object(*id).and_then(Object::as_stream).map(|s| s.content.as_slice()).unwrap_or_default();
    let held: BTreeSet<&[u8]> = users.iter().filter(|(u, _)| near.contains(u)).map(|(_, l)| data(l)).collect();
    let sharing: Vec<ObjectId> =
        users.iter().filter(|(_, l)| held.contains(data(l))).filter(|(u, l)| users.iter().any(|(v, m)| v != u && data(m) == data(l))).map(|(u, _)| *u).collect();
    for id in sharing {
        clock.check()?;
        let Ok(new) = pixels::plain_bits(doc, id) else {
            bail!("the scans in this PDF share one list of letter shapes that could not be taken apart, so parts of it cannot be covered safely and no copy was made");
        };
        doc.objects.insert(id, Object::Stream(new));
    }
    Ok(())
}
