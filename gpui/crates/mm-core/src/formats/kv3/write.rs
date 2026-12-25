//! Writing a block anew from its tree.

use super::*;

const ARRAYS: [u8; 4] = [8, 10, 24, 25];

/// A uint32 0 or 1 stored as its type alone (26, 27) is version 5's: a block written here is version
/// 4 at most, so such a value goes as a plain uint32 (12) with its four bytes.
fn uint32_by_type(t: u8) -> Option<i32> {
    match t {
        26 => Some(0),
        27 => Some(1),
        _ => None,
    }
}

/// A typed array's element type as written: arrays with a one-byte length (24, 25) go as ARRAY_TYPED
/// (10) with a four-byte one, every version reads that; each element in the shape of the type declared.
fn element_type(t: u8) -> u8 {
    if t == 24 || t == 25 {
        10
    } else if uint32_by_type(t).is_some() {
        12
    } else {
        t
    }
}

/// The type a node is written under in its slot. A typed array stays typed, unless it is empty or
/// holds an empty array (Valve never writes an empty typed array), then it goes as a plain one.
fn slot_type(n: &Node) -> u8 {
    match &n.value {
        Value::Object(_) => 9,
        Value::Array { items, element, .. } => match element {
            Some(e) if !items.is_empty() => {
                let holds_empty = ARRAYS.contains(&e.ty)
                    && items.iter().any(|x| matches!(&x.value, Value::Array { items, .. } if items.is_empty()));
                if holds_empty {
                    8
                } else {
                    10
                }
            }
            _ => 8,
        },
        Value::Str(_) => 6,
        Value::Blob(_) => 7,
        Value::Number { ty, .. } | Value::Other { ty, .. } => {
            if uint32_by_type(*ty).is_some() {
                12
            } else {
                *ty
            }
        }
    }
}

struct Writer<'a> {
    kv: &'a Block,
    strings: Vec<String>,
    ids: HashMap<String, i32>,
    l1: Vec<u8>,
    l2: Vec<u8>,
    l4: Vec<u8>,
    l8: Vec<u8>,
    types: Vec<u8>,
    blobs: Vec<&'a [u8]>,
    objects: usize,
    arrays: usize,
}

impl<'a> Writer<'a> {
    fn sid(&mut self, s: &str) -> i32 {
        if s.is_empty() {
            return -1;
        }
        if let Some(&i) = self.ids.get(s) {
            return i;
        }
        let i = self.strings.len() as i32;
        self.strings.push(s.to_string());
        self.ids.insert(s.to_string(), i);
        i
    }
    fn ty(&mut self, t: u8, flag: u8) {
        if flag != 0 {
            self.types.extend([t | 0x80, flag]);
        } else {
            self.types.push(t);
        }
    }
    fn int(&mut self, n: i32) {
        self.l4.extend_from_slice(&n.to_le_bytes());
    }
    fn write(&mut self, n: &'a Node, slot: u8) -> Result<(), Kv3Error> {
        match &n.value {
            Value::Number { ty, cell, raw, .. } => {
                let bytes: Option<&[u8]> = match (raw, cell) {
                    (Some(r), _) => Some(r),
                    (None, Some(c)) => match self.kv.buffers.get(c.buffer as usize).and_then(|b| b.get(c.range())) {
                        None => return err("a number of another block"),
                        there => there,
                    },
                    _ => None,
                };
                match bytes {
                    Some(b) => match b.len() {
                        1 => self.l1.extend_from_slice(b),
                        2 => self.l2.extend_from_slice(b),
                        4 => self.l4.extend_from_slice(b),
                        8 => self.l8.extend_from_slice(b),
                        w => return err(format!("a number {w} bytes wide")),
                    },
                    None => {
                        if let Some(v) = uint32_by_type(*ty) {
                            self.int(v);
                        }
                    }
                }
            }
            Value::Other { ty, value } => {
                if *ty == 2 {
                    self.l1.push(value.unwrap_or(0));
                }
            }
            Value::Str(s) => {
                let i = self.sid(s);
                self.int(i);
            }
            Value::Blob(i) => {
                self.blobs.push(self.kv.blobs.get(*i).ok_or_else(|| Kv3Error("a blob that is not there".into()))?)
            }
            Value::Array { items, element, .. } => {
                self.arrays += 1;
                self.int(items.len() as i32);
                if slot == 10 {
                    let e = element.ok_or_else(|| Kv3Error("a typed array with no element type".into()))?;
                    let t = element_type(e.ty);
                    self.ty(t, e.flag);
                    for x in items {
                        self.write(x, t)?;
                    }
                } else {
                    for x in items {
                        self.ty(slot_type(x), x.flag);
                        self.write(x, slot_type(x))?;
                    }
                }
            }
            Value::Object(m) => {
                self.objects += 1;
                self.int(m.len() as i32);
                for (name, x) in m.iter() {
                    self.ty(slot_type(x), x.flag);
                    let i = self.sid(name);
                    self.int(i);
                    self.write(x, slot_type(x))?;
                }
            }
        }
        Ok(())
    }
}

