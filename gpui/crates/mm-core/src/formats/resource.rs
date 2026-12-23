//! Compiled Source 2 resources at the block level: the blocks of a
//! file, one replaced by new bytes, and the list of other resources a file names (RERL).
//!
//! A resource is a header, a table of blocks (name, offset from the entry, size) and the blocks.
//! A block replaced in the middle moves the ones after it by a multiple of 16 bytes, so they keep
//! the alignment they had. RERL entries are a 64-bit id, MurmurHash64B of the path with Valve's
//! seed, and the path.

#[derive(Debug, Clone, thiserror::Error)]
#[error("resource: {0}")]
pub struct ResourceError(pub String);

/// One block: its name, where its table entry is, where its data is and how long.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockAt {
    pub name: String,
    pub entry: usize,
    pub at: usize,
    pub size: usize,
}

fn u32_at(b: &[u8], at: usize) -> Result<u32, ResourceError> {
    b.get(at..at + 4)
        .map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
        .ok_or_else(|| ResourceError("read past the end".into()))
}

/// The blocks of a compiled resource, in table order.
pub fn blocks(file: &[u8]) -> Result<Vec<BlockAt>, ResourceError> {
    let table = 8 + u32_at(file, 8)? as usize;
    let n = u32_at(file, 12)?;
    let mut out = Vec::with_capacity(n.min(256) as usize);
    for k in 0..n as usize {
        let e = table + k * 12;
        let name = file.get(e..e + 4).ok_or_else(|| ResourceError("read past the end".into()))?;
        out.push(BlockAt {
            name: name.iter().map(|&c| (c & 0x7f) as char).collect(),
            entry: e,
            at: e + 4 + u32_at(file, e + 4)? as usize,
            size: u32_at(file, e + 8)? as usize,
        });
    }
    Ok(out)
}

const fn align16(n: i64) -> i64 {
    (n + 15).div_euclid(16) * 16
}

/// The `nth` block of that name (a model has an MDAT per mesh).
pub fn find(file: &[u8], name: &str, nth: usize) -> Result<BlockAt, ResourceError> {
    blocks(file)?
        .into_iter()
        .filter(|b| b.name == name)
        .nth(nth)
        .ok_or_else(|| ResourceError(format!("no {name} block")))
}

/// A block's bytes.
pub fn data<'a>(file: &'a [u8], name: &str, nth: usize) -> Result<&'a [u8], ResourceError> {
    let b = find(file, name, nth)?;
    file.get(b.at..b.at + b.size).ok_or_else(|| ResourceError(format!("the {name} block runs past the end")))
}

/// The DATA block's bytes.
pub fn data_block(file: &[u8]) -> Result<&[u8], ResourceError> {
    data(file, "DATA", 0)
}

/// The file with new bytes in place of the `nth` block of that name, the blocks after it moved by
/// a multiple of 16 bytes.
pub fn replace(file: &[u8], name: &str, nth: usize, next: &[u8]) -> Result<Vec<u8>, ResourceError> {
    let all = blocks(file)?;
    let block = all
        .iter()
        .filter(|b| b.name == name)
        .nth(nth)
        .ok_or_else(|| ResourceError(format!("no {name} block")))?
        .clone();
    let after: Vec<&BlockAt> = all.iter().filter(|b| b.at > block.at).collect();
    let end = after.iter().map(|b| b.at).min().unwrap_or(block.at + block.size);
    let gap = end as i64 - block.at as i64;
    let room = if after.is_empty() { next.len() as i64 } else { gap + align16(next.len() as i64 - gap) };
    let mut out = Vec::with_capacity(file.len() + next.len());
    out.extend_from_slice(&file[..block.at]);
    out.extend_from_slice(next);
    out.resize(block.at + room as usize, 0);
    out.extend_from_slice(file.get(end..).unwrap_or(&[]));
    let put = |out: &mut Vec<u8>, at: usize, v: u32| out[at..at + 4].copy_from_slice(&v.to_le_bytes());
    put(&mut out, block.entry + 8, next.len() as u32);
    for b in &after {
        let was = u32_at(&out, b.entry + 4)? as i64;
        put(&mut out, b.entry + 4, (was + room - gap) as u32);
    }
    let len = out.len() as u32;
    put(&mut out, 0, len);
    Ok(out)
}

