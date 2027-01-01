//! Usage stats dashboard pipeline (`mm-ci ops-stats [--offline] [--force] [--only=<part>]`).
//!
//! Pulls fresh raw dumps into
//! `out/stats/raw/` unless `--offline` is passed, then builds `out/stats/mod-manager-stats.html`.

pub mod aggregate;
pub mod fetch;
pub mod prep;
#[cfg(test)]
mod tests;

use crate::dota_watch::http::UreqHttp;
use crate::js::now_utc_ms;
use crate::repo::repo_root;
use crate::Out;

pub fn run(args: &[String], out: Out) -> Result<u8, String> {
    let root = repo_root()?;
    let raw = root.join("out").join("stats").join("raw");
    let tpl = root.join("tools").join("ops").join("stats").join("tpl.html");
    let html = root.join("out").join("stats").join("mod-manager-stats.html");

    let offline = args.iter().any(|a| a == "--offline");
    let force = args.iter().any(|a| a == "--force");
    let only = args.iter().find_map(|a| a.strip_prefix("--only=")).map(str::to_string);

    if !offline {
        let http = UreqHttp::new();
        let runner = fetch::RealCmdRunner;
        let opts = fetch::FetchOpts {
            root: root.clone(),
            raw: raw.clone(),
            only,
            force,
            now_ms: now_utc_ms(),
            sleep_enabled: true,
        };
        let code = fetch::run_fetch(&opts, &http, &runner, out)?;
        if code != 0 {
            return Ok(code);
        }
    }

    let paths = prep::Paths {
        raw,
        tpl,
        worker: root.join("tools").join("ops").join("report-worker").join("worker.mjs"),
        findings: root.join("out").join("stats").join("findings.json"),
        html: html.clone(),
    };
    prep::run_prep(&paths, out)?;
    tell!(out, "{}", html.display());
    Ok(0)
}
