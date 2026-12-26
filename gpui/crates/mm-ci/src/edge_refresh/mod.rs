//! `mm-ci edge-refresh [--check]`: copies the six public lists of the catalog's services into
//! the R2 bucket behind `cdn.dota2modmanager.com/live/` (and the legacy `api/counts` and
//! `api/authors` paths for `api.dota2modmanager.com`), and twice a day (06:00 and 18:00 UTC, or
//! when `--check` is passed) verifies that every copy is fresh and both Workers answer cleanly.

#[cfg(test)]
mod tests;

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::Value;

use crate::dota_watch::http::{Http, UreqHttp};
use crate::js::{js_round, parse_http_date_ms, slice_utf16, utc_hour, utf16_len};
use crate::r2::client::R2Client;
use crate::Out;

pub const CDN_LIVE: &str = "https://cdn.dota2modmanager.com/live";
const COPY_TIMEOUT: Duration = Duration::from_secs(15);
const MAX_COPY: usize = 8 * 1024 * 1024;

pub struct CopySpec {
    pub name: &'static str,
    pub url: &'static str,
    pub every: u64,
    pub plain: Option<&'static str>,
    pub ok: fn(&Value) -> bool,
}

fn is_obj(v: &Value) -> bool {
    v.is_object()
}

fn is_non_empty_obj(v: &Value) -> bool {
    v.as_object().is_some_and(|m| !m.is_empty())
}

fn ok_counts(v: &Value) -> bool {
    v.get("likes").is_some_and(is_non_empty_obj) && v.get("followers").is_some_and(is_obj)
}

fn ok_presets(v: &Value) -> bool {
    v.get("presets")
        .and_then(Value::as_array)
        .is_some_and(|a| !a.is_empty())
}

fn ok_road(v: &Value) -> bool {
    v.get("downloads").is_some_and(Value::is_number)
}

pub const COPIES: &[CopySpec] = &[
    CopySpec {
        name: "counts",
        url: "https://d2pfx-api.hrdq.workers.dev/api/counts",
        every: 10,
        plain: Some("api/counts"),
        ok: ok_counts,
    },
    CopySpec {
        name: "presets",
        url: "https://d2pfx-api.hrdq.workers.dev/api/presets",
        every: 10,
        plain: None,
        ok: ok_presets,
    },
    CopySpec {
        name: "authors",
        url: "https://d2pfx-api.hrdq.workers.dev/api/authors",
        every: 10,
        plain: Some("api/authors"),
        ok: is_non_empty_obj,
    },
    CopySpec {
        name: "badge-events",
        url: "https://d2pfx-api.hrdq.workers.dev/api/badges/events",
        every: 10,
        plain: None,
        ok: is_non_empty_obj,
    },
    CopySpec {
        name: "downloads",
        url: "https://d2pfx-counter.hrdqfck.workers.dev/downloads.json",
        every: 10,
        plain: None,
        ok: is_non_empty_obj,
    },
    CopySpec {
        name: "road",
        url: "https://d2pfx-event.u2777052587.workers.dev/event/downloads",
        every: 2,
        plain: None,
        ok: ok_road,
    },
];

fn copy_one(
    fetch_http: &dyn Http,
    r2_http: &dyn Http,
    r2: &R2Client,
    spec: &CopySpec,
    now_ms: i64,
) -> Result<(), String> {
    let res = fetch_http.request(
        spec.name,
        "GET",
        spec.url,
        &[("User-Agent", "d2mm-edge")],
        None,
    )?;
    if !res.ok() {
        return Err(format!("HTTP {}", res.status));
    }
    let text = String::from_utf8_lossy(&res.body);
    if utf16_len(&text) > MAX_COPY {
        return Err("too big".into());
    }
    let val: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let has_error = val.as_object().is_some_and(|m| m.contains_key("error"));
    if !is_obj(&val) || has_error || !(spec.ok)(&val) {
        return Err("not the list it should be".into());
    }
    let content_type = "application/json; charset=utf-8";
    let cache_control = format!("public, max-age={}", spec.every * 30);
    r2.put(
        r2_http,
        &format!("live/{}.bin", spec.name),
        text.as_bytes(),
        content_type,
        Some(&cache_control),
        now_ms,
    )?;
    if let Some(plain) = spec.plain {
        r2.put(
            r2_http,
            plain,
            text.as_bytes(),
            content_type,
            Some(&cache_control),
            now_ms,
        )?;
    }
    Ok(())
}

