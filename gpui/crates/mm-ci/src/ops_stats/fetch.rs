//! Pulls raw dumps for the usage dashboard into `out/stats/raw/`.
//!
//! Ported from `tools/ops/stats/fetch.mjs`. Each source is independent: when one fails it prints
//! a warning to stderr and leaves the previous file (if any) untouched.

use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::Duration;

use serde_json::{json, Map, Value};

use super::aggregate::{aggregate, load_rows, sync_pings, SyncOpts};
use crate::dota_watch::http::Http;
use crate::js::{day_of_ms, slice_utf16};
use crate::Out;

const REPO: &str = "dota2modmanager/dota2-mod-manager";
const ZONE: &str = "b1b7154350d99e0812859bbc6d775806";
const ACCOUNT: &str = "ec5e23319254720ab206fe2ca6eccabc";
const SITE_TAG: &str = "ce97babd32d34aa8a69ac053624eae3a";

const ALLOWED_FILES: &[&str] = &[
    "repo.json",
    "releases.json",
    "issues.json",
    "views.json",
    "clones.json",
    "referrers.json",
    "stars.json",
    "counts.json",
    "presets.json",
    "downloads.json",
    "pubstats.json",
    "discord.json",
    "site_human.json",
    "d1.json",
    "history.json",
    "rerr.json",
    "rum_date.json",
    "rum_countryName.json",
    "rum_refererHost.json",
    "rum_userAgentOS.json",
    "rum_userAgentBrowser.json",
    "rum_deviceType.json",
    "rum_requestPath.json",
];

const RUM_DIMS: &[&str] = &[
    "date",
    "countryName",
    "refererHost",
    "userAgentOS",
    "userAgentBrowser",
    "deviceType",
    "requestPath",
];

const REPORTS_SQL: &str = "select id, at, kind, version, os, lang, channel, country, shots, size, signature, status, fixed_in, discord is not null hasDiscord, substr(note,1,140) note from reports order by at";

pub struct FetchOpts {
    pub root: PathBuf,
    pub raw: PathBuf,
    pub only: Option<String>,
    pub force: bool,
    pub now_ms: i64,
    pub sleep_enabled: bool,
}

#[derive(Debug, Clone)]
pub struct CmdResult {
    pub success: bool,
    pub stdout: String,
    pub stderr: String,
}

pub trait CmdRunner {
    fn run(&self, program: &str, args: &[&str], extra_env: &[(&str, &str)]) -> Result<CmdResult, String>;
}

pub struct RealCmdRunner;

impl CmdRunner for RealCmdRunner {
    fn run(&self, program: &str, args: &[&str], extra_env: &[(&str, &str)]) -> Result<CmdResult, String> {
        let mut cmd = Command::new(program);
        cmd.args(args);
        for (k, v) in extra_env {
            cmd.env(k, v);
        }
        let out = cmd.output().map_err(|e| format!("{program}: {e}"))?;
        Ok(CmdResult {
            success: out.status.success(),
            stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        })
    }
}

fn save_raw(raw_dir: &Path, name: &str, data: &Value) -> Result<(), String> {
    if !ALLOWED_FILES.contains(&name) {
        return Err(format!("unexpected raw file name: {name}"));
    }
    let text = mm_core::js::stringify(data, "");
    let path = raw_dir.join(name);
    fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))
}

fn warn(what: &str, err: &str) {
    let first = err.lines().next().unwrap_or(err);
    let short = slice_utf16(first, 200);
    eprintln!("WARN {what}: {short} (keeping previous file if any)");
}

fn gh_api(runner: &dyn CmdRunner, args: &[&str]) -> Result<Value, String> {
    let mut full = Vec::with_capacity(args.len() + 1);
    full.push("api");
    full.extend_from_slice(args);
    let res = runner.run("gh", &full, &[])?;
    if !res.success {
        let msg = if !res.stderr.trim().is_empty() {
            res.stderr.trim().to_string()
        } else {
            res.stdout.trim().to_string()
        };
        return Err(format!("gh api failed: {msg}"));
    }
    serde_json::from_str(&res.stdout).map_err(|e| format!("gh api invalid JSON: {e}"))
}