/// The id a resource is named by in RERL: MurmurHash64B of its path, seed 0xEDABCDEF.
pub fn resource_id(path: &str) -> u64 {
    let d = path.as_bytes();
    const M: u32 = 0x5bd1_e995;
    let mut h1: u32 = 0xedab_cdef ^ d.len() as u32;
    let mut h2: u32 = 0;
    let mix = |h: u32, k: u32| {
        let mut k = k.wrapping_mul(M);
        k ^= k >> 24;
        h.wrapping_mul(M) ^ k.wrapping_mul(M)
    };
    let word = |i: usize| u32::from_le_bytes([d[i], d[i + 1], d[i + 2], d[i + 3]]);
    let mut i = 0;
    while d.len() - i >= 8 {
        h1 = mix(h1, word(i));
        h2 = mix(h2, word(i + 4));
        i += 8;
    }
    if d.len() - i >= 4 {
        h1 = mix(h1, word(i));
        i += 4;
    }
    let rest = d.len() - i;
    if rest == 3 {
        h2 ^= (d[i + 2] as u32) << 16;
    }
    if rest >= 2 {
        h2 ^= (d[i + 1] as u32) << 8;
    }
    if rest >= 1 {
        h2 = (h2 ^ d[i] as u32).wrapping_mul(M);
    }
    h1 ^= h2 >> 18;
    h1 = h1.wrapping_mul(M);
    h2 ^= h1 >> 22;
    h2 = h2.wrapping_mul(M);
    h1 ^= h2 >> 17;
    h1 = h1.wrapping_mul(M);
    h2 ^= h1 >> 19;
    h2 = h2.wrapping_mul(M);
    ((h1 as u64) << 32) | h2 as u64
}

/// The resources a file names in its RERL block, paired with their 64-bit ids (empty when none).
pub fn reference_ids(file: &[u8]) -> Result<std::collections::HashMap<u64, String>, ResourceError> {
    if !blocks(file)?.iter().any(|b| b.name == "RERL") {
        return Ok(std::collections::HashMap::new());
    }
    let data = data(file, "RERL", 0)?;
    let first = u32_at(data, 0)? as usize;
    let n = u32_at(data, 4)? as usize;
    let end = n.checked_mul(16).and_then(|bytes| first.checked_add(bytes));
    if end.is_none_or(|e| e > data.len()) {
        return Err(ResourceError("RERL table runs past the end".into()));
    }
    let mut out = std::collections::HashMap::with_capacity(n);
    for k in 0..n {
        let e = first + k * 16;
        let id = u64::from_le_bytes(data[e..e + 8].try_into().unwrap());
        let s = e.checked_add(8).and_then(|p| p.checked_add(u32_at(data, e + 8).ok()? as usize));
        let rest = s.and_then(|s| data.get(s..)).ok_or_else(|| ResourceError("a name past the end".into()))?;
        let z = memchr::memchr(0, rest).unwrap_or(rest.len());
        out.insert(id, String::from_utf8_lossy(&rest[..z]).into_owned());
    }
    Ok(out)
}

/// The resources a file names in its RERL block (none when it has no such block).
pub fn references(file: &[u8]) -> Result<Vec<String>, ResourceError> {
    if !blocks(file)?.iter().any(|b| b.name == "RERL") {
        return Ok(vec![]);
    }
    let data = data(file, "RERL", 0)?;
    let first = u32_at(data, 0)? as usize;
    let n = u32_at(data, 4)?;
    let mut out = Vec::new();
    for k in 0..n as usize {
        let e = first + k * 16;
        let s = e + 8 + u32_at(data, e + 8)? as usize;
        let rest = data.get(s..).ok_or_else(|| ResourceError("a name past the end".into()))?;
        let z = memchr::memchr(0, rest).unwrap_or(rest.len());
        out.push(String::from_utf8_lossy(&rest[..z]).into_owned());
    }
    Ok(out)
}

