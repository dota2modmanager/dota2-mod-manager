//! `mm-ci site-previews pull [--best-effort] | push`: pulls the catalog mod pictures named by
//! `site/src/data/{heroes,categories}.json` from the public CDN into `site/public/mods/`, or
//! pushes new/changed pictures up to R2 under `site/mods/`.

#[cfg(test)]
mod tests;

use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::Value;

use crate::dota_watch::http::{Http, HttpError, UreqHttp};
use crate::js::encode_uri_component;
use crate::r2::client::R2Client;
use crate::repo::repo_root;
use crate::Out;

pub const PREFIX: &str = "site/mods/";
pub const PUBLIC: &str = "https://cdn.dota2modmanager.com/site/mods/";
const PULL_CONCURRENCY: usize = 16;
const PUSH_CONCURRENCY: usize = 8;

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// A picture name must stay inside `site/public/mods/`: no dot names, no separators, no Windows
/// drive colon and no NUL byte.
pub fn is_safe_name(name: &str) -> bool {
    !name.is_empty() && name != "." && name != ".." && !name.contains(['/', '\\', ':', '\0'])
}

/// The file names under `/mods/` that page data files use, each once, sorted in JS UTF-16 order.
pub fn pictures_in(docs: &[&Value]) -> Vec<String> {
    fn walk(v: &Value, out: &mut HashSet<String>) {
        match v {
            Value::Array(arr) => {
                for item in arr {
                    walk(item, out);
                }
            }
            Value::Object(map) => {
                for (k, x) in map {
                    if k == "src" {
                        if let Some(s) = x.as_str() {
                            if let Some(name) = s.strip_prefix("/mods/") {
                                if is_safe_name(name) {
                                    out.insert(name.to_string());
                                }
                            }
                        }
                    } else {
                        walk(x, out);
                    }
                }
            }
            _ => {}
        }
    }

    let mut out = HashSet::new();
    for doc in docs {
        walk(doc, &mut out);
    }
    let mut names: Vec<String> = out.into_iter().collect();
    names.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
    names
}

pub fn content_type(name: &str) -> &'static str {
    let ext = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "webp" => "image/webp",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        _ => "application/octet-stream",
    }
}

/// Write `bytes` to `dir/name` whole or not at all, via a sibling temp file and rename.
pub fn write_atomic(dir: &Path, name: &str, bytes: &[u8]) -> Result<(), String> {
    if !is_safe_name(name) {
        return Err(format!("refusing unsafe picture name: {name}"));
    }
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = dir.join(format!(".{name}.tmp-{}-{seq}", std::process::id()));
    let dest = dir.join(name);
    if let Err(e) = fs::write(&tmp, bytes) {
        let _ = fs::remove_file(&tmp);
        return Err(e.to_string());
    }
    if let Err(e) = fs::rename(&tmp, &dest) {
        let _ = fs::remove_file(&tmp);
        return Err(e.to_string());
    }
    Ok(())
}

pub fn pull_with(
    http: &(dyn Http + Sync),
    root: &Path,
    best_effort: bool,
    out: Out,
) -> Result<u8, String> {
    let data_dir = root.join("site").join("src").join("data");
    let mut docs = Vec::with_capacity(2);
    for file in ["heroes.json", "categories.json"] {
        let path = data_dir.join(file);
        let raw = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let val: Value =
            serde_json::from_str(&raw).map_err(|e| format!("{}: {e}", path.display()))?;
        docs.push(val);
    }
    let refs: Vec<&Value> = docs.iter().collect();
    let names = pictures_in(&refs);

    let dir = root.join("site").join("public").join("mods");
    fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;

    let want: Vec<String> = names
        .iter()
        .filter(|n| !dir.join(n).exists())
        .cloned()
        .collect();

    let next = AtomicUsize::new(0);
    let missing: Mutex<Vec<String>> = Mutex::new(Vec::new());
    let workers = PULL_CONCURRENCY.min(want.len());

    std::thread::scope(|s| {
        for _ in 0..workers {
            let next = &next;
            let want = &want;
            let dir = &dir;
            let missing = &missing;
            s.spawn(move || loop {
                let idx = next.fetch_add(1, Ordering::Relaxed);
                let Some(name) = want.get(idx) else {
                    break;
                };
                if !is_safe_name(name) {
                    if let Ok(mut guard) = missing.lock() {
                        guard.push(format!("{name} (unsafe picture name)"));
                    }
                    continue;
                }
                let url = format!("{PUBLIC}{}", encode_uri_component(name));
                for attempt in 1..=3 {
                    match http.request(name, "GET", &url, &[], None) {
                        Ok(res) if res.status == 404 => {
                            if let Ok(mut guard) = missing.lock() {
                                guard.push(name.clone());
                            }
                            break;
                        }
                        Ok(res) if !res.ok() => {
                            if attempt == 3 {
                                if let Ok(mut guard) = missing.lock() {
                                    guard.push(format!("{name} (HTTP {})", res.status));
                                }
                            }
                        }
                        Ok(res) => match write_atomic(dir, name, &res.body) {
                            Ok(()) => break,
                            Err(e) => {
                                if attempt == 3 {
                                    if let Ok(mut guard) = missing.lock() {
                                        guard.push(format!("{name} ({e})"));
                                    }
                                }
                            }
                        },
                        Err(e) => {
                            if attempt == 3 {
                                if let Ok(mut guard) = missing.lock() {
                                    guard.push(format!("{name} ({e})"));
                                }
                            }
                        }
                    }
                }
            });
        }
    });

    let missing = missing.into_inner().unwrap_or_default();
    tell!(
        out,
        "site previews: {} named, {} already here, {} fetched, {} missing",
        names.len(),
        names.len() - want.len(),
        want.len() - missing.len(),
        missing.len()
    );
    if !missing.is_empty() {
        for m in missing.iter().take(20) {
            tell!(out, "  missing {m}");
        }
        if !best_effort {
            return Ok(1);
        }
    }
    Ok(0)
}

