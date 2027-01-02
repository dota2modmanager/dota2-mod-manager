//! `modkit catalog`: the community catalog (D2PFX) as examples to learn from. Lists mods by how
//! often they were installed and fetches one with its picture, its archive checked against the
//! checksum the catalog publishes.

use std::path::Path;

use mm_core::manifest::{Manifest, URLS};
use mm_core::net_fetch::{now_ms, Net};
use mm_core::safe_zip::{safe_join, OpenedZip, Source};
use mm_core::RAW_BASE;
use serde_json::Value;

use crate::game::write_file;
use crate::parts::Opts;
use crate::Out;

/// How often each was installed: our CDN's copy of the catalog's counter.
const COUNTS: &str = "https://cdn.dota2modmanager.com/live/downloads.bin";

fn get(net: &Net, url: &str) -> Result<Vec<u8>, String> {
    let a = net.direct_answer("GET", url, &[], None, 120_000).map_err(|e| format!("{url}: {}", e.message))?;
    if (200..300).contains(&a.status) {
        Ok(a.body)
    } else {
        Err(format!("{url}: HTTP {}", a.status))
    }
}

fn json(net: &Net, url: &str) -> Result<Value, String> {
    serde_json::from_slice(&get(net, url)?).map_err(|e| format!("{url}: {e}"))
}

/// What the catalog lists beside mods.
const NOT_MODS: [&str; 5] = ["tools", "sites", "guides", "packs", "news"];

/// A category's mods, each with its group when the category has them: a list, or a list a group.
fn of_category(v: &Value) -> Vec<(&str, &Value)> {
    fn list(v: Option<&Value>) -> &[Value] {
        v.and_then(Value::as_array).map_or(&[], Vec::as_slice)
    }
    match v.get("groups") {
        Some(g) => list(Some(g))
            .iter()
            .flat_map(|g| {
                let id = g.get("id").and_then(Value::as_str).unwrap_or("");
                list(g.get("mods")).iter().map(move |m| (id, m))
            })
            .collect(),
        None => list(Some(v)).iter().map(|m| ("", m)).collect(),
    }
}

/// "category/name" and its count, out of the counter's answer whatever it is wrapped in.
pub fn counts(v: &Value, key: &str) -> u64 {
    match v {
        Value::Object(m) => match m.get(key).and_then(Value::as_u64) {
            Some(n) => n,
            None => m.values().filter(|v| v.is_object()).map(|v| counts(v, key)).max().unwrap_or(0),
        },
        _ => 0,
    }
}

/// The mods whose category or name holds every word, most installed first.
pub fn listed(mods: &Value, count: &Value, words: &[String], category: Option<&str>) -> Vec<(u64, String, String)> {
    let mut all = Vec::new();
    for (cat, list) in mods.get("modsData").and_then(Value::as_object).into_iter().flatten() {
        if NOT_MODS.contains(&cat.as_str()) || category.is_some_and(|c| c != cat) {
            continue;
        }
        for (group, m) in of_category(list) {
            let Some(name) = m.get("name").and_then(Value::as_str) else { continue };
            let key = format!("{cat}/{name}");
            let low = key.to_lowercase();
            if words.iter().all(|w| low.contains(&w.to_lowercase())) {
                let n = counts(count, &key)
                    + if group.is_empty() { 0 } else { counts(count, &format!("{cat}/{group}/{name}")) };
                all.push((n, key, m.get("preview").and_then(Value::as_str).unwrap_or("").to_string()));
            }
        }
    }
    all.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    all
}

