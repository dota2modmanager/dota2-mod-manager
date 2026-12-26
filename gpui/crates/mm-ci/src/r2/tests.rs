//! Tests for `r2`: SigV4 golden vectors, wire-header verification against a local TCP socket,
//! purge batches, catalog walk, mirror-plan decisions, `r2-sync` and `r2-toolchain`.

use std::collections::{HashMap, VecDeque};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::Mutex;

use indexmap::IndexMap;
use mm_core::toolchain::{self, Pin};
use serde_json::{json, Value};

use super::catalog::{iter_mods, mods_under};
use super::client::{encode_path, rfc3986, sha256_hex, R2Client};
use super::plan::{
    budget_note, check_body, fits, preview_paths, published_hash, shape_of, stale_copies,
    validate_sync_credentials,
};
use super::purge::{purge_cache, PurgeEnv, PurgeResult};
use super::sync::{run_with as run_sync_with, SyncEnv, PUBLIC_BASE, RAW};
use super::toolchain::{run_with as run_toolchain_with, ToolPinEntry};
use crate::dota_watch::http::{Http, HttpError, Response, UreqHttp};

// 2026-09-10T12:34:56.789Z in UTC epoch milliseconds.
const FIXED_NOW_MS: i64 = 1_789_043_696_789;

fn golden_r2() -> R2Client {
    R2Client::new(
        "0123456789abcdef0123456789abcdef".into(),
        "abcdef0123456789abcdef0123456789".into(),
        "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef".into(),
        "d2mm-mods".into(),
    )
}

fn short_r2() -> R2Client {
    R2Client::new(
        "account".into(),
        "key".into(),
        "secret".into(),
        "bucket".into(),
    )
}

// ---------- SigV4 & r2-client (ported from test/r2-client.test.js + golden JS vectors) ----------

#[test]
fn the_characters_s3_encodes_and_encode_uri_component_does_not() {
    assert_eq!(rfc3986("Blast Off!.zip"), "Blast%20Off%21.zip");
    assert_eq!(rfc3986("a'b(c)d*e"), "a%27b%28c%29d%2Ae");
}

#[test]
fn unreserved_characters_are_left_alone() {
    assert_eq!(rfc3986("Abc-123_x.y~z"), "Abc-123_x.y~z");
}

#[test]
fn separators_stay_separators() {
    assert_eq!(
        encode_path("assets/files/heroes/Bare Brewmaster.zip"),
        "/assets/files/heroes/Bare%20Brewmaster.zip"
    );
}

#[test]
fn signed_request_carries_the_four_things_s3_checks() {
    let r2 = short_r2();
    let headers = r2.sign("GET", "bucket", "e3b0c442", &[], "", FIXED_NOW_MS);
    let auth = headers.get("Authorization").unwrap();
    assert!(auth.starts_with(
        "AWS4-HMAC-SHA256 Credential=key/20260910/auto/s3/aws4_request, SignedHeaders="
    ));
    let sig = auth.split("Signature=").nth(1).unwrap();
    assert_eq!(sig.len(), 64);
    assert!(sig.bytes().all(|b| b.is_ascii_hexdigit()));
    assert_eq!(
        headers.get("x-amz-date").map(String::as_str),
        Some("20260910T123456Z")
    );
    assert_eq!(
        headers.get("host").map(String::as_str),
        Some("account.r2.cloudflarestorage.com")
    );
    assert_eq!(
        headers.get("x-amz-content-sha256").map(String::as_str),
        Some("e3b0c442")
    );
}

#[test]
fn path_and_secret_are_part_of_what_is_signed() {
    let r2 = short_r2();
    let a = r2.sign("GET", "bucket/one.zip", "x", &[], "", FIXED_NOW_MS);
    let b = r2.sign("GET", "bucket/two.zip", "x", &[], "", FIXED_NOW_MS);
    assert_ne!(a["Authorization"], b["Authorization"]);

    let other = R2Client::new(
        "account".into(),
        "key".into(),
        "other".into(),
        "bucket".into(),
    );
    let s1 = r2.sign("GET", "bucket", "x", &[], "", FIXED_NOW_MS);
    let s2 = other.sign("GET", "bucket", "x", &[], "", FIXED_NOW_MS);
    assert_ne!(s1["Authorization"], s2["Authorization"]);
}

#[test]
fn client_with_no_credentials_says_so() {
    assert!(!R2Client::new("".into(), "".into(), "".into(), "bucket".into()).configured());
    assert!(short_r2().configured());
}

#[test]
fn public_url_is_the_signed_path() {
    let r2 = short_r2();
    assert_eq!(
        r2.url("bucket/x!y.zip", ""),
        "https://account.r2.cloudflarestorage.com/bucket/x%21y.zip"
    );
}

