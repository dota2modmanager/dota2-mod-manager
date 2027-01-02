//! Downloading a small sample of real catalog mods into `sandbox/mods` and updating
//! `tools/sandbox-mods.json`.

use std::collections::HashMap;
use std::fs;
use std::path::Path;

use serde_json::{json, Value};

use super::tree::{encode_uri_component, format_mb, sha256_hex};
use crate::dota_watch::http::Http;
use modkit::game::write_file;
use crate::Out;

// How many mods to pull per category. Small on purpose: the point is one real file of each
// shape (single vpk, multi-part, zip, font, cursor), not a mirror of the catalog.
const PER_CATEGORY: usize = 2;
const MAX_MODS: usize = 14;

#[derive(Debug, Clone)]
pub struct WantedMod {
    pub category_id: String,
    pub name: String,
    pub file: String,
}

fn is_archive_ref(s: &str) -> bool {
    let lower = s.to_ascii_lowercase();
    lower.ends_with(".vpk") || lower.ends_with(".zip")
}

fn is_http_url(s: &str) -> bool {
    let lower = s.to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

fn file_basename(file: &str) -> &str {
    file.rsplit(['/', '\\']).next().unwrap_or(file)
}

pub fn pick_wanted_mods(by_category: &Value) -> Vec<WantedMod> {
    let Some(map) = by_category.as_object() else {
        return Vec::new();
    };
    let mut wanted = Vec::new();
    for (category_id, list) in map {
        if category_id == "tools" {
            continue; // tools are exes, not mods
        }
        let Some(items) = list.as_array() else {
            continue;
        };
        let mut taken = 0;
        for m in items {
            if taken >= PER_CATEGORY || wanted.len() >= MAX_MODS {
                break;
            }
            let Some(file) = m.get("file").and_then(Value::as_str) else {
                continue;
            };
            if !is_archive_ref(file) {
                continue;
            }
            let name = m
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            wanted.push(WantedMod {
                category_id: category_id.clone(),
                name,
                file: file.to_string(),
            });
            taken += 1;
        }
        if wanted.len() >= MAX_MODS {
            break;
        }
    }
    wanted
}

pub fn download_mods_with(
    root: &Path,
    mods_dir: &Path,
    manifest_path: &Path,
    raw_base: &str,
    by_category: &Value,
    http: &dyn Http,
    out: Out,
) -> Result<(), String> {
    fs::create_dir_all(mods_dir).map_err(|e| format!("{}: {e}", mods_dir.display()))?;
    let wanted = pick_wanted_mods(by_category);

    let known: HashMap<String, String> = fs::read_to_string(manifest_path)
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|v| v.get("mods").and_then(Value::as_array).cloned())
        .unwrap_or_default()
        .into_iter()
        .filter_map(|m| {
            let cat = m.get("categoryId")?.as_str()?;
            let file = m.get("file")?.as_str()?;
            let sha = m.get("sha256")?.as_str()?;
            Some((format!("{cat}/{file}"), sha.to_string()))
        })
        .collect();

    let mut entries = Vec::new();
    for item in wanted {
        let url = if is_http_url(&item.file) {
            item.file.clone()
        } else {
            format!(
                "{raw_base}/assets/files/{}/{}",
                item.category_id,
                encode_uri_component(&item.file)
            )
        };
        // The catalog numbers files per category, so plain basenames collide across categories
        // (five different mods are all called pak10_dir.vpk). Keep the category in the name or
        // the later downloads silently reuse the first mod's file.
        let dest = mods_dir.join(format!(
            "{}__{}",
            item.category_id,
            file_basename(&item.file)
        ));
        let label = format!("{}/{}", item.category_id, item.file);

        if dest.exists() {
            let data = fs::read(&dest).map_err(|e| format!("{}: {e}", dest.display()))?;
            let sha = sha256_hex(&data);
            if known.get(&label).is_some_and(|exp| exp != &sha) {
                tell!(out, "  ! {label}: sha256 changed upstream");
            } else {
                tell!(out, "  = {label} (cached)");
            }
            entries.push(json!({
                "categoryId": item.category_id,
                "name": item.name,
                "file": item.file,
                "url": url,
                "sha256": sha,
                "bytes": data.len(),
            }));
            continue;
        }

        match http.request(&label, "GET", &url, &[], None) {
            Ok(res) if res.ok() => {
                write_file(&dest, &res.body)?;
                let bytes = res.body.len() as u64;
                tell!(out, "  + {label} ({} MB)", format_mb(bytes));
                entries.push(json!({
                    "categoryId": item.category_id,
                    "name": item.name,
                    "file": item.file,
                    "url": url,
                    "sha256": sha256_hex(&res.body),
                    "bytes": bytes,
                }));
            }
            Ok(res) => {
                tell!(out, "  x {label}: HTTP {}", res.status);
            }
            Err(e) => {
                let msg = e.strip_prefix(&format!("{label}: ")).unwrap_or(&e);
                tell!(out, "  x {label}: {msg}");
            }
        }
    }

    // Committed alongside the script: the heavy files stay out of git, the list of what a
    // sandbox should contain (and each file's hash) travels with the repo.
    let manifest = json!({ "source": raw_base, "mods": entries });
    let pretty = serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())?;
    write_file(manifest_path, format!("{pretty}\n").as_bytes())?;
    let rel = manifest_path.strip_prefix(root).unwrap_or(manifest_path);
    tell!(
        out,
        "manifest -> {} ({} mods)",
        rel.display(),
        entries.len()
    );
    Ok(())
}

pub fn download_mods(
    root: &Path,
    mods_dir: &Path,
    user_data: &Path,
    manifest_path: &Path,
    http: &dyn Http,
    out: Out,
) -> Result<(), String> {
    fs::create_dir_all(mods_dir).map_err(|e| format!("{}: {e}", mods_dir.display()))?;
    tell!(out, "fetching the catalog");
    let catalog = crate::scripts::catalog(user_data)?;
    let raw_base = catalog["source"].as_str().unwrap_or("");
    download_mods_with(
        root,
        mods_dir,
        manifest_path,
        raw_base,
        &catalog["mods"],
        http,
        out,
    )
}
