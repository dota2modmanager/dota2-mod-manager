//! Tests for `mm-ci edge-refresh`: copying and validating all six lists, refusing error bodies
//! or empty lists while keeping good ones, failing when all fail, and twice-daily / `--check`
//! freshness and worker health checks.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};

use super::{run_with, COPIES};
use crate::dota_watch::http::{Http, Response};
use crate::js::parse_http_date_ms;
use crate::r2::client::R2Client;

// 2026-12-26T05:00:00Z (hour 5: outside the 06:00 / 18:00 check hours)
const HOUR_5_MS: i64 = 1_798_261_200_000;
// 2026-12-26T06:00:00Z (hour 6: triggers health check automatically)
const HOUR_6_MS: i64 = 1_798_264_800_000;

fn good_map() -> HashMap<&'static str, Value> {
    HashMap::from([
        (
            "counts",
            json!({ "likes": { "heroes/A": 2 }, "followers": {} }),
        ),
        ("presets", json!({ "presets": [{ "id": "a" }] })),
        ("authors", json!({ "authors": ["A"] })),
        ("badge-events", json!({ "events": [] })),
        ("downloads", json!({ "heroes/A": 5 })),
        ("road", json!({ "downloads": 7, "feed": [] })),
    ])
}

fn r2() -> R2Client {
    R2Client::new(
        "acct".into(),
        "key".into(),
        "sec".into(),
        "d2mm-mods".into(),
    )
}

type ReqFn =
    Box<dyn Fn(&str, &str, &[(&str, &str)], Option<&[u8]>) -> Result<Response, String> + Sync>;
type HeadFn = Box<dyn Fn(&str, &str) -> Result<(u16, Option<String>), String> + Sync>;

struct MockHttp {
    on_req: ReqFn,
    on_head: HeadFn,
}

impl MockHttp {
    fn new(
        on_req: impl Fn(&str, &str, &[(&str, &str)], Option<&[u8]>) -> Result<Response, String>
            + Sync
            + 'static,
        on_head: impl Fn(&str, &str) -> Result<(u16, Option<String>), String> + Sync + 'static,
    ) -> Self {
        Self {
            on_req: Box::new(on_req),
            on_head: Box::new(on_head),
        }
    }
}

impl Http for MockHttp {
    fn request(
        &self,
        _what: &str,
        method: &str,
        url: &str,
        headers: &[(&str, &str)],
        body: Option<&[u8]>,
    ) -> Result<Response, String> {
        (self.on_req)(method, url, headers, body)
    }

    fn head_header(
        &self,
        _what: &str,
        url: &str,
        header: &str,
    ) -> Result<(u16, Option<String>), String> {
        (self.on_head)(url, header)
    }
}

#[test]
fn copies_all_six_and_writes_plain_aliases_for_counts_and_authors() {
    let good = good_map();
    type StoredMap = HashMap<String, (Vec<u8>, String)>;
    let stored: Arc<Mutex<StoredMap>> = Arc::new(Mutex::new(HashMap::new()));
    let stored_w = stored.clone();

    let http = MockHttp::new(
        move |method, url, headers, body| {
            if method == "GET" {
                let spec = COPIES.iter().find(|c| c.url == url).unwrap();
                return Ok(Response {
                    status: 200,
                    body: serde_json::to_vec(&good[spec.name]).unwrap(),
                });
            }
            if method == "PUT" {
                let key = url.split("/d2mm-mods/").nth(1).unwrap().to_string();
                let cc = headers
                    .iter()
                    .find(|(k, _)| k.eq_ignore_ascii_case("cache-control"))
                    .map(|(_, v)| (*v).to_string())
                    .unwrap_or_default();
                stored_w
                    .lock()
                    .unwrap()
                    .insert(key, (body.unwrap_or_default().to_vec(), cc));
                return Ok(Response {
                    status: 200,
                    body: Vec::new(),
                });
            }
            Ok(Response {
                status: 404,
                body: Vec::new(),
            })
        },
        |_, _| panic!("HEAD should not run at hour 5 without --check"),
    );

    let now = || HOUR_5_MS;
    let mut out = Vec::new();
    let mut err = Vec::new();
    assert_eq!(
        run_with(&http, &http, &r2(), &now, &[], &mut out, &mut err).unwrap(),
        0
    );
    assert_eq!(
        String::from_utf8(out).unwrap(),
        "copied: counts, presets, authors, badge-events, downloads, road\n"
    );
    assert!(err.is_empty());

    let files = stored.lock().unwrap();
    assert_eq!(files.len(), 8);
    assert_eq!(files["live/counts.bin"].1, "public, max-age=300");
    assert_eq!(files["api/counts"].1, "public, max-age=300");
    assert_eq!(files["api/authors"].1, "public, max-age=300");
    assert_eq!(files["live/road.bin"].1, "public, max-age=60");
}