pub fn push_with(
    http: &(dyn Http + Sync),
    r2: &R2Client,
    root: &Path,
    now_ms: &(dyn Fn() -> i64 + Sync),
    out: Out,
) -> Result<u8, String> {
    if !r2.configured() {
        return Err(
            "R2_ACCOUNT_ID, R2_ACCESS_KEY_ID and R2_SECRET_ACCESS_KEY are needed to push".into(),
        );
    }
    let have = r2
        .list(http, PREFIX, now_ms)
        .map_err(HttpError::into_message)?;
    let dir = root.join("site").join("public").join("mods");

    let mut files: Vec<(String, u64)> = Vec::new();
    if dir.exists() {
        for entry in fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))? {
            let entry = entry.map_err(|e| format!("{}: {e}", dir.display()))?;
            let path = entry.path();
            let meta = fs::metadata(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            if meta.is_file() {
                if let Some(name) = entry.file_name().to_str() {
                    files.push((name.to_string(), meta.len()));
                }
            }
        }
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));

    let send: Vec<String> = files
        .iter()
        .filter(|(name, size)| have.get(&format!("{PREFIX}{name}")) != Some(size))
        .map(|(name, _)| name.clone())
        .collect();

    let next = AtomicUsize::new(0);
    let first_err: Mutex<Option<String>> = Mutex::new(None);
    let workers = PUSH_CONCURRENCY.min(send.len());

    std::thread::scope(|s| {
        for _ in 0..workers {
            let next = &next;
            let send = &send;
            let dir = &dir;
            let first_err = &first_err;
            s.spawn(move || loop {
                if first_err.lock().is_ok_and(|g| g.is_some()) {
                    break;
                }
                let idx = next.fetch_add(1, Ordering::Relaxed);
                let Some(name) = send.get(idx) else {
                    break;
                };
                let path = dir.join(name);
                let body = match fs::read(&path) {
                    Ok(b) => b,
                    Err(e) => {
                        if let Ok(mut g) = first_err.lock() {
                            if g.is_none() {
                                *g = Some(format!("{}: {e}", path.display()));
                            }
                        }
                        break;
                    }
                };
                let key = format!("{PREFIX}{name}");
                if let Err(e) = r2.put(http, &key, &body, content_type(name), None, now_ms()) {
                    if let Ok(mut g) = first_err.lock() {
                        if g.is_none() {
                            *g = Some(e);
                        }
                    }
                    break;
                }
            });
        }
    });

    if let Some(e) = first_err.into_inner().unwrap_or_default() {
        return Err(e);
    }

    tell!(
        out,
        "site previews: {} here, {} in the bucket before, {} sent",
        files.len(),
        have.len(),
        send.len()
    );
    Ok(0)
}

pub fn run_with(
    http: &(dyn Http + Sync),
    r2: &R2Client,
    root: &Path,
    now_ms: &(dyn Fn() -> i64 + Sync),
    args: &[String],
    out: Out,
    err: Out,
) -> Result<u8, String> {
    let cmd = args.first().map(String::as_str).unwrap_or("");
    let rest = args.get(1..).unwrap_or_default();
    match cmd {
        "pull" => pull_with(http, root, rest.iter().any(|a| a == "--best-effort"), out),
        "push" => push_with(http, r2, root, now_ms, out),
        _ => {
            let _ = writeln!(
                err,
                "usage: mm-ci site-previews pull [--best-effort] | push"
            );
            Ok(2)
        }
    }
}

pub fn run(args: &[String], out: Out) -> Result<u8, String> {
    let root = repo_root()?;
    let http = UreqHttp::new();
    let r2 = R2Client::from_env();
    let now = || {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as i64)
    };
    run_with(&http, &r2, &root, &now, args, out, &mut std::io::stderr())
}
