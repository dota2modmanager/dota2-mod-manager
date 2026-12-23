//! KV3 as text, the way Valve's sources are written (`.vpcf`, `.vsndevts`, `.vmat` in KV3...):
//! read into the tree the binary writer takes, and written back out of a binary block. A string can
//! carry a flag (`resource:"x.vmat"`, `soundevent:"x"`...), which the binary keeps in the byte
//! after its type.

use indexmap::IndexMap;

use crate::kv3::{Block, Node, Value};

/// The flags a value can carry, by the byte the binary stores and the word the text writes.
pub const FLAGS: [(u8, &str); 5] =
    [(1, "resource"), (2, "resource_name"), (3, "panorama"), (4, "soundevent"), (5, "subclass")];

fn flag_of(word: &str) -> Option<u8> {
    FLAGS.iter().find(|(_, w)| *w == word).map(|(f, _)| *f)
}
fn word_of(flag: u8) -> Option<&'static str> {
    FLAGS.iter().find(|(f, _)| *f == flag).map(|(_, w)| *w)
}

/// A whole number as the compiler stores one: 0 and 1 in their type alone, else eight bytes.
pub fn int(v: i64) -> Node {
    match v {
        0 => num(15, None),
        1 => num(16, None),
        _ => num(3, Some(v.to_le_bytes().to_vec())),
    }
}
/// A number with a fraction: 0.0 and 1.0 in their type alone, else a double.
pub fn double(v: f64) -> Node {
    if v == 0.0 && v.is_sign_positive() {
        num(17, None)
    } else if v == 1.0 {
        num(18, None)
    } else {
        num(5, Some(v.to_le_bytes().to_vec()))
    }
}
fn num(ty: u8, raw: Option<Vec<u8>>) -> Node {
    Node::new(Value::Number { ty, cell: None, type_at: None, raw: raw.map(Box::new) })
}
fn other(ty: u8) -> Node {
    Node::new(Value::Other { ty, value: None })
}

struct Parser<'a> {
    s: &'a [u8],
    at: usize,
}

impl Parser<'_> {
    fn err<T>(&self, what: &str) -> Result<T, String> {
        let line = 1 + self.s[..self.at.min(self.s.len())].iter().filter(|&&c| c == b'\n').count();
        Err(format!("KV3 text, line {line}: {what}"))
    }
    fn skip(&mut self) {
        loop {
            while self.at < self.s.len() && (self.s[self.at] as char).is_ascii_whitespace() {
                self.at += 1;
            }
            let rest = &self.s[self.at..];
            if rest.starts_with(b"//") {
                while self.at < self.s.len() && self.s[self.at] != b'\n' {
                    self.at += 1;
                }
            } else if rest.starts_with(b"/*") {
                match rest.windows(2).position(|w| w == b"*/") {
                    Some(p) => self.at += p + 2,
                    None => self.at = self.s.len(),
                }
            } else if rest.starts_with(b"<!--") {
                match rest.windows(3).position(|w| w == b"-->") {
                    Some(p) => self.at += p + 3,
                    None => self.at = self.s.len(),
                }
            } else {
                return;
            }
        }
    }
    fn peek(&mut self) -> Option<u8> {
        self.skip();
        self.s.get(self.at).copied()
    }
    fn word(&mut self) -> String {
        let start = self.at;
        while self.at < self.s.len() {
            let c = self.s[self.at];
            if c.is_ascii_alphanumeric() || b"_.-+$|/\\#@".contains(&c) {
                self.at += 1;
            } else {
                break;
            }
        }
        String::from_utf8_lossy(&self.s[start..self.at]).into_owned()
    }
    fn string(&mut self) -> Result<String, String> {
        // """multi-line""" as the tools write long text
        if self.s[self.at..].starts_with(b"\"\"\"") {
            self.at += 3;
            let rest = &self.s[self.at..];
            let Some(p) = rest.windows(3).position(|w| w == b"\"\"\"") else { return self.err("an unclosed \"\"\"") };
            let mut text = String::from_utf8_lossy(&rest[..p]).into_owned();
            self.at += p + 3;
            if text.starts_with('\n') {
                text.remove(0);
            } else if text.starts_with("\r\n") {
                text.drain(..2);
            }
            if text.ends_with('\n') {
                text.pop();
                if text.ends_with('\r') {
                    text.pop();
                }
            }
            return Ok(text);
        }
        self.at += 1;
        let mut out = Vec::new();
        while self.at < self.s.len() {
            let c = self.s[self.at];
            self.at += 1;
            match c {
                b'"' => return Ok(String::from_utf8_lossy(&out).into_owned()),
                b'\\' if self.at < self.s.len() => {
                    let e = self.s[self.at];
                    self.at += 1;
                    out.push(match e {
                        b'n' => b'\n',
                        b't' => b'\t',
                        b'r' => b'\r',
                        other => other,
                    });
                }
                _ => out.push(c),
            }
        }
        self.err("an unclosed string")
    }
    fn value(&mut self) -> Result<Node, String> {
        let Some(c) = self.peek() else { return self.err("the text ends where a value should be") };
        match c {
            b'{' => {
                self.at += 1;
                let mut m = IndexMap::new();
                loop {
                    match self.peek() {
                        Some(b'}') => {
                            self.at += 1;
                            break;
                        }
                        Some(b',') => {
                            self.at += 1;
                        }
                        Some(b'"') => {
                            let k = self.string()?;
                            self.member(&mut m, k)?;
                        }
                        Some(_) => {
                            let k = self.word();
                            if k.is_empty() {
                                return self.err("a member with no name");
                            }
                            self.member(&mut m, k)?;
                        }
                        None => return self.err("an unclosed {"),
                    }
                }
                Ok(Node::new(Value::Object(m.into())))
            }
            b'[' => {
                self.at += 1;
                let mut items = Vec::new();
                loop {
                    match self.peek() {
                        Some(b']') => {
                            self.at += 1;
                            break;
                        }
                        Some(b',') => self.at += 1,
                        Some(_) => items.push(self.value()?),
                        None => return self.err("an unclosed ["),
                    }
                }
                Ok(Node::new(Value::Array { items, element: None, ty: 8 }))
            }
            b'"' => Ok(Node::new(Value::Str(self.string()?))),
            _ => {
                let start = self.at;
                let w = self.word();
                if w.is_empty() {
                    return self.err(&format!("an unexpected '{}'", c as char));
                }
                // a flag before its value: resource:"x"
                if self.s.get(self.at) == Some(&b':') {
                    if let Some(f) = flag_of(&w) {
                        self.at += 1;
                        let mut n = self.value()?;
                        n.flag = f;
                        return Ok(n);
                    }
                }
                match w.as_str() {
                    "true" => return Ok(other(13)),
                    "false" => return Ok(other(14)),
                    "null" => return Ok(other(1)),
                    _ => {}
                }
                if let Ok(i) = w.parse::<i64>() {
                    return Ok(int(i));
                }
                if let Ok(f) = w.parse::<f64>() {
                    return Ok(double(f));
                }
                self.at = start;
                self.err(&format!("not a value: {w}"))
            }
        }
    }
    fn member(&mut self, m: &mut IndexMap<String, Node>, k: String) -> Result<(), String> {
        if self.peek() != Some(b'=') {
            return self.err(&format!("no = after {k}"));
        }
        self.at += 1;
        let v = self.value()?;
        m.insert(k, v);
        Ok(())
    }
}

