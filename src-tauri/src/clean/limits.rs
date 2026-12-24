use anyhow::{bail, Result};
use lopdf::{DecompressError, Document, Error, Object, ObjectId, Stream};
use std::collections::{HashMap, HashSet};

pub(super) const PAGE_GROUPS_DEEP: usize = 60;
pub(super) const OPERATIONS_ON_A_PAGE: usize = 1_200_000;
pub(super) const OPERATIONS_IN_ALL: usize = 10_000_000;
pub(super) const UNPACKED_AT_ONCE: usize = 256 << 20;
pub(super) const UNPACKED_IN_ALL: usize = 1 << 30;
pub(super) const TABLE_ENTRIES: usize = 1_000_000;
pub(super) const LAST_CODE: u32 = 0xFFFF;

const GROUPS: &str = "the groups of pages in this PDF are nested without end or lead in a circle, so Clean cannot read it and no copy was made";
const LARGE: &str = "this PDF unpacks to more than Clean can hold safely, so no copy was made";
const BUSY: &str = "this PDF has too many drawing instructions for Clean to cover parts of it safely, so no copy was made";

pub(super) fn page_groups(doc: &Document) -> Result<Vec<ObjectId>> {
    let root = doc.catalog().ok().and_then(|c| c.get(b"Pages").ok()).and_then(|o| o.as_reference().ok());
    let mut todo: Vec<(ObjectId, usize)> = root.map(|r| (r, 0)).into_iter().collect();
    let mut seen: HashSet<ObjectId> = HashSet::new();
    let mut groups = Vec::new();
    while let Some((id, depth)) = todo.pop() {
        let Ok(d) = doc.get_dictionary(id) else { continue };
        let Some(kids) = d.get(b"Kids").ok().and_then(|k| doc.dereference(k).ok()).and_then(|(_, k)| k.as_array().ok()) else { continue };
        if depth > PAGE_GROUPS_DEEP || !seen.insert(id) {
            bail!(GROUPS);
        }
        groups.push(id);
        todo.extend(kids.iter().filter_map(|k| k.as_reference().ok()).map(|k| (k, depth + 1)));
    }
    Ok(groups)
}

pub(super) fn operations(d: &[u8]) -> usize {
    let mut n = 0;
    each_operator(d, &mut |_, _| n += 1);
    n
}

pub(super) fn each_operator(d: &[u8], seen: &mut dyn FnMut(&[u8], &[u8])) {
    let blank = |b: u8| matches!(b, 0 | 9 | 10 | 12 | 13 | 32);
    let end = |b: u8| blank(b) || matches!(b, b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'{' | b'}' | b'/' | b'%');
    let (mut i, mut before) = (0, 0..0);
    while i < d.len() {
        match d[i] {
            b'(' => {
                let mut open = 0usize;
                while i < d.len() {
                    match d[i] {
                        b'\\' => i += 1,
                        b'(' => open += 1,
                        b')' => open -= 1,
                        _ => {}
                    }
                    i += 1;
                    if open == 0 {
                        break;
                    }
                }
            }
            b'%' => i += d[i..].iter().position(|b| matches!(b, 10 | 13)).unwrap_or(d.len() - i),
            b'/' => i += 1 + d[i + 1..].iter().position(|b| end(*b)).unwrap_or(d.len() - i - 1),
            b if end(b) => i += 1,
            b => {
                let len = d[i..].iter().position(|b| end(*b)).unwrap_or(d.len() - i);
                if b.is_ascii_alphabetic() || matches!(b, b'\'' | b'"') {
                    seen(&d[i..i + len], &d[before]);
                }
                before = i..i + len;
                let picture = &d[i..i + len] == b"ID";
                i += len;
                if picture {
                    let close = |w: &[u8]| blank(w[0]) && &w[1..3] == b"EI" && w.get(3).is_none_or(|b| end(*b));
                    i += (0..(d.len() - i).saturating_sub(2)).find(|k| close(&d[i + k..d.len().min(i + k + 4)])).map_or(d.len() - i, |k| k + 1);
                }
            }
        }
    }
}

fn unpacked(s: &Stream) -> Result<Vec<u8>> {
    match s.decompressed_content_with_limit(UNPACKED_AT_ONCE) {
        Ok(d) => Ok(d),
        Err(Error::Decompress(DecompressError::MemoryLimitExceeded { .. })) => bail!(LARGE),
        Err(_) => Ok(Vec::new()),
    }
}

pub(super) fn size(doc: &Document) -> Result<()> {
    let name = |s: &Stream, k: &[u8]| s.dict.get(k).ok().and_then(|o| o.as_name().ok()).unwrap_or(b"").to_vec();
    let mut busy: HashMap<ObjectId, (usize, usize)> = HashMap::new();
    let mut bytes = 0;
    let pages = doc.get_pages();
    let written: HashSet<ObjectId> = pages.values().flat_map(|p| doc.get_page_contents(*p)).collect();
    for (id, o) in &doc.objects {
        let Object::Stream(s) = o else { continue };
        if name(s, b"Subtype") == b"Image" || name(s, b"Type") == b"EmbeddedFile" {
            continue;
        }
        let d = unpacked(s)?;
        bytes += d.len();
        if bytes > UNPACKED_IN_ALL {
            bail!(LARGE);
        }
        let n = if written.contains(id) || s.dict.has(b"BBox") { operations(&d) } else { 0 };
        if n > OPERATIONS_ON_A_PAGE {
            bail!(BUSY);
        }
        if written.contains(id) {
            busy.insert(*id, (n, d.len()));
        }
    }
    let mut all = 0;
    for p in pages.values() {
        let parts = doc.get_page_contents(*p).into_iter().filter_map(|c| busy.get(&c)).fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1));
        all += parts.0;
        if parts.0 > OPERATIONS_ON_A_PAGE || all > OPERATIONS_IN_ALL {
            bail!(BUSY);
        }
        if parts.1 > UNPACKED_AT_ONCE {
            bail!(LARGE);
        }
    }
    Ok(())
}

pub(super) fn page_content(doc: &Document, page: ObjectId) -> Option<Vec<u8>> {
    let mut all = Vec::new();
    for id in doc.get_page_contents(page) {
        let Ok(Object::Stream(s)) = doc.get_object(id) else { continue };
        match s.decompressed_content_with_limit(UNPACKED_AT_ONCE - all.len()) {
            Ok(d) => all.extend_from_slice(&d),
            Err(Error::Decompress(DecompressError::MemoryLimitExceeded { .. })) => return None,
            Err(_) => {}
        }
        all.push(b'\n');
        if all.len() >= UNPACKED_AT_ONCE {
            return None;
        }
    }
    Some(all)
}

#[cfg(test)]
mod tests {
    use super::operations;

    #[test]
    fn instructions_are_counted_without_reading_them_all() {
        let some = b"q 1 0 0 1 0 0 cm /F1 12 Tf (not (a) q \\) Q) Tj [(a) -20 (b)] TJ <41> ' % q Q q\nBI /W 1 ID q Q q Q\nEI Q T* f*";
        assert_eq!(operations(some), 12);
        assert_eq!(operations(b""), 0);
        assert_eq!(operations(b"(never closed q Q"), 0);
        assert_eq!(operations(b"q ID never closed"), 2);
        assert_eq!(operations(&b"q Q ".repeat(1000)), 2000);
    }
}
