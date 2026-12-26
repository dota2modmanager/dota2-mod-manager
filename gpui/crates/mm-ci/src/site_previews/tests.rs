//! Tests for `mm-ci site-previews`: name safety against path traversal, parallel pull with
//! retries and atomic writes, `--best-effort`, and push deduplication by size.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Mutex;

use serde_json::json;

use super::{
    content_type, is_safe_name, pictures_in, pull_with, push_with, run_with, write_atomic,
};
use crate::dota_watch::http::{Http, HttpError, Response};
use crate::r2::client::R2Client;

static SEQ: AtomicU64 = AtomicU64::new(0);

struct TempRepo(PathBuf);
impl TempRepo {
    fn new(heroes: &serde_json::Value, cats: &serde_json::Value) -> Self {
        let id = SEQ.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("mm-ci-site-previews-{}-{id}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let data = dir.join("site").join("src").join("data");
        fs::create_dir_all(&data).unwrap();
        fs::write(
            data.join("heroes.json"),
            serde_json::to_string(heroes).unwrap(),
        )
        .unwrap();
        fs::write(
            data.join("categories.json"),
            serde_json::to_string(cats).unwrap(),
        )
        .unwrap();
        Self(dir)
    }

    fn mods_dir(&self) -> PathBuf {
        self.0.join("site").join("public").join("mods")
    }
}
impl Drop for TempRepo {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

type Handler = Box<dyn Fn(&str, &str, Option<&[u8]>) -> Result<Response, HttpError> + Sync>;

struct MockHttp {
    handler: Handler,
    calls: Mutex<Vec<(String, String)>>,
}

impl MockHttp {
    fn new(
        handler: impl Fn(&str, &str, Option<&[u8]>) -> Result<Response, HttpError> + Sync + 'static,
    ) -> Self {
        Self {
            handler: Box::new(handler),
            calls: Mutex::new(Vec::new()),
        }
    }
}

impl Http for MockHttp {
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
        self.calls.lock().unwrap().push((method.into(), url.into()));
        (self.handler)(method, url, body)
    }
}

// --- Ported from test/site-previews.test.js ---

#[test]
fn only_the_mods_pictures_the_page_data_names_are_fetched_each_once() {
    let heroes = json!([
        { "mods": [{ "image": { "src": "/mods/b.webp", "w": 1 } }, { "image": { "src": "/mods/a.webp" } }] }
    ]);
    let cats = json!({
        "x": [
            { "image": { "src": "/mods/a.webp" } },
            { "image": { "src": "/mods/t/a.webp" } },
            { "image": { "src": "https://elsewhere/a.webp" } },
            { "image": { "src": "/mods/.." } },
            { "image": { "src": "/mods/." } },
            { "src": "/other/c.webp" },
            { "image": { "src": "/mods/..\\..\\x.webp" } },
            { "image": { "src": "/mods/C:x.webp" } }
        ]
    });
    assert_eq!(pictures_in(&[&heroes, &cats]), vec!["a.webp", "b.webp"]);
}

#[test]
fn unsafe_names_are_refused_before_touching_disk() {
    for bad in [
        "",
        ".",
        "..",
        "a/b.webp",
        r"..\x.webp",
        "C:x.webp",
        "a\0b.webp",
    ] {
        assert!(!is_safe_name(bad), "accepted unsafe name: {bad:?}");
        assert!(write_atomic(std::path::Path::new("."), bad, b"x").is_err());
    }
    assert!(is_safe_name("axe-1.webp"));
    assert_eq!(content_type("a.WEBP"), "image/webp");
    assert_eq!(content_type("a.jpg"), "image/jpeg");
    assert_eq!(content_type("a.unknown"), "application/octet-stream");
}

#[test]
fn pull_fetches_missing_skips_present_retries_transient_errors_and_leaves_no_partial_files() {
    let repo = TempRepo::new(
        &json!([
            { "src": "/mods/present.webp" },
            { "src": "/mods/flaky.webp" },
            { "src": "/mods/gone.webp" },
            { "src": "/mods/broken.webp" }
        ]),
        &json!([]),
    );
    fs::create_dir_all(repo.mods_dir()).unwrap();
    fs::write(repo.mods_dir().join("present.webp"), b"already").unwrap();

    let flaky_tries = AtomicUsize::new(0);
    let gone_tries = AtomicUsize::new(0);
    let broken_tries = AtomicUsize::new(0);

    let http = MockHttp::new(move |_method, url, _body| {
        if url.ends_with("/flaky.webp") {
            let n = flaky_tries.fetch_add(1, Ordering::SeqCst);
            if n == 0 {
                return Ok(Response {
                    status: 503,
                    body: b"busy".to_vec(),
                });
            }
            return Ok(Response {
                status: 200,
                body: b"flaky-ok".to_vec(),
            });
        }
        if url.ends_with("/gone.webp") {
            gone_tries.fetch_add(1, Ordering::SeqCst);
            return Ok(Response {
                status: 404,
                body: Vec::new(),
            });
        }
        if url.ends_with("/broken.webp") {
            broken_tries.fetch_add(1, Ordering::SeqCst);
            return Err(HttpError::Unreachable("timeout".into()));
        }
        Ok(Response {
            status: 404,
            body: Vec::new(),
        })
    });

    // Without --best-effort, missing pictures return exit 1.
    let mut out = Vec::new();
    let code = pull_with(&http, &repo.0, false, &mut out).unwrap();
    assert_eq!(code, 1);
    let text = String::from_utf8(out).unwrap();
    assert!(
        text.contains("site previews: 4 named, 1 already here, 1 fetched, 2 missing"),
        "{text}"
    );
    assert!(text.contains("  missing gone.webp"), "{text}");
    assert!(text.contains("  missing broken.webp (timeout)"), "{text}");
    assert_eq!(
        fs::read(repo.mods_dir().join("flaky.webp")).unwrap(),
        b"flaky-ok"
    );
    assert!(!repo.mods_dir().join("broken.webp").exists());
    // No leftover temp files in site/public/mods.
    let leftover: Vec<String> = fs::read_dir(repo.mods_dir())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert!(
        !leftover.iter().any(|n| n.contains(".tmp-")),
        "{leftover:?}"
    );

    // With --best-effort, missing pictures still print but return exit 0.
    let mut out2 = Vec::new();
    let code2 = pull_with(&http, &repo.0, true, &mut out2).unwrap();
    assert_eq!(code2, 0);
    let text2 = String::from_utf8(out2).unwrap();
    assert!(
        text2.contains("site previews: 4 named, 2 already here, 0 fetched, 2 missing"),
        "{text2}"
    );
}

#[test]
fn push_uploads_only_missing_or_resized_files_and_refuses_without_credentials() {
    let repo = TempRepo::new(&json!([]), &json!([]));
    fs::create_dir_all(repo.mods_dir()).unwrap();
    fs::write(repo.mods_dir().join("same.webp"), b"1234").unwrap();
    fs::write(repo.mods_dir().join("changed.png"), b"123456").unwrap();
    fs::write(repo.mods_dir().join("new.jpg"), b"abc").unwrap();

    let unconfigured = R2Client::new("".into(), "".into(), "".into(), "bucket".into());
    let noop_http = MockHttp::new(|_, _, _| {
        Ok(Response {
            status: 200,
            body: Vec::new(),
        })
    });
    let now = || 1_789_043_696_789i64;
    let err = push_with(&noop_http, &unconfigured, &repo.0, &now, &mut Vec::new()).unwrap_err();
    assert!(err.contains("R2_ACCOUNT_ID"));

    let put_keys: std::sync::Arc<Mutex<Vec<String>>> = std::sync::Arc::new(Mutex::new(Vec::new()));
    let put_keys_clone = put_keys.clone();
    let http = MockHttp::new(move |method, url, _body| {
        if method == "GET" {
            let xml = "<ListBucketResult>\
                <Contents><Key>site/mods/same.webp</Key><Size>4</Size></Contents>\
                <Contents><Key>site/mods/changed.png</Key><Size>2</Size></Contents>\
                </ListBucketResult>";
            return Ok(Response {
                status: 200,
                body: xml.as_bytes().to_vec(),
            });
        }
        if method == "PUT" {
            put_keys_clone.lock().unwrap().push(url.to_string());
            return Ok(Response {
                status: 200,
                body: Vec::new(),
            });
        }
        Ok(Response {
            status: 404,
            body: Vec::new(),
        })
    });

    let r2 = R2Client::new("acct".into(), "key".into(), "sec".into(), "bucket".into());
    let mut out = Vec::new();
    assert_eq!(push_with(&http, &r2, &repo.0, &now, &mut out).unwrap(), 0);
    assert_eq!(
        String::from_utf8(out).unwrap(),
        "site previews: 3 here, 2 in the bucket before, 2 sent\n"
    );
    let mut keys = put_keys.lock().unwrap().clone();
    keys.sort();
    assert_eq!(
        keys,
        vec![
            "https://acct.r2.cloudflarestorage.com/bucket/site/mods/changed.png",
            "https://acct.r2.cloudflarestorage.com/bucket/site/mods/new.jpg",
        ]
    );

    // Bad subcommand exits 2.
    let mut err_out = Vec::new();
    assert_eq!(
        run_with(
            &http,
            &r2,
            &repo.0,
            &now,
            &["nope".into()],
            &mut Vec::new(),
            &mut err_out
        )
        .unwrap(),
        2
    );
    assert!(String::from_utf8(err_out).unwrap().contains("usage:"));
}