#[test]
fn sigv4_matches_js_golden_answers_including_techies_bang() {
    let r2 = golden_r2();

    // Known answers computed with Node 24 tools/r2-client.js at 2026-09-10T12:34:56.789Z.
    let get_list = r2.sign(
        "GET",
        "d2mm-mods",
        &sha256_hex(b""),
        &[],
        "list-type=2&max-keys=1000&prefix=tools%2F",
        FIXED_NOW_MS,
    );
    assert_eq!(
        get_list["Authorization"],
        "AWS4-HMAC-SHA256 Credential=abcdef0123456789abcdef0123456789/20260910/auto/s3/aws4_request, SignedHeaders=host;x-amz-content-sha256;x-amz-date, Signature=d89b21591cd099f8b2bb4912784e279cc9dd8360623140421d714fb6e4bc270c"
    );

    let put_techies = r2.sign(
        "PUT",
        "d2mm-mods/assets/files/heroes/Techies Bismillah Blast Off!.zip",
        &sha256_hex(b"hello world"),
        &[
            ("content-length", "11"),
            ("content-type", "application/octet-stream"),
        ],
        "",
        FIXED_NOW_MS,
    );
    assert_eq!(
        put_techies["Authorization"],
        "AWS4-HMAC-SHA256 Credential=abcdef0123456789abcdef0123456789/20260910/auto/s3/aws4_request, SignedHeaders=content-length;content-type;host;x-amz-content-sha256;x-amz-date, Signature=72133f5cbcf3821d1816567a3c7b6445a334f5197bae43ae553fcf0c90299c04"
    );

    let put_cached = r2.sign(
        "PUT",
        "d2mm-mods/updates/latest.yml",
        &sha256_hex(b"v: 1"),
        &[
            ("content-length", "4"),
            ("content-type", "text/yaml"),
            ("cache-control", "public, max-age=60"),
        ],
        "",
        FIXED_NOW_MS,
    );
    assert_eq!(
        put_cached["Authorization"],
        "AWS4-HMAC-SHA256 Credential=abcdef0123456789abcdef0123456789/20260910/auto/s3/aws4_request, SignedHeaders=cache-control;content-length;content-type;host;x-amz-content-sha256;x-amz-date, Signature=d926ae636c3fe265f7b17677bb3d10ee5250b6384a67d656f339c6731ced1c69"
    );

    let del_techies = r2.sign(
        "DELETE",
        "d2mm-mods/assets/files/heroes/Techies Bismillah Blast Off!.zip",
        &sha256_hex(b""),
        &[],
        "",
        FIXED_NOW_MS,
    );
    assert_eq!(
        del_techies["Authorization"],
        "AWS4-HMAC-SHA256 Credential=abcdef0123456789abcdef0123456789/20260910/auto/s3/aws4_request, SignedHeaders=host;x-amz-content-sha256;x-amz-date, Signature=6e091e7fd15d0fb29f420dd465d13a46c287aa66869db532ac328d664908a365"
    );
}

#[test]
fn ureq_wire_headers_match_signed_headers_once_each() {
    // Spin up a local TCP listener to inspect the exact HTTP/1.1 headers ureq sends over the wire
    // for GET (list), PUT (with body and cache-control), PUT (empty body) and DELETE.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let host = format!("127.0.0.1:{}", addr.port());

    let captured = std::thread::spawn(move || {
        let mut requests = Vec::new();
        for _ in 0..4 {
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut request_line = String::new();
            reader.read_line(&mut request_line).unwrap();

            let mut headers: Vec<(String, String)> = Vec::new();
            let mut content_len: usize = 0;
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                let trimmed = line.trim_end_matches(['\r', '\n']);
                if trimmed.is_empty() {
                    break;
                }
                if let Some((k, v)) = trimmed.split_once(':') {
                    let kl = k.to_ascii_lowercase();
                    let vt = v.trim().to_string();
                    if kl == "content-length" {
                        content_len = vt.parse().unwrap_or(0);
                    }
                    headers.push((kl, vt));
                }
            }
            let mut body = vec![0u8; content_len];
            if content_len > 0 {
                reader.read_exact(&mut body).unwrap();
            }
            let reply = if request_line.starts_with("GET ") {
                "HTTP/1.1 200 OK\r\nContent-Length: 43\r\nConnection: close\r\n\r\n<ListBucketResult></ListBucketResult>      "
            } else {
                "HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            };
            stream.write_all(reply.as_bytes()).unwrap();
            requests.push((request_line, headers, body));
        }
        requests
    });

    let mut r2 = golden_r2();
    r2.endpoint_override = Some(("http".into(), host.clone()));
    let http = UreqHttp::new();
    let clock = || FIXED_NOW_MS;

    r2.list(&http, "tools/", &clock).unwrap();
    r2.put(
        &http,
        "assets/files/heroes/Techies Bismillah Blast Off!.zip",
        b"hello world",
        "application/octet-stream",
        Some("public, max-age=60"),
        FIXED_NOW_MS,
    )
    .unwrap();
    r2.put(
        &http,
        "empty.bin",
        b"",
        "application/octet-stream",
        None,
        FIXED_NOW_MS,
    )
    .unwrap();
    r2.remove(
        &http,
        "assets/files/heroes/Techies Bismillah Blast Off!.zip",
        FIXED_NOW_MS,
    )
    .unwrap();

    let requests = captured.join().unwrap();
    assert_eq!(requests.len(), 4);

    for (req_line, wire_headers, body) in &requests {
        let auth = wire_headers
            .iter()
            .find(|(k, _)| k == "authorization")
            .map(|(_, v)| v.as_str())
            .expect("Authorization header missing");
        let signed_part = auth
            .split("SignedHeaders=")
            .nth(1)
            .unwrap()
            .split(',')
            .next()
            .unwrap();
        let signed_names: Vec<&str> = signed_part.split(';').collect();

        // Every header in SignedHeaders must appear in the wire request EXACTLY ONCE.
        for name in &signed_names {
            let matches: Vec<&str> = wire_headers
                .iter()
                .filter(|(k, _)| k == name)
                .map(|(_, v)| v.as_str())
                .collect();
            assert_eq!(
                matches.len(),
                1,
                "signed header `{name}` appeared {} times on wire for `{req_line}`: {wire_headers:?}",
                matches.len()
            );
            if *name == "host" {
                assert_eq!(matches[0], host);
            }
            if *name == "content-length" {
                assert_eq!(matches[0], body.len().to_string());
            }
        }
        // Host must never be duplicated even if not checked above.
        assert_eq!(wire_headers.iter().filter(|(k, _)| k == "host").count(), 1);
        assert!(
            wire_headers
                .iter()
                .filter(|(k, _)| k == "content-length")
                .count()
                <= 1
        );
    }
    assert!(requests[1].0.starts_with(
        "PUT /d2mm-mods/assets/files/heroes/Techies%20Bismillah%20Blast%20Off%21.zip "
    ));
}

