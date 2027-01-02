//! Panorama's compiled layouts (vxml_c), written without Valve's resourcecompiler. A layout is
//! kept as its parsed tree in a KV3 block, LaCo: `m_AST.m_pRoot`, a ROOT node holding the
//! `<styles>`, `<scripts>` and `<snippets>` sections and the panels. A node with one child keeps it
//! in `child`, one with more in `vecChildren`; an element carries `sourceLineColumn`, its line and
//! the column of its name. A panel's attributes come first, each a PANEL_ATTRIBUTE with its value: a
//! plain PANEL_ATTRIBUTE_VALUE, a REFERENCE_COMPILED (a file the compiler turned into a compiled
//! resource, named by that resource's path) or a REFERENCE_PASSTHROUGH (left for the game to find).
//! DATA is the CRC of the source and the pictures the layout names, as in a compiled style.

use indexmap::IndexMap;

use crate::kv3::{Node, Value};

/// An element of the source: its name, attributes in order, children, and where it starts.
#[derive(Debug, Clone, PartialEq)]
pub struct Element {
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub children: Vec<Element>,
    pub line: u32,
    pub column: u32,
}

/// The XML read into elements; comments, the declaration and text between elements are skipped.
pub fn parse_xml(text: &str) -> Result<Element, String> {
    let s = text.trim_start_matches('\u{feff}');
    let b = s.as_bytes();
    let mut at = 0usize;
    let pos = |at: usize| -> (u32, u32) {
        let before = &s[..at];
        let line = 1 + before.matches('\n').count() as u32;
        let col = 1 + before.rfind('\n').map_or(before.chars().count(), |n| before[n + 1..].chars().count()) as u32;
        (line, col)
    };
    let err = |at: usize, what: &str| -> String {
        let (l, c) = pos(at);
        format!("layout, line {l} column {c}: {what}")
    };
    let mut stack: Vec<Element> = vec![Element { name: String::new(), attrs: vec![], children: vec![], line: 0, column: 0 }];
    while at < b.len() {
        if b[at] != b'<' {
            at += 1;
            continue;
        }
        let rest = &s[at..];
        if rest.starts_with("<!--") {
            at += rest.find("-->").map(|p| p + 3).ok_or_else(|| err(at, "an unclosed comment"))?;
            continue;
        }
        if rest.starts_with("<?") {
            at += rest.find("?>").map(|p| p + 2).ok_or_else(|| err(at, "an unclosed <?"))?;
            continue;
        }
        if rest.starts_with("<![CDATA[") {
            at += rest.find("]]>").map(|p| p + 3).ok_or_else(|| err(at, "an unclosed CDATA"))?;
            continue;
        }
        if rest.starts_with("<!") {
            at += rest.find('>').map(|p| p + 1).ok_or_else(|| err(at, "an unclosed <!"))?;
            continue;
        }
        if rest.starts_with("</") {
            let end = rest.find('>').ok_or_else(|| err(at, "an unclosed end tag"))?;
            let name = rest[2..end].trim();
            let done = stack.pop().ok_or_else(|| err(at, "an end tag with nothing open"))?;
            if done.name != name || stack.is_empty() {
                return Err(err(at, &format!("</{name}> closes <{}>", done.name)));
            }
            stack.last_mut().unwrap().children.push(done);
            at += end + 1;
            continue;
        }
        // a start tag: its name, then name="value" pairs, then > or />
        let name_at = at + 1;
        let mut i = name_at;
        while i < b.len() && !b[i].is_ascii_whitespace() && b[i] != b'>' && b[i] != b'/' {
            i += 1;
        }
        let name = s[name_at..i].to_string();
        if name.is_empty() {
            return Err(err(at, "a tag with no name"));
        }
        let (line, column) = pos(name_at);
        let mut el = Element { name, attrs: vec![], children: vec![], line, column };
        let closed;
        loop {
            while i < b.len() && b[i].is_ascii_whitespace() {
                i += 1;
            }
            if i >= b.len() {
                return Err(err(at, "an unclosed tag"));
            }
            if b[i] == b'>' {
                closed = false;
                i += 1;
                break;
            }
            if s[i..].starts_with("/>") {
                closed = true;
                i += 2;
                break;
            }
            let k0 = i;
            while i < b.len() && b[i] != b'=' && !b[i].is_ascii_whitespace() && b[i] != b'>' && b[i] != b'/' {
                i += 1;
            }
            let key = s[k0..i].to_string();
            while i < b.len() && b[i].is_ascii_whitespace() {
                i += 1;
            }
            if i >= b.len() || b[i] != b'=' {
                // an attribute with no value
                el.attrs.push((key, String::new()));
                continue;
            }
            i += 1;
            while i < b.len() && b[i].is_ascii_whitespace() {
                i += 1;
            }
            let q = *b.get(i).ok_or_else(|| err(at, "an attribute with no value"))?;
            if q != b'"' && q != b'\'' {
                return Err(err(i, "an attribute value not in quotes"));
            }
            let v0 = i + 1;
            let v1 = s[v0..].find(q as char).map(|p| v0 + p).ok_or_else(|| err(i, "an unclosed attribute value"))?;
            el.attrs.push((key, unescape(&s[v0..v1])));
            i = v1 + 1;
        }
        at = i;
        if closed {
            stack.last_mut().unwrap().children.push(el);
        } else {
            stack.push(el);
        }
    }
    if stack.len() != 1 {
        return Err(format!("layout: <{}> is not closed", stack.last().map_or("", |e| e.name.as_str())));
    }
    let mut top = stack.pop().unwrap().children;
    if top.len() != 1 {
        return Err(format!("layout: {} elements at the top, one expected", top.len()));
    }
    Ok(top.remove(0))
}

