//! Tests for `mm-ci cla`: signature matching, unsigned commit checks, recording with 409 retry,
//! reminders, backfill, failure on unreadable GitHub replies and workflow write-safety.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use serde_json::{json, Value};

use super::logic::{encode_signatures_b64, is_signature, unsigned, DOC, MARK, SENTENCE};
use super::{run_with, ClaEnv};
use crate::dota_watch::http::{Http, Response};

static SEQ: AtomicU64 = AtomicU64::new(0);

struct TempEvent(PathBuf);
impl TempEvent {
    fn write(val: &Value) -> Self {
        let id = SEQ.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("mm-ci-cla-{}-{id}.json", std::process::id()));
        fs::write(&path, serde_json::to_string(val).unwrap()).unwrap();
        Self(path)
    }
}
impl Drop for TempEvent {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

#[derive(Debug, Clone)]
struct Call {
    method: String,
    url: String,
    body: Option<Value>,
}

struct MockHttp {
    replies: RefCell<VecDeque<Result<Response, String>>>,
    calls: RefCell<Vec<Call>>,
}

impl MockHttp {
    fn new(replies: Vec<Result<Response, String>>) -> Self {
        Self {
            replies: RefCell::new(replies.into()),
            calls: RefCell::new(Vec::new()),
        }
    }

    fn json(status: u16, val: &Value) -> Result<Response, String> {
        Ok(Response {
            status,
            body: serde_json::to_vec(val).unwrap(),
        })
    }