// ---------- purgeCache (ported from test/r2-purge.test.js) ----------

struct RecordedCall {
    url: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

struct ScriptedHttp {
    calls: Mutex<Vec<RecordedCall>>,
    replies: Mutex<VecDeque<Result<Response, HttpError>>>,
}

impl ScriptedHttp {
    fn new(replies: Vec<Result<Response, HttpError>>) -> Self {
        Self {
            calls: Mutex::new(Vec::new()),
            replies: Mutex::new(replies.into()),
        }
    }

    fn ok_json(val: Value) -> Result<Response, HttpError> {
        Ok(Response {
            status: 200,
            body: serde_json::to_vec(&val).unwrap(),
        })
    }
}

impl Http for ScriptedHttp {
    fn request(
        &self,
        what: &str,
        method: &str,
        url: &str,
        headers: &[(&str, &str)],
        body: Option<&[u8]>,
    ) -> Result<Response, String> {
        self.request_classified(what, method, url, headers, body)
            .map_err(HttpError::into_message)
    }

    fn request_classified(
        &self,
        _what: &str,
        _method: &str,
        url: &str,
        headers: &[(&str, &str)],
        body: Option<&[u8]>,
    ) -> Result<Response, HttpError> {
        self.calls.lock().unwrap().push(RecordedCall {
            url: url.into(),
            headers: headers
                .iter()
                .map(|(k, v)| ((*k).into(), (*v).into()))
                .collect(),
            body: body.unwrap_or_default().to_vec(),
        });
        self.replies.lock().unwrap().pop_front().unwrap_or_else(|| {
            Ok(Response {
                status: 404,
                body: Vec::new(),
            })
        })
    }
}

fn purge_env() -> PurgeEnv {
    PurgeEnv {
        zone_id: "zone123".into(),
        purge_token: "tok".into(),
    }
}

#[test]
fn purge_nothing_asks_nobody_anything() {
    let http = ScriptedHttp::new(vec![]);
    let out = purge_cache(&http, &[], &purge_env(), &mut |_| {});
    assert_eq!(
        out,
        PurgeResult {
            purged: 0,
            failed: 0,
            skipped: None
        }
    );
    assert!(http.calls.lock().unwrap().is_empty());
}

#[test]
fn purge_sends_unique_urls_to_the_zone_once_each() {
    let http = ScriptedHttp::new(vec![ScriptedHttp::ok_json(
        json!({ "success": true, "errors": [] }),
    )]);
    let urls = vec![
        "https://cdn.example/a.zip".into(),
        "https://cdn.example/b.vpk".into(),
        "https://cdn.example/a.zip".into(),
    ];
    let out = purge_cache(&http, &urls, &purge_env(), &mut |_| {});
    assert_eq!(
        out,
        PurgeResult {
            purged: 2,
            failed: 0,
            skipped: None
        }
    );
    let calls = http.calls.lock().unwrap();
    assert_eq!(calls.len(), 1);
    assert!(calls[0].url.ends_with("zones/zone123/purge_cache"));
    assert!(calls[0]
        .headers
        .iter()
        .any(|(k, v)| k == "authorization" && v == "Bearer tok"));
    let body: Value = serde_json::from_slice(&calls[0].body).unwrap();
    assert_eq!(
        body["files"],
        json!(["https://cdn.example/a.zip", "https://cdn.example/b.vpk"])
    );
}

#[test]
fn purge_batches_by_thirty() {
    let http = ScriptedHttp::new(vec![
        ScriptedHttp::ok_json(json!({ "success": true })),
        ScriptedHttp::ok_json(json!({ "success": true })),
        ScriptedHttp::ok_json(json!({ "success": true })),
    ]);
    let urls: Vec<String> = (0..71)
        .map(|i| format!("https://cdn.example/{i}.zip"))
        .collect();
    let out = purge_cache(&http, &urls, &purge_env(), &mut |_| {});
    assert_eq!(out.purged, 71);
    assert_eq!(out.failed, 0);
    let sizes: Vec<usize> = http
        .calls
        .lock()
        .unwrap()
        .iter()
        .map(|c| {
            serde_json::from_slice::<Value>(&c.body).unwrap()["files"]
                .as_array()
                .unwrap()
                .len()
        })
        .collect();
    assert_eq!(sizes, vec![30, 30, 11]);
}

#[test]
fn purge_no_credentials_skips_without_calling_api() {
    let http = ScriptedHttp::new(vec![]);
    let mut said = Vec::new();
    let out = purge_cache(
        &http,
        &["https://cdn.example/a.zip".into()],
        &PurgeEnv::default(),
        &mut |m| said.push(m.to_string()),
    );
    assert_eq!(
        out,
        PurgeResult {
            purged: 0,
            failed: 0,
            skipped: Some("no credentials".into())
        }
    );
    assert!(http.calls.lock().unwrap().is_empty());
    assert!(said.join(" ").contains("CLOUDFLARE_ZONE_ID"));
}

#[test]
fn purge_refused_and_network_error_are_counted_not_thrown() {
    let refused_http = ScriptedHttp::new(vec![Ok(Response {
        status: 403,
        body: serde_json::to_vec(&json!({
            "success": false,
            "errors": [{ "message": "Actor is not authorized" }]
        }))
        .unwrap(),
    })]);
    let mut said = Vec::new();
    let out = purge_cache(
        &refused_http,
        &["https://cdn.example/a.zip".into()],
        &purge_env(),
        &mut |m| said.push(m.to_string()),
    );
    assert_eq!(out.purged, 0);
    assert_eq!(out.failed, 1);
    assert!(said.join(" ").contains("Actor is not authorized"));

    let err_http = ScriptedHttp::new(vec![Err(HttpError::Unreachable(
        "getaddrinfo ENOTFOUND".into(),
    ))]);
    let mut err_said = Vec::new();
    let out2 = purge_cache(
        &err_http,
        &["https://cdn.example/a.zip".into()],
        &purge_env(),
        &mut |m| err_said.push(m.to_string()),
    );
    assert_eq!(out2.purged, 0);
    assert_eq!(out2.failed, 1);
    assert!(err_said.join(" ").contains("ENOTFOUND"));
}

#[test]
fn mirror_workflow_and_app_updater_agree_on_zone_token_and_public_base() {
    let root = crate::repo::repo_root().unwrap();
    let yml = std::fs::read_to_string(root.join(".github/workflows/r2.yml"))
        .unwrap()
        .replace("\r\n", "\n");
    let step = yml
        .split("- name: Copy what is missing\n")
        .nth(1)
        .expect("r2.yml has no Copy what is missing step")
        .split("\n        run:")
        .next()
        .unwrap();
    assert!(step.contains("CLOUDFLARE_ZONE_ID: "));
    assert!(step.contains("CLOUDFLARE_API_TOKEN: ${{ secrets.CLOUDFLARE_API_TOKEN }}"));

    let updater =
        std::fs::read_to_string(root.join("gpui/crates/mm-core/src/app/updater.rs")).unwrap();
    assert!(updater.contains(&format!("\"{PUBLIC_BASE}/updates/\"")));
}

// ---------- catalog walk (ported from test/catalog-mods.test.js) ----------

fn mod_val(file: &str) -> Value {
    let name = file.rsplit_once('.').map_or(file, |(n, _)| n);
    json!({ "name": name, "file": file })
}

fn walk_files(data: &Value, skip: &[&str]) -> Vec<String> {
    iter_mods(data, skip)
        .into_iter()
        .map(|(cat, m)| format!("{cat}/{}", m["file"].as_str().unwrap()))
        .collect()
}

#[test]
fn catalog_walk_handles_arrays_groups_nested_skip_and_rubbish() {
    assert_eq!(
        walk_files(
            &json!({ "heroes": [mod_val("A.zip"), mod_val("B.zip")] }),
            &[]
        ),
        vec!["heroes/A.zip", "heroes/B.zip"]
    );

    let grouped = json!({
        "hero-items": {
            "groups": [
                { "id": "abaddon", "name": "Abaddon", "mods": [] },
                { "id": "alchemist", "name": "Alchemist", "mods": [mod_val("Alchemist Radiance Blades.zip")] }
            ]
        }
    });
    assert_eq!(
        walk_files(&grouped, &[]),
        vec!["hero-items/Alchemist Radiance Blades.zip"]
    );

    let mixed = json!({
        "heroes": [mod_val("Hero.zip")],
        "item-effects": { "groups": [{ "id": "x", "mods": [mod_val("Effect.zip")] }] }
    });
    let mut got = walk_files(&mixed, &[]);
    got.sort();
    assert_eq!(got, vec!["heroes/Hero.zip", "item-effects/Effect.zip"]);

    let deep =
        json!({ "odd": { "by": { "hero": { "list": [{ "deeper": [mod_val("Buried.zip")] }] } } } });
    assert_eq!(walk_files(&deep, &[]), vec!["odd/Buried.zip"]);

    let skippable = json!({
        "heroes": [mod_val("A.zip")],
        "tools": [mod_val("vpkedit.zip")],
        "news": [mod_val("n.zip")]
    });
    assert_eq!(
        walk_files(&skippable, &["tools", "news"]),
        vec!["heroes/A.zip"]
    );

    let scaffold =
        json!({ "hero-items": { "groups": [{ "id": "abaddon", "name": "Abaddon", "mods": [] }] } });
    assert!(walk_files(&scaffold, &[]).is_empty());

    for bad in [Value::Null, json!("a string"), json!(42), json!([])] {
        assert!(iter_mods(&bad, &[]).is_empty());
    }
    let mut out = Vec::new();
    mods_under(&Value::Null, &mut out);
    assert!(out.is_empty());

    let rich =
        json!({ "name": "X", "file": "X.zip", "tags": { "effects": true }, "meta": { "date": 1 } });
    let mut found = Vec::new();
    let wrapped = json!({ "groups": [{ "mods": [rich.clone()] }] });
    mods_under(&wrapped, &mut found);
    assert_eq!(found.len(), 1);
    assert_eq!(Value::Object(found[0].clone()), rich);
}

// ---------- mirror-plan r2-sync rules (ported from the old mirror-plan tests) ----------

#[test]
fn preview_paths_filters_blobs_under_assets_previews() {
    let listing = json!({
        "tree": [
            { "path": "assets/previews/categories/shaders.webp", "type": "blob" },
            { "path": "assets/previews/heroes/clip.mp4", "type": "blob" },
            { "path": "assets/previews/heroes", "type": "tree" },
            { "path": "assets/files/heroes/mod.zip", "type": "blob" }
        ]
    });
    assert_eq!(
        preview_paths(&listing),
        vec![
            "assets/previews/categories/shaders.webp",
            "assets/previews/heroes/clip.mp4"
        ]
    );
    assert!(preview_paths(&Value::Null).is_empty());
}

#[test]
fn stale_copies_published_hash_check_body_budget_note_and_fits() {
    let kratos = "assets/files/heroes/Axe Kratos.zip";
    let preview = "assets/previews/heroes/axe.png";
    let present = [kratos, "assets/files/heroes/Same.zip", preview];
    let have = IndexMap::from([
        (kratos.to_string(), 28_000_000u64),
        ("assets/files/heroes/Same.zip".to_string(), 5_000),
        (preview.to_string(), 900),
    ]);
    let upstream = HashMap::from([
        (kratos.to_string(), 31_500_000u64),
        ("assets/files/heroes/Same.zip".to_string(), 5_000),
        (preview.to_string(), 900),
    ]);
    let stale: Vec<String> = stale_copies(&present, &upstream, &have)
        .into_iter()
        .collect();
    assert_eq!(stale, vec![kratos]);

    // Missing upstream HEAD must not mark an object stale.
    assert!(stale_copies(&[kratos], &HashMap::new(), &have).is_empty());

    let published = json!({
        "heroes/Axe Kratos.zip": sha256_hex(b"current").to_ascii_uppercase(),
        "heroes/Broken.zip": "not-a-hash",
        "terrains/Short.zip": "abc123"
    })
    .as_object()
    .unwrap()
    .clone();
    assert_eq!(
        published_hash(&published, kratos),
        Some(sha256_hex(b"current"))
    );
    assert_eq!(
        published_hash(&published, "assets/files/heroes/Broken.zip"),
        None
    );
    assert_eq!(
        published_hash(&published, "assets/files/terrains/Short.zip"),
        None
    );
    assert_eq!(
        published_hash(&published, "assets/files/heroes/Unlisted.zip"),
        None
    );
    assert_eq!(published_hash(&published, preview), None);

    let want = sha256_hex(b"the file the author published");
    let good = check_body(b"the file the author published", Some(&want));
    assert!(good.ok);
    assert_eq!(good.got.as_deref(), Some(want.as_str()));

    let bad = check_body(b"the file from August", Some(&want));
    assert!(!bad.ok);
    assert_eq!(bad.got, Some(sha256_hex(b"the file from August")));

    let unverified = check_body(b"anything", None);
    assert!(unverified.ok);
    assert_eq!(unverified.got, None);

    let gb = 1024u64.pow(3);
    let full = budget_note(9 * gb, 9 * gb, "budget");
    assert!(full.warn);
    assert!(full.text.contains("full at 9.00 GB of 9.00"));
    assert!(full.text.contains("--budget"));

    let nearly = budget_note((8.7 * gb as f64) as u64, 9 * gb, "");
    assert!(nearly.warn);
    assert!(nearly.text.contains("0.30 GB left"));

    let fine = budget_note(7 * gb, 9 * gb, "");
    assert!(!fine.warn);
    assert!(fine.text.contains("2.00 GB"));

    assert!(!budget_note(gb, 9 * gb, "limit").warn);

    assert!(fits(100, 90, 30, 20));
    assert!(!fits(100, 90, 0, 1));
    assert!(fits(80, 90, 10, 20));
    assert!(!fits(80, 90, 10, 21));
}

#[test]
fn credential_validation_prints_shapes_only_never_values() {
    assert_eq!(shape_of("09afgzAZ-_"), "00xxaaAA-_");
    let bad_secret = "SECRET_VALUE_MUST_NEVER_APPEAR_1234567890";
    let err = validate_sync_credentials("not-hex", "also-bad", bad_secret).unwrap_err();
    assert!(!err.contains("SECRET_VALUE"));
    assert!(err.contains("Shapes only, no values."));
}

// ---------- r2-sync and r2-toolchain end-to-end tests + deletion safety ----------

type RouteHandler = Box<dyn Fn(&str, &str, Option<&[u8]>) -> Result<Response, HttpError> + Sync>;

struct MockSyncHttp {
    handler: RouteHandler,
    heads: HashMap<String, (u16, Option<u64>)>,
    deleted: Mutex<Vec<String>>,
    uploaded: Mutex<Vec<String>>,
}

impl Http for MockSyncHttp {
    fn request(
        &self,
        what: &str,
        method: &str,
        url: &str,
        headers: &[(&str, &str)],
        body: Option<&[u8]>,
    ) -> Result<Response, String> {
        self.request_classified(what, method, url, headers, body)
            .map_err(HttpError::into_message)
    }