fn unescape(v: &str) -> String {
    if !v.contains('&') {
        return v.to_string();
    }
    let mut out = String::new();
    let mut rest = v;
    while let Some(p) = rest.find('&') {
        out.push_str(&rest[..p]);
        rest = &rest[p..];
        let Some(end) = rest.find(';').filter(|e| *e <= 10) else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let ent = &rest[1..end];
        let ch = match ent {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ if ent.starts_with("#x") => u32::from_str_radix(&ent[2..], 16).ok().and_then(char::from_u32),
            _ if ent.starts_with('#') => ent[1..].parse::<u32>().ok().and_then(char::from_u32),
            _ => None,
        };
        match ch {
            Some(c) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn escape(v: &str) -> String {
    v.replace('&', "&amp;").replace('"', "&quot;").replace('<', "&lt;").replace('>', "&gt;")
}

/// What a value names, as the compiler keeps it: a file it compiles, by the compiled resource's
/// path ("file://{images}/a/b.png" is panorama/images/a/b_png.vtex, "file://{resources}/styles/x.css"
/// panorama/styles/x.vcss, "s2r://p_c" p); a file it leaves to the game; or plain text.
pub enum Reference {
    Compiled(String),
    Passthrough(String),
    Plain,
}

const PICTURES: [&str; 5] = ["png", "psd", "jpg", "jpeg", "tga"];

/// The compiled resource a source path becomes; None for a file the compiler passes through.
pub fn compiled_path(path: &str) -> Option<String> {
    let lower = path.to_lowercase();
    let (stem, ext) = lower.rsplit_once('.')?;
    if stem.contains('/') && stem.rsplit_once('/').is_some_and(|(_, f)| f.is_empty()) {
        return None;
    }
    Some(match ext {
        e if PICTURES.contains(&e) => format!("{stem}_{e}.vtex"),
        "svg" => format!("{stem}.vsvg"),
        "css" => format!("{stem}.vcss"),
        "js" => format!("{stem}.vjs"),
        "ts" => format!("{stem}.vts"),
        "xml" => format!("{stem}.vxml"),
        e if e.starts_with('v') => lower.clone(),
        _ => return None,
    })
}

pub fn reference(v: &str) -> Reference {
    if let Some(p) = v.strip_prefix("s2r://") {
        let bare = p.strip_suffix("_c").unwrap_or(p);
        // a movie is not compiled: with "_c" behind its name the game looks for a file nobody has
        if bare == p && compiled_path(p).is_none() {
            return Reference::Passthrough(v.to_string());
        }
        return Reference::Compiled(bare.to_lowercase());
    }
    for (prefix, root) in [("file://{images}/", "panorama/images/"), ("file://{resources}/", "panorama/")] {
        if let Some(rest) = v.strip_prefix(prefix) {
            return match compiled_path(&format!("{root}{rest}")) {
                Some(c) => Reference::Compiled(c),
                None => Reference::Passthrough(v.to_string()),
            };
        }
    }
    if v.starts_with("{resources}/") || v.starts_with("{images}/") || v.starts_with("file://") {
        return Reference::Passthrough(v.to_string());
    }
    Reference::Plain
}

fn s(v: &str) -> Node {
    Node::new(Value::Str(v.to_string()))
}
fn int(v: i64) -> Node {
    crate::kv3_text::int(v)
}
fn arr(items: Vec<Node>) -> Node {
    Node::new(Value::Array { items, element: None, ty: 8 })
}
fn node(ty: &str, name: Option<&str>, children: Vec<Node>, at: Option<(u32, u32)>) -> Node {
    let mut m = IndexMap::new();
    m.insert("eType".to_string(), s(ty));
    if let Some(n) = name {
        m.insert("name".to_string(), s(n));
    }
    match children.len() {
        0 => {}
        1 => {
            m.insert("child".to_string(), children.into_iter().next().unwrap());
        }
        _ => {
            m.insert("vecChildren".to_string(), arr(children));
        }
    }
    if let Some((l, c)) = at {
        let lc = if l == 0 { vec![] } else { vec![int(l as i64), int(c as i64)] };
        m.insert("sourceLineColumn".to_string(), arr(lc));
    }
    Node::new(Value::Object(m.into()))
}

fn value(v: &str, refs: &mut Vec<String>) -> Node {
    match reference(v) {
        Reference::Compiled(p) => {
            if !refs.contains(&p) {
                refs.push(p.clone());
            }
            node("REFERENCE_COMPILED", Some(&p), vec![], None)
        }
        Reference::Passthrough(p) => node("REFERENCE_PASSTHROUGH", Some(&p), vec![], None),
        Reference::Plain if v.is_empty() => node("PANEL_ATTRIBUTE_VALUE", None, vec![], None),
        Reference::Plain => node("PANEL_ATTRIBUTE_VALUE", Some(v), vec![], None),
    }
}

fn panel(e: &Element, refs: &mut Vec<String>) -> Node {
    let mut kids: Vec<Node> =
        e.attrs.iter().map(|(k, v)| node("PANEL_ATTRIBUTE", Some(k), vec![value(v, refs)], None)).collect();
    kids.extend(e.children.iter().map(|c| panel(c, refs)));
    node("PANEL", Some(&e.name), kids, Some((e.line, e.column)))
}

/// The layout's tree, and the compiled resources it names in the order met.
pub fn tree(root: &Element) -> Result<(Node, Vec<String>), String> {
    if !root.name.eq_ignore_ascii_case("root") {
        return Err(format!("layout: the top element is <{}>, not <root>", root.name));
    }
    let mut refs = Vec::new();
    let mut kids = Vec::new();
    for c in &root.children {
        let at = Some((c.line, c.column));
        match c.name.to_lowercase().as_str() {
            "styles" | "scripts" => {
                let ty = if c.name.eq_ignore_ascii_case("styles") { "STYLES" } else { "SCRIPTS" };
                let inc: Vec<Node> = c
                    .children
                    .iter()
                    .map(|i| {
                        let src = i.attrs.iter().find(|(k, _)| k == "src").map(|(_, v)| v.as_str()).unwrap_or("");
                        node("INCLUDE", None, vec![value(src, &mut refs)], Some((i.line, i.column)))
                    })
                    .collect();
                kids.push(node(ty, None, inc, at));
            }
            "snippets" => {
                let sn: Vec<Node> = c
                    .children
                    .iter()
                    .map(|sn| {
                        let name = sn.attrs.iter().find(|(k, _)| k == "name").map(|(_, v)| v.as_str()).unwrap_or("");
                        let body = sn.children.iter().map(|p| panel(p, &mut refs)).collect();
                        node("SNIPPET", Some(name), body, Some((sn.line, sn.column)))
                    })
                    .collect();
                kids.push(node("SNIPPETS", None, sn, at));
            }
            _ => kids.push(panel(c, &mut refs)),
        }
    }
    let root = node("ROOT", None, kids, Some((0, 0)));
    let mut ast = IndexMap::new();
    ast.insert("m_pRoot".to_string(), root);
    let mut top = IndexMap::new();
    top.insert("m_AST".to_string(), Node::new(Value::Object(ast.into())));
    Ok((Node::new(Value::Object(top.into())), refs))
}

/// A compiled layout's tree written back as XML.
pub fn to_xml(kv: &crate::kv3::Block) -> Result<String, String> {
    fn kids(n: &Node) -> Vec<&Node> {
        if let Some(c) = n.get("child") {
            return vec![c];
        }
        n.get("vecChildren").map(|v| v.items().iter().collect()).unwrap_or_default()
    }
    fn ty(n: &Node) -> &str {
        n.get("eType").and_then(|t| t.as_str()).unwrap_or("")
    }
    fn name(n: &Node) -> &str {
        n.get("name").and_then(|t| t.as_str()).unwrap_or("")
    }
    fn val(n: &Node) -> String {
        match ty(n) {
            "REFERENCE_COMPILED" => format!("s2r://{}_c", name(n)),
            _ => name(n).to_string(),
        }
    }
    fn go(n: &Node, ind: usize, out: &mut String) {
        let t = "\t".repeat(ind);
        match ty(n) {
            "STYLES" | "SCRIPTS" => {
                let tag = if ty(n) == "STYLES" { "styles" } else { "scripts" };
                out.push_str(&format!("{t}<{tag}>\n"));
                for i in kids(n) {
                    let src = kids(i).first().map(|v| val(v)).unwrap_or_default();
                    out.push_str(&format!("{t}\t<include src=\"{}\" />\n", escape(&src)));
                }
                out.push_str(&format!("{t}</{tag}>\n"));
            }
            "SNIPPETS" => {
                out.push_str(&format!("{t}<snippets>\n"));
                for sn in kids(n) {
                    out.push_str(&format!("{t}\t<snippet name=\"{}\">\n", escape(name(sn))));
                    for p in kids(sn) {
                        go(p, ind + 2, out);
                    }
                    out.push_str(&format!("{t}\t</snippet>\n"));
                }
                out.push_str(&format!("{t}</snippets>\n"));
            }
            "PANEL" => {
                let all = kids(n);
                let attrs: Vec<&Node> = all.iter().copied().filter(|k| ty(k) == "PANEL_ATTRIBUTE").collect();
                let panels: Vec<&Node> = all.iter().copied().filter(|k| ty(k) == "PANEL").collect();
                out.push_str(&format!("{t}<{}", name(n)));
                for a in attrs {
                    let v = kids(a).first().map(|v| val(v)).unwrap_or_default();
                    out.push_str(&format!(" {}=\"{}\"", name(a), escape(&v)));
                }
                if panels.is_empty() {
                    out.push_str(" />\n");
                } else {
                    out.push_str(">\n");
                    for p in panels {
                        go(p, ind + 1, out);
                    }
                    out.push_str(&format!("{t}</{}>\n", name(n)));
                }
            }
            _ => {}
        }
    }
    let root = kv.root.get("m_AST").and_then(|a| a.get("m_pRoot")).ok_or("layout: no m_AST.m_pRoot")?;
    let mut out = String::from("<root>\n");
    for c in kids(root) {
        go(c, 1, &mut out);
    }
    out.push_str("</root>\n");
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const XML: &str = "<root>\n\t<styles>\n\t\t<include src=\"file://{resources}/styles/x.css\" />\n\t</styles>\n\t<Panel class=\"A\" hittest=\"false\">\n\t\t<Image src=\"file://{images}/hud/a.png\" />\n\t\t<Label text=\"#DOTA_X\" visible=\"\" />\n\t\t<!-- a note -->\n\t\t<Movie src=\"{resources}/videos/x.webm\" />\n\t</Panel>\n</root>\n";

    #[test]
    fn a_layout_becomes_its_tree() {
        let root = parse_xml(XML).unwrap();
        let (tree, refs) = tree(&root).unwrap();
        assert_eq!(refs, ["panorama/styles/x.vcss", "panorama/images/hud/a_png.vtex"]);
        let r = tree.get("m_AST").unwrap().get("m_pRoot").unwrap();
        let kids = r.get("vecChildren").unwrap().items();
        assert_eq!(kids[0].get("eType").unwrap().as_str(), Some("STYLES"));
        let inc = kids[0].get("child").unwrap();
        assert_eq!(inc.get("child").unwrap().get("name").unwrap().as_str(), Some("panorama/styles/x.vcss"));
        let lc: Vec<f64> = {
            let b = crate::kv3::read(&crate::kv3_text::compile(&format!("{{ a = {} }}", "[3, 4]")).unwrap()).unwrap();
            b.root.get("a").unwrap().items().iter().map(|n| b.number_of(n).unwrap()).collect()
        };
        assert_eq!(lc, [3.0, 4.0]);
        let panel = &kids[1];
        assert_eq!(panel.get("name").unwrap().as_str(), Some("Panel"));
        let p = panel.get("vecChildren").unwrap().items();
        assert_eq!(p.len(), 5, "two attributes and three panels");
        let movie = p[4].get("vecChildren").or_else(|| p[4].get("child")).unwrap();
        let v = movie.get("child").unwrap();
        assert_eq!(v.get("eType").unwrap().as_str(), Some("REFERENCE_PASSTHROUGH"));
        let label = p[3].get("vecChildren").unwrap().items();
        assert!(label[1].get("child").unwrap().get("name").is_none(), "an empty value has no name");
    }

    #[test]
    fn the_tree_written_as_xml_reads_back_the_same() {
        let (t1, _) = tree(&parse_xml(XML).unwrap()).unwrap();
        let mut b = crate::kv3::Block::made(t1);
        b.format = crate::kv3_text::GENERIC;
        let kv = crate::kv3::read(&crate::kv3::write(&b).unwrap()).unwrap();
        let xml = to_xml(&kv).unwrap();
        let (t2, _) = tree(&parse_xml(&xml).unwrap()).unwrap();
        let strip = |n: Node| {
            let mut b = crate::kv3::Block::made(n);
            b.format = crate::kv3_text::GENERIC;
            let t = crate::kv3_text::to_text(&crate::kv3::read(&crate::kv3::write(&b).unwrap()).unwrap());
            regex::Regex::new(r"(?s)sourceLineColumn = \[.*?\]").unwrap().replace_all(&t, "").into_owned()
        };
        let (t1, _) = tree(&parse_xml(XML).unwrap()).unwrap();
        assert_eq!(strip(t1), strip(t2));
    }
}
