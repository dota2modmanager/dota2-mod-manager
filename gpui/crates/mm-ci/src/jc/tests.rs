//! Tests for `mm-ci jc`: HTTP seam, 429 rate limits, pagination, u64 snowflake ordering,
//! token redaction, cache format compatibility, commands and Russian keyboard typos.

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::fs;
use std::path::PathBuf;

use serde_json::{json, Value};

use super::api::{cmp_id, id_at, DiscordApi};
use super::cache::{write_json, Paths};
use super::commands::{is_addressed_to_bot, watch_poll_once, WatchState};
use super::{run_with, typo, JcCtx};
use crate::dota_watch::http::{Http, Response};

struct RecordedReq {
    method: String,
    url: String,
    body: Option<String>,
}

struct MockHttp {
    queue: RefCell<VecDeque<Result<Response, String>>>,
    calls: RefCell<Vec<RecordedReq>>,
}

impl MockHttp {
    fn new(responses: Vec<Result<Response, String>>) -> Self {
        Self {
            queue: RefCell::new(responses.into()),
            calls: RefCell::new(Vec::new()),
        }
    }
}

impl Http for MockHttp {
    fn request(
        &self,
        _what: &str,
        method: &str,
        url: &str,
        _headers: &[(&str, &str)],
        body: Option<&[u8]>,
    ) -> Result<Response, String> {
        self.calls.borrow_mut().push(RecordedReq {
            method: method.into(),
            url: url.into(),
            body: body.map(|b| String::from_utf8_lossy(b).into_owned()),
        });
        self.queue.borrow_mut().pop_front().unwrap_or_else(|| {
            Ok(Response {
                status: 200,
                body: b"[]".to_vec(),
            })
        })
    }
}

fn ok_json(v: Value) -> Result<Response, String> {
    Ok(Response {
        status: 200,
        body: serde_json::to_vec(&v).unwrap(),
    })
}

