use lopdf::{Dictionary, Document, Object, Stream};

pub(super) const LARGEST: usize = 256 << 20;
pub(super) const STRANGE: &str = "a picture in this PDF is packed in a way that Clean cannot read, so its details could not be removed and no copy was made";

pub(super) enum Packed {
    No,
    Jpeg(Vec<u8>, Option<Object>),
    Strange,
}

fn names(doc: &Document, d: &Dictionary) -> Option<Vec<Vec<u8>>> {
    let name = |o: &Object| doc.dereference(o).ok().and_then(|(_, o)| o.as_name().ok()).map(<[u8]>::to_vec);
    match d.get(b"Filter").ok().map(|o| doc.dereference(o).map(|(_, o)| o)) {
        None | Some(Ok(Object::Null)) => Some(Vec::new()),
        Some(Ok(Object::Array(a))) => a.iter().map(name).collect(),
        Some(Ok(o)) => name(o).map(|n| vec![n]),
        Some(Err(_)) => None,
    }
}

fn is_dct(n: &[u8]) -> bool {
    n == b"DCTDecode" || n == b"DCT"
}

fn picture(d: &Dictionary) -> bool {
    d.get(b"Subtype").and_then(|o| o.as_name()).is_ok_and(|n| n == b"Image")
}

pub(super) fn packed(doc: &Document, s: &Stream) -> Packed {
    let Some(names) = names(doc, &s.dict) else { return if picture(&s.dict) { Packed::Strange } else { Packed::No } };
    let Some(at) = names.iter().position(|n| is_dct(n)) else { return Packed::No };
    if at + 1 != names.len() {
        return Packed::Strange;
    }
    let value = |o: &Object| doc.dereference(o).map(|(_, o)| o.clone()).unwrap_or(Object::Null);
    let given = s.dict.get(b"DecodeParms").or_else(|_| s.dict.get(b"DP")).ok().map(value);
    let each: Vec<Object> = match given {
        Some(Object::Array(a)) => names.iter().enumerate().map(|(k, _)| a.get(k).map_or(Object::Null, value)).collect(),
        Some(o @ Object::Dictionary(_)) if names.len() == 1 => vec![o],
        Some(Object::Dictionary(_)) => return Packed::Strange,
        _ => vec![Object::Null; names.len()],
    };
    let last = each.last().filter(|o| matches!(o, Object::Dictionary(_))).cloned();
    if at == 0 {
        return Packed::Jpeg(s.content.clone(), last);
    }
    let mut d = Dictionary::new();
    d.set("Filter", Object::Array(names[..at].iter().map(|n| Object::Name(n.clone())).collect()));
    d.set("DecodeParms", Object::Array(each[..at].to_vec()));
    match Stream::new(d, s.content.clone()).decompressed_content_with_limit(LARGEST) {
        Ok(data) if data.starts_with(&[0xFF, 0xD8]) => Packed::Jpeg(data, last),
        _ => Packed::Strange,
    }
}

pub(super) fn change(doc: &mut Document, new: &dyn Fn(&[u8]) -> Option<Vec<u8>>) -> anyhow::Result<()> {
    let ids: Vec<_> = doc.objects.iter().filter(|(_, o)| matches!(o, Object::Stream(_))).map(|(id, _)| *id).collect();
    for id in ids {
        let Ok(Object::Stream(s)) = doc.get_object(id) else { continue };
        let (data, last) = match packed(doc, s) {
            Packed::No => continue,
            Packed::Strange => anyhow::bail!(STRANGE),
            Packed::Jpeg(data, last) => (data, last),
        };
        let data = new(&data).unwrap_or(data);
        if let Ok(Object::Stream(s)) = doc.get_object_mut(id) {
            s.dict.remove(b"DecodeParms");
            s.dict.remove(b"DP");
            s.dict.set("Filter", "DCTDecode");
            if let Some(l) = last {
                s.dict.set("DecodeParms", l);
            }
            s.set_content(data);
        }
    }
    Ok(())
}