/// KV3 text read into a tree; the header comment and any other comment are skipped.
pub fn parse(text: &str) -> Result<Node, String> {
    let mut p = Parser { s: text.trim_start_matches('\u{feff}').as_bytes(), at: 0 };
    let root = p.value()?;
    if p.peek().is_some() {
        return p.err("more after the root");
    }
    Ok(root)
}

/// The format GUID the header names, as the binary stores it: `format:<name>:version{guid}`.
pub fn format_of(text: &str) -> Option<[u8; 16]> {
    let at = text.find("format:")?;
    let rest = &text[at..];
    let g = &rest[rest.find("version{")? + 8..];
    let g = &g[..g.find('}')?];
    let hex: String = g.chars().filter(|c| c.is_ascii_hexdigit()).collect();
    if hex.len() != 32 {
        return None;
    }
    let b: Vec<u8> = (0..16).map(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).unwrap_or(0)).collect();
    // the GUID's first three groups are stored little-endian
    let mut out = [0u8; 16];
    out[0..4].copy_from_slice(&[b[3], b[2], b[1], b[0]]);
    out[4..6].copy_from_slice(&[b[5], b[4]]);
    out[6..8].copy_from_slice(&[b[7], b[6]]);
    out[8..16].copy_from_slice(&b[8..16]);
    Some(out)
}

/// The generic format, for text whose header names none.
pub const GENERIC: [u8; 16] =
    [0x7c, 0x16, 0x12, 0x74, 0xe9, 0x06, 0x98, 0x46, 0xaf, 0xf2, 0xe6, 0x3e, 0xb5, 0x90, 0x37, 0xe7];

/// The text compiled to a binary KV3 block, with the format its header names.
pub fn compile(text: &str) -> Result<Vec<u8>, String> {
    let mut b = Block::made(parse(text)?);
    b.format = format_of(text).unwrap_or(GENERIC);
    crate::kv3::write(&b).map_err(|e| e.0)
}

/// Every string of the tree that names a resource (flag 1), in the order met: what a compiled
/// file lists as its references.
pub fn resources(n: &Node, out: &mut Vec<String>) {
    match &n.value {
        Value::Str(s) if n.flag == 1 && !s.is_empty() => {
            if !out.contains(s) {
                out.push(s.clone());
            }
        }
        Value::Object(m) => m.values().for_each(|v| resources(v, out)),
        Value::Array { items, .. } => items.iter().for_each(|v| resources(v, out)),
        _ => {}
    }
}

fn quoted(s: &str) -> String {
    if s.contains('\n') {
        return format!("\"\"\"\n{s}\n\"\"\"");
    }
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\t' => o.push_str("\\t"),
            _ => o.push(c),
        }
    }
    o + "\""
}

