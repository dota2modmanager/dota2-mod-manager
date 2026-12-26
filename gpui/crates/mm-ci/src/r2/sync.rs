//! `mm-ci r2-sync`: mirrors the catalog's preview pictures (and optionally drops old archives)
//! into Cloudflare R2, checking upstream sizes, published checksums and budget, and purging
//! replaced objects from Cloudflare's edge cache.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use indexmap::IndexMap;
use mm_core::js::to_fixed;
use serde_json::{Map, Value};

use super::catalog::iter_mods;
use super::client::R2Client;
use super::plan::{
    budget_note, check_body, content_type_of, fits, preview_paths, published_hash, stale_copies,
    validate_sync_credentials,
};
use super::purge::{purge_cache, PurgeEnv};
use crate::dota_watch::http::{Http, UreqHttp};
use crate::Out;

pub const RAW: &str = "https://raw.githubusercontent.com/h6rd/Dota2PornFxWeb/main";
pub const GITHUB_TREE_URL: &str =
    "https://api.github.com/repos/h6rd/Dota2PornFxWeb/git/trees/main?recursive=1";
pub const PUBLIC_BASE: &str = "https://cdn.dota2modmanager.com";
const ARCHIVES_PREFIX: &str = "assets/files/";
const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
const MIB: f64 = 1024.0 * 1024.0;
const HEAD_CONCURRENCY: usize = 16;

#[derive(Debug, Clone, PartialEq)]
pub struct SyncOptions {
    pub dry: bool,
    pub limit: Option<usize>,
    pub budget: u64,
    pub drop_archives: bool,
}

fn flag_value<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    let idx = args.iter().position(|a| a == name)?;
    args.get(idx + 1)
        .filter(|s| !s.is_empty())
        .map(String::as_str)
}

pub fn parse_args(args: &[String]) -> Result<SyncOptions, String> {
    let dry = args.iter().any(|a| a == "--dry");
    let drop_archives = args.iter().any(|a| a == "--drop-archives");
    let limit = match flag_value(args, "--limit") {
        Some(raw) => {
            let n: f64 = raw.parse().map_err(|_| format!("invalid --limit: {raw}"))?;
            if n.is_finite() && n > 0.0 {
                Some(n as usize)
            } else {
                None
            }
        }
        None => None,
    };
    let budget_gb: f64 = match flag_value(args, "--budget") {
        Some(raw) => raw
            .parse()
            .map_err(|_| format!("invalid --budget: {raw}"))?,
        None => 9.0,
    };
    let budget = if budget_gb.is_finite() && budget_gb > 0.0 {
        (budget_gb * GIB) as u64
    } else {
        0
    };
    Ok(SyncOptions {
        dry,
        limit,
        budget,
        drop_archives,
    })
}

#[derive(Debug, Clone)]
pub struct SyncEnv {
    pub r2: R2Client,
    pub github_token: String,
    pub purge: PurgeEnv,
}

impl SyncEnv {
    pub fn from_env() -> Self {
        Self {
            r2: R2Client::from_env(),
            github_token: std::env::var("GITHUB_TOKEN").unwrap_or_default(),
            purge: PurgeEnv::from_env(),
        }
    }
}

fn starts_with_http_scheme(s: &str) -> bool {
    s.get(..7)
        .is_some_and(|p| p.eq_ignore_ascii_case("http://"))
        || s.get(..8)
            .is_some_and(|p| p.eq_ignore_ascii_case("https://"))
}

fn source_sizes(http: &(dyn Http + Sync), items: &[&str]) -> HashMap<String, u64> {
    if items.is_empty() {
        return HashMap::new();
    }
    let next = AtomicUsize::new(0);
    let sizes = Mutex::new(HashMap::with_capacity(items.len()));
    let workers = HEAD_CONCURRENCY.min(items.len());
    std::thread::scope(|s| {
        for _ in 0..workers {
            let next = &next;
            let sizes = &sizes;
            s.spawn(move || loop {
                let idx = next.fetch_add(1, Ordering::Relaxed);
                let Some(&path) = items.get(idx) else {
                    break;
                };
                let url = format!("{RAW}/{path}");
                if let Ok((status, len)) = http.head_content_length(&url, &url) {
                    if (200..300).contains(&status) {
                        if let Ok(mut guard) = sizes.lock() {
                            guard.insert(path.to_string(), len.unwrap_or(0));
                        }
                    }
                }
            });
        }
    });
    sizes.into_inner().unwrap_or_default()
}

