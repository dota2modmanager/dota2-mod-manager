//! `mm-ci gen-fingerprints`: incremental catalog fingerprinting over HTTP with concurrent
//! worker threads and deterministic output ordering.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::time::Duration;

use mm_core::RAW_BASE;
use mm_core::js;
use mm_core::manifest::{Manifest, URLS as MANIFEST_URLS};
use mm_core::safe_zip;
use serde_json::{Map, Value};

use super::logic::{
    attach_hashes, file_url, fingerprint_buf, is_pending, is_vpk_or_zip, iter_mods, key_of, make_fail_record,
    make_ok_record, parse_progress, prune_and_backfill, render_fingerprints, render_hero_index, render_mod_paths,
    render_progress, sources_moved, FingerprintResult, Target,
};
use crate::dota_watch::http::{Http, UreqHttp};
use crate::Out;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    pub out: PathBuf,
    pub heroes: PathBuf,
    pub paths: PathBuf,
    pub progress: PathBuf,
    pub limit: Option<usize>,
    pub conc: usize,
    pub fresh: bool,
}

fn resolve_against(cwd: &Path, raw: &str) -> PathBuf {
    let p = Path::new(raw);
    if p.is_absolute() {
        safe_zip::resolve(p)
    } else {
        safe_zip::resolve(&cwd.join(p))
    }
}

/// Parse CLI flags matching `tools/gen-fingerprints.js`.
pub fn parse_args(args: &[String], cwd: &Path) -> Result<Options, String> {
    let mut map: HashMap<String, Option<String>> = HashMap::new();
    let mut i = 0;
    while i < args.len() {
        if let Some(flag) = args[i].strip_prefix("--") {
            if !flag.is_empty() && flag.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-') {
                let next = args.get(i + 1);
                if let Some(val) = next.filter(|v| !v.starts_with("--")) {
                    map.insert(flag.to_string(), Some(val.clone()));
                    i += 2;
                    continue;
                }
                map.insert(flag.to_string(), None);
            }
        }
        i += 1;
    }
    let val = |k: &str| map.get(k).and_then(|v| v.as_deref());
    let limit = match val("limit") {
        Some(s) => Some(s.parse::<usize>().map_err(|_| format!("invalid --limit: {s}"))?),
        None => None,
    };
    let conc = match val("conc") {
        Some(s) => s.parse::<usize>().map_err(|_| format!("invalid --conc: {s}"))?.max(1),
        None => 5,
    };
    Ok(Options {
        out: resolve_against(cwd, val("out").unwrap_or("fingerprints.json")),
        heroes: resolve_against(cwd, val("heroes").unwrap_or("hero-index.json")),
        paths: resolve_against(cwd, val("paths").unwrap_or("mod-paths.json")),
        progress: resolve_against(cwd, val("progress").unwrap_or("fingerprints.state.json")),
        limit,
        conc,
        fresh: map.contains_key("fresh"),
    })
}

/// Fetch a URL with linear backoff (`retry_base_ms * (attempt + 1)`), matching `fetchBuf`.
pub fn fetch_buf(http: &dyn Http, url: &str, tries: usize, retry_base_ms: u64) -> Result<Vec<u8>, String> {
    let mut last = String::from("request failed");
    for i in 0..tries.max(1) {
        match http.request(url, "GET", url, &[], None) {
            Ok(res) if res.ok() => return Ok(res.body),
            Ok(res) => last = format!("HTTP {}", res.status),
            Err(e) => last = e,
        }
        if retry_base_ms > 0 {
            std::thread::sleep(Duration::from_millis(retry_base_ms * (i as u64 + 1)));
        }
    }
    Err(last)
}

fn read_releases(http: &dyn Http, retry_base_ms: u64) -> Result<Manifest, String> {
    let mut last = String::from("manifest unreachable");
    for url in MANIFEST_URLS {
        match fetch_buf(http, url, 3, retry_base_ms).and_then(|b| {
            let text = String::from_utf8(b).map_err(|e| e.to_string())?;
            Manifest::parse(&text)
        }) {
            Ok(m) => return Ok(m),
            Err(e) => last = e,
        }
    }
    Err(format!("no releases manifest: {last}"))
}

