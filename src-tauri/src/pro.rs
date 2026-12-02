//! Schemaless reader for ProPresenter 7 `.pro` files (protobuf).
//!
//! We deliberately avoid a generated schema: the wire format is walked directly, which keeps
//! working when ProPresenter adds fields. Only a handful of fields are interpreted:
//!
//! * top-level field 2  -> presentation UUID (message, field 1 = string)
//! * top-level field 3  -> presentation name (string)
//! * top-level field 12 -> cue groups (field 1 = group {2 = name}, field 2 = cue UUIDs)
//! * top-level field 13 -> cues (field 1 = UUID); slide text is any RTF blob found beneath a cue

use std::collections::HashMap;

#[derive(Debug, Default)]
pub struct Parsed {
    pub uuid: Option<String>,
    pub name: Option<String>,
    pub slides: Vec<RawSlide>,
}

#[derive(Debug, Clone)]
pub struct RawSlide {
    pub label: String,
    pub rtfs: Vec<Vec<u8>>,
}

#[allow(dead_code)]
enum Val<'a> {
    Varint(u64),
    Bytes(&'a [u8]),
    Other,
}

fn varint(b: &[u8], i: &mut usize) -> Option<u64> {
    let mut r = 0u64;
    let mut shift = 0u32;
    loop {
        let c = *b.get(*i)?;
        *i += 1;
        if shift >= 64 {
            return None;
        }
        r |= ((c & 0x7f) as u64) << shift;
        if c & 0x80 == 0 {
            return Some(r);
        }
        shift += 7;
    }
}

/// Parse one protobuf message level. Returns None if the bytes are not a well-formed message.
fn fields(b: &[u8]) -> Option<Vec<(u32, Val<'_>)>> {
    let mut i = 0usize;
    let mut out = Vec::new();
    while i < b.len() {
        let key = varint(b, &mut i)?;
        let num = (key >> 3) as u32;
        if num == 0 {
            return None;
        }
        match key & 7 {
            0 => {
                let v = varint(b, &mut i)?;
                out.push((num, Val::Varint(v)));
            }
            1 | 5 => {
                let n = if key & 7 == 1 { 8 } else { 4 };
                i = i.checked_add(n)?;
                if i > b.len() {
                    return None;
                }
                out.push((num, Val::Other));
            }
            2 => {
                let len = varint(b, &mut i)? as usize;
                let end = i.checked_add(len)?;
                if end > b.len() {
                    return None;
                }
                out.push((num, Val::Bytes(&b[i..end])));
                i = end;
            }
            _ => return None,
        }
    }
    Some(out)
}

fn bytes_of<'a>(fs: &[(u32, Val<'a>)], num: u32) -> Option<&'a [u8]> {
    fs.iter().find_map(|(n, v)| match v {
        Val::Bytes(b) if *n == num => Some(*b),
        _ => None,
    })
}

fn lossy(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

/// A `UUID` message is `{ string = 1 }`.
fn uuid_msg(b: &[u8]) -> Option<String> {
    let fs = fields(b)?;
    bytes_of(&fs, 1).map(lossy)
}

const RTF_MAGIC: &[u8] = b"{\\rtf";

fn collect_rtf(b: &[u8], out: &mut Vec<Vec<u8>>, depth: usize) {
    if let Some(fs) = fields(b) {
        for (_, v) in fs {
            if let Val::Bytes(p) = v {
                if p.starts_with(RTF_MAGIC) {
                    out.push(p.to_vec());
                } else if depth < 32 && p.len() > 1 {
                    collect_rtf(p, out, depth + 1);
                }
            }
        }
    }
}

pub fn parse(bytes: &[u8]) -> Option<Parsed> {
    let top = fields(bytes)?;
    let name = bytes_of(&top, 3).map(lossy).filter(|s| !s.trim().is_empty());
    let uuid = bytes_of(&top, 2).and_then(uuid_msg);

    // Cues in file order.
    let mut cues: Vec<(Option<String>, Vec<Vec<u8>>)> = Vec::new();
    for (n, v) in &top {
        if let (13, Val::Bytes(c)) = (*n, v) {
            let id = fields(c).and_then(|cf| bytes_of(&cf, 1).and_then(uuid_msg));
            let mut rtfs = Vec::new();
            collect_rtf(c, &mut rtfs, 0);
            cues.push((id, rtfs));
        }
    }

    // Cue groups: (name, cue ids).
    let mut groups: Vec<(String, Vec<String>)> = Vec::new();
    for (n, v) in &top {
        if let (12, Val::Bytes(g)) = (*n, v) {
            let Some(gf) = fields(g) else { continue };
            let gname = bytes_of(&gf, 1)
                .and_then(fields)
                .and_then(|inner| bytes_of(&inner, 2).map(lossy))
                .unwrap_or_default();
            let ids = gf
                .iter()
                .filter_map(|(n, v)| match v {
                    Val::Bytes(b) if *n == 2 => uuid_msg(b),
                    _ => None,
                })
                .collect();
            groups.push((gname, ids));
        }
    }

    let by_id: HashMap<&str, usize> = cues
        .iter()
        .enumerate()
        .filter_map(|(i, (id, _))| id.as_deref().map(|s| (s, i)))
        .collect();

    let mut used = vec![false; cues.len()];
    let mut slides = Vec::new();
    for (gname, ids) in &groups {
        for id in ids {
            if let Some(&ci) = by_id.get(id.as_str()) {
                if !used[ci] {
                    used[ci] = true;
                    slides.push(RawSlide { label: gname.clone(), rtfs: cues[ci].1.clone() });
                }
            }
        }
    }
    for (ci, (_, rtfs)) in cues.iter().enumerate() {
        if !used[ci] {
            slides.push(RawSlide { label: String::new(), rtfs: rtfs.clone() });
        }
    }

    Some(Parsed { uuid, name, slides })
}