pub fn run_with(
    args: &[String],
    env: &SyncEnv,
    http: &(dyn Http + Sync),
    clock: &(dyn Fn() -> i64 + Sync),
    out: Out,
    err_out: Out,
) -> Result<u8, String> {
    let opts = parse_args(args)?;

    if let Err(msg) = validate_sync_credentials(&env.r2.account, &env.r2.key, &env.r2.secret) {
        let _ = writeln!(err_out, "{msg}");
        return Ok(1);
    }

    let catalog_url = format!("{RAW}/assets/data/mods.json");
    let catalog_res = http.request(&catalog_url, "GET", &catalog_url, &[], None)?;
    if !catalog_res.ok() {
        let _ = writeln!(
            err_out,
            "the catalog itself is unreachable: HTTP {}",
            catalog_res.status
        );
        return Ok(1);
    }
    let catalog: Value = catalog_res.json()?;
    let by_category = catalog.get("modsData").unwrap_or(&catalog);

    let mut wanted: Vec<String> = Vec::new();
    for (category_id, m) in iter_mods(by_category, &["tools", "news"]) {
        if let Some(preview) = m
            .get("preview")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
        {
            if !starts_with_http_scheme(preview) {
                let key = if preview.starts_with("assets/previews/") {
                    preview.to_string()
                } else {
                    format!("assets/previews/{category_id}/{preview}")
                };
                wanted.push(key);
            }
        }
    }

    // Repository listing catches covers, style previews and hero art outside mod.preview.
    let tree_result: Result<Value, String> = (|| {
        let auth = format!("Bearer {}", env.github_token);
        let headers: Vec<(&str, &str)> = if env.github_token.is_empty() {
            Vec::new()
        } else {
            vec![("Authorization", auth.as_str())]
        };
        let res = http.request("github tree", "GET", GITHUB_TREE_URL, &headers, None)?;
        if !res.ok() {
            return Err(format!("HTTP {}", res.status));
        }
        res.json()
    })();
    match tree_result {
        Ok(listing) => {
            let known: HashSet<String> = wanted.iter().cloned().collect();
            for path in preview_paths(&listing) {
                if !known.contains(&path) {
                    wanted.push(path);
                }
            }
        }
        Err(e) => {
            tell!(out, "repository listing unavailable: {e}");
        }
    }
    tell!(out, "catalog: {} pictures", wanted.len());

    let have: IndexMap<String, u64> = env.r2.list(http, "", clock).map_err(|e| e.into_message())?;
    let archives: Vec<String> = have
        .keys()
        .filter(|k| k.starts_with(ARCHIVES_PREFIX))
        .cloned()
        .collect();
    // Old archives are on their way out and take no room from a new picture.
    let mut used: i128 = have
        .iter()
        .filter(|(k, _)| !k.starts_with(ARCHIVES_PREFIX))
        .map(|(_, &sz)| sz as i128)
        .sum();
    tell!(
        out,
        "bucket: {} objects, {} of them old archives, {} GB of {} GB budget",
        have.len(),
        archives.len(),
        to_fixed(used as f64 / GIB, 2),
        to_fixed(opts.budget as f64 / GIB, 0)
    );

    let present: Vec<&str> = wanted
        .iter()
        .filter(|p| have.contains_key(p.as_str()))
        .map(String::as_str)
        .collect();
    let upstream = source_sizes(http, &present);
    let changed = stale_copies(&present, &upstream, &have);
    tell!(
        out,
        "upstream: {} of {} objects here are a copy of something older",
        changed.len(),
        present.len()
    );

    let hashes_url = format!("{RAW}/assets/data/mod-hashes.json");
    let published: Map<String, Value> = http
        .request(&hashes_url, "GET", &hashes_url, &[], None)
        .ok()
        .filter(|r| r.ok())
        .and_then(|r| r.json().ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default();

    let mut replaced: Vec<String> = Vec::new();
    let mut copied = 0usize;
    let mut skipped = 0usize;
    let mut failed = 0usize;
    let mut refused = 0usize;
    let mut stopped = "";

    for path in &wanted {
        let replacing = have.contains_key(path.as_str());
        if replacing && !changed.contains(path.as_str()) {
            skipped += 1;
            continue;
        }
        if opts.limit.is_some_and(|lim| copied >= lim) {
            stopped = "limit";
            break;
        }
        let used_u64 = used.max(0) as u64;
        if !replacing && used_u64 >= opts.budget {
            stopped = "budget";
            continue;
        }

        let item_url = format!("{RAW}/{path}");
        let step: Result<(), String> = (|| {
            let res = http.request(&item_url, "GET", &item_url, &[], None)?;
            if !res.ok() {
                return Err(format!("source HTTP {}", res.status));
            }
            let body = res.body;
            let already = have.get(path.as_str()).copied().unwrap_or(0);
            if !fits(used.max(0) as u64, opts.budget, already, body.len() as u64) {
                stopped = "budget";
                return Ok(());
            }

            let want = published_hash(&published, path);
            let chk = check_body(&body, want.as_deref());
            if !chk.ok {
                refused += 1;
                let got_prefix = chk.got.as_deref().unwrap_or("").get(..12).unwrap_or("");
                let want_prefix = want.as_deref().unwrap_or("").get(..12).unwrap_or("");
                tell!(
                    out,
                    "not copied {path}: source hashes to {got_prefix}, the catalog publishes {want_prefix}"
                );
                return Ok(());
            }

            let mb = to_fixed(body.len() as f64 / MIB, 1);
            let verb = if replacing { "refreshed" } else { "copied" };
            if opts.dry {
                let dry_verb = if replacing { "refresh" } else { "copy" };
                tell!(out, "would {dry_verb} {path} ({mb} MB)");
            } else {
                env.r2
                    .put(http, path, &body, content_type_of(path), None, clock())?;
                tell!(out, "{verb} {path} ({mb} MB)");
            }
            used += (body.len() as i128) - (already as i128);
            copied += 1;
            if replacing && !opts.dry {
                replaced.push(format!("{PUBLIC_BASE}/{path}"));
            }
            Ok(())
        })();

        if let Err(e) = step {
            failed += 1;
            tell!(out, "skipped {path}: {e}");
        }
    }

    if opts.drop_archives {
        for key in &archives {
            if opts.dry {
                tell!(out, "would delete {key}");
            } else {
                env.r2.remove(http, key, clock())?;
            }
        }
        tell!(
            out,
            "{} {} old archives",
            if opts.dry { "would delete" } else { "deleted" },
            archives.len()
        );
    }

    let mut purge_logs = Vec::new();
    let purge = purge_cache(http, &replaced, &env.purge, &mut |line| {
        purge_logs.push(line.to_string());
    });
    for line in purge_logs {
        tell!(out, "{line}");
    }

    let mut exit_code = 0u8;
    if !replaced.is_empty() && (purge.skipped.is_some() || purge.failed > 0) {
        let why = purge
            .skipped
            .unwrap_or_else(|| format!("{} refused or failed at Cloudflare", purge.failed));
        let _ = writeln!(
            err_out,
            "::error::{} replaced file(s) may still be cached at the edge ({why}). The token in CLOUDFLARE_API_TOKEN needs Zone, Cache Purge on dota2modmanager.com; see .github/credentials.json",
            replaced.len()
        );
        exit_code = 1;
    }

    let stopped_suffix = if stopped.is_empty() {
        String::new()
    } else {
        format!(", stopped on {stopped}")
    };
    tell!(
        out,
        "\ncopied {copied}, already current {skipped}, failed {failed}, refused {refused}{stopped_suffix}"
    );
    let final_used = used.max(0) as u64;
    tell!(
        out,
        "bucket now ~{} GB",
        to_fixed(final_used as f64 / GIB, 2)
    );

    let note = budget_note(final_used, opts.budget, stopped);
    if note.warn {
        tell!(out, "::warning::R2 mirror: {}", note.text);
    } else {
        tell!(out, "room: {}", note.text);
    }

    Ok(exit_code)
}

pub fn run(args: &[String], out: Out) -> Result<u8, String> {
    let http = UreqHttp::new();
    let env = SyncEnv::from_env();
    let clock = || {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as i64)
    };
    let stderr = std::io::stderr();
    let mut err_out = stderr.lock();
    run_with(args, &env, &http, &clock, out, &mut err_out)
}
