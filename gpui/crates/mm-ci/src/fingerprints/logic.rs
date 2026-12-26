//! Pure logic of `mm-ci gen-fingerprints`: catalog traversal, archive fingerprinting, incremental
//! state management and deterministic rendering of `fingerprints.json`, `hero-index.json`,
//! `mod-paths.json` and `fingerprints.state.json`.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::panic::{catch_unwind, AssertUnwindSafe};

use mm_core::js;
use mm_core::manifest::Manifest;
use mm_core::safe_zip::{self, OpenedZip, Source};
use mm_core::{vpk, vpk_analyze};
use serde_json::{json, Map, Value};

use super::json_lines::{json_lines_file, DEFAULT_INLINE_AT};

/// Tools aren't mods (they're utilities/programs) — never fingerprint them.
pub const SKIP_CATEGORIES: &[&str] = &["tools"];

/// Longest one-line entry in `mod-paths.json`: a folder's files stay on one line up to a few KB.
pub const PATHS_INLINE_AT: usize = 4000;

/// One downloadable archive target from `mods.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub category_id: String,
    pub name: String,
    pub style_label: Option<String>,
    pub file_ref: String,
    pub stamp: String,
    pub sha: Option<String>,
}

/// Content fingerprint of one archive.
#[derive(Debug, Clone, PartialEq)]
pub enum FingerprintResult {
    Vpk {
        fp: String,
        kind: String,
        subjects: Vec<Value>,
        /// Sorted paths inside a `*_dir.vpk`, or `None` for whole-map terrains (`maps/dota.vpk`).
        paths: Option<Vec<String>>,
    },
    Files {
        fp: String,
        /// Per-file sha1 hashes so the app can subset-match mods sharing a folder with vanilla files.
        hashes: Map<String, Value>,
    },
}

pub fn is_skip_category(category_id: &str) -> bool {
    SKIP_CATEGORIES.contains(&category_id)
}

/// Whether so many downloads failed that the sources must have moved, not a file or two.
pub fn sources_moved(failed: usize, tried: usize) -> bool {
    failed >= 20 && failed * 2 > tried
}

/// UTF-16 code-unit comparison, matching JS `Array.prototype.sort()` with no comparator.
pub fn cmp_utf16(a: &str, b: &str) -> Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

/// JS `a.name.localeCompare(b.name) || String(a.styleLabel).localeCompare(String(b.styleLabel))`.
fn cmp_name_style(a_name: &str, a_style: Option<&str>, b_name: &str, b_style: Option<&str>) -> Ordering {
    js::locale_compare(a_name, b_name)
        .then_with(|| js::locale_compare(a_style.unwrap_or("null"), b_style.unwrap_or("null")))
}