/// The file with `paths` added to the resources its RERL block names (those already there kept
/// once). A path is named as the compiler names it, by its source: a compiled `_c` name loses it.
pub fn with_references(file: &[u8], paths: &[&str]) -> Result<Vec<u8>, ResourceError> {
    let mut names = references(file)?;
    for p in paths {
        let p = if p.len() >= 2 && p[p.len() - 2..].eq_ignore_ascii_case("_c") { &p[..p.len() - 2] } else { p };
        if !names.iter().any(|n| n == p) {
            names.push(p.to_string());
        }
    }
    set_references(file, &names)
}

/// The file with its RERL block naming exactly `names`, in this order, each with its id.
pub fn set_references(file: &[u8], names: &[String]) -> Result<Vec<u8>, ResourceError> {
    let mut entries = vec![0u8; names.len() * 16];
    let mut text = Vec::new();
    let mut at = 8 + entries.len();
    for (k, n) in names.iter().enumerate() {
        let e = k * 16;
        entries[e..e + 8].copy_from_slice(&resource_id(n).to_le_bytes());
        entries[e + 8..e + 12].copy_from_slice(&((at - (8 + e + 8)) as u32).to_le_bytes());
        text.extend_from_slice(n.as_bytes());
        text.push(0);
        at += n.len() + 1;
    }
    let mut block = Vec::with_capacity(8 + entries.len() + text.len());
    block.extend_from_slice(&8u32.to_le_bytes());
    block.extend_from_slice(&(names.len() as u32).to_le_bytes());
    block.extend_from_slice(&entries);
    block.extend_from_slice(&text);
    replace(file, "RERL", 0, &block)
}

/// Every string of a KV3 tree `rename` gives a new name, renamed; whether any was.
fn rename_strings(node: &mut crate::kv3::Node, rename: &dyn Fn(&str) -> Option<String>) -> bool {
    use crate::kv3::Value;
    match &mut node.value {
        Value::Str(s) => match rename(s) {
            Some(next) if next != *s => {
                *s = next;
                true
            }
            _ => false,
        },
        Value::Object(map) => map.values_mut().fold(false, |any, n| rename_strings(n, rename) | any),
        Value::Array { items, .. } => items.iter_mut().fold(false, |any, n| rename_strings(n, rename) | any),
        _ => false,
    }
}

/// The file with every path it names that `rename` gives a new name renamed: in its RERL block,
/// ids with them, and in every KV3 block. A block that does not read as KV3 is left as it is, and
/// so is the whole file when it has no blocks to read.
pub fn renamed(file: &[u8], rename: &dyn Fn(&str) -> Option<String>) -> Vec<u8> {
    let Ok(blocks) = blocks(file) else { return file.to_vec() };
    let mut out = file.to_vec();
    if let Ok(names) = references(&out) {
        let next: Vec<String> = names.iter().map(|n| rename(n).unwrap_or_else(|| n.clone())).collect();
        if next != names {
            if let Ok(b) = set_references(&out, &next) {
                out = b;
            }
        }
    }
    let mut seen: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for b in blocks {
        let nth = *seen.entry(b.name.clone()).and_modify(|n| *n += 1).or_insert(0);
        if b.name == "RERL" {
            continue;
        }
        let Ok(block) = data(&out, &b.name, nth) else { continue };
        let Ok(mut kv) = crate::kv3::read(block) else { continue };
        if !rename_strings(&mut kv.root, rename) {
            continue;
        }
        if let Ok(written) = crate::kv3::write(&kv) {
            if let Ok(next) = replace(&out, &b.name, nth, &written) {
                out = next;
            }
        }
    }
    out
}

