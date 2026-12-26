//! `mm-ci release-watch`: after a release, is everything that should have happened done, and if
//! not, do it.
//!
//! release.yml publishes, then more jobs finish the release: the update mirror, the Discord post,
//! the antivirus check and the Mac images. A failed one used to leave the release half done behind
//! a red run somebody had to notice. This notices every few hours and after every release run, and
//! with `--repair` puts right what it can. What it cannot it says, and the run goes red.
//!
//! Releases published before `WATCH_FROM` are only held to the mirror.

use serde_json::{json, Value};

use super::state::{
    announced, asset_names, channel_heads, discord_payload, head_of, mac_owed, missing_assets, scanned, text,
    watched, ANNOUNCED,
};
use super::{borrowed, mirror, World};
use crate::js::encode_uri_component;
use crate::Out;

/// Runs a release gets to bring its Mac images before somebody has to look.
const MAC_TRIES: f64 = 8.0;

fn api(w: &World, method: &str, path: &str, body: Option<&Value>) -> Result<Value, String> {
    let mut i = 1;
    loop {
        let mut headers = w.github_headers(&w.env("GH_TOKEN"));
        if body.is_some() {
            headers.push(("Content-Type", "application/json".into()));
        }
        let url = format!("https://api.github.com/repos/{}/{path}", w.repository());
        let sent = body.map(Value::to_string);
        let what = format!("{method} {path}");
        let res = w.http.request(&what, method, &url, &borrowed(&headers), sent.as_deref().map(str::as_bytes))?;
        if res.ok() {
            if res.body.is_empty() {
                return Ok(Value::Null);
            }
            return res.json().map_err(|e| format!("{what}: {e}"));
        }
        if i >= 4 || res.status < 500 {
            return Err(format!("{what}: HTTP {} {}", res.status, head_of(&res.body, 200)));
        }
        (w.sleep)(3000 * i);
        i += 1;
    }
}

fn list<'a>(v: &'a Value, key: &str) -> &'a [Value] {
    v.get(key).and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

/// The Release run for a tag, newest first.
fn release_run(w: &World, tag: &str) -> Result<Option<Value>, String> {
    let runs = api(w, "GET", "actions/workflows/release.yml/runs?per_page=30", None)?;
    Ok(list(&runs, "workflow_runs").iter().find(|r| text(r, "head_branch") == tag).cloned())
}

fn post_to_discord(w: &World, release: &Value) -> Result<(), String> {
    let address = w.env("DISCORD_WEBHOOK_URL");
    if address.is_empty() {
        return Err("DISCORD_WEBHOOK_URL is not set".into());
    }
    let name = Some(text(release, "name")).filter(|n| !n.is_empty()).unwrap_or_else(|| text(release, "tag_name"));
    let post = discord_payload(name, text(release, "html_url"), text(release, "body")).to_string();
    let url = format!("{address}?wait=true");
    let mut i = 1;
    loop {
        let headers = [("Content-Type", "application/json")];
        let res = w.http.request("Discord webhook", "POST", &url, &headers, Some(post.as_bytes()))?;
        if res.ok() {
            return Ok(());
        }
        if i >= 4 || (res.status < 500 && res.status != 429) {
            return Err(format!("Discord answered HTTP {}: {}", res.status, head_of(&res.body, 200)));
        }
        (w.sleep)(5000 * i);
        i += 1;
    }
}

fn id(v: &Value) -> String {
    v.get("id").map_or_else(|| "undefined".into(), mm_core::js::string)
}

