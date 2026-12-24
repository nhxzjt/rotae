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

const JPX_START: &[u8] = b"\0\0\0\x0CjP  ";
const JPX_KEEP: [&[u8]; 6] = [b"jP  ", b"ftyp", b"rreq", b"jp2h", b"jpch", b"jp2c"];

fn picture_boxes(data: &[u8]) -> Option<Vec<u8>> {
    let (mut out, mut at) = (Vec::with_capacity(data.len()), 0);
    while at < data.len() {
        let short = u32::from_be_bytes(data.get(at..at + 4)?.try_into().ok()?) as usize;
        let kind = data.get(at + 4..at + 8)?;
        let len = match short {
            0 => data.len() - at,
            1 => usize::try_from(u64::from_be_bytes(data.get(at + 8..at + 16)?.try_into().ok()?)).ok()?,
            n => n,
        };
        let whole = data.get(at..at.checked_add(len.max(8))?)?;
        if JPX_KEEP.contains(&kind) {
            out.extend_from_slice(whole);
        }
        at += whole.len();
    }
    Some(out)
}

pub(super) fn without_notes(doc: &mut Document) -> anyhow::Result<()> {
    let ids: Vec<_> = doc.objects.iter().filter(|(_, o)| matches!(o, Object::Stream(s) if s.content.starts_with(JPX_START))).map(|(id, _)| *id).collect();
    for id in ids {
        let Ok(Object::Stream(s)) = doc.get_object(id) else { continue };
        if names(doc, &s.dict).is_none_or(|n| n != [b"JPXDecode"]) {
            anyhow::bail!(STRANGE);
        }
        let Some(data) = picture_boxes(&s.content) else { anyhow::bail!(STRANGE) };
        if let Ok(Object::Stream(s)) = doc.get_object_mut(id) {
            s.set_content(data);
        }
    }
    Ok(())
}