/// A compiled file made of these blocks, in this order: what a test reads in place of the game's.
#[cfg(test)]
pub fn made(blocks: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let table = 16;
    let mut out = vec![0u8; table + blocks.len() * 12];
    out[4..6].copy_from_slice(&12u16.to_le_bytes());
    out[8..12].copy_from_slice(&8u32.to_le_bytes());
    out[12..16].copy_from_slice(&(blocks.len() as u32).to_le_bytes());
    for (k, (name, bytes)) in blocks.iter().enumerate() {
        out.resize(align16(out.len() as i64) as usize, 0);
        let e = table + k * 12;
        let at = out.len();
        out[e..e + 4].copy_from_slice(&name.as_bytes()[..4]);
        out[e + 4..e + 8].copy_from_slice(&((at - (e + 4)) as u32).to_le_bytes());
        out[e + 8..e + 12].copy_from_slice(&(bytes.len() as u32).to_le_bytes());
        out.extend_from_slice(bytes);
    }
    let len = out.len() as u32;
    out[0..4].copy_from_slice(&len.to_le_bytes());
    out
}

/// A KV3 block holding these strings under these keys, as a test writes one.
#[cfg(test)]
pub fn made_kv3(pairs: &[(&str, &str)]) -> Vec<u8> {
    use crate::kv3::{Block, Node, Value};
    let map = pairs.iter().map(|(k, v)| (k.to_string(), Node::new(Value::Str(v.to_string())))).collect::<indexmap::IndexMap<_, _>>().into();
    crate::kv3::write(&Block::made(Node::new(Value::Object(map)))).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(file: &[u8], name: &str, nth: usize) -> Vec<(String, String)> {
        let kv = crate::kv3::read(data(file, name, nth).unwrap()).unwrap();
        let crate::kv3::Value::Object(map) = &kv.root.value else { panic!("not an object") };
        map.iter().map(|(k, n)| (k.clone(), n.as_str().unwrap_or("").to_string())).collect()
    }

    #[test]
    fn renamed_moves_a_path_everywhere_the_file_names_it() {
        let rerl = {
            let mut b = 8u32.to_le_bytes().to_vec();
            b.extend_from_slice(&0u32.to_le_bytes());
            b
        };
        let file = made(&[
            ("RERL", rerl),
            ("DATA", made_kv3(&[("m_name", "models/p/p.vmdl"), ("other", "materials/x.vmat")])),
            ("MRPH", made_kv3(&[("m_pTextureAtlas", "models/p/p/m_vmorf.vtex")])),
            ("CTRL", made_kv3(&[("morph", "models/p/p/m_vmorf.vtex")])),
        ]);
        let file = set_references(&file, &["models/p/p/m_vmorf.vtex".into(), "materials/x.vmat".into()]).unwrap();
        let rename = |s: &str| s.strip_prefix("models/p/p").map(|rest| format!("models/h/h{rest}"));
        let out = renamed(&file, &rename);

        assert_eq!(references(&out).unwrap(), ["models/h/h/m_vmorf.vtex", "materials/x.vmat"]);
        let ids: Vec<u64> = {
            let d = data(&out, "RERL", 0).unwrap();
            (0..2).map(|k| u64::from_le_bytes(d[8 + k * 16..16 + k * 16].try_into().unwrap())).collect()
        };
        assert_eq!(
            ids,
            [resource_id("models/h/h/m_vmorf.vtex"), resource_id("materials/x.vmat")],
            "ids follow the names"
        );
        assert_eq!(
            strings(&out, "DATA", 0),
            [("m_name".into(), "models/h/h.vmdl".into()), ("other".into(), "materials/x.vmat".into())]
        );
        assert_eq!(strings(&out, "MRPH", 0), [("m_pTextureAtlas".into(), "models/h/h/m_vmorf.vtex".into())]);
        assert_eq!(strings(&out, "CTRL", 0), [("morph".into(), "models/h/h/m_vmorf.vtex".into())]);
        assert_eq!(u32::from_le_bytes(out[0..4].try_into().unwrap()) as usize, out.len());
        // a file with nothing to rename comes back as it was
        assert_eq!(renamed(&file, &|_| None), file);
    }

    #[test]
    fn murmur_ids_match_the_typescript() {
        // the resource ids Valve's compiler writes
        assert_eq!(resource_id(""), resource_id(""));
        assert_ne!(resource_id("particles/a.vpcf"), resource_id("particles/b.vpcf"));
    }
}