/// Percent-encoding matching JS `encodeURIComponent`.
pub fn encode_uri_component(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        let keep = b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')');
        if keep {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Download address of a catalog archive: explicit URL, release manifest entry, or old raw files tree.
pub fn file_url(raw_base: &str, manifest: &Manifest, category_id: &str, file_ref: &str) -> String {
    if starts_with_http_scheme(file_ref) {
        return file_ref.to_string();
    }
    if let Some(entry) = manifest.find(category_id, file_ref) {
        return entry.url.clone();
    }
    format!("{raw_base}/assets/files/{category_id}/{}", encode_uri_component(file_ref))
}

fn starts_with_http_scheme(s: &str) -> bool {
    s.get(..7).is_some_and(|p| p.eq_ignore_ascii_case("http://"))
        || s.get(..8).is_some_and(|p| p.eq_ignore_ascii_case("https://"))
}

/// Unique key for a target in `fingerprints.state.json`. NUL cannot appear in category, name or style.
pub fn key_of(category_id: &str, name: &str, style_label: Option<&str>) -> String {
    format!("{category_id}\0{name}\0{}", style_label.unwrap_or(""))
}

fn non_empty_str(v: Option<&Value>) -> Option<&str> {
    v.and_then(Value::as_str).filter(|s| !s.is_empty())
}

/// Stable per-mod version marker from the catalog, so unchanged mods are skipped.
pub fn stamp_of(mod_obj: &Map<String, Value>) -> String {
    let Some(m) = mod_obj.get("meta").and_then(Value::as_object) else {
        return String::new();
    };
    if let Some(v) = m.get("commit-sha").filter(|v| js::truthy(v)) {
        return js::string(v);
    }
    if let Some(v) = m.get("date").filter(|v| js::truthy(v)) {
        return js::string(v);
    }
    String::new()
}

pub fn is_vpk_or_zip(file_ref: &str) -> bool {
    let lower = file_ref.to_ascii_lowercase();
    lower.ends_with(".vpk") || lower.ends_with(".zip")
}

/// Every catalog target in `modsData` (excluding skipped categories), before extension filtering.
pub fn iter_mods(mods_data: &Value) -> Result<Vec<Target>, String> {
    let cats = mods_data.as_object().ok_or_else(|| "mods.json has no modsData object".to_string())?;
    let mut out = Vec::new();
    for (category_id, data) in cats {
        if is_skip_category(category_id) {
            continue;
        }
        let lists: Vec<&Vec<Value>> = match data {
            Value::Array(arr) => vec![arr],
            Value::Object(obj) => obj
                .get("groups")
                .and_then(Value::as_array)
                .map(|groups| {
                    groups
                        .iter()
                        .filter_map(|g| g.as_object().and_then(|o| o.get("mods")).and_then(Value::as_array))
                        .collect()
                })
                .unwrap_or_default(),
            _ => Vec::new(),
        };
        for list in lists {
            for mod_val in list {
                let Some(mod_obj) = mod_val.as_object() else { continue };
                let Some(name) = non_empty_str(mod_obj.get("name")) else { continue };
                let stamp = stamp_of(mod_obj);
                if let Some(styles) = mod_obj.get("styles").and_then(Value::as_array).filter(|s| !s.is_empty()) {
                    for st in styles {
                        let Some(st_obj) = st.as_object() else { continue };
                        let Some(file_ref) = non_empty_str(st_obj.get("file")) else { continue };
                        out.push(Target {
                            category_id: category_id.clone(),
                            name: name.to_string(),
                            style_label: non_empty_str(st_obj.get("label")).map(str::to_string),
                            file_ref: file_ref.to_string(),
                            stamp: stamp.clone(),
                            sha: None,
                        });
                    }
                } else if let Some(file_ref) = non_empty_str(mod_obj.get("file")) {
                    out.push(Target {
                        category_id: category_id.clone(),
                        name: name.to_string(),
                        style_label: None,
                        file_ref: file_ref.to_string(),
                        stamp,
                        sha: None,
                    });
                }
            }
        }
    }
    Ok(out)
}

/// Attach published sha256 hashes from `mod-hashes.json` (`"category/file"` -> hash).
pub fn attach_hashes(targets: &mut [Target], hashes: &HashMap<String, String>) {
    for t in targets {
        let key = format!("{}/{}", t.category_id, t.file_ref);
        t.sha = hashes.get(&key).filter(|s| !s.is_empty()).cloned();
    }
}

/// Parse a VPK buffer: fingerprint, hero subjects, kind and (for pak archives) sorted inner paths.
/// Panics in VPK parsing are caught so one broken archive cannot stop the run.
pub fn read_vpk_bytes(buf: &[u8], is_pak: bool) -> Result<FingerprintResult, String> {
    catch_unwind(AssertUnwindSafe(|| {
        let fp = vpk::fingerprint_vpk(buf).map_err(|e| e.to_string())?;
        let mut paths = vpk::list_paths(buf).map_err(|e| e.to_string())?;
        let analysis = vpk_analyze::analyze_vpk_paths(&paths);
        let subjects: Vec<Value> = vpk_analyze::subject_heroes(&analysis)
            .into_iter()
            .map(|h| json!({ "id": h.id, "name": h.name, "slots": h.slots, "models": h.models }))
            .collect();
        let kept_paths = if is_pak {
            paths.sort_by(|a, b| cmp_utf16(a, b));
            Some(paths)
        } else {
            None
        };
        Ok(FingerprintResult::Vpk { fp, kind: analysis.kind, subjects, paths: kept_paths })
    }))
    .unwrap_or_else(|_| Err("the archive could not be read".into()))
}

fn is_ignored_loose_file(lower_path: &str) -> bool {
    let base = lower_path.rsplit('/').next().unwrap_or("");
    matches!(base, "guide.txt" | "install.bat" | "uninstall.bat") || base.starts_with("readme")
}

/// Loose payload files of a zip mod, keyed by lowercased basename so the fingerprint reproduces
/// from installed files regardless of the zip's folder wrapper.
fn loose_files_from_zip(zip: &mut OpenedZip, category_id: &str) -> Result<Vec<(String, Vec<u8>)>, String> {
    let files = zip.files.clone();
    let mut out = Vec::new();
    match category_id {
        "cursors" => {
            for f in &files {
                let lower = f.path.to_lowercase();
                let tail = lower
                    .strip_prefix("cursor/")
                    .or_else(|| lower.find("/cursor/").map(|i| &lower[i + "/cursor/".len()..]));
                if let Some(rest) = tail.filter(|r| !r.is_empty()) {
                    let base = rest.rsplit('/').next().unwrap_or("").to_string();
                    let data = zip.read(f)?;
                    out.push((base, data));
                }
            }
        }
        "fonts" => {
            for f in &files {
                let lower = f.path.to_lowercase();
                let tail = lower.find("assets/custom/").map(|i| &lower[i + "assets/custom/".len()..]);
                if let Some(rest) = tail.filter(|r| !r.is_empty()) {
                    let base = rest.rsplit('/').next().unwrap_or("").to_string();
                    let data = zip.read(f)?;
                    out.push((base, data));
                }
            }
        }
        _ => {
            for f in &files {
                let lower = f.path.to_lowercase();
                let base = lower.rsplit('/').next().unwrap_or("");
                if base.is_empty()
                    || lower.contains("!guide")
                    || is_ignored_loose_file(&lower)
                    || lower.ends_with(".vpk")
                {
                    continue;
                }
                let data = zip.read(f)?;
                out.push((base.to_string(), data));
            }
        }
    }
    Ok(out)
}

/// Fingerprint a downloaded mod buffer (`.vpk` or `.zip`). Prefers any VPK inside a zip
/// (`*_dir.vpk` first, then any `.vpk`), falling back to loose payload files.
pub fn fingerprint_buf(buf: &[u8], file_ref: &str, category_id: &str) -> Result<Option<FingerprintResult>, String> {
    catch_unwind(AssertUnwindSafe(|| {
        let lower = file_ref.to_ascii_lowercase();
        if lower.ends_with(".vpk") {
            return read_vpk_bytes(buf, true).map(Some);
        }
        if !lower.ends_with(".zip") {
            return Ok(None);
        }
        let mut zip = OpenedZip::open(Source::Bytes(buf.to_vec()), Some(file_ref), None)?;
        let vpk_entry = zip
            .files
            .iter()
            .find(|f| f.path.to_ascii_lowercase().ends_with("_dir.vpk"))
            .or_else(|| zip.files.iter().find(|f| f.path.to_ascii_lowercase().ends_with(".vpk")))
            .cloned();
        if let Some(entry) = vpk_entry {
            // a zip entry that will not unpack, or a VPK inside it that cannot be read: fall through
            if let Ok(inner) = zip.read(&entry) {
                let is_pak = entry.path.to_ascii_lowercase().ends_with("_dir.vpk");
                if let Ok(r) = read_vpk_bytes(&inner, is_pak) {
                    return Ok(Some(r));
                }
            }
        }
        let files = loose_files_from_zip(&mut zip, category_id)?;
        if files.is_empty() {
            return Ok(None);
        }
        let mut hashes = Map::new();
        for (path, data) in &files {
            hashes.insert(path.clone(), Value::String(safe_zip::sha1_hex(data)));
        }
        let borrowed: Vec<(String, &[u8])> = files.iter().map(|(n, d)| (n.clone(), d.as_slice())).collect();
        let fp = vpk::fingerprint_files(&borrowed);
        Ok(Some(FingerprintResult::Files { fp, hashes }))
    }))
    .unwrap_or_else(|_| Err("the archive could not be read".into()))
}

/// Load the `processed` map from a previously saved state file (or start empty if fresh/invalid).
pub fn parse_progress(val: Option<Value>, fresh: bool) -> Map<String, Value> {
    if fresh {
        return Map::new();
    }
    val.and_then(|v| match v {
        Value::Object(mut o) => match o.remove("processed") {
            Some(Value::Object(p)) => Some(p),
            _ => None,
        },
        _ => None,
    })
    .unwrap_or_default()
}

/// Drop stale state (tools and mods no longer in `all`) and backfill older state predating stamp/type.
pub fn prune_and_backfill(processed: &mut Map<String, Value>, all: &[Target], targets: &[Target]) {
    let live: HashSet<String> =
        all.iter().map(|t| key_of(&t.category_id, &t.name, t.style_label.as_deref())).collect();
    processed.retain(|k, v| {
        let cat = v.get("categoryId").and_then(Value::as_str).unwrap_or("");
        !is_skip_category(cat) && live.contains(k)
    });
    for t in targets {
        let k = key_of(&t.category_id, &t.name, t.style_label.as_deref());
        if let Some(rec) = processed.get_mut(&k).and_then(Value::as_object_mut) {
            if rec.get("fp").is_some_and(js::truthy) && !rec.contains_key("stamp") {
                rec.insert("stamp".into(), Value::String(t.stamp.clone()));
                if !rec.get("type").is_some_and(js::truthy) {
                    rec.insert("type".into(), Value::String("vpk".into()));
                }
            }
        }
    }
}

/// Whether `t` needs to be (re)downloaded and fingerprinted.
pub fn is_pending(processed: &Map<String, Value>, t: &Target, fresh: bool) -> bool {
    if fresh {
        return true;
    }
    let k = key_of(&t.category_id, &t.name, t.style_label.as_deref());
    let Some(rec) = processed.get(&k).and_then(Value::as_object) else {
        return true;
    };
    let has_fp = rec.get("fp").is_some_and(js::truthy);
    let same_stamp = rec.get("stamp").and_then(Value::as_str) == Some(t.stamp.as_str());
    if !(has_fp && same_stamp) {
        return true;
    }
    if let Some(sha) = &t.sha {
        if rec.get("sha").and_then(Value::as_str) != Some(sha.as_str()) {
            return true;
        }
    }
    // State written before hero subjects or mod-paths were recorded: re-fetch once.
    rec.get("type").and_then(Value::as_str) == Some("vpk")
        && (!rec.contains_key("subjects") || !rec.contains_key("paths"))
}

fn base_record(t: &Target) -> Map<String, Value> {
    let mut m = Map::new();
    m.insert("name".into(), Value::String(t.name.clone()));
    m.insert("categoryId".into(), Value::String(t.category_id.clone()));
    m.insert("styleLabel".into(), t.style_label.clone().map_or(Value::Null, Value::String));
    m.insert("stamp".into(), Value::String(t.stamp.clone()));
    if let Some(sha) = &t.sha {
        m.insert("sha".into(), Value::String(sha.clone()));
    }
    m
}

/// State record for a target that downloaded cleanly (either fingerprinted or skipped empty).
pub fn make_ok_record(t: &Target, res: Option<&FingerprintResult>) -> Value {
    let mut m = base_record(t);
    match res {
        Some(FingerprintResult::Vpk { fp, kind, subjects, paths }) => {
            m.insert("fp".into(), Value::String(fp.clone()));
            m.insert("type".into(), Value::String("vpk".into()));
            m.insert("subjects".into(), Value::Array(subjects.clone()));
            m.insert("kind".into(), Value::String(kind.clone()));
            m.insert(
                "paths".into(),
                match paths {
                    Some(list) => Value::Array(list.iter().cloned().map(Value::String).collect()),
                    None => Value::Null,
                },
            );
            m.insert("error".into(), Value::Null);
        }
        Some(FingerprintResult::Files { fp, hashes }) => {
            m.insert("fp".into(), Value::String(fp.clone()));
            m.insert("type".into(), Value::String("files".into()));
            if t.category_id == "fonts" {
                m.insert("hashes".into(), Value::Object(hashes.clone()));
            }
            m.insert("paths".into(), Value::Null);
            m.insert("error".into(), Value::Null);
        }
        None => {
            m.insert("fp".into(), Value::Null);
            m.insert("type".into(), Value::Null);
            m.insert("paths".into(), Value::Null);
            m.insert("error".into(), Value::String("no content to fingerprint".into()));
        }
    }
    Value::Object(m)
}

/// State record for a target whose download or archive read failed (used only when no prior fp exists).
pub fn make_fail_record(t: &Target, err: &str) -> Value {
    let mut m = base_record(t);
    m.insert("fp".into(), Value::Null);
    m.insert("type".into(), Value::Null);
    m.insert("error".into(), Value::String(err.to_string()));
    Value::Object(m)
}

/// Build `fingerprints.json` (`{ count, mods, fonts }`) and return it with unique fingerprint count.
pub fn build_fingerprints_json(processed: &Map<String, Value>) -> (Value, usize) {
    let mut mods: Map<String, Value> = Map::new();
    let mut fonts: Vec<Value> = Vec::new();

    for rec in processed.values() {
        let Some(obj) = rec.as_object() else { continue };
        let Some(fp) = non_empty_str(obj.get("fp")) else { continue };
        let name = obj.get("name").cloned().unwrap_or(Value::Null);
        let category_id = obj.get("categoryId").and_then(Value::as_str).unwrap_or("");
        let style_label = non_empty_str(obj.get("styleLabel")).map(|s| Value::String(s.to_string())).unwrap_or(Value::Null);

        if category_id == "fonts" {
            if let Some(hashes) = obj.get("hashes").filter(|v| js::truthy(v)) {
                fonts.push(json!({
                    "name": name,
                    "categoryId": category_id,
                    "styleLabel": style_label,
                    "files": hashes,
                }));
            }
            continue;
        }
        let typ = non_empty_str(obj.get("type")).unwrap_or("vpk");
        let id = json!({
            "name": name,
            "categoryId": category_id,
            "styleLabel": style_label,
            "type": typ,
        });
        let entry = mods.entry(fp.to_string()).or_insert_with(|| Value::Array(Vec::new()));
        if let Value::Array(list) = entry {
            let dup = list.iter().any(|x| {
                x.get("name") == id.get("name")
                    && x.get("categoryId") == id.get("categoryId")
                    && x.get("styleLabel") == id.get("styleLabel")
            });
            if !dup {
                list.push(id);
            }
        }
    }

    let mut keys: Vec<String> = mods.keys().cloned().collect();
    keys.sort_by(|a, b| cmp_utf16(a, b));
    let mut sorted = Map::new();
    for fp in keys {
        if let Some(v) = mods.remove(&fp) {
            sorted.insert(fp, v);
        }
    }

    fonts.sort_by(|a, b| {
        cmp_name_style(
            a.get("name").and_then(Value::as_str).unwrap_or(""),
            a.get("styleLabel").and_then(Value::as_str),
            b.get("name").and_then(Value::as_str).unwrap_or(""),
            b.get("styleLabel").and_then(Value::as_str),
        )
    });

    let count = sorted.len();
    (json!({ "count": count, "mods": Value::Object(sorted), "fonts": Value::Array(fonts) }), count)
}

/// Build `hero-index.json` (`{ heroes, mods, byHero }`), sorted and timeless.
pub fn build_hero_index_json(processed: &Map<String, Value>) -> Value {
    let mut heroes: HashMap<String, (String, Vec<Value>)> = HashMap::new();

    for rec in processed.values() {
        let Some(obj) = rec.as_object() else { continue };
        let Some(subjects) = obj.get("subjects").and_then(Value::as_array).filter(|s| !s.is_empty()) else {
            continue;
        };
        let name = obj.get("name").cloned().unwrap_or(Value::Null);
        let category_id = obj.get("categoryId").cloned().unwrap_or(Value::Null);
        let style_label = non_empty_str(obj.get("styleLabel")).map(|s| Value::String(s.to_string())).unwrap_or(Value::Null);
        for h in subjects {
            let Some(h_obj) = h.as_object() else { continue };
            let Some(id) = h_obj.get("id").and_then(Value::as_str) else { continue };
            let hero_name = h_obj.get("name").and_then(Value::as_str).unwrap_or("");
            let slots = h_obj.get("slots").filter(|v| js::truthy(v)).cloned().unwrap_or_else(|| json!([]));
            let entry = heroes.entry(id.to_string()).or_insert_with(|| (hero_name.to_string(), Vec::new()));
            entry.1.push(json!({
                "name": name,
                "categoryId": category_id,
                "styleLabel": style_label,
                "slots": slots,
            }));
        }
    }

    let mut ids: Vec<String> = heroes.keys().cloned().collect();
    ids.sort_by(|a, b| cmp_utf16(a, b));
    let mut by_hero = Map::new();
    let mut total_mods = 0usize;
    for id in ids {
        if let Some((hero_name, mut mods)) = heroes.remove(&id) {
            mods.sort_by(|a, b| {
                cmp_name_style(
                    a.get("name").and_then(Value::as_str).unwrap_or(""),
                    a.get("styleLabel").and_then(Value::as_str),
                    b.get("name").and_then(Value::as_str).unwrap_or(""),
                    b.get("styleLabel").and_then(Value::as_str),
                )
            });
            total_mods += mods.len();
            by_hero.insert(id, json!({ "name": hero_name, "mods": Value::Array(mods) }));
        }
    }

    json!({
        "heroes": by_hero.len(),
        "mods": total_mods,
        "byHero": Value::Object(by_hero),
    })
}

/// Build `mod-paths.json` (`{ count, mods }`), grouping each pak mod's inner paths by folder.
pub fn build_mod_paths_json(processed: &Map<String, Value>) -> Value {
    let mut mods: Map<String, Value> = Map::new();

    for rec in processed.values() {
        let Some(obj) = rec.as_object() else { continue };
        let Some(paths) = obj.get("paths").and_then(Value::as_array).filter(|p| !p.is_empty()) else {
            continue;
        };
        let mut dirs: Map<String, Value> = Map::new();
        for p_val in paths {
            let Some(p) = p_val.as_str() else { continue };
            let (dir, file) = match p.rfind('/') {
                None => ("", p),
                Some(at) => (&p[..at], &p[at + 1..]),
            };
            let list = dirs.entry(dir.to_string()).or_insert_with(|| Value::Array(Vec::new()));
            if let Value::Array(arr) = list {
                arr.push(Value::String(file.to_string()));
            }
        }
        let name = obj.get("name").and_then(Value::as_str).unwrap_or("");
        let cat = obj.get("categoryId").and_then(Value::as_str).unwrap_or("");
        let style = non_empty_str(obj.get("styleLabel"));
        let key = match style {
            Some(s) => format!("{cat}/{name} [{s}]"),
            None => format!("{cat}/{name}"),
        };
        mods.insert(
            key,
            json!({
                "name": name,
                "categoryId": cat,
                "styleLabel": style.map_or(Value::Null, |s| Value::String(s.to_string())),
                "dirs": Value::Object(dirs),
            }),
        );
    }

    let mut keys: Vec<String> = mods.keys().cloned().collect();
    keys.sort_by(|a, b| cmp_utf16(a, b));
    let mut sorted = Map::new();
    for k in keys {
        if let Some(v) = mods.remove(&k) {
            sorted.insert(k, v);
        }
    }
    json!({ "count": sorted.len(), "mods": Value::Object(sorted) })
}

pub fn render_fingerprints(processed: &Map<String, Value>) -> (String, usize) {
    let (val, count) = build_fingerprints_json(processed);
    (json_lines_file(&val, DEFAULT_INLINE_AT), count)
}

pub fn render_hero_index(processed: &Map<String, Value>) -> String {
    json_lines_file(&build_hero_index_json(processed), DEFAULT_INLINE_AT)
}

pub fn render_mod_paths(processed: &Map<String, Value>) -> String {
    json_lines_file(&build_mod_paths_json(processed), PATHS_INLINE_AT)
}

pub fn render_progress(processed: &Map<String, Value>) -> String {
    serde_json::to_string(&json!({ "processed": Value::Object(processed.clone()) })).unwrap_or_default()
}