#[test]
fn bad_answers_leave_other_copies_alone_and_total_failure_exits_1() {
    // One service up (road), others return bad shapes/statuses -> exits 0 and prints errors.
    let bad_cases: Vec<Response> = vec![
        Response {
            status: 500,
            body: br#"{"error":"internal_error"}"#.to_vec(),
        },
        Response {
            status: 429,
            body: b"error code: 1027".to_vec(),
        },
        Response {
            status: 200,
            body: br#"{"error":"internal_error"}"#.to_vec(),
        },
        Response {
            status: 200,
            body: br#"{"likes":{},"followers":{},"presets":[]}"#.to_vec(),
        },
        Response {
            status: 200,
            body: b"<html>".to_vec(),
        },
    ];
    let now = || HOUR_5_MS;
    for bad in bad_cases {
        let http = MockHttp::new(
            move |method, url, _, _| {
                if method == "PUT" {
                    return Ok(Response {
                        status: 200,
                        body: Vec::new(),
                    });
                }
                if url.ends_with("/event/downloads") {
                    return Ok(Response {
                        status: 200,
                        body: br#"{"downloads":7}"#.to_vec(),
                    });
                }
                Ok(bad.clone())
            },
            |_, _| Ok((200, None)),
        );
        let mut out = Vec::new();
        let mut err = Vec::new();
        assert_eq!(
            run_with(&http, &http, &r2(), &now, &[], &mut out, &mut err).unwrap(),
            0
        );
        let text = String::from_utf8(out).unwrap();
        assert!(
            !text.contains("counts") && !text.contains("presets") && text.contains("road"),
            "{text}"
        );
        assert!(String::from_utf8(err).unwrap().contains("copy counts:"));
    }

    // All six failing -> "copied: nothing" and exit 1.
    let all_bad = MockHttp::new(
        |_, _, _, _| {
            Ok(Response {
                status: 503,
                body: b"down".to_vec(),
            })
        },
        |_, _| Ok((200, None)),
    );
    let mut out = Vec::new();
    assert_eq!(
        run_with(
            &all_bad,
            &all_bad,
            &r2(),
            &now,
            &[],
            &mut out,
            &mut Vec::new()
        )
        .unwrap(),
        1
    );
    assert_eq!(String::from_utf8(out).unwrap(), "copied: nothing\n");
}

#[test]
fn missing_r2_credentials_prints_message_and_exits_1() {
    let empty = R2Client::new("".into(), "".into(), "".into(), "d2mm-mods".into());
    let http = MockHttp::new(
        |_, _, _, _| panic!("should not call network"),
        |_, _| panic!(),
    );
    let now = || HOUR_5_MS;
    let mut err = Vec::new();
    assert_eq!(
        run_with(&http, &http, &empty, &now, &[], &mut Vec::new(), &mut err).unwrap(),
        1
    );
    assert_eq!(String::from_utf8(err).unwrap(), "no R2 credentials\n");
}

