//! `modkit explain <mod>`: how somebody's mod is made, told file by file. Most mods of the catalog
//! are the game's own files under other names, and the checksums in the VPK indexes say which: a
//! courier is another courier's model under the donkey's path. What is left is the author's work,
//! with what changed in it against the game's file at that path.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

use mm_core::kv3::{self, Node, Value};
use mm_core::{kv3_text, ntro, panorama_files, resource, vsnd, vtex_decode};

use crate::game::write_file;
use crate::paks::{Game, ModFiles};
use crate::parts::Opts;
use crate::Out;

/// What a file of a mod is to the game.
#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    /// the game's file at this very path
    Same,
    /// the game's file from another path
    Copy(String),
    /// the game has this path, with another file
    Edited,
    /// the game has no such path
    New,
}

/// A file told by its checksum and path.
pub fn kind_of(path: &str, crc: u32, by_crc: &HashMap<u32, Vec<&str>>, in_game: bool) -> Kind {
    match by_crc.get(&crc) {
        Some(paths) if paths.contains(&path) => Kind::Same,
        Some(paths) => Kind::Copy(nearest(path, paths).to_string()),
        None if in_game => Kind::Edited,
        None => Kind::New,
    }
}

/// Of several paths with the same file, the one that shares most of its words with `path`.
fn nearest<'a>(path: &str, paths: &[&'a str]) -> &'a str {
    let words = |p: &str| -> HashSet<String> { p.split(['/', '_', '.']).map(String::from).collect() };
    let own = words(path);
    paths
        .iter()
        .max_by_key(|p| (words(p).intersection(&own).count(), std::cmp::Reverse(p.len())))
        .copied()
        .unwrap_or("")
}

/// A compiled file as the text an author would write, when it is of a kind that has one.
pub fn text_of(path: &str, file: &[u8]) -> Option<String> {
    let ext = path.rsplit('.').next()?;
    match ext {
        "vcss_c" => panorama_files::read_style(file).ok().map(|(_, css)| spaced_css(&css)),
        "vjs_c" => resource::data_block(file).ok().map(|d| String::from_utf8_lossy(d).into_owned()),
        "vxml_c" => {
            let block = resource::data(file, "LaCo", 0).ok()?;
            mm_core::panorama_layout::to_xml(&kv3::read(block).ok()?).ok()
        }
        "txt" | "cfg" | "res" | "vdf" | "gi" => Some(String::from_utf8_lossy(file).into_owned()),
        "vtex_c" | "vsnd_c" | "vmdl_c" | "vmesh_c" | "vanim_c" | "webm" => None,
        _ if ext.ends_with("_c") => ntro::read_data(file).ok().map(|kv| kv3_text::to_text(&kv)),
        _ => None,
    }
}

/// A compiled style is one long line: a rule's head and each of its properties on their own.
pub fn spaced_css(css: &str) -> String {
    let (mut out, mut deep, mut round, mut quote) = (String::with_capacity(css.len() * 5 / 4), 0usize, 0usize, None);
    let fresh = |out: &mut String, deep: usize| {
        while out.ends_with([' ', '\t', '\n', '\r']) {
            out.pop();
        }
        if !out.is_empty() {
            out.push('\n');
        }
        out.extend(std::iter::repeat_n('\t', deep));
    };
    for c in css.chars() {
        if let Some(q) = quote {
            out.push(c);
            if c == q {
                quote = None;
            }
            continue;
        }
        match c {
            '"' | '\'' => {
                quote = Some(c);
                out.push(c);
            }
            '(' => {
                round += 1;
                out.push(c);
            }
            ')' => {
                round = round.saturating_sub(1);
                out.push(c);
            }
            '{' => {
                out.push_str(if out.ends_with(' ') { "{" } else { " {" });
                deep += 1;
                fresh(&mut out, deep);
            }
            '}' => {
                deep = deep.saturating_sub(1);
                fresh(&mut out, deep);
                out.push('}');
                fresh(&mut out, deep);
            }
            ';' if round == 0 => {
                out.push(';');
                fresh(&mut out, deep);
            }
            c if c.is_whitespace() && out.ends_with(['\n', '\t', ' ']) => {}
            c => out.push(if c.is_whitespace() { ' ' } else { c }),
        }
    }
    out
}

/// What a file says, one fact a line with where it stands, so two versions of it can be held side
/// by side: `m_Operators/C_OP_FadeOut/m_flFadeOutTime = 0.5`, `#HUD .Map | width: 20px`.
pub fn facts(path: &str, file: &[u8]) -> Option<Vec<String>> {
    let text = text_of(path, file)?;
    let mut out = Vec::new();
    if path.ends_with(".vcss_c") {
        let mut heads: Vec<String> = Vec::new();
        for l in text.lines().map(str::trim) {
            if let Some(h) = l.strip_suffix('{') {
                heads.push(h.trim().to_string());
            } else if l == "}" {
                heads.pop();
            } else if let Some((k, v)) = l.trim_end_matches(';').split_once(':') {
                out.push(format!("{} | {}: {}", heads.join(" "), k.trim(), tidy(v)));
            }
        }
        return Some(out);
    }
    let Some(kv) = path.ends_with("_c").then(|| ntro::read_data(file).ok()).flatten() else {
        return Some(text.lines().map(str::trim).filter(|l| !l.is_empty()).map(String::from).collect());
    };
    flat(&kv, &kv.root, "", &mut out);
    Some(out)
}