fn temp_dir(tag: &str) -> PathBuf {
    let mut seed = [0u8; 6];
    let _ = getrandom::fill(&mut seed);
    let dir = std::env::temp_dir().join(format!("mm-ci-jc-{tag}-{}", crate::hex(&seed)));
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn snowflakes_use_full_u64_precision_not_f64() {
    // Two 64-bit snowflakes that collide in f64 (above 2^53 = 9007199254740992)
    let a = "1578613552955265036";
    let b = "1578613552955265037";
    assert_eq!(a.parse::<f64>().unwrap(), b.parse::<f64>().unwrap());
    assert_eq!(cmp_id(a, b), std::cmp::Ordering::Less);
    assert_eq!(cmp_id(b, a), std::cmp::Ordering::Greater);
    assert_eq!(cmp_id(a, a), std::cmp::Ordering::Equal);

    // Epoch math matches JS BigInt((ms - 1420070400000) << 22)
    assert_eq!(id_at(1_420_070_400_000), "0");
    assert_eq!(
        id_at(1_796_551_200_000),
        ((1_796_551_200_000u64 - 1_420_070_400_000) << 22).to_string()
    );
}

#[test]
fn rate_limit_429_retries_with_retry_after_and_token_never_leaks() {
    let token = "SUPER_SECRET_BOT_TOKEN_XYZ";
    let sleeps = RefCell::new(Vec::<u64>::new());
    let sleep_fn = |ms: u64| sleeps.borrow_mut().push(ms);
    let http = MockHttp::new(vec![
        Ok(Response {
            status: 429,
            body: br#"{"retry_after": 1.25}"#.to_vec(),
        }),
        ok_json(json!({ "id": "100", "username": "jean", "global_name": "Жан Клод" })),
    ]);

    let home = temp_dir("rl");
    let now = || 1_796_551_200_000i64;
    let rng = || 0.5;
    let ctx = JcCtx {
        paths: Paths::from_home(home.clone()),
        gifs_path: home.join("gifs.json"),
        env_token: Some(token.into()),
        http: &http,
        now_ms: &now,
        sleep_ms: &sleep_fn,
        rng: &rng,
    };
    let mut out = Vec::new();
    assert_eq!(run_with(&["whoami".into()], &ctx, &mut out).unwrap(), 0);
    assert_eq!(String::from_utf8(out).unwrap(), "jean (Жан Клод) id=100\n");
    assert_eq!(*sleeps.borrow(), vec![1350]); // ceil(1.25 * 1000) + 100

    // Error response echoing the token must be scrubbed
    let http_err = MockHttp::new(vec![Ok(Response {
        status: 500,
        body: format!("boom {token}").into_bytes(),
    })]);
    let ctx_err = JcCtx { http: &http_err, ..ctx };
    let mut out2 = Vec::new();
    let err = run_with(&["whoami".into()], &ctx_err, &mut out2).unwrap_err();
    assert!(!err.contains(token), "token leaked into error: {err}");
    assert!(err.contains("[redacted]"));

    let _ = fs::remove_dir_all(&home);
}

#[test]
fn sync_paginates_and_writes_compatible_cache_then_read_dump_search_corpus_work() {
    let home = temp_dir("sync");
    // Build a 100-message first page + 1-message second page to test pagination
    let mut page1 = Vec::new();
    for i in (0..100u64).rev() {
        page1.push(json!({
            "id": (1_578_613_552_955_265_000u64 + i).to_string(),
            "timestamp": "2026-12-06T10:00:00.000+00:00",
            "author": { "id": "u1", "username": "misha", "global_name": "Миша", "bot": false },
            "content": format!("msg {i}"),
            "attachments": [],
            "embeds": []
        }));
    }
    let page2 = vec![json!({
        "id": "1578613552955265101",
        "timestamp": "2026-12-06T10:05:00.000Z",
        "author": { "id": "u2", "username": "alice", "bot": false },
        "content": "привет всем",
        "attachments": [{ "filename": "shot.png", "size": 2048, "content_type": "image/png" }],
        "embeds": [{ "title": "T", "description": "D" }],
        "message_reference": { "message_id": "1578613552955265000" },
        "reactions": [{ "emoji": { "name": "💀" }, "count": 2 }]
    })];

    let http = MockHttp::new(vec![
        ok_json(json!([{ "id": "g1", "name": "D2MM" }])),
        ok_json(json!([{ "id": "c1", "name": "chat", "type": 0 }])),
        ok_json(json!({ "threads": [] })),
        ok_json(json!({ "threads": [] })),
        ok_json(Value::Array(page1)),
        ok_json(Value::Array(page2)),
    ]);

    let now = || 1_796_551_200_000i64;
    let sleep_fn = |_: u64| {};
    let rng = || 0.5;
    let ctx = JcCtx {
        paths: Paths::from_home(home.clone()),
        gifs_path: home.join("gifs.json"),
        env_token: Some("tok".into()),
        http: &http,
        now_ms: &now,
        sleep_ms: &sleep_fn,
        rng: &rng,
    };

    let mut out = Vec::new();
    assert_eq!(
        run_with(&["sync".into(), "--days".into(), "7".into()], &ctx, &mut out).unwrap(),
        0
    );
    let sync_out = String::from_utf8(out).unwrap();
    assert!(sync_out.contains("#chat: +101"));
    assert!(sync_out.contains("synced 101 new messages"));

    // Verify second page requested after the highest u64 id of page 1
    let calls = http.calls.borrow();
    assert!(calls.iter().any(|c| c.url.contains("after=1578613552955265099")));

    // Read last 2 messages
    let mut read_out = Vec::new();
    let args = vec!["read".into(), "#chat".into(), "--last".into(), "2".into()];
    assert_eq!(run_with(&args, &ctx, &mut read_out).unwrap(), 0);
    let rtxt = String::from_utf8(read_out).unwrap();
    assert!(rtxt.contains("-- #chat (2)"));
    assert!(rtxt.contains("msg 99"));
    assert!(rtxt.contains("[files: shot.png 2KB] [embed: T - D] (💀x2)"));
    assert!(rtxt.contains("↩1578613552955265000"));

    // Search regex case-insensitively
    let mut search_out = Vec::new();
    assert_eq!(
        run_with(&["search".into(), "ПРИВЕТ".into()], &ctx, &mut search_out).unwrap(),
        0
    );
    assert!(String::from_utf8(search_out).unwrap().contains("1578613552955265101"));

    // Corpus for u2 includes reply context
    let mut corpus_out = Vec::new();
    assert_eq!(
        run_with(&["corpus".into(), "u2".into()], &ctx, &mut corpus_out).unwrap(),
        0
    );
    assert_eq!(
        String::from_utf8(corpus_out).unwrap(),
        "\"привет всем\"   <- Миша: \"msg 0\"\n"
    );

    let _ = fs::remove_dir_all(&home);
}

#[test]
fn watch_poll_detects_triggers_and_caches_roles_and_state() {
    let home = temp_dir("watch");
    let state_file = home.join("watch-c1.json");
    let http = MockHttp::new(vec![
        ok_json(json!([
            {
                "id": "1578613552955265010",
                "author": { "id": "u1", "username": "bob", "global_name": "Bob", "bot": false },
                "content": "обычное сообщение"
            },
            {
                "id": "1578613552955265011",
                "author": { "id": "u2", "username": "dev", "global_name": "Dev", "bot": false },
                "content": "Жан Клод, ты тут?"
            }
        ])),
        ok_json(json!({ "roles": ["r1"] })),
    ]);
    let sleep_fn = |_: u64| {};
    let api = DiscordApi {
        http: &http,
        token: "tok",
        sleep_ms: &sleep_fn,
    };
    let mut role_names = HashMap::new();
    role_names.insert("r1".into(), "Mod Dev".into());
    let mut st = WatchState {
        me: "bot1".into(),
        ch_id: "c1".into(),
        guild_id: Some("g1".into()),
        last: "1578613552955265000".into(),
        recent: Vec::new(),
        role_names,
        member_roles: HashMap::new(),
    };

    let mut out = Vec::new();
    watch_poll_once(&api, &mut st, &state_file, 1_796_551_200_000, &mut out).unwrap();
    let printed = String::from_utf8(out).unwrap();
    assert_eq!(
        printed,
        ">> id=1578613552955265011 Dev [Mod Dev]: Жан Клод, ты тут? | до этого: Bob: обычное сообщение\n"
    );
    let saved: Value = serde_json::from_str(&fs::read_to_string(&state_file).unwrap()).unwrap();
    assert_eq!(saved["last"], json!("1578613552955265011"));

    // Bot ignores itself and other bots, does not false-trigger inside words
    assert!(!is_addressed_to_bot(
        &json!({"author":{"id":"bot1"},"content":"клод"}),
        "bot1"
    ));
    assert!(!is_addressed_to_bot(
        &json!({"author":{"id":"u9","bot":true},"content":"клод"}),
        "bot1"
    ));
    assert!(!is_addressed_to_bot(
        &json!({"author":{"id":"u9"},"content":"подклод"}),
        "bot1"
    ));
    assert!(is_addressed_to_bot(
        &json!({"author":{"id":"u9"},"content":"эй, клод!"}),
        "bot1"
    ));

    let _ = fs::remove_dir_all(&home);
}

#[test]
fn send_chat_gif_react_and_review_work_over_http_seam() {
    let home = temp_dir("send");
    let paths = Paths::from_home(home.clone());
    fs::create_dir_all(&paths.cache).unwrap();
    write_json(
        &paths.channels,
        &json!([{ "id": "c1", "name": "chat", "type": 0, "guild": "g1", "guildName": "D2MM", "parent": null }]),
    )
    .unwrap();
    let gifs_path = home.join("gifs.json");
    fs::write(
        &gifs_path,
        r#"{"_":"doc","pon":{"url":"https://gif.test/pon","when":"пон"}}"#,
    )
    .unwrap();

    let http = MockHttp::new(vec![
        // send --chat (2 lines: typing + msg, typing + msg)
        Ok(Response {
            status: 204,
            body: vec![],
        }),
        ok_json(json!({ "id": "m1" })),
        Ok(Response {
            status: 204,
            body: vec![],
        }),
        ok_json(json!({ "id": "m2" })),
        // gif pon
        ok_json(json!({ "id": "m3" })),
        // react
        Ok(Response {
            status: 204,
            body: vec![],
        }),
    ]);

    let now = || 1_796_551_200_000i64;
    let sleeps = RefCell::new(Vec::<u64>::new());
    let sleep_fn = |ms: u64| sleeps.borrow_mut().push(ms);
    let rng = || 0.99; // above 0.01 -> no slip
    let ctx = JcCtx {
        paths,
        gifs_path,
        env_token: Some("tok".into()),
        http: &http,
        now_ms: &now,
        sleep_ms: &sleep_fn,
        rng: &rng,
    };

    let mut out = Vec::new();
    let send_args = vec![
        "send".into(),
        "#chat".into(),
        "первая\nвторая".into(),
        "--reply".into(),
        "r1".into(),
        "--chat".into(),
    ];
    assert_eq!(run_with(&send_args, &ctx, &mut out).unwrap(), 0);
    assert_eq!(String::from_utf8(out).unwrap(), "sent m1 to #chat\nsent m2 to #chat\n");
    assert_eq!(sleeps.borrow().len(), 2);

    let mut gif_list = Vec::new();
    assert_eq!(
        run_with(&["gif".into(), "list".into()], &ctx, &mut gif_list).unwrap(),
        0
    );
    assert_eq!(String::from_utf8(gif_list).unwrap(), "pon: пон\n");

    let mut gif_send = Vec::new();
    assert_eq!(
        run_with(&["gif".into(), "#chat".into(), "pon".into()], &ctx, &mut gif_send).unwrap(),
        0
    );
    assert_eq!(String::from_utf8(gif_send).unwrap(), "sent m3 to #chat\n");

    let mut react_out = Vec::new();
    let react_args = vec!["react".into(), "#chat".into(), "m1".into(), "💀".into()];
    assert_eq!(run_with(&react_args, &ctx, &mut react_out).unwrap(), 0);
    assert_eq!(String::from_utf8(react_out).unwrap(), "reacted 💀 on m1\n");

    let calls = http.calls.borrow();
    assert_eq!(calls[1].method, "POST");
    assert!(calls[1].body.as_deref().unwrap_or("").contains("первая"));
    assert_eq!(calls.last().unwrap().method, "PUT");

    let _ = fs::remove_dir_all(&home);
}

#[test]
fn typo_slip_respects_code_links_and_keeps_first_letter() {
    let mut seq = [0.0, 0.0, 0.0, 0.1, 0.0].into_iter();
    let mut rnd = || seq.next().unwrap_or(0.0);
    // Skips inline code
    assert_eq!(typo::slip("посмотри `привет`", 1.0, &mut rnd), "посмотри `привет`");
    // Skips URLs / mentions / short words
    let mut always_zero = || 0.0;
    assert_eq!(
        typo::slip("да нет ок @привет /путь", 1.0, &mut always_zero),
        "да нет ок @привет /путь"
    );

    // Modifies a Cyrillic word while keeping its first letter
    let mut vals = [0.0, 0.0, 0.0, 0.85].into_iter(); // drop letter at index 1
    let mut r = || vals.next().unwrap_or(0.0);
    let slipped = typo::slip("привет", 1.0, &mut r);
    assert_eq!(slipped, "пивет");
}
