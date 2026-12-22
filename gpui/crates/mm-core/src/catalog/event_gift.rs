//! The gift key the site's mini game hands out (the event's Worker, d2pfx-event, src/gift.js in
//! its own repository). The game is played on the catalog site and the worker decides the score
//! by replaying the run; the key it pays is spent here, once, on the signed-in account.
//!
//! The call is an app write like the event game's: the d2pfx-api session as a Bearer, the build's
//! app token (the one the download counter carries, never committed), X-D2PFX-Client: app and no
//! Origin. A key typed on a Russian layout or with Cyrillic look-alikes is read back as the Latin
//! it meant (looks/pumpkin.rs readings, the same normalization the pumpkin key lives by).
//! Nothing here is retried: a refusal is an answer, and the window says it in words.

use serde_json::{json, Value};

use crate::net_fetch::Net;

/// The event's Worker: POST /api/gift/redeem spends a key on the account.
pub const EVENT_API: &str = "https://d2pfx-event.u2777052587.workers.dev";
const TIMEOUT_MS: u64 = 15_000;

/// Spend a typed key. `{ok: true, reward: "gift"}` when the account keeps the gift (a repeat with
/// the same key answers the same, so a reinstall works); otherwise `{error}` with a code the
/// window puts into words: signin, empty, wrong, taken, already, notoken, offline.
pub fn redeem(net: &Net, api: &str, session: Option<&str>, app_token: Option<&str>, typed: &str) -> Value {
    let Some(session) = session else { return json!({ "error": "signin" }) };
    // a build without the counter's token cannot prove it is the app; the window says so plainly
    let Some(app_token) = app_token else { return json!({ "error": "notoken" }) };
    let tries = crate::pumpkin::readings(typed);
    if tries.is_empty() {
        return json!({ "error": if crate::js::trim(typed).is_empty() { "empty" } else { "wrong" } });
    }
    let auth = format!("Bearer {session}");
    let mut answer = json!({ "error": "wrong" });
    for key in tries {
        let body = json!({ "key": key }).to_string();
        let res = net.direct(
            "POST",
            &format!("{api}/api/gift/redeem"),
            &[
                ("Content-Type", "application/json"),
                ("Authorization", auth.as_str()),
                ("X-App-Token", app_token),
                ("X-D2PFX-Client", "app"),
            ],
            Some(body.as_bytes()),
            TIMEOUT_MS,
        );
        let (status, bytes) = match res {
            Ok(a) => a,
            Err(e) => return json!({ "error": "offline", "detail": e.message }),
        };
        let v: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        match status {
            200 => return json!({ "ok": true, "reward": "gift" }),
            // this reading is not a key the worker knows: the next reading may be
            404 => answer = json!({ "error": "wrong" }),
            401 | 403 => return json!({ "error": "signin" }),
            409 => {
                let code = v.get("error").and_then(Value::as_str).unwrap_or("");
                return json!({ "error": if code == "already" { "already" } else { "taken" } });
            }
            _ => return json!({ "error": "offline", "detail": format!("HTTP {status}") }),
        }
    }
    answer
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::sync::{Arc, Mutex};

    /// A worker on a local port: answers like d2pfx-event's redeem, and says what it was asked.
    /// `answer_for` decides the status and the body by the key it was handed.
    fn fake_worker(answer_for: fn(&str) -> (u16, &'static str)) -> (String, Arc<Mutex<Vec<String>>>) {
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let api = format!("http://{}", server.local_addr().unwrap());
        let asked = Arc::new(Mutex::new(Vec::new()));
        let seen = asked.clone();
        std::thread::spawn(move || {
            for sock in server.incoming() {
                let Ok(mut sock) = sock else { continue };
                // the whole request before answering: the client sends the body after the headers,
                // and closing with unread bytes makes Windows reset the connection, so the client
                // loses the answer it was already owed (os error 10054)
                let mut raw = Vec::new();
                let mut buf = [0u8; 8192];
                loop {
                    let n = sock.read(&mut buf).unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    raw.extend_from_slice(&buf[..n]);
                    if let Some(head) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                        let headers = String::from_utf8_lossy(&raw[..head]).to_ascii_lowercase();
                        let len: usize = headers
                            .lines()
                            .find_map(|l| l.strip_prefix("content-length:"))
                            .and_then(|v| v.trim().parse().ok())
                            .unwrap_or(0);
                        if raw.len() >= head + 4 + len {
                            break;
                        }
                    }
                }
                let req = String::from_utf8_lossy(&raw).to_string();
                seen.lock().unwrap().push(req.clone());
                let body = req.split("\r\n\r\n").nth(1).unwrap_or("");
                let key = serde_json::from_str::<Value>(body)
                    .ok()
                    .and_then(|v| v.get("key").and_then(Value::as_str).map(String::from))
                    .unwrap_or_default();
                let (status, body) = answer_for(&key);
                let _ = write!(sock, "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
            }
        });
        (api, asked)
    }

    fn ok_if(key: &str) -> (u16, &'static str) {
        if key == KEY {
            (200, r#"{"ok":true,"reward":"gift"}"#)
        } else {
            (404, r#"{"error":"not_found"}"#)
        }
    }

    const KEY: &str = "ABCDEFGHJKLMNPQR";

    #[test]
    fn a_key_is_read_through_case_dashes_layout_and_lookalikes() {
        let (api, asked) = fake_worker(ok_if);
        let net = Net::new(|| 0.0);
        for typed in [
            "abcd-efgh-jklm-npqr",
            "ABCDEFGHJKLMNPQR",
            "фисв-уапр-олдь-тзйк", // the same letters on the Russian layout
            "АВСD-ЕFGН-JКLM-NРQR", // Cyrillic look-alikes mixed in (N has no look-alike)
        ] {
            let r = redeem(&net, &api, Some("sess"), Some("tok"), typed);
            assert_eq!(r, json!({ "ok": true, "reward": "gift" }), "{typed}");
        }
        // the call is an app write: the session, the build token, the client mark, and no Origin
        let req = asked.lock().unwrap()[0].clone();
        assert!(req.contains("Bearer sess"));
        assert!(req.to_lowercase().contains("x-app-token: tok"));
        assert!(req.to_lowercase().contains("x-d2pfx-client: app"));
        assert!(!req.to_lowercase().contains("origin:"));
    }

    #[test]
    fn without_a_session_or_a_build_token_nothing_is_asked() {
        let (api, asked) = fake_worker(ok_if);
        let net = Net::new(|| 0.0);
        assert_eq!(redeem(&net, &api, None, Some("tok"), KEY), json!({ "error": "signin" }));
        assert_eq!(redeem(&net, &api, Some("sess"), None, KEY), json!({ "error": "notoken" }));
        assert!(asked.lock().unwrap().is_empty());
    }

    #[test]
    fn an_empty_or_wrong_key_is_said_without_a_call() {
        let (api, asked) = fake_worker(ok_if);
        let net = Net::new(|| 0.0);
        assert_eq!(redeem(&net, &api, Some("s"), Some("t"), "  "), json!({ "error": "empty" }));
        assert_eq!(redeem(&net, &api, Some("s"), Some("t"), "short"), json!({ "error": "wrong" }));
        assert!(asked.lock().unwrap().is_empty());
    }

    #[test]
    fn the_workers_refusals_keep_their_meaning() {
        let net = Net::new(|| 0.0);
        let (api, _) = fake_worker(|_| (404, r#"{"error":"not_found"}"#));
        assert_eq!(redeem(&net, &api, Some("s"), Some("t"), KEY), json!({ "error": "wrong" }));
        let (api, _) = fake_worker(|_| (409, r#"{"error":"already"}"#));
        assert_eq!(redeem(&net, &api, Some("s"), Some("t"), KEY), json!({ "error": "already" }));
        let (api, _) = fake_worker(|_| (409, r#"{"error":"taken"}"#));
        assert_eq!(redeem(&net, &api, Some("s"), Some("t"), KEY), json!({ "error": "taken" }));
        let (api, _) = fake_worker(|_| (401, r#"{"error":"unauthorized"}"#));
        assert_eq!(redeem(&net, &api, Some("s"), Some("t"), KEY), json!({ "error": "signin" }));
        let (api, _) = fake_worker(|_| (503, r#"{"error":"unavailable"}"#));
        let r = redeem(&net, &api, Some("s"), Some("t"), KEY);
        assert_eq!(r["error"], json!("offline"));
        // a worker that cannot be reached at all
        let r = redeem(&net, "http://127.0.0.1:1", Some("s"), Some("t"), KEY);
        assert_eq!(r["error"], json!("offline"));
    }
}