/// A CSS value as either of the compilers spaces it.
fn tidy(v: &str) -> String {
    v.split_whitespace().collect::<Vec<_>>().join(" ").replace(", ", ",").replace(" ,", ",")
}

/// What names the line already, and what only Valve's particle editor reads.
const NOISE: [&str; 6] = [
    "_class",
    "m_name",
    "m_SoundName",
    "m_controlPointConfigurations",
    "m_nBehaviorVersion",
    "m_nFirstMultipleOverride_BackwardCompat",
];

fn flat(kv: &kv3::Block, n: &Node, at: &str, out: &mut Vec<String>) {
    let under = |k: &str| if at.is_empty() { k.to_string() } else { format!("{at}/{k}") };
    let plain = |n: &Node| match &n.value {
        Value::Str(s) => Some(format!("{s:?}")),
        Value::Object(_) | Value::Array { .. } => None,
        // true and false as types of their own, or as a byte
        Value::Other { ty: 13, .. } | Value::Other { ty: 2, value: Some(1) } => Some("true".into()),
        Value::Other { ty: 14, .. } | Value::Other { ty: 2, value: Some(0) } => Some("false".into()),
        // two compilers keep a number with more digits or fewer
        _ => Some(match kv.number_of(n) {
            Some(v) => format!("{}", format!("{v:.4e}").parse::<f64>().unwrap_or(v)),
            None => format!("{:?}", n.value),
        }),
    };
    match &n.value {
        Value::Object(m) => {
            m.iter().filter(|(k, _)| !NOISE.contains(&k.as_str())).for_each(|(k, v)| flat(kv, v, &under(k), out))
        }
        Value::Array { items, .. } if items.iter().all(|i| plain(i).is_some()) => {
            out.push(format!("{at} = [{}]", items.iter().filter_map(plain).collect::<Vec<_>>().join(", ")));
        }
        Value::Array { items, .. } => {
            let mut seen: HashMap<String, usize> = HashMap::new();
            for i in items {
                let name = ["_class", "m_name", "m_SoundName"]
                    .iter()
                    .find_map(|k| i.get(k)?.as_str())
                    .unwrap_or("")
                    .to_string();
                let nth = seen.entry(name.clone()).or_insert(0);
                *nth += 1;
                let here = under(&if *nth > 1 || name.is_empty() { format!("{name}#{nth}") } else { name });
                out.push(here.clone());
                flat(kv, i, &here, out);
            }
        }
        _ => out.push(format!("{at} = {}", plain(n).unwrap_or_default())),
    }
}

/// Lines only one of two files has: (gone from the game's, added by the mod).
pub fn lines_changed<'a>(game: &'a [String], own: &'a [String]) -> (Vec<&'a str>, Vec<&'a str>) {
    fn beyond<'a>(a: &'a [String], b: &[String]) -> Vec<&'a str> {
        let mut left: HashMap<&str, usize> = HashMap::new();
        b.iter().for_each(|l| *left.entry(l).or_insert(0) += 1);
        let mut new = Vec::new();
        for l in a {
            match left.get_mut(l.as_str()) {
                Some(n) if *n > 0 => *n -= 1,
                _ => new.push(l.as_str()),
            }
        }
        new
    }
    (beyond(game, own), beyond(own, game))
}

/// What a file is, in a few words: a picture's size, a sound's length, what a model wears.
pub fn about(path: &str, file: &[u8]) -> String {
    let ext = path.rsplit('.').next().unwrap_or("");
    match ext {
        "vtex_c" => vtex_decode::rgba_of(file).map_or_else(|e| e, |p| format!("{}x{}", p.width, p.height)),
        "vsnd_c" => vsnd::info(file).map_or_else(|e| e, |i| format!("{:.1} s", i.seconds)),
        "webm" => format!("{:.1} MB", file.len() as f64 / 1e6),
        _ => {
            let refs = resource::references(file).unwrap_or_default();
            if refs.is_empty() {
                format!("{} bytes", file.len())
            } else {
                format!("names {}", refs.len())
            }
        }
    }
}