/// The block written anew from `kv.root`, with the source's format GUID: one buffer, LZ4, the
/// layout of versions 2 to 4 (1 and 2 as 2, 3 as 3, 4 and 5 as 4, so a flag byte means what it meant).
pub fn write(kv: &Block) -> Result<Vec<u8>, Kv3Error> {
    let version: u32 = match kv.version {
        0..=2 => 2,
        3 => 3,
        _ => 4,
    };
    let mut w = Writer {
        kv,
        strings: vec![],
        ids: HashMap::new(),
        l1: vec![],
        l2: vec![],
        l4: vec![],
        l8: vec![],
        types: vec![],
        blobs: vec![],
        objects: 0,
        arrays: 0,
    };
    w.ty(slot_type(&kv.root), kv.root.flag);
    w.write(&kv.root, slot_type(&kv.root))?;

    let mut text = Vec::new();
    for s in &w.strings {
        text.extend_from_slice(s.as_bytes());
        text.push(0);
    }
    let chunks: Vec<Vec<u8>> = w.blobs.iter().flat_map(|b| b.chunks(FRAME)).map(lz4::literals).collect();
    let mut tail = Vec::new();
    for b in &w.blobs {
        tail.extend_from_slice(&(b.len() as i32).to_le_bytes());
    }
    tail.extend_from_slice(&TRAILER.to_le_bytes());
    if !w.blobs.is_empty() {
        for c in &chunks {
            if c.len() > 0xffff {
                return err("a blob frame too long");
            }
            tail.extend_from_slice(&(c.len() as u16).to_le_bytes());
        }
    }
    let mut raw = w.l1.clone();
    let place = |raw: &mut Vec<u8>, b: &[u8], a: usize| {
        raw.resize(align(raw.len(), a), 0);
        raw.extend_from_slice(b);
    };
    if version >= 4 {
        place(&mut raw, &w.l2, 2);
    }
    let mut l4 = (w.strings.len() as i32).to_le_bytes().to_vec();
    l4.extend_from_slice(&w.l4);
    place(&mut raw, &l4, 4);
    place(&mut raw, &w.l8, 8);
    raw.extend_from_slice(&text);
    raw.extend_from_slice(&w.types);
    raw.extend_from_slice(&tail);
    let packed = lz4::literals(&raw);

    let mut head = vec![0u8; if version >= 4 { 72 } else { 64 }];
    head[0..4].copy_from_slice(&(MAGIC + version).to_le_bytes());
    head[4..20].copy_from_slice(&kv.format);
    head[20..24].copy_from_slice(&LZ4.to_le_bytes());
    head[26..28].copy_from_slice(&(FRAME as u16).to_le_bytes());
    put_i32(&mut head, 28, w.l1.len() as i64);
    put_i32(&mut head, 32, 1 + w.l4.len() as i64 / 4);
    put_i32(&mut head, 36, w.l8.len() as i64 / 8);
    put_i32(&mut head, 40, (text.len() + w.types.len()) as i64);
    // where there are more than fit, Valve's files say the most that does (Dawnbreaker's motions)
    let most = |n: usize| (n.min(0xffff) as u16).to_le_bytes();
    head[44..46].copy_from_slice(&most(w.objects));
    head[46..48].copy_from_slice(&most(w.arrays));
    put_i32(&mut head, 48, raw.len() as i64);
    put_i32(&mut head, 52, packed.len() as i64);
    put_i32(&mut head, 56, w.blobs.len() as i64);
    put_i32(&mut head, 60, w.blobs.iter().map(|b| b.len() as i64).sum());
    if version >= 4 {
        put_i32(&mut head, 64, w.l2.len() as i64 / 2); // and 0 for the frame table's size, as Valve's version 4 files have
    }
    let mut out = head;
    out.extend_from_slice(&packed);
    if !w.blobs.is_empty() {
        for c in &chunks {
            out.extend_from_slice(c);
        }
        out.extend_from_slice(&TRAILER.to_le_bytes());
    }
    Ok(out)
}