fn read_hashes(http: &dyn Http, retry_base_ms: u64, out: Out) -> Result<HashMap<String, String>, String> {
    let url = format!("{RAW_BASE}/assets/data/mod-hashes.json");
    let parsed = fetch_buf(http, &url, 3, retry_base_ms).and_then(|b| {
        let val: Value = serde_json::from_slice(&b).map_err(|e| e.to_string())?;
        Ok(val)
    });
    match parsed {
        Ok(Value::Object(map)) => Ok(map
            .into_iter()
            .filter_map(|(k, v)| v.as_str().map(|s| (k, s.to_string())))
            .collect()),
        Ok(_) => Ok(HashMap::new()),
        Err(e) => {
            tell!(out, "no mod-hashes.json ({e}): replaced files are not looked for");
            Ok(HashMap::new())
        }
    }
}

fn write_file_ensuring_parent(path: &Path, content: &str) -> Result<(), String> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    std::fs::write(path, content).map_err(|e| format!("{}: {e}", path.display()))
}

enum Outcome {
    Done(Value),
    Failed(Value),
}

/// Apply completed outcomes in `pending` index order so output files never depend on thread finish order.
fn snapshot_processed(
    base: &Map<String, Value>,
    pending: &[Target],
    outcomes: &[Option<Outcome>],
) -> Map<String, Value> {
    let mut processed = base.clone();
    for (t, outcome) in pending.iter().zip(outcomes.iter()) {
        let Some(outcome) = outcome else { continue };
        let k = key_of(&t.category_id, &t.name, t.style_label.as_deref());
        match outcome {
            Outcome::Done(rec) => {
                processed.insert(k, rec.clone());
            }
            Outcome::Failed(rec) => {
                // a file that would not come down keeps what was read of it before; its old stamp
                // and hash stay too, so the next run asks again
                let has_fp = processed.get(&k).and_then(|v| v.get("fp")).is_some_and(js::truthy);
                if !has_fp {
                    processed.insert(k, rec.clone());
                }
            }
        }
    }
    processed
}

fn save_all(opts: &Options, processed: &Map<String, Value>) -> Result<usize, String> {
    let (fp_text, fp_count) = render_fingerprints(processed);
    write_file_ensuring_parent(&opts.out, &fp_text)?;
    write_file_ensuring_parent(&opts.progress, &render_progress(processed))?;
    write_file_ensuring_parent(&opts.heroes, &render_hero_index(processed))?;
    write_file_ensuring_parent(&opts.paths, &render_mod_paths(processed))?;
    Ok(fp_count)
}

fn load_json(path: &Path) -> Option<Value> {
    let text = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&text).ok()
}

