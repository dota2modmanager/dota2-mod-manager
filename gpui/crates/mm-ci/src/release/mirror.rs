//! `mm-ci r2-release`: a second place to get an update from.
//!
//! The app updates itself out of GitHub Releases, so when GitHub is down no copy can fetch one.
//! This puts the release on the bucket too: the manifests electron-updater reads and the binaries
//! they point at, under updates/, served from cdn.dota2modmanager.com. Only the current release is
//! kept, and the current beta when one newer than it is out.
//!
//! `--current` is what release.yml and `release-watch` run: it puts the folder in the state GitHub
//! is in, whatever state it was in. `--check` only reads what the mirror serves and compares it
//! with GitHub, by version and by size: an old latest.yml answers 200 too.

use std::collections::{HashMap, HashSet};

use mm_core::js::to_fixed;
use serde_json::Value;

use super::plan::{current_plan, release_plan, retarget_feed, retarget_json, stale_release_files, Plan, MIRROR, UPDATES};
use super::state::{
    assets, channel_heads, feed_version, mirror_drift, mirror_expectation, text, version_of, Heads, Seen, Want,
};
use super::{borrowed, World, REPO};
use crate::package::release::is_release_version;
use crate::r2::client::R2Client;
use crate::Out;

// The names stay the same from release to release, and with no word about it the CDN hands out the
// old installer for four hours beside the new latest.yml: the app refuses it by its hash (6.4.0).
const CACHE: &str = "public, max-age=60";
const MB: f64 = 1024.0 * 1024.0;

/// A request that failed on the network or on the other side's bad minute is asked again.
fn retry<T>(w: &World, out: Out, what: &str, mut f: impl FnMut() -> Result<T, String>) -> Result<T, String> {
    let mut i = 1;
    loop {
        match f() {
            Ok(v) => return Ok(v),
            Err(e) if i >= 4 => return Err(e),
            Err(e) => {
                tell!(out, "  {what}: {e}, trying again");
                (w.sleep)(2000 * 4u64.pow(i - 1));
                i += 1;
            }
        }
    }
}

fn github(w: &World, out: Out, path: &str) -> Result<Value, String> {
    let what = format!("GitHub {path}");
    retry(w, out, &what, || {
        let headers = w.github_headers(&w.env("GH_TOKEN"));
        let url = format!("https://api.github.com/repos/{REPO}/{path}");
        let res = w.http.request("request", "GET", &url, &borrowed(&headers), None)?;
        if !res.ok() {
            return Err(format!("HTTP {}", res.status));
        }
        res.json()
    })
}

fn download(w: &World, out: Out, url: &str) -> Result<Vec<u8>, String> {
    let what = format!("download {}", url.rsplit('/').next().unwrap_or(""));
    retry(w, out, &what, || {
        let res = w.http.request("request", "GET", url, &[], None)?;
        if !res.ok() {
            return Err(format!("HTTP {}", res.status));
        }
        Ok(res.body)
    })
}

/// What the mirror serves now, for each name it has to hold: a feed's version, a binary's size.
fn read_mirror(w: &World, out: Out, want: &[Want]) -> Result<HashMap<String, Seen>, String> {
    let fresh = [("Cache-Control", "no-cache"), ("Pragma", "no-cache")];
    let mut seen = HashMap::new();
    for item in want {
        let url = format!("{MIRROR}{}", item.name);
        let bad_minute = |status: u16| if status >= 500 { Err(format!("HTTP {status}")) } else { Ok(()) };
        let got = retry(w, out, &format!("mirror {}", item.name), || {
            if item.version.is_some() {
                let res = w.http.request("request", "GET", &url, &fresh, None)?;
                bad_minute(res.status)?;
                let version = res.ok().then(|| feed_version(&String::from_utf8_lossy(&res.body))).flatten();
                Ok(Seen { status: res.status, version, size: None })
            } else {
                let (status, length) = w.http.head_with("request", &url, &fresh)?;
                bad_minute(status)?;
                let size = (200..300).contains(&status).then(|| length.unwrap_or(0));
                Ok(Seen { status, version: None, size })
            }
        });
        seen.insert(item.name.clone(), got.unwrap_or_default());
    }
    Ok(seen)
}

/// Compare the mirror with GitHub: what is wrong.
fn check(w: &World, out: Out, heads: Heads) -> Result<Vec<String>, String> {
    let want = mirror_expectation(heads);
    let seen = read_mirror(w, out, &want)?;
    let drift = mirror_drift(&want, &seen);
    let stable = heads.stable.map_or("", version_of);
    let beta = heads.beta.map(|b| format!(" and the beta {}", version_of(b))).unwrap_or_default();
    tell!(out, "the mirror has to serve {stable}{beta}");
    for item in &want {
        let start = format!("{} ", item.name);
        let mark = if drift.iter().any(|d| d.starts_with(&start)) { "WRONG " } else { "ok    " };
        tell!(out, "  {mark} {}", item.name);
    }
    for d in &drift {
        tell!(out, "::error::{d}");
    }
    Ok(drift)
}

