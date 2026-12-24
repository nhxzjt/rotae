use super::fontcut::{be16, sfnt_table};
use super::{cff, type1};

const NAMES_OF_THE_FONT: [u16; 8] = [1, 4, 6, 16, 18, 21, 22, 25];

#[derive(Default)]
pub struct Said {
    pub names: Vec<Vec<u8>>,
    pub remarks: Vec<Vec<u8>>,
}

pub fn without_digits(d: &[u8]) -> Vec<u8> {
    d.iter().map(|b| if b.is_ascii_digit() { 0 } else { *b }).collect()
}

pub fn said_in(program: &[u8]) -> Said {
    let mut out = Said::default();
    let read = match program.get(..4) {
        Some([0, 1, 0, 0] | b"true" | b"OTTO") => in_sfnt(program, &mut out),
        Some([1, ..]) => in_cff(program, &mut out),
        _ => in_type1(program, &mut out),
    };
    if read.is_none() {
        out.remarks.push(program.to_vec());
    }
    out
}

fn in_sfnt(d: &[u8], out: &mut Said) -> Option<()> {
    let tables = be16(d, 4)? as usize;
    d.get(..12 + tables * 16)?;
    if let Some(names) = sfnt_table(d, b"name") {
        let (count, texts) = (be16(names, 2)? as usize, be16(names, 4)? as usize);
        for at in (0..count).map(|k| 6 + k * 12) {
            let (id, len, from) = (be16(names, at + 6)?, be16(names, at + 8)? as usize, be16(names, at + 10)? as usize);
            let Some(text) = names.get(texts + from..texts + from + len) else { continue };
            if NAMES_OF_THE_FONT.contains(&id) { &mut out.names } else { &mut out.remarks }.push(text.to_vec());
        }
    }
    if let Some(post) = sfnt_table(d, b"post").filter(|p| p.starts_with(&[0, 2, 0, 0])) {
        let mut rest = post.get(34 + be16(post, 32)? as usize * 2..)?;
        while let Some((len, more)) = rest.split_first() {
            let len = (*len as usize).min(more.len());
            out.remarks.push(more[..len].to_vec());
            rest = &more[len..];
        }
    }
    match sfnt_table(d, b"CFF ") {
        Some(program) => in_cff(program, out),
        None => Some(()),
    }
}

fn in_cff(d: &[u8], out: &mut Said) -> Option<()> {
    let (names, strings) = cff::texts(d)?;
    out.names.extend(names);
    out.remarks.extend(strings);
    Some(())
}

fn in_type1(d: &[u8], out: &mut Said) -> Option<()> {
    let (clear, hidden) = type1::opened(d)?;
    let clear_names = slashed(&clear);
    out.names.extend(clear_names);
    out.remarks.extend(clear.split(|b| *b == b'(').skip(1).map(|t| t.split(|b| *b == b')').next().unwrap_or_default().to_vec()));
    out.remarks.extend(slashed(&hidden));
    Some(())
}

fn slashed(d: &[u8]) -> Vec<Vec<u8>> {
    let ends = |b: &u8| !b.is_ascii_graphic() || b"/()<>[]{}%".contains(b);
    d.split(|b| *b == b'/').skip(1).map(|t| t.split(ends).next().unwrap_or_default().to_vec()).filter(|t| !t.is_empty()).collect()
}