pub fn run(args: &[String], w: &World, out: Out, err: Out) -> Result<u8, String> {
    let repair = args.iter().any(|a| a == "--repair");
    let mut problems: Vec<String> = Vec::new();
    let mut done: Vec<String> = Vec::new();

    let releases = api(w, "GET", "releases?per_page=30", None)?;
    let heads = channel_heads(&releases);
    if let Some(stable) = heads.stable {
        let tag = text(stable, "tag_name");
        let beta = heads.beta.map_or_else(|| ", no newer beta".into(), |b| format!(", beta {}", text(b, "tag_name")));
        tell!(out, "release {tag}{beta}");
        let both = || [Some(stable), heads.beta].into_iter().flatten().filter(|r| watched(r));

        // 1. every file on the releases the updater reads
        for rel in both() {
            let gone = missing_assets(&asset_names(rel));
            let tag = text(rel, "tag_name");
            if gone.is_empty() {
                tell!(out, "{tag} carries every file");
            } else {
                problems.push(format!("{tag} is missing {}; a published release cannot gain a file, so the next version has to carry it", gone.join(", ")));
            }
        }

        // 2. the mirror, by version and by size
        let mut behind = |flag: &str, out: Out| {
            mirror::run(&[flag.to_string()], w, out, err).unwrap_or_else(|e| {
                let _ = writeln!(err, "{e}");
                1
            })
        };
        if behind("--check", out) == 0 {
            tell!(out, "the mirror serves what GitHub does");
        } else if repair && !w.env("R2_ACCESS_KEY_ID").is_empty() {
            tell!(out, "the mirror is behind: bringing it up to date");
            if behind("--current", out) == 0 {
                done.push("brought the update mirror up to date".into());
            } else {
                problems.push("the update mirror is behind and could not be brought up to date: see the log above".into());
            }
        } else {
            problems.push("the update mirror is behind GitHub".into());
        }

        // 3. the Discord post, for a release (a beta is never announced)
        if watched(stable) && !announced(stable) {
            let run = release_run(w, tag)?;
            let jobs = match &run {
                Some(run) => api(w, "GET", &format!("actions/runs/{}/jobs?filter=latest&per_page=50", id(run)), None)?,
                None => Value::Null,
            };
            let notified = list(&jobs, "jobs")
                .iter()
                .find(|j| text(j, "name") == "notify")
                .is_some_and(|j| text(j, "conclusion") == "success");
            if run.as_ref().is_some_and(|r| text(r, "status") != "completed") {
                tell!(out, "{tag}: the release run is still going, the post is its job for now");
            } else if notified {
                tell!(out, "{tag} was announced by the release run");
            } else if repair {
                let sent = post_to_discord(w, stable).and_then(|()| {
                    let notes = text(stable, "body").trim_end_matches(mm_core::js::is_space);
                    let marked = json!({ "body": format!("{notes}\n\n{ANNOUNCED}\n") });
                    api(w, "PATCH", &format!("releases/{}", id(stable)), Some(&marked)).map(drop)
                });
                match sent {
                    Ok(()) => done.push(format!("announced {tag} in Discord, which the release run had not")),
                    Err(e) => problems.push(format!("{tag} was never announced in Discord, and posting it failed: {e}")),
                }
            } else {
                problems.push(format!("{tag} was never announced in Discord"));
            }
        }

        // 4. the Mac images, which wait for a runner on their own (release.yml, macos-release)
        if watched(stable) && mac_owed(stable, &releases) {
            match release_run(w, tag)? {
                None => problems.push(format!("{tag} has no Mac images and no release run to make them")),
                Some(run) if text(&run, "status") != "completed" => {
                    tell!(out, "{tag}: the Mac images are still being made");
                }
                Some(run) if run.get("run_attempt").and_then(Value::as_f64).is_some_and(|n| n >= MAC_TRIES) => {
                    let attempts = run.get("run_attempt").map_or_else(String::new, mm_core::js::string);
                    problems.push(format!("{tag} has no Mac images after {attempts} runs ({})", text(&run, "html_url")));
                }
                Some(run) if repair => {
                    api(w, "POST", &format!("actions/runs/{}/rerun-failed-jobs", id(&run)), None)?;
                    done.push(format!("started the Mac jobs of {tag} again"));
                }
                Some(_) => problems.push(format!("{tag} has no Mac images yet")),
            }
        }

        // 5. the antivirus report, on the release and on the beta
        for rel in both() {
            let tag = text(rel, "tag_name");
            if scanned(rel) {
                tell!(out, "{tag} carries its antivirus report");
                continue;
            }
            let published = text(rel, "published_at");
            let since = encode_uri_component(&format!(">={}", published.get(..19).unwrap_or(published)));
            let path = format!("actions/workflows/virustotal.yml/runs?created={since}&per_page=30");
            let answer = api(w, "GET", &path, None)?;
            let runs: Vec<&Value> = list(&answer, "workflow_runs")
                .iter()
                .filter(|r| text(r, "display_title").contains(tag))
                .collect();
            if runs.iter().any(|r| text(r, "status") != "completed") {
                tell!(out, "{tag}: the antivirus check is running");
            } else if let Some(first) = runs.first() {
                let link = text(first, "html_url");
                problems.push(format!("{tag}: the antivirus check ran {} time(s) and wrote no report ({link})", runs.len()));
            } else if repair {
                let ask = json!({ "ref": "main", "inputs": { "tag": tag } });
                api(w, "POST", "actions/workflows/virustotal.yml/dispatches", Some(&ask))?;
                done.push(format!("asked for the antivirus check on {tag}, which nothing had run"));
            } else {
                problems.push(format!("{tag}: nothing ran the antivirus check"));
            }
        }
    } else {
        problems.push("GitHub lists no published release".into());
    }

    for d in &done {
        tell!(out, "fixed: {d}");
    }
    for p in &problems {
        tell!(out, "::error::{p}");
    }
    if problems.is_empty() {
        tell!(out, "everything a release should leave behind is in place");
    }
    Ok(u8::from(!problems.is_empty()))
}