#[test]
fn check_runs_at_hour_6_or_with_flag_and_reports_stale_copies_and_5xx_workers() {
    let good = good_map();
    let http = MockHttp::new(
        move |method, url, _, _| {
            if method == "PUT" {
                return Ok(Response {
                    status: 200,
                    body: Vec::new(),
                });
            }
            if url == "https://report.dota2modmanager.com/" {
                return Ok(Response {
                    status: 429,
                    body: b"error code: 1027".to_vec(),
                });
            }
            if url == "https://edge.dota2modmanager.com/" {
                return Ok(Response {
                    status: 404,
                    body: b"nothing_here".to_vec(),
                });
            }
            let spec = COPIES.iter().find(|c| c.url == url).unwrap();
            Ok(Response {
                status: 200,
                body: serde_json::to_vec(&good[spec.name]).unwrap(),
            })
        },
        |url, _header| {
            if url.ends_with("/counts.bin") {
                // 30 hours before 2026-12-26T06:00:00Z -> 2026-12-25T00:00:00Z
                return Ok((200, Some("Fri, 25 Dec 2026 00:00:00 GMT".into())));
            }
            if url.ends_with("/road.bin") {
                return Ok((502, None));
            }
            // Fresh: 1 hour before 2026-12-26T06:00:00Z
            Ok((200, Some("Sat, 26 Dec 2026 05:00:00 GMT".into())))
        },
    );

    let now = || HOUR_6_MS;
    let mut out = Vec::new();
    assert_eq!(
        run_with(&http, &http, &r2(), &now, &[], &mut out, &mut Vec::new()).unwrap(),
        1
    );
    let text = String::from_utf8(out).unwrap();
    assert!(text.contains("::error::counts: 30 hours old\n"), "{text}");
    assert!(text.contains("::error::road: HTTP 502\n"), "{text}");
    assert!(
        text.contains("::error::report.dota2modmanager.com: HTTP 429 error code: 1027\n"),
        "{text}"
    );
    assert!(!text.contains("edge.dota2modmanager.com"), "{text}");

    // HTTP-date parser sanity checks.
    assert_eq!(
        parse_http_date_ms("Sat, 26 Dec 2026 05:00:00 GMT"),
        Some(HOUR_5_MS)
    );
    assert_eq!(
        parse_http_date_ms("Sat Dec 26 05:00:00 2026"),
        Some(HOUR_5_MS)
    );
    assert_eq!(parse_http_date_ms("2026-12-26T05:00:00Z"), Some(HOUR_5_MS));
    assert_eq!(parse_http_date_ms(""), None);
}

/// The Worker makes the same copies on its own schedule and serves them, so the two lists are one.
#[test]
fn the_worker_and_this_command_copy_the_same_lists() {
    let root = crate::repo::repo_root().unwrap();
    let source = std::fs::read_to_string(root.join("tools/edge-worker/worker.mjs")).unwrap();
    let list = source.split_once("export const COPIES = [").unwrap().1.split_once("];").unwrap().0;
    let theirs: Vec<&str> = list.lines().filter(|l| l.contains("name:")).collect();
    assert_eq!(theirs.len(), COPIES.len());
    let plain = source.lines().find(|l| l.starts_with("const PLAIN = ")).unwrap();
    for (line, ours) in theirs.iter().zip(COPIES) {
        let path = ours.url.split_once(".workers.dev").unwrap().1;
        assert!(line.contains(&format!("name: '{}'", ours.name)), "{line}");
        assert!(line.contains(&format!("{path}`, every: {},", ours.every)), "{line}");
        let there = plain.contains(&format!("{}: '", ours.name));
        assert_eq!(there, ours.plain.is_some(), "{plain}");
        assert!(ours.plain.is_none_or(|p| plain.contains(&format!("{}: '{p}'", ours.name))), "{plain}");
    }
}