fn gh_all(runner: &dyn CmdRunner, path: &str, extra: &[&str]) -> Result<Vec<Value>, String> {
    let mut args = vec![path, "--paginate", "--slurp"];
    args.extend_from_slice(extra);
    let pages = gh_api(runner, &args)?;
    let mut flat = Vec::new();
    if let Some(arr) = pages.as_array() {
        for page in arr {
            if let Some(items) = page.as_array() {
                flat.extend(items.iter().cloned());
            } else {
                flat.push(page.clone());
            }
        }
    }
    Ok(flat)
}

fn get_json(
    http: &dyn Http,
    what: &str,
    url: &str,
    method: &str,
    headers: &[(&str, &str)],
    body: Option<&[u8]>,
) -> Result<Value, String> {
    let res = http.request(what, method, url, headers, body)?;
    if !res.ok() {
        return Err(format!("{what} -> HTTP {}", res.status));
    }
    res.json()
}

fn run_wrangler(runner: &dyn CmdRunner, wrangler_js: &Path, args: &[&str]) -> Result<CmdResult, String> {
    let w = wrangler_js.to_string_lossy().into_owned();
    let mut full = Vec::with_capacity(args.len() + 1);
    full.push(w.as_str());
    full.extend_from_slice(args);
    // a login that sees more than one account has to be told which
    runner.run("node", &full, &[("WRANGLER_HIDE_BANNER", "true"), ("CLOUDFLARE_ACCOUNT_ID", ACCOUNT)])
}

fn last_quoted_text(s: &str) -> Option<String> {
    let mut found = None;
    let needle = "\"text\": \"";
    let mut rest = s;
    while let Some(pos) = rest.find(needle) {
        let after = &rest[pos + needle.len()..];
        let end = after.find('"').unwrap_or(after.len());
        found = Some(format!("{needle}{}", &after[..end]));
        rest = &after[end..];
    }
    found
}

fn run_d1(
    runner: &dyn CmdRunner,
    wrangler_js: &Path,
    sql: &str,
    sleep_enabled: bool,
    out: Out,
) -> Result<Vec<Value>, String> {
    for t in 0..6u64 {
        let res = run_wrangler(
            runner,
            wrangler_js,
            &[
                "d1",
                "execute",
                "d2mm-reports-2",
                "--remote",
                "--json",
                "--command",
                sql,
            ],
        );
        match res {
            Ok(r) if r.success => {
                if let Some(idx) = r.stdout.find('[') {
                    let parsed: Value =
                        serde_json::from_str(&r.stdout[idx..]).map_err(|e| format!("d1 invalid JSON: {e}"))?;
                    let results = parsed
                        .as_array()
                        .and_then(|a| a.first())
                        .and_then(|o| o.get("results"))
                        .and_then(Value::as_array)
                        .cloned()
                        .ok_or_else(|| "d1 output missing [0].results".to_string())?;
                    if sleep_enabled {
                        thread::sleep(Duration::from_secs(4));
                    }
                    return Ok(results);
                }
                return Err("d1 output contained no JSON array".into());
            }
            Ok(r) => {
                let combined = format!("{}\n{}", r.stdout, r.stderr);
                let msg = last_quoted_text(&r.stdout)
                    .or_else(|| combined.lines().find(|l| !l.trim().is_empty()).map(str::to_string))
                    .unwrap_or_else(|| "d1 failed".into());
                if t == 5 || !combined.to_ascii_lowercase().contains("overloaded") {
                    return Err(msg);
                }
                tell!(out, "d1 retry {t} {msg}");
                if sleep_enabled {
                    thread::sleep(Duration::from_secs(20 * (t + 1)));
                }
            }
            Err(e) => {
                if t == 5 || !e.to_ascii_lowercase().contains("overloaded") {
                    return Err(e);
                }
                tell!(out, "d1 retry {t} {e}");
                if sleep_enabled {
                    thread::sleep(Duration::from_secs(20 * (t + 1)));
                }
            }
        }
    }
    Err("d1 retries exhausted".into())
}