pub fn run_with(
    fetch_http: &(dyn Http + Sync),
    r2_http: &(dyn Http + Sync),
    r2: &R2Client,
    now_ms: &(dyn Fn() -> i64 + Sync),
    args: &[String],
    out: Out,
    err: Out,
) -> Result<u8, String> {
    if !r2.configured() {
        let _ = writeln!(err, "no R2 credentials");
        return Ok(1);
    }

    let results: Vec<Result<(), String>> = std::thread::scope(|s| {
        let handles: Vec<_> = COPIES
            .iter()
            .map(|spec| s.spawn(move || copy_one(fetch_http, r2_http, r2, spec, now_ms())))
            .collect();
        handles
            .into_iter()
            .map(|h| {
                h.join()
                    .unwrap_or_else(|_| Err("copy worker panicked".into()))
            })
            .collect()
    });

    let mut done: Vec<&str> = Vec::new();
    for (spec, outcome) in COPIES.iter().zip(results) {
        match outcome {
            Ok(()) => done.push(spec.name),
            Err(e) => {
                let _ = writeln!(err, "copy {}: {e}", spec.name);
            }
        }
    }

    let summary = if done.is_empty() {
        "nothing".to_string()
    } else {
        done.join(", ")
    };
    tell!(out, "copied: {summary}");

    // One service being down is its own trouble and leaves the last copy; none at all is ours.
    let mut exit_code: u8 = if done.is_empty() { 1 } else { 0 };

    let check_now = now_ms();
    let hour = utc_hour(check_now);
    if hour == 6 || hour == 18 || args.iter().any(|a| a == "--check") {
        let mut wrong: Vec<String> = Vec::new();
        for c in COPIES {
            let url = format!("{CDN_LIVE}/{}.bin", c.name);
            let (status, last_modified) = r2_http.head_header(&url, &url, "last-modified")?;
            let ok = (200..300).contains(&status);
            let age = last_modified
                .as_deref()
                .and_then(parse_http_date_ms)
                .map(|lm| (now_ms() - lm) as f64 / 3_600_000.0);
            if !ok || !age.is_some_and(|a| a < 24.0) {
                let detail = if ok {
                    match age {
                        Some(a) => format!("{} hours old", js_round(a)),
                        None => "NaN hours old".into(),
                    }
                } else {
                    format!("HTTP {status}")
                };
                wrong.push(format!("{}: {detail}", c.name));
            }
        }
        for host in ["report", "edge"] {
            let url = format!("https://{host}.dota2modmanager.com/");
            let res = r2_http.request(&url, "GET", &url, &[], None)?;
            if res.status == 429 || res.status >= 500 {
                let text = String::from_utf8_lossy(&res.body);
                wrong.push(format!(
                    "{host}.dota2modmanager.com: HTTP {} {}",
                    res.status,
                    slice_utf16(&text, 60)
                ));
            }
        }
        for w in &wrong {
            tell!(out, "::error::{w}");
        }
        if !wrong.is_empty() {
            exit_code = 1;
        }
    }

    Ok(exit_code)
}

pub fn run(args: &[String], out: Out) -> Result<u8, String> {
    let fetch_http = UreqHttp::with_timeout(COPY_TIMEOUT);
    let r2_http = UreqHttp::new();
    let r2 = R2Client::from_env();
    let now = || {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as i64)
    };
    run_with(
        &fetch_http,
        &r2_http,
        &r2,
        &now,
        args,
        out,
        &mut std::io::stderr(),
    )
}