/// Upload what the plan names and clear out what it does not. A binary already there at the size
/// GitHub reports is left alone: a release tag never gets two builds. Returns (in place, failed).
fn publish(
    w: &World,
    out: Out,
    dry: bool,
    plan: &Plan,
    releases: &HashMap<&str, &Value>,
) -> Result<(usize, usize), String> {
    let r2 = R2Client::new(
        w.env("R2_ACCOUNT_ID"),
        w.env("R2_ACCESS_KEY_ID"),
        w.env("R2_SECRET_ACCESS_KEY"),
        w.env("R2_BUCKET"),
    );
    if !r2.configured() {
        return Err("R2 credentials are not set, so there is nowhere to publish to".into());
    }
    let before = retry(w, out, "list the bucket", || {
        r2.list(w.http, UPDATES, &|| (w.now_ms)()).map_err(|e| e.into_message())
    })?;
    let held: f64 = before.values().fold(0.0, |n, v| n + *v as f64);
    tell!(out, "updates/ holds {} object(s), {} MB", before.len(), to_fixed(held / MB, 0));
    let mut uploaded = HashSet::new();
    let mut failed = 0;
    for u in &plan.uploads {
        let key = format!("{UPDATES}{}", u.name);
        let asset = releases
            .get(u.version.as_str())
            .and_then(|r| assets(r).iter().find(|a| text(a, "name") == u.asset));
        let mut one = || -> Result<bool, String> {
            let Some(asset) = asset else {
                if u.optional {
                    tell!(out, "v{} carries no {}, and need not", u.version, u.asset);
                    return Ok(false);
                }
                return Err(format!("v{} carries no {}", u.version, u.asset));
            };
            let size = asset.get("size").and_then(Value::as_u64);
            let feed = u.name.ends_with(".yml") || u.name.ends_with(".json");
            if let Some(size) = size.filter(|s| !feed && before.get(&key) == Some(s)) {
                tell!(out, "already there {} ({} MB)", u.name, to_fixed(size as f64 / MB, 0));
                return Ok(true);
            }
            let mut body = download(w, out, text(asset, "browser_download_url"))?;
            // a beta's feed has to ask for the -beta copies of the files it names
            if u.retarget {
                body = retarget_feed(&String::from_utf8_lossy(&body)).into_bytes();
            }
            // and a Rust copy's feed for the mirror's own copies, -beta ones for a beta
            if let Some(kind) = u.json {
                body = retarget_json(&String::from_utf8_lossy(&body), kind)?.into_bytes();
            }
            if !dry {
                retry(w, out, &format!("upload {}", u.name), || {
                    r2.put(w.http, &key, &body, u.kind, Some(CACHE), (w.now_ms)())
                })?;
            }
            let did = if dry { "would upload" } else { "uploaded" };
            tell!(out, "{did} {key} from v{} ({} MB)", u.version, to_fixed(body.len() as f64 / MB, 1));
            Ok(true)
        };
        match one() {
            Ok(true) => {
                uploaded.insert(key);
            }
            Ok(false) => {}
            Err(e) => {
                failed += 1;
                tell!(out, "::warning::skipped {}: {e}", u.name);
            }
        }
    }
    let keys: Vec<&str> = before.keys().map(String::as_str).collect();
    let stale = match &plan.keep {
        // an old file may be the only copy the mirror has of what did not arrive
        _ if failed > 0 => {
            tell!(out, "nothing is removed, because {failed} file(s) could not be put in place");
            Vec::new()
        }
        Some(keep) => keys.iter().filter(|k| !keep.contains(**k)).map(|k| (*k).to_string()).collect(),
        None => stale_release_files(&keys, &uploaded, plan.beta),
    };
    for key in stale {
        if !dry {
            retry(w, out, &format!("remove {key}"), || r2.remove(w.http, &key, (w.now_ms)()))?;
        }
        tell!(out, "{} {key}", if dry { "would remove" } else { "removed" });
    }
    let missed = if failed > 0 { format!(", {failed} could not be") } else { String::new() };
    tell!(out, "\n{} of {} files in place{missed}", uploaded.len(), plan.uploads.len());
    Ok((uploaded.len(), failed))
}

/// Which release and which beta are out, out of what GitHub lists.
fn listed(w: &World, out: Out) -> Result<Value, String> {
    let releases = github(w, out, "releases?per_page=30")?;
    if channel_heads(&releases).stable.is_none() {
        return Err("GitHub lists no published release".into());
    }
    Ok(releases)
}

pub fn run(args: &[String], w: &World, out: Out, err: Out) -> Result<u8, String> {
    let has = |flag: &str| args.iter().any(|a| a == flag);
    let dry = has("--dry");
    if has("--check") {
        let releases = listed(w, out)?;
        let drift = check(w, out, channel_heads(&releases))?;
        Ok(u8::from(!drift.is_empty()))
    } else if has("--current") {
        let releases = listed(w, out)?;
        let heads = channel_heads(&releases);
        let both: HashMap<&str, &Value> =
            [heads.stable, heads.beta].into_iter().flatten().map(|r| (version_of(r), r)).collect();
        let plan = current_plan(heads.stable.map_or("", version_of), heads.beta.map(version_of));
        let (_, failed) = publish(w, out, dry, &plan, &both)?;
        if dry {
            return Ok(0);
        }
        // what the mirror serves, read back through the same address the app uses
        let mut drift = check(w, out, heads)?;
        for _ in 0..3 {
            if drift.is_empty() {
                break;
            }
            (w.sleep)(15_000);
            drift = check(w, out, heads)?;
        }
        Ok(u8::from(!drift.is_empty() || failed > 0))
    } else {
        let version = args.iter().find(|a| !a.starts_with("--")).map_or("", String::as_str);
        let version = version.strip_prefix('v').unwrap_or(version);
        if !is_release_version(version) {
            let _ = writeln!(err, "usage: mm-ci r2-release --current [--dry] | --check | <version> [--dry]");
            return Ok(1);
        }
        let release = github(w, out, &format!("releases/tags/v{version}"))?;
        let (uploaded, failed) = publish(w, out, dry, &release_plan(version), &HashMap::from([(version, &release)]))?;
        Ok(u8::from(uploaded == 0 || failed > 0))
    }
}