pub fn run_fetch(opts: &FetchOpts, http: &dyn Http, runner: &dyn CmdRunner, out: Out) -> Result<u8, String> {
    fs::create_dir_all(&opts.raw).map_err(|e| format!("{}: {e}", opts.raw.display()))?;
    let wrangler_js = opts
        .root
        .join("site")
        .join("node_modules")
        .join("wrangler")
        .join("bin")
        .join("wrangler.js");

    let mut ok_list: Vec<&str> = Vec::new();
    let mut failed_list: Vec<&str> = Vec::new();
    let cf_token: RefCell<Option<String>> = RefCell::new(None);

    let day = |offset: i64| day_of_ms(opts.now_ms + offset * 86_400_000);

    let mut run_source = |name: &'static str, f: &mut dyn FnMut(Out) -> Result<(), String>| -> Result<(), String> {
        if let Some(ref only) = opts.only {
            if !name.contains(only.as_str()) {
                return Ok(());
            }
        }
        match f(out) {
            Ok(()) => {
                ok_list.push(name);
                tell!(out, "ok   {name}");
            }
            Err(e) => {
                failed_list.push(name);
                warn(name, &e);
            }
        }
        Ok(())
    };

    // ---- GitHub ----
    run_source("github repo", &mut |_| {
        let data = gh_api(runner, &[&format!("repos/{REPO}")])?;
        save_raw(&opts.raw, "repo.json", &data)
    })?;
    run_source("github releases", &mut |_| {
        let data = gh_all(runner, &format!("repos/{REPO}/releases?per_page=100"), &[])?;
        save_raw(&opts.raw, "releases.json", &Value::Array(data))
    })?;
    run_source("github issues", &mut |_| {
        let all = gh_all(runner, &format!("repos/{REPO}/issues?state=all&per_page=100"), &[])?;
        let slim: Vec<Value> = all
            .into_iter()
            .map(|x| {
                let mut m = Map::new();
                if let Some(st) = x.get("state") {
                    m.insert("state".into(), st.clone());
                }
                if x.get("pull_request").is_some_and(mm_core::js::truthy) {
                    m.insert("pull_request".into(), json!({}));
                }
                Value::Object(m)
            })
            .collect();
        save_raw(&opts.raw, "issues.json", &Value::Array(slim))
    })?;
    run_source("github traffic", &mut |_| {
        let views = gh_api(runner, &[&format!("repos/{REPO}/traffic/views")])?;
        let clones = gh_api(runner, &[&format!("repos/{REPO}/traffic/clones")])?;
        let referrers = gh_api(runner, &[&format!("repos/{REPO}/traffic/popular/referrers")])?;
        save_raw(&opts.raw, "views.json", &views)?;
        save_raw(&opts.raw, "clones.json", &clones)?;
        save_raw(&opts.raw, "referrers.json", &referrers)
    })?;
    run_source("github stars", &mut |_| {
        let all = gh_all(
            runner,
            &format!("repos/{REPO}/stargazers?per_page=100"),
            &["-H", "Accept: application/vnd.github.star+json"],
        )?;
        let slim: Vec<Value> = all
            .into_iter()
            .map(|s| json!({ "starred_at": s.get("starred_at").cloned().unwrap_or(Value::Null) }))
            .collect();
        save_raw(&opts.raw, "stars.json", &Value::Array(slim))
    })?;

    // ---- public JSON ----
    run_source("counts", &mut |_| {
        let data = get_json(
            http,
            "counts",
            "https://d2pfx-api.hrdq.workers.dev/api/counts",
            "GET",
            &[],
            None,
        )?;
        save_raw(&opts.raw, "counts.json", &data)
    })?;
    run_source("presets", &mut |_| {
        let data = get_json(
            http,
            "presets",
            "https://d2pfx-api.hrdq.workers.dev/api/presets",
            "GET",
            &[],
            None,
        )?;
        save_raw(&opts.raw, "presets.json", &data)
    })?;
    run_source("downloads", &mut |_| {
        let data = get_json(
            http,
            "downloads",
            "https://d2pfx-counter.hrdqfck.workers.dev/downloads.json",
            "GET",
            &[],
            None,
        )?;
        save_raw(&opts.raw, "downloads.json", &data)
    })?;
    run_source("pubstats", &mut |_| {
        let data = get_json(
            http,
            "pubstats",
            "https://report.dota2modmanager.com/stats",
            "GET",
            &[],
            None,
        )?;
        save_raw(&opts.raw, "pubstats.json", &data)
    })?;
    run_source("discord", &mut |_| {
        let d = get_json(
            http,
            "discord invite",
            "https://discord.com/api/v10/invites/PBvG8D9MxT?with_counts=true",
            "GET",
            &[],
            None,
        )?;
        let name = d
            .pointer("/guild/name")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .unwrap_or("Discord");
        let out_arr = json!([{
            "name": name,
            "members": d.get("approximate_member_count").cloned().unwrap_or(Value::Null),
            "online": d.get("approximate_presence_count").cloned().unwrap_or(Value::Null),
        }]);
        save_raw(&opts.raw, "discord.json", &out_arr)
    })?;

    // ---- Cloudflare GraphQL ----
    let gql = |query: &str| -> Result<Value, String> {
        let tok = {
            let mut slot = cf_token.borrow_mut();
            if slot.is_none() {
                let res = run_wrangler(runner, &wrangler_js, &["auth", "token", "--json"])?;
                if !res.success {
                    return Err("wrangler auth token failed".into());
                }
                let idx = res
                    .stdout
                    .find('{')
                    .ok_or_else(|| "wrangler auth token: no JSON".to_string())?;
                let parsed: Value = serde_json::from_str(&res.stdout[idx..])
                    .map_err(|_| "wrangler auth token: invalid JSON".to_string())?;
                let t = parsed
                    .get("token")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| "wrangler auth token: missing token".to_string())?;
                *slot = Some(t.to_string());
            }
            slot.clone().unwrap_or_default()
        };
        let auth = format!("Bearer {tok}");
        let body = serde_json::to_vec(&json!({ "query": query })).map_err(|e| e.to_string())?;
        let r = get_json(
            http,
            "cloudflare graphql",
            "https://api.cloudflare.com/client/v4/graphql",
            "POST",
            &[("Authorization", auth.as_str()), ("Content-Type", "application/json")],
            Some(&body),
        )
        .map_err(|e| e.replace(&tok, "[redacted]"))?;
        if let Some(msg) = r.pointer("/errors/0/message").and_then(Value::as_str) {
            return Err(format!("GraphQL: {msg}"));
        }
        Ok(r)
    };

    run_source("cloudflare site (zone)", &mut |_| {
        let f = format!(
            "{{ date_geq: \"{}\", date_leq: \"{}\", requestSource: \"eyeball\", edgeResponseContentTypeName: \"html\", userAgentBrowser_notin: [\"Unknown\", \"YandexBot\", \"Googlebot\", \"bingbot\"] }}",
            day(-29),
            day(0)
        );
        let g = |alias: &str, dim: &str, n: usize| {
            format!("{alias}: httpRequestsAdaptiveGroups(limit: {n}, filter: {f}, orderBy: [count_DESC]) {{ count dimensions {{ {dim} }} }}")
        };
        let q = format!(
            "{{ viewer {{ zones(filter: {{ zoneTag: \"{ZONE}\" }}) {{ {} {} {} {} {} }} }} }}",
            g("a", "date", 40),
            g("b", "clientCountryName", 40),
            g("c", "clientRequestPath", 40),
            g("d", "userAgentBrowser", 8),
            g("e", "clientDeviceType", 3)
        );
        let r = gql(&q)?;
        save_raw(&opts.raw, "site_human.json", &r)
    })?;

    run_source("cloudflare web analytics", &mut |_| {
        let f = format!(
            "{{ siteTag: \"{SITE_TAG}\", date_geq: \"{}\", date_leq: \"{}\" }}",
            day(-89),
            day(0)
        );
        for &dim in RUM_DIMS {
            let lim = if dim == "date" { 100 } else { 400 };
            let q = format!(
                "{{ viewer {{ accounts(filter: {{ accountTag: \"{ACCOUNT}\" }}) {{ rumPageloadEventsAdaptiveGroups(limit: {lim}, filter: {f}, orderBy: [count_DESC]) {{ count sum {{ visits }} dimensions {{ {dim} }} }} }} }} }}"
            );
            let r = gql(&q)?;
            save_raw(&opts.raw, &format!("rum_{dim}.json"), &r)?;
        }
        Ok(())
    })?;

    // ---- D1 ----
    run_source("d1 pings and reports", &mut |out| {
        let pings_dir = opts.raw.join("pings");
        let sync_opts = SyncOpts {
            now_ms: opts.now_ms,
            force: opts.force,
            raw_days: 7,
        };
        let mut logs: Vec<String> = Vec::new();
        let estimate = |since: &str, _today: &str| -> Result<Option<u64>, String> {
            let sql = format!(
                "select day, value from daily where metric='users' and key='all' and day >= '{since}' order by day"
            );
            let mut dummy = Vec::new();
            let known = run_d1(runner, &wrangler_js, &sql, opts.sleep_enabled, &mut dummy)?;
            if known.is_empty() {
                return Ok(None);
            }
            let last = known
                .last()
                .and_then(|r| r.get("value"))
                .and_then(Value::as_u64)
                .unwrap_or(0);
            let sum: u64 = known
                .iter()
                .filter_map(|r| r.get("value").and_then(Value::as_u64))
                .sum();
            Ok(Some(sum + 2 * last))
        };
        sync_pings(
            &pings_dir,
            &sync_opts,
            |sql| {
                let mut dummy = Vec::new();
                run_d1(runner, &wrangler_js, sql, opts.sleep_enabled, &mut dummy)
            },
            Some(estimate),
            |line| logs.push(line.to_string()),
        )?;
        for line in logs {
            tell!(out, "{line}");
        }
        let mut res = aggregate(&load_rows(&pings_dir)?);
        let reports = run_d1(runner, &wrangler_js, REPORTS_SQL, opts.sleep_enabled, out)?;
        tell!(out, "  d1 reports {}", reports.len());
        if let Some(obj) = res.as_object_mut() {
            obj.insert("reports".into(), Value::Array(reports));
        }
        save_raw(&opts.raw, "d1.json", &res)
    })?;

    run_source("d1 history", &mut |out| {
        let sql = format!(
            "select day, metric, key, value from daily where day >= '{}' and (metric like 'gh:%' or metric like 'discord:%' or metric like 'mods:%' or metric like 'cloud:%') order by day",
            day(-400)
        );
        let rows = run_d1(runner, &wrangler_js, &sql, opts.sleep_enabled, out)?;
        save_raw(&opts.raw, "history.json", &Value::Array(rows))
    })?;

    run_source("d1 window errors", &mut |out| {
        let sql = format!(
            "select day, key, value from daily where day >= '{}' and metric='usage' and key like 'rerr:%' order by day",
            day(-400)
        );
        let rows = run_d1(runner, &wrangler_js, &sql, opts.sleep_enabled, out)?;
        save_raw(&opts.raw, "rerr.json", &Value::Array(rows))
    })?;

    let failed_suffix = if failed_list.is_empty() {
        String::new()
    } else {
        format!(" ({})", failed_list.join(", "))
    };
    tell!(
        out,
        "fetch: {} ok, {} failed{failed_suffix}",
        ok_list.len(),
        failed_list.len()
    );
    if !failed_list.is_empty() && !opts.raw.exists() {
        Ok(1)
    } else {
        Ok(0)
    }
}