    fn text(status: u16, s: &str) -> Result<Response, String> {
        Ok(Response {
            status,
            body: s.as_bytes().to_vec(),
        })
    }
}

impl Http for MockHttp {
    fn request(
        &self,
        what: &str,
        method: &str,
        url: &str,
        _headers: &[(&str, &str)],
        body: Option<&[u8]>,
    ) -> Result<Response, String> {
        self.calls.borrow_mut().push(Call {
            method: method.into(),
            url: url.into(),
            body: body.and_then(|b| serde_json::from_slice(b).ok()),
        });
        self.replies
            .borrow_mut()
            .pop_front()
            .unwrap_or_else(|| Err(format!("unexpected call: {what}")))
    }
}

fn commit(login: Option<&str>, id: i64, name: &str) -> Value {
    let author = match login {
        Some(l) => json!({ "login": l, "id": id }),
        None => Value::Null,
    };
    json!({ "author": author, "commit": { "author": { "name": name } } })
}

fn env_for(ev: &TempEvent) -> ClaEnv {
    ClaEnv {
        repo: "o/r".into(),
        token: "secret-cla-token".into(),
        event_path: ev.0.to_string_lossy().into_owned(),
    }
}

fn cla_file_reply(sha: &str, list: &[Value]) -> Result<Response, String> {
    let b64 = encode_signatures_b64(list).unwrap();
    // GitHub wraps base64 lines every 60 chars; insert a newline to exercise whitespace stripping.
    let wrapped = format!(
        "{}\n{}",
        &b64[..b64.len().min(12)],
        &b64[b64.len().min(12)..]
    );
    MockHttp::json(200, &json!({ "sha": sha, "content": wrapped }))
}

// --- Ported from test/cla.test.js ---

#[test]
fn a_signature_is_the_sentence_and_nothing_else() {
    assert!(is_signature(Some(SENTENCE)));
    assert!(is_signature(Some(&format!("  {SENTENCE}\n"))));
    assert!(!is_signature(Some(&format!(
        "{SENTENCE}, but not for my old code"
    ))));
    assert!(!is_signature(Some("I agree")));
    assert!(!is_signature(None));
}

#[test]
fn every_commit_author_has_to_sign_matched_by_account_id_rather_than_by_name() {
    let signed = vec![json!({ "name": "old-name", "id": 2 })];
    assert_eq!(
        unsigned(
            &[
                commit(Some("renamed"), 2, "renamed"),
                commit(Some("TheFleece"), 1, "TheFleece"),
                commit(Some("dependabot[bot]"), 3, "dependabot[bot]"),
            ],
            &signed
        )
        .unwrap(),
        Vec::<String>::new()
    );
    assert_eq!(
        unsigned(
            &[
                commit(Some("someone"), 4, "someone"),
                commit(Some("someone"), 4, "someone"),
            ],
            &signed
        )
        .unwrap(),
        vec!["@someone"]
    );
}

#[test]
fn a_commit_with_no_github_account_behind_its_email_blocks_the_merge_and_says_why() {
    let missing = unsigned(&[commit(None, 0, "Jane")], &[]).unwrap();
    assert_eq!(missing.len(), 1);
    assert!(
        missing[0].starts_with("Jane (no GitHub account"),
        "{}",
        missing[0]
    );
}

#[test]
fn the_workflows_that_can_write_never_run_on_a_pull_request_event() {
    let root = crate::repo::repo_root().unwrap();
    let dir = root.join(".github").join("workflows");
    for f in ["cla-sign.yml", "cla-remind.yml"] {
        let text = fs::read_to_string(dir.join(f))
            .unwrap()
            .replace("\r\n", "\n");
        assert!(
            !text.contains("\n  pull_request:") && !text.contains("\n  pull_request_target:"),
            "{f} runs on a pull request with a token that can write"
        );
        assert!(
            !text.contains("ref: ${{ github.event.pull_request.head")
                && !text.contains("ref: ${{ github.event.workflow_run.head"),
            "{f} checks out the pull request"
        );
    }
    let cla = fs::read_to_string(dir.join("cla.yml"))
        .unwrap()
        .replace("\r\n", "\n");
    assert!(
        !cla.contains("contents: write") && !cla.contains("pull-requests: write"),
        "the check on the pull request has a token that can write"
    );
}

// --- End-to-end subcommand and failure tests ---

#[test]
fn check_passes_when_all_signed_and_refuses_with_error_annotations_when_unsigned() {
    let ev = TempEvent::write(&json!({ "pull_request": { "number": 42 } }));
    let env = env_for(&ev);

    let ok_http = MockHttp::new(vec![
        cla_file_reply("sha1", &[json!({ "name": "alice", "id": 10 })]),
        MockHttp::json(200, &json!([commit(Some("alice"), 10, "Alice")])),
    ]);
    let mut out = Vec::new();
    let mut err = Vec::new();
    assert_eq!(
        run_with(&ok_http, &env, &["check".into()], &mut out, &mut err).unwrap(),
        0
    );
    assert_eq!(
        String::from_utf8(out).unwrap(),
        "Every author of this pull request has signed the CLA.\n"
    );
    assert!(err.is_empty());

    let fail_http = MockHttp::new(vec![
        MockHttp::text(404, "not found"),
        MockHttp::json(
            200,
            &json!([commit(Some("bob"), 20, "Bob"), commit(None, 0, "Jane")]),
        ),
    ]);
    let mut out = Vec::new();
    let mut err = Vec::new();
    assert_eq!(
        run_with(&fail_http, &env, &["check".into()], &mut out, &mut err).unwrap(),
        1
    );
    assert_eq!(
        String::from_utf8(out).unwrap(),
        format!(
            "::error::@bob has not signed the CLA\n::error::Jane (no GitHub account on this commit's email) has not signed the CLA\nRead {DOC} and post this comment on the pull request:\n{SENTENCE}\n"
        )
    );
}

#[test]
fn unreadable_github_answers_fail_and_never_read_as_passed() {
    let ev = TempEvent::write(&json!({ "pull_request": { "number": 42 } }));
    let env = env_for(&ev);

    // 500 on signatures read
    let http500 = MockHttp::new(vec![MockHttp::text(500, "internal error")]);
    let err = run_with(
        &http500,
        &env,
        &["check".into()],
        &mut Vec::new(),
        &mut Vec::new(),
    )
    .unwrap_err();
    assert!(err.contains("500"));
    assert!(!err.contains("secret-cla-token"));

    // Invalid JSON in commits response
    let bad_json = MockHttp::new(vec![
        MockHttp::text(404, "missing"),
        MockHttp::text(200, "<html>not json</html>"),
    ]);
    assert!(run_with(
        &bad_json,
        &env,
        &["check".into()],
        &mut Vec::new(),
        &mut Vec::new()
    )
    .is_err());

    // 404 on PR commits must fail (not look like 0 commits)
    let missing_pr = MockHttp::new(vec![
        MockHttp::text(404, "missing"),
        MockHttp::text(404, "no such pr"),
    ]);
    assert!(run_with(
        &missing_pr,
        &env,
        &["check".into()],
        &mut Vec::new(),
        &mut Vec::new()
    )
    .is_err());

    // Corrupt CLA ledger JSON
    let bad_ledger = MockHttp::new(vec![MockHttp::json(
        200,
        &json!({ "sha": "s", "content": STANDARD.encode(b"{not json") }),
    )]);
    assert!(run_with(
        &bad_ledger,
        &env,
        &["check".into()],
        &mut Vec::new(),
        &mut Vec::new()
    )
    .is_err());
}

#[test]
fn sign_retries_on_409_thanks_the_signer_and_reruns_failed_cla_check() {
    let ev = TempEvent::write(&json!({
        "repository": { "id": 999 },
        "issue": { "number": 55, "pull_request": { "url": "https://api.github.com/..." } },
        "comment": {
            "id": 777,
            "created_at": "2026-12-26T10:00:00Z",
            "body": format!("  {SENTENCE}\n"),
            "user": { "login": "alice", "id": 10 }
        }
    }));
    let env = env_for(&ev);
    let http = MockHttp::new(vec![
        // Attempt 1: read then 409 conflict on PUT
        cla_file_reply("sha-old", &[]),
        MockHttp::text(409, "conflict"),
        // Attempt 2: re-read with another signer already added, then PUT succeeds
        cla_file_reply("sha-new", &[json!({ "name": "other", "id": 9 })]),
        MockHttp::json(200, &json!({ "commit": { "sha": "done" } })),
        // Thank-you comment
        MockHttp::json(201, &json!({ "id": 888 })),
        // Rerun: GET PR, GET workflow runs, POST rerun
        MockHttp::json(200, &json!({ "head": { "sha": "abc123" } })),
        MockHttp::json(
            200,
            &json!({ "workflow_runs": [{ "id": 321, "conclusion": "failure" }] }),
        ),
        MockHttp::text(201, "{}"),
    ]);

    assert_eq!(
        run_with(
            &http,
            &env,
            &["sign".into()],
            &mut Vec::new(),
            &mut Vec::new()
        )
        .unwrap(),
        0
    );
    let calls = http.calls.borrow();
    assert_eq!(calls.len(), 8);
    assert_eq!(calls[0].method, "GET");
    assert_eq!(calls[1].method, "PUT");
    assert_eq!(calls[3].method, "PUT");
    assert_eq!(calls[4].method, "POST");
    assert_eq!(calls[7].method, "POST");
    // Verify the second PUT preserved "other" and appended "alice" with exact field order.
    let put_body = calls[3].body.as_ref().unwrap();
    assert_eq!(put_body["sha"], "sha-new");
    let decoded = String::from_utf8(
        STANDARD
            .decode(put_body["content"].as_str().unwrap())
            .unwrap(),
    )
    .unwrap();
    assert!(decoded.ends_with('\n'));
    let parsed: Value = serde_json::from_str(&decoded).unwrap();
    let arr = parsed["signedContributors"].as_array().unwrap();
    assert_eq!(arr.len(), 2);
    assert_eq!(arr[1]["name"], "alice");
    assert_eq!(arr[1]["pullRequestNo"], 55);
    assert_eq!(
        calls[4].body.as_ref().unwrap()["body"],
        "@alice signed the CLA. Thank you."
    );
    assert!(calls[7].url.ends_with("/actions/runs/321/rerun"));
}

#[test]
fn remind_finds_fork_pr_by_head_sha_and_posts_once() {
    let ev = TempEvent::write(&json!({
        "workflow_run": {
            "event": "pull_request",
            "conclusion": "failure",
            "head_sha": "deadbeef",
            "pull_requests": []
        }
    }));
    let env = env_for(&ev);
    let http = MockHttp::new(vec![
        MockHttp::json(
            200,
            &json!([
                { "number": 70, "head": { "sha": "deadbeef" } },
                { "number": 71, "head": { "sha": "other" } }
            ]),
        ),
        MockHttp::json(200, &json!([{ "body": "nice work" }])),
        MockHttp::text(404, "not found"),
        MockHttp::json(200, &json!([commit(Some("carol"), 30, "Carol")])),
        MockHttp::json(201, &json!({ "id": 1 })),
    ]);

    assert_eq!(
        run_with(
            &http,
            &env,
            &["remind".into()],
            &mut Vec::new(),
            &mut Vec::new()
        )
        .unwrap(),
        0
    );
    let calls = http.calls.borrow();
    assert_eq!(calls.len(), 5);
    let posted = calls[4].body.as_ref().unwrap()["body"].as_str().unwrap();
    assert!(posted.starts_with(MARK));
    assert!(posted.contains("@carol need to sign"));

    // Second run when the marker comment is already there posts nothing.
    let http2 = MockHttp::new(vec![
        MockHttp::json(
            200,
            &json!([{ "number": 70, "head": { "sha": "deadbeef" } }]),
        ),
        MockHttp::json(200, &json!([{ "body": format!("{MARK}\nalready told") }])),
    ]);
    assert_eq!(
        run_with(
            &http2,
            &env,
            &["remind".into()],
            &mut Vec::new(),
            &mut Vec::new()
        )
        .unwrap(),
        0
    );
    assert_eq!(http2.calls.borrow().len(), 2);
}

#[test]
fn bad_subcommand_exits_2() {
    let ev = TempEvent::write(&json!({}));
    let env = env_for(&ev);
    let http = MockHttp::new(vec![]);
    let mut err = Vec::new();
    assert_eq!(
        run_with(&http, &env, &["bogus".into()], &mut Vec::new(), &mut err).unwrap(),
        2
    );
    assert!(String::from_utf8(err).unwrap().contains("usage:"));
}