    fn request_classified(
        &self,
        _what: &str,
        method: &str,
        url: &str,
        _headers: &[(&str, &str)],
        body: Option<&[u8]>,
    ) -> Result<Response, HttpError> {
        if method == "DELETE" {
            self.deleted.lock().unwrap().push(url.to_string());
        } else if method == "PUT" {
            self.uploaded.lock().unwrap().push(url.to_string());
        }
        (self.handler)(method, url, body)
    }

    fn head_content_length(&self, _what: &str, url: &str) -> Result<(u16, Option<u64>), String> {
        Ok(self.heads.get(url).copied().unwrap_or((404, None)))
    }
}

#[test]
fn r2_sync_copies_refreshes_purges_and_only_deletes_archives_when_asked() {
    let catalog = json!({
        "modsData": {
            "heroes": [
                { "file": "A.zip", "preview": "a.png" },
                { "file": "B.zip", "preview": "b.png" }
            ],
            "tools": [{ "file": "t.zip", "preview": "skip.png" }]
        }
    });
    let list_xml = concat!(
        "<ListBucketResult>",
        "<Contents><Key>assets/previews/heroes/b.png</Key><Size>10</Size></Contents>",
        "<Contents><Key>assets/files/heroes/old.zip</Key><Size>500</Size></Contents>",
        "</ListBucketResult>"
    );
    let http = MockSyncHttp {
        handler: Box::new(move |method, url, _| {
            if url.ends_with("/assets/data/mods.json") {
                return Ok(Response {
                    status: 200,
                    body: serde_json::to_vec(&catalog).unwrap(),
                });
            }
            if url.contains("git/trees") {
                return Ok(Response {
                    status: 200,
                    body: br#"{"tree":[]}"#.to_vec(),
                });
            }
            if url.ends_with("/assets/data/mod-hashes.json") {
                return Ok(Response {
                    status: 200,
                    body: b"{}".to_vec(),
                });
            }
            if method == "GET" && url.contains("list-type=2") {
                return Ok(Response {
                    status: 200,
                    body: list_xml.as_bytes().to_vec(),
                });
            }
            if method == "GET" && url.ends_with("a.png") {
                return Ok(Response {
                    status: 200,
                    body: b"new-preview-a".to_vec(),
                });
            }
            if method == "GET" && url.ends_with("b.png") {
                return Ok(Response {
                    status: 200,
                    body: b"updated-preview-b-bytes".to_vec(),
                });
            }
            if method == "PUT" || method == "DELETE" {
                return Ok(Response {
                    status: 200,
                    body: Vec::new(),
                });
            }
            if url.contains("/purge_cache") {
                return Ok(Response {
                    status: 200,
                    body: br#"{"success":true}"#.to_vec(),
                });
            }
            Ok(Response {
                status: 404,
                body: Vec::new(),
            })
        }),
        heads: HashMap::from([(
            format!("{RAW}/assets/previews/heroes/b.png"),
            (200, Some(23)),
        )]),
        deleted: Mutex::new(Vec::new()),
        uploaded: Mutex::new(Vec::new()),
    };

    // Without --drop-archives, nothing is deleted even though an old archive sits in the bucket.
    let env = SyncEnv {
        r2: golden_r2(),
        github_token: String::new(),
        purge: purge_env(),
    };
    let mut out = Vec::new();
    let mut err = Vec::new();
    let code = run_sync_with(&[], &env, &http, &|| FIXED_NOW_MS, &mut out, &mut err).unwrap();
    assert_eq!(code, 0);
    assert!(http.deleted.lock().unwrap().is_empty());
    assert_eq!(http.uploaded.lock().unwrap().len(), 2);
    let stdout = String::from_utf8(out).unwrap();
    assert!(stdout.contains("copied assets/previews/heroes/a.png"));
    assert!(stdout.contains("refreshed assets/previews/heroes/b.png"));
    assert!(stdout.contains("cache: purged 1 of 1 replaced object(s)"));

    // With --drop-archives, ONLY assets/files/* is deleted (never previews).
    let mut out2 = Vec::new();
    let mut err2 = Vec::new();
    let code2 = run_sync_with(
        &["--drop-archives".into()],
        &env,
        &http,
        &|| FIXED_NOW_MS,
        &mut out2,
        &mut err2,
    )
    .unwrap();
    assert_eq!(code2, 0);
    let deleted = http.deleted.lock().unwrap();
    assert_eq!(deleted.len(), 1);
    assert!(deleted[0].ends_with("/d2mm-mods/assets/files/heroes/old.zip"));
}

#[test]
fn r2_sync_fails_job_when_replaced_files_cannot_be_purged() {
    let catalog = json!({ "modsData": { "heroes": [{ "file": "B.zip", "preview": "b.png" }] } });
    let list_xml = "<ListBucketResult><Contents><Key>assets/previews/heroes/b.png</Key><Size>10</Size></Contents></ListBucketResult>";
    let http = MockSyncHttp {
        handler: Box::new(move |method, url, _| {
            if url.ends_with("/assets/data/mods.json") {
                return Ok(Response {
                    status: 200,
                    body: serde_json::to_vec(&catalog).unwrap(),
                });
            }
            if url.contains("git/trees") {
                return Ok(Response {
                    status: 200,
                    body: br#"{"tree":[]}"#.to_vec(),
                });
            }
            if url.ends_with("/assets/data/mod-hashes.json") {
                return Ok(Response {
                    status: 200,
                    body: b"{}".to_vec(),
                });
            }
            if method == "GET" && url.contains("list-type=2") {
                return Ok(Response {
                    status: 200,
                    body: list_xml.as_bytes().to_vec(),
                });
            }
            if method == "GET" && url.ends_with("b.png") {
                return Ok(Response {
                    status: 200,
                    body: b"newer-bytes-12345".to_vec(),
                });
            }
            if method == "PUT" {
                return Ok(Response {
                    status: 200,
                    body: Vec::new(),
                });
            }
            Ok(Response {
                status: 404,
                body: Vec::new(),
            })
        }),
        heads: HashMap::from([(
            format!("{RAW}/assets/previews/heroes/b.png"),
            (200, Some(17)),
        )]),
        deleted: Mutex::new(Vec::new()),
        uploaded: Mutex::new(Vec::new()),
    };
    let env = SyncEnv {
        r2: golden_r2(),
        github_token: String::new(),
        purge: PurgeEnv::default(),
    };
    let mut out = Vec::new();
    let mut err = Vec::new();
    let code = run_sync_with(&[], &env, &http, &|| FIXED_NOW_MS, &mut out, &mut err).unwrap();
    assert_eq!(code, 1);
    let stderr = String::from_utf8(err).unwrap();
    assert!(stderr
        .contains("::error::1 replaced file(s) may still be cached at the edge (no credentials)"));
}

#[test]
fn r2_sync_failed_or_empty_listing_never_deletes_anything() {
    let catalog = json!({ "modsData": { "heroes": [{ "file": "A.zip", "preview": "a.png" }] } });
    let failed_list_http = MockSyncHttp {
        handler: Box::new(move |method, url, _| {
            if url.ends_with("/assets/data/mods.json") {
                return Ok(Response {
                    status: 200,
                    body: serde_json::to_vec(&catalog).unwrap(),
                });
            }
            if url.contains("git/trees") {
                return Ok(Response {
                    status: 200,
                    body: br#"{"tree":[]}"#.to_vec(),
                });
            }
            if method == "GET" && url.contains("list-type=2") {
                return Ok(Response {
                    status: 500,
                    body: b"Internal Error".to_vec(),
                });
            }
            Ok(Response {
                status: 200,
                body: Vec::new(),
            })
        }),
        heads: HashMap::new(),
        deleted: Mutex::new(Vec::new()),
        uploaded: Mutex::new(Vec::new()),
    };
    let env = SyncEnv {
        r2: golden_r2(),
        github_token: String::new(),
        purge: PurgeEnv::default(),
    };
    let mut out = Vec::new();
    let mut err = Vec::new();
    let res = run_sync_with(
        &["--drop-archives".into()],
        &env,
        &failed_list_http,
        &|| FIXED_NOW_MS,
        &mut out,
        &mut err,
    );
    assert!(res.is_err());
    assert!(failed_list_http.deleted.lock().unwrap().is_empty());
}

#[test]
fn r2_toolchain_uploads_verified_pins_removes_only_unpinned_and_guards_empty_or_failed_list() {
    let body = b"fake-vrf-zip-bytes".to_vec();
    let digest = sha256_hex(&body);
    let pins = vec![ToolPinEntry {
        name: "vrf".into(),
        build: "win32-x64".into(),
        pin: Pin {
            version: "20.1".into(),
            url: "https://github.com/ValveResourceFormat/ValveResourceFormat/releases/download/20.1/cli-windows-x64.zip".into(),
            sha256: digest,
            bytes: body.len() as u64,
            exe: "Source2Viewer-CLI.exe".into(),
            license: "MIT".into(),
            project: "https://github.com/ValveResourceFormat/ValveResourceFormat".into(),
        },
        fallback: "vrf-20.1.zip".into(),
    }];

    // Normal run: keeps pinned, removes old unpinned vrf-19.0.zip.
    let list_xml = "<ListBucketResult><Contents><Key>tools/vrf-19.0.zip</Key><Size>100</Size></Contents></ListBucketResult>";
    let body_clone = body.clone();
    let http = MockSyncHttp {
        handler: Box::new(move |method, url, _| {
            if method == "GET" && url.contains("list-type=2") {
                return Ok(Response {
                    status: 200,
                    body: list_xml.as_bytes().to_vec(),
                });
            }
            if method == "GET" && url.contains("cli-windows-x64.zip") {
                return Ok(Response {
                    status: 200,
                    body: body_clone.clone(),
                });
            }
            Ok(Response {
                status: 200,
                body: Vec::new(),
            })
        }),
        heads: HashMap::new(),
        deleted: Mutex::new(Vec::new()),
        uploaded: Mutex::new(Vec::new()),
    };
    let mut out = Vec::new();
    let mut err = Vec::new();
    let code = run_toolchain_with(
        &[],
        &golden_r2(),
        &pins,
        &http,
        &|| FIXED_NOW_MS,
        &mut out,
        &mut err,
    )
    .unwrap();
    assert_eq!(code, 0);
    assert_eq!(http.uploaded.lock().unwrap().len(), 1);
    let del = http.deleted.lock().unwrap();
    assert_eq!(del.len(), 1);
    assert!(del[0].ends_with("/d2mm-mods/tools/vrf-19.0.zip"));
    let stdout = String::from_utf8(out).unwrap();
    assert!(stdout.contains("uploaded vrf 20.1 win32-x64"));
    assert!(stdout.contains("removed vrf-19.0.zip (no pin points at it)"));

    // Failed listing must never delete anything.
    let fail_list = MockSyncHttp {
        handler: Box::new(|_, _, _| {
            Ok(Response {
                status: 503,
                body: b"Service Unavailable".to_vec(),
            })
        }),
        heads: HashMap::new(),
        deleted: Mutex::new(Vec::new()),
        uploaded: Mutex::new(Vec::new()),
    };
    let mut out2 = Vec::new();
    let mut err2 = Vec::new();
    assert!(run_toolchain_with(
        &[],
        &golden_r2(),
        &pins,
        &fail_list,
        &|| FIXED_NOW_MS,
        &mut out2,
        &mut err2
    )
    .is_err());
    assert!(fail_list.deleted.lock().unwrap().is_empty());

    // Empty pin list must refuse rather than deleting every existing tool.
    let mut out3 = Vec::new();
    let mut err3 = Vec::new();
    assert!(run_toolchain_with(
        &[],
        &golden_r2(),
        &[],
        &http,
        &|| FIXED_NOW_MS,
        &mut out3,
        &mut err3
    )
    .is_err());
}

#[test]
fn every_built_in_toolchain_pin_has_valid_hash_size_url_and_fallback() {
    // Ported from test/mm-ci.test.js.
    let all = toolchain::built_in_pins();
    assert!(all.get("vrf").and_then(|b| b.get("win32-x64")).is_some());
    for (name, builds) in all {
        for (build, pin) in builds {
            let fallback = toolchain::fallback_name(&name, &pin.version, &build);
            assert_eq!(pin.sha256.len(), 64, "{name} for {build}");
            assert!(
                pin.sha256
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
                "{name} for {build}"
            );
            assert!(pin.bytes > 0, "{name} for {build}");
            assert!(
                pin.url.starts_with("https://github.com/")
                    && pin.url.contains("/releases/download/"),
                "{name} for {build}"
            );
            assert!(
                pin.url.contains(&format!("/{}/", pin.version)),
                "{name} for {build}"
            );
            assert!(
                fallback.starts_with(&format!("{name}-{}", pin.version)),
                "{name} for {build}"
            );
        }
    }
}