fn plain_key(k: &str) -> bool {
    !k.is_empty() && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') && !k.starts_with(|c: char| c.is_ascii_digit())
}

/// A block written as KV3 text, for reading and for the round trip of the tests.
pub fn to_text(kv: &Block) -> String {
    fn go(kv: &Block, n: &Node, ind: usize, out: &mut String) {
        let t = "\t".repeat(ind);
        if let Some(w) = word_of(n.flag) {
            out.push_str(w);
            out.push(':');
        }
        match &n.value {
            Value::Object(m) => {
                out.push_str("{\n");
                for (k, v) in m.iter() {
                    out.push_str(&t);
                    out.push('\t');
                    out.push_str(&if plain_key(k) { k.clone() } else { quoted(k) });
                    out.push_str(" = ");
                    go(kv, v, ind + 1, out);
                    out.push('\n');
                }
                out.push_str(&t);
                out.push('}');
            }
            Value::Array { items, .. } => {
                out.push_str("[\n");
                for v in items {
                    out.push_str(&t);
                    out.push('\t');
                    go(kv, v, ind + 1, out);
                    out.push_str(",\n");
                }
                out.push_str(&t);
                out.push(']');
            }
            Value::Str(s) => out.push_str(&quoted(s)),
            Value::Number { ty, .. } => {
                let v = kv.number_of(n).unwrap_or(0.0);
                let float = matches!(ty, 5 | 17 | 18 | 19) || matches!(&n.value, Value::Number { cell: Some(c), .. } if c.float);
                if float {
                    let s = format!("{v:?}");
                    out.push_str(&s);
                } else {
                    out.push_str(&format!("{}", v as i64));
                }
            }
            Value::Other { ty: 2, value } => out.push_str(if value.unwrap_or(0) != 0 { "true" } else { "false" }),
            Value::Other { ty: 13, .. } => out.push_str("true"),
            Value::Other { ty: 14, .. } => out.push_str("false"),
            Value::Other { .. } => out.push_str("null"),
            Value::Blob(_) => out.push_str("null"),
        }
    }
    let g = kv.format;
    let hex = |b: &[u8]| b.iter().map(|x| format!("{x:02x}")).collect::<String>();
    let guid = format!(
        "{}-{}-{}-{}-{}",
        hex(&[g[3], g[2], g[1], g[0]]),
        hex(&[g[5], g[4]]),
        hex(&[g[7], g[6]]),
        hex(&g[8..10]),
        hex(&g[10..16])
    );
    let mut out = format!(
        "<!-- kv3 encoding:text:version{{e21c7f3c-8a33-41c5-9977-a76d3a32aa0d}} format:generic:version{{{guid}}} -->\n"
    );
    go(kv, &kv.root, 0, &mut out);
    out.push('\n');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_reads_objects_arrays_flags_and_numbers() {
        let text = "<!-- kv3 encoding:text:version{e21c7f3c-8a33-41c5-9977-a76d3a32aa0d} format:generic:version{7412167c-06e9-4698-aff2-e63eb59037e7} -->\n{\n\t// a note\n\t_class = \"C_OP_X\"\n\tm_n = 3\n\tm_f = 0.5\n\tm_one = 1.0\n\tm_on = true\n\tm_mat = resource:\"materials/a.vmat\"\n\tm_list = [ 1, 2.5, \"x\", ]\n\t\"odd key\" = null\n}\n";
        let root = parse(text).unwrap();
        assert_eq!(root.get("_class").and_then(|n| n.as_str()), Some("C_OP_X"));
        assert_eq!(root.get("m_mat").unwrap().flag, 1);
        assert!(matches!(root.get("m_n").unwrap().value, Value::Number { ty: 3, .. }));
        assert!(matches!(root.get("m_f").unwrap().value, Value::Number { ty: 5, .. }));
        assert!(matches!(root.get("m_one").unwrap().value, Value::Number { ty: 18, .. }));
        assert_eq!(root.get("m_list").unwrap().items().len(), 3);
        assert!(root.get("odd key").is_some());
        let mut refs = Vec::new();
        resources(&root, &mut refs);
        assert_eq!(refs, ["materials/a.vmat"]);
        assert_eq!(format_of(text), Some(GENERIC));
    }

    #[test]
    fn a_compiled_block_reads_back_and_writes_the_same_text() {
        let text = "{\n\ta = 5\n\tb = [\n\t\tresource:\"m/x.vmdl\",\n\t]\n\tc = \"\"\"\nline one\nline two\n\"\"\"\n\td = -2.25\n}";
        let block = compile(text).unwrap();
        let kv = crate::kv3::read(&block).unwrap();
        let again = to_text(&kv);
        let kv2 = crate::kv3::read(&compile(&again).unwrap()).unwrap();
        assert_eq!(to_text(&kv2), again);
        assert!(again.contains("resource:\"m/x.vmdl\""));
        assert!(again.contains("line one\nline two"));
        assert!(again.contains("-2.25"));
    }
}