fn run_inner(
    args: &[String],
    cwd: &Path,
    http: &(dyn Http + Sync),
    retry_base_ms: u64,
    out: Out,
) -> Result<Result<u8, String>, String> {
    let opts = parse_args(args, cwd)?;
    let catalog_url = format!("{RAW_BASE}/assets/data/mods.json");
    tell!(out, "catalog: {catalog_url}");

    let catalog_buf = fetch_buf(http, &catalog_url, 3, retry_base_ms)?;
    let catalog_json: Value = serde_json::from_slice(&catalog_buf).map_err(|e| e.to_string())?;
    let mods_data = catalog_json.get("modsData").ok_or_else(|| "mods.json has no modsData".to_string())?;
    let manifest = read_releases(http, retry_base_ms)?;

    let mut all: Vec<Target> = iter_mods(mods_data)?.into_iter().filter(|t| is_vpk_or_zip(&t.file_ref)).collect();
    let hashes = read_hashes(http, retry_base_ms, out)?;
    attach_hashes(&mut all, &hashes);

    let limit = opts.limit.unwrap_or(all.len()).min(all.len());
    let targets = &all[..limit];

    let mut base_processed = parse_progress(load_json(&opts.progress), opts.fresh);
    prune_and_backfill(&mut base_processed, &all, targets);

    let pending: Vec<Target> = targets.iter().filter(|t| is_pending(&base_processed, t, opts.fresh)).cloned().collect();
    tell!(
        out,
        "mods with vpk/zip: {}; this run: {}; up-to-date: {}; to (re)fetch: {}",
        all.len(),
        targets.len(),
        targets.len() - pending.len(),
        pending.len()
    );
    tell!(
        out,
        "state: {}\noutput: {}\nheroes: {}\nconcurrency: {}\n",
        opts.progress.display(),
        opts.out.display(),
        opts.heroes.display(),
        opts.conc
    );

    let pending_len = pending.len();
    let mut outcomes: Vec<Option<Outcome>> = (0..pending_len).map(|_| None).collect();
    let (mut done, mut ok, mut skip, mut fail, mut since_save) = (0usize, 0usize, 0usize, 0usize, 0usize);
    let mut write_err: Option<String> = None;

    let next_idx = AtomicUsize::new(0);
    let workers = opts.conc.min(pending_len.max(1));
    std::thread::scope(|s| {
        let (tx, rx) = mpsc::channel();
        for _ in 0..workers {
            let tx = tx.clone();
            let next_idx = &next_idx;
            let pending = &pending;
            let manifest = &manifest;
            s.spawn(move || loop {
                let idx = next_idx.fetch_add(1, Ordering::Relaxed);
                if idx >= pending_len {
                    return;
                }
                let t = &pending[idx];
                let url = file_url(RAW_BASE, manifest, &t.category_id, &t.file_ref);
                let result = fetch_buf(http, &url, 3, retry_base_ms)
                    .and_then(|buf| fingerprint_buf(&buf, &t.file_ref, &t.category_id));
                if tx.send((idx, result)).is_err() {
                    return;
                }
            });
        }
        drop(tx);

        for (idx, result) in rx {
            if write_err.is_some() {
                continue;
            }
            let t = &pending[idx];
            done += 1;
            let line = match result {
                Ok(Some(r)) => {
                    let (fp_short, kind_pad) = match &r {
                        FingerprintResult::Vpk { fp, .. } => (fp.get(..8).unwrap_or(fp.as_str()), "       "),
                        FingerprintResult::Files { fp, .. } => (fp.get(..8).unwrap_or(fp.as_str()), "(files)"),
                    };
                    let style_suffix = t.style_label.as_deref().map_or(String::new(), |s| format!(" [{s}]"));
                    let msg = format!("[{done}/{pending_len}] ok   {fp_short} {kind_pad} {}{style_suffix}", t.name);
                    outcomes[idx] = Some(Outcome::Done(make_ok_record(t, Some(&r))));
                    ok += 1;
                    msg
                }
                Ok(None) => {
                    outcomes[idx] = Some(Outcome::Done(make_ok_record(t, None)));
                    skip += 1;
                    format!("[{done}/{pending_len}] skip (empty)  {}", t.name)
                }
                Err(e) => {
                    outcomes[idx] = Some(Outcome::Failed(make_fail_record(t, &e)));
                    fail += 1;
                    format!("[{done}/{pending_len}] FAIL {}: {e}", t.name)
                }
            };
            if let Err(e) = writeln!(out, "{line}").map_err(|e| e.to_string()) {
                write_err = Some(e);
                continue;
            }
            since_save += 1;
            if since_save >= 15 {
                let snap = snapshot_processed(&base_processed, &pending, &outcomes);
                if let Err(e) = save_all(&opts, &snap) {
                    write_err = Some(e);
                    continue;
                }
                since_save = 0;
            }
        }
    });

    if let Some(e) = write_err {
        return Err(e);
    }
    let final_processed = snapshot_processed(&base_processed, &pending, &outcomes);
    let fp_count = save_all(&opts, &final_processed)?;

    tell!(
        out,
        "\ndone. ok={ok} skip={skip} fail={fail}. unique fingerprints={fp_count}. -> {}",
        opts.out.display()
    );
    if fail > 0 {
        tell!(out, "some downloads failed — re-run the same command to retry just those.");
    }
    if sources_moved(fail, done) {
        return Ok(Err(format!("{fail} of {done} downloads failed: the catalog's archives have moved")));
    }
    Ok(Ok(0))
}

/// Entry point with injectable HTTP client, working directory and retry delay (0 ms in tests).
pub fn run_with(
    args: &[String],
    cwd: &Path,
    http: &(dyn Http + Sync),
    retry_base_ms: u64,
    out: Out,
) -> Result<u8, String> {
    match run_inner(args, cwd, http, retry_base_ms, out) {
        Ok(Ok(code)) => Ok(code),
        Ok(Err(moved_msg)) => Err(moved_msg),
        Err(fatal) => Err(format!("fatal: {fatal}")),
    }
}

pub fn run(args: &[String], out: Out) -> Result<u8, String> {
    let cwd = std::env::current_dir().map_err(|e| format!("fatal: {e}"))?;
    let http = UreqHttp::new();
    run_with(args, &cwd, &http, 600, out)
}