/// modkit explain <mod.vpk|zip|folder> [--full] [--copies <list>] [--diff <path>]
pub fn explain(opts: &Opts, out: Out) -> Result<u8, String> {
    let file = opts.word(0).ok_or("missing a mod: a .vpk, a .zip of the catalog or a folder")?;
    let mut game = Game::open(opts.text("game"))?;
    let m = ModFiles::open(file)?;
    if !m.maps.is_empty() {
        game = game.with_maps(opts.text("game"))?;
    }
    if let Some(one) = opts.text("diff") {
        return diff(&game, &m, one, out);
    }
    let by_crc = game.by_crc();
    let mut groups: BTreeMap<u8, Vec<(String, String)>> = BTreeMap::new();
    let mut copies = Vec::new();
    for (p, data) in &m.files {
        let (at, note) = match kind_of(p, mm_core::vpk::crc32(data), &by_crc, game.has(p)) {
            Kind::Same => (3, String::new()),
            Kind::Copy(from) => {
                copies.push(format!("{from} -> {p}"));
                (0, format!("<- {from}"))
            }
            Kind::Edited => (1, edited(p, game.read(p).as_deref().unwrap_or_default(), data)),
            Kind::New => (2, about(p, data)),
        };
        groups.entry(at).or_default().push((p.clone(), note));
    }
    let of = |k: u8| groups.get(&k).map_or(0, Vec::len);
    tell!(
        out,
        "{} files: {} of the game's under another path, {} changed, {} new, {} the game's own as they are",
        m.files.len(),
        of(0),
        of(1),
        of(2),
        of(3)
    );
    let most = if opts.has("full") { usize::MAX } else { 25 };
    for (k, title) in
        [(0, "the game's files under another path"), (1, "changed"), (2, "new"), (3, "the game's own, no use in a mod")]
    {
        let Some(list) = groups.get(&k) else { continue };
        tell!(out, "\n{title}:");
        for (p, note) in list.iter().take(most) {
            tell!(out, "  {p}{}{note}", if note.is_empty() { "" } else { "  " });
        }
        if list.len() > most {
            tell!(out, "  ... {} more (--full)", list.len() - most);
        }
    }
    // a compiled model or material reads only what it names, so a new file nothing names is dead weight
    let named: HashSet<String> = m
        .files
        .iter()
        .flat_map(|(_, d)| resource::references(d).unwrap_or_default())
        .map(|r| format!("{}_c", r.to_lowercase()))
        .collect();
    let unused: Vec<&String> = groups
        .get(&2)
        .into_iter()
        .flatten()
        .map(|(p, _)| p)
        .filter(|p| [".vmat_c", ".vtex_c", ".vmdl_c", ".vpcf_c"].iter().any(|e| p.ends_with(e)) && !named.contains(*p))
        .collect();
    if !unused.is_empty() && m.files.len() > unused.len() {
        tell!(out, "\nnew files no other file of the mod names (unused, or named in text): {}", unused.len());
        for p in unused.iter().take(most.min(8)) {
            tell!(out, "  {p}");
        }
    }
    for (name, files) in &m.maps {
        let also = if m.maps.iter().map(|(_, n)| n).sum::<usize>() == m.files.len() {
            "the files above"
        } else {
            "not listed"
        };
        tell!(out, "\na map, which goes to maps/{name}: {files} files, {also}");
    }
    if !m.beside.is_empty() {
        tell!(out, "\nbeside the VPK: {}", m.beside.iter().take(12).cloned().collect::<Vec<_>>().join(", "));
    }
    if let Some(list) = opts.text("copies") {
        write_file(Path::new(list), (copies.join("\n") + "\n").as_bytes())?;
        tell!(
            out,
            "\n{} copies written to {list}: modkit copy --list {list} --out <dir> makes them again",
            copies.len()
        );
    }
    Ok(0)
}

fn edited(path: &str, theirs: &[u8], own: &[u8]) -> String {
    match (facts(path, theirs), facts(path, own)) {
        (Some(a), Some(b)) => {
            let (gone, added) = lines_changed(&a, &b);
            if gone.is_empty() && added.is_empty() {
                "the same text, compiled anew".into()
            } else {
                format!("-{} +{} lines", gone.len(), added.len())
            }
        }
        _ => format!("{} (the game's: {})", about(path, own), about(path, theirs)),
    }
}

/// What one file changes, line by line.
fn diff(game: &Game, m: &ModFiles, path: &str, out: Out) -> Result<u8, String> {
    let mut path = crate::parts::game_path(path);
    if m.get(&path).is_none() {
        path += "_c";
    }
    let own = m.get(&path).ok_or_else(|| format!("no {} in the mod", path.trim_end_matches("_c")))?;
    // a model or a texture has no text, but the files it names say what was swapped in it
    let facts = |file: &[u8]| {
        let named = || resource::references(file).ok().filter(|n| !n.is_empty());
        facts(&path, file).or_else(|| named().map(|n| n.iter().map(|n| format!("names {n}")).collect()))
    };
    let b =
        facts(own).ok_or("this kind of file has no text: modkit open writes it as a picture, a sound or a model")?;
    let Some(theirs) = game.read(&path) else {
        tell!(out, "{}", text_of(&path, own).unwrap_or_default());
        return Ok(0);
    };
    let a = facts(&theirs).unwrap_or_default();
    let (gone, added) = lines_changed(&a, &b);
    for l in gone {
        tell!(out, "- {l}");
    }
    for l in added {
        tell!(out, "+ {l}");
    }
    Ok(0)
}