/// modkit catalog [words] [--category <c>] [--limit 20]; modkit catalog get "<category>/<name>"
/// --out <dir>, or `picture` for what the catalog shows of it and nothing else
pub fn catalog(opts: &Opts, out: Out) -> Result<u8, String> {
    let net = Net::new(now_ms);
    let mods = json(&net, &format!("{RAW_BASE}/assets/data/mods.json"))?;
    if matches!(opts.word(0), Some("get" | "picture")) {
        return fetch(&net, &mods, opts, out);
    }
    let count = json(&net, COUNTS).unwrap_or(Value::Null);
    if opts.words.is_empty() && opts.text("category").is_none() {
        for (cat, list) in mods.get("modsData").and_then(Value::as_object).into_iter().flatten() {
            if NOT_MODS.contains(&cat.as_str()) {
                continue;
            }
            let best = listed(&mods, &count, &[], Some(cat))
                .into_iter()
                .take(3)
                .map(|(_, k, _)| k.split_once('/').map_or(k.clone(), |(_, n)| n.into()));
            tell!(out, "{cat:<18} {:>5}  {}", of_category(list).len(), best.collect::<Vec<_>>().join("; "));
        }
        return Ok(0);
    }
    let all = listed(&mods, &count, &opts.words, opts.text("category"));
    let limit = opts.text("limit").and_then(|l| l.parse().ok()).unwrap_or(20);
    for (n, key, _) in all.iter().take(limit) {
        tell!(out, "{n:>7}  {key}");
    }
    tell!(out, "{} mod(s)", all.len());
    Ok(0)
}

fn fetch(net: &Net, mods: &Value, opts: &Opts, out: Out) -> Result<u8, String> {
    let dir = Path::new(opts.text("out").ok_or("missing --out <folder>")?);
    let key = opts.word(1).ok_or("give a mod as the list names it: \"roshan/Golden Roshan\"")?;
    let (cat, name) = key.split_once('/').ok_or("give a mod as the list names it: \"roshan/Golden Roshan\"")?;
    let entry = mods.pointer(&format!("/modsData/{cat}")).map(of_category).unwrap_or_default();
    let entry = entry
        .into_iter()
        .map(|(_, m)| m)
        .find(|m| m.get("name").and_then(Value::as_str) == Some(name))
        .ok_or_else(|| format!("no {key} in the catalog"))?;
    if opts.word(0) == Some("picture") {
        return picture(net, cat, entry, dir, out);
    }
    let manifest = URLS
        .iter()
        .find_map(|u| Manifest::parse(&String::from_utf8_lossy(&get(net, u).ok()?)).ok())
        .ok_or("the catalog's list of files cannot be read")?;
    let mut files: Vec<String> = Vec::new();
    for at in ["file", "files", "styles"] {
        names_in(entry.get(at).unwrap_or(&Value::Null), &mut files);
    }
    if files.is_empty() {
        files.push(format!("{name}.zip"));
    }
    for f in files {
        let Some(e) = manifest.find(cat, &f) else {
            tell!(out, "not among the catalog's files: {f}");
            continue;
        };
        let data = get(net, &e.url)?;
        let to = safe_join(dir, &f)?;
        write_file(&to, &data)?;
        let sum = mm_core::net_fetch::sha256_file(&to).map_err(|e| e.to_string())?;
        if !sum.eq_ignore_ascii_case(&e.sha256) {
            let _ = std::fs::remove_file(&to);
            return Err(format!("{f}: the download is not the file the catalog lists"));
        }
        let into = dir.join(f.trim_end_matches(".zip"));
        if f.to_lowercase().ends_with(".zip") {
            let mut zip = OpenedZip::open(Source::File(&to), None, None)?;
            for z in zip.files.clone() {
                let data = zip.read(&z)?;
                write_file(&safe_join(&into, &z.path)?, &data)?;
            }
        }
        tell!(out, "{}", into.display());
    }
    picture(net, cat, entry, dir, out)
}

fn picture(net: &Net, cat: &str, entry: &Value, dir: &Path, out: Out) -> Result<u8, String> {
    if let Some(p) = entry.get("preview").and_then(Value::as_str) {
        let url = format!("{RAW_BASE}/assets/previews/{}/{}", encoded(cat), encoded(p));
        match get(net, &url) {
            Ok(data) => {
                let to = safe_join(dir, p)?;
                write_file(&to, &data)?;
                tell!(out, "{}", to.display());
            }
            Err(e) => tell!(out, "no picture: {e}"),
        }
    }
    Ok(0)
}

fn names_in(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::String(s) if s.to_lowercase().ends_with(".zip") && !out.contains(s) => out.push(s.clone()),
        Value::Array(a) => a.iter().for_each(|v| names_in(v, out)),
        Value::Object(m) => m.values().for_each(|v| names_in(v, out)),
        _ => {}
    }
}

fn encoded(s: &str) -> String {
    s.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-_.".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}
