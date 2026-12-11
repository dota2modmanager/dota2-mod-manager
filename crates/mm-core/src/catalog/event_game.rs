//! The event's game: the sides, the votes for the hidden items, the watch, the finds, the mini
//! games' scores and the sides' feed, all kept by the event's Worker (d2pfx-event, src/event.js).
//! This module only carries the window's asks to it and its answers back: GET /api/event/state
//! reads the game (with a session the Worker adds the personal part, `me`), POST /api/event/{action}
//! is one move of the signed-in account, sent as the app with the d2pfx-api session as a Bearer.

use serde_json::{json, Value};

use crate::net_fetch::Net;

pub const ACTIONS: &[&str] = &["side", "vote", "watch", "seize", "score"];
const TIMEOUT_MS: u64 = 8_000;
const MAX_BODY: usize = 2048;

/// GET {api}/api/event/state; with a session the Worker adds the personal part, `me`.
pub fn state(net: &Net, api: &str, session: Option<&str>) -> Value {
    let auth = session.map(|s| format!("Bearer {s}"));
    let mut headers = vec![("X-D2PFX-Client", "app")];
    if let Some(a) = &auth {
        headers.push(("Authorization", a.as_str()));
    }
    let res = net.direct("GET", &format!("{api}/api/event/state"), &headers, None, TIMEOUT_MS);
    let (status, bytes) = match res {
        Ok(a) => a,
        Err(e) => return json!({ "error": "offline", "detail": e.message }),
    };
    if status != 200 {
        return json!({ "error": "offline", "detail": format!("HTTP {status}") });
    }
    let mut v: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    let Some(o) = v.as_object_mut() else { return json!({ "error": "broken" }) };
    o.insert("ok".into(), json!(true));
    v
}

/// POST {api}/api/event/{action} with the body of one move. The Worker's answer, or `{error}`:
/// bad (an unknown move or a body it would not read), signin (no session, or the Worker refused
/// it), slow, its own refusal code with the status (side_chosen, account_too_new, ...), offline.
pub fn act(net: &Net, api: &str, session: Option<&str>, app_token: Option<&str>, action: &str, body: &Value) -> Value {
    if !ACTIONS.contains(&action) || !body.is_object() {
        return json!({ "error": "bad" });
    }
    let text = body.to_string();
    if text.len() > MAX_BODY {
        return json!({ "error": "bad" });
    }
    let Some(session) = session else { return json!({ "error": "signin" }) };
    let auth = format!("Bearer {session}");
    // the app token is the build's own and not every build has one; the move goes up without it
    let mut headers =
        vec![("Content-Type", "application/json"), ("Authorization", auth.as_str()), ("X-D2PFX-Client", "app")];
    if let Some(token) = app_token {
        headers.push(("X-App-Token", token));
    }
    let res = net.direct("POST", &format!("{api}/api/event/{action}"), &headers, Some(text.as_bytes()), TIMEOUT_MS);
    let (status, bytes) = match res {
        Ok(a) => a,
        Err(e) => return json!({ "error": "offline", "detail": e.message }),
    };
    let mut v: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    match status {
        200 => {
            let Some(o) = v.as_object_mut() else { return json!({ "error": "broken" }) };
            o.insert("ok".into(), json!(true));
            v
        }
        401 => json!({ "error": "signin" }),
        429 => json!({ "error": "slow" }),
        _ => {
            // the Worker names its refusals (409 side_chosen, 403 account_too_new, 404 not_here,
            // 410 already_found, 409 votes_spent, 403 wrong_side): a code the window can read
            let code = v
                .get("error")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty() && s.len() <= 40 && s.bytes().all(|b| b.is_ascii_lowercase() || b == b'_'));
            match code {
                Some(c) => json!({ "error": c, "status": status }),
                None => json!({ "error": "offline", "detail": format!("HTTP {status}") }),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::sync::{Arc, Mutex};

    /// A one-route Worker on localhost: answers every request with `status` and `body`, and keeps
    /// what it was sent (the request line, headers and body) for the test to read.
    fn fake(status: u16, body: &'static str) -> (String, Arc<Mutex<Vec<String>>>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let api = format!("http://{}", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let keep = seen.clone();
        std::thread::spawn(move || {
            for sock in listener.incoming() {
                let Ok(mut sock) = sock else { break };
                let mut buf = vec![0u8; 16 * 1024];
                let mut got = Vec::new();
                sock.set_read_timeout(Some(std::time::Duration::from_millis(300))).ok();
                while let Ok(n) = sock.read(&mut buf) {
                    if n == 0 {
                        break;
                    }
                    got.extend_from_slice(&buf[..n]);
                    let s = String::from_utf8_lossy(&got);
                    if let Some(end) = s.find("\r\n\r\n") {
                        let len = s[..end]
                            .lines()
                            .find_map(|l| {
                                l.to_ascii_lowercase()
                                    .strip_prefix("content-length:")
                                    .map(|v| v.trim().parse::<usize>().unwrap_or(0))
                            })
                            .unwrap_or(0);
                        if got.len() >= end + 4 + len {
                            break;
                        }
                    }
                }
                keep.lock().unwrap().push(String::from_utf8_lossy(&got).into_owned());
                let _ = write!(sock, "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
            }
        });
        (api, seen)
    }

    #[test]
    fn the_state_is_read_and_the_session_only_added_when_there_is_one() {
        let net = Net::new(|| 0.0);
        let (api, seen) = fake(200, r#"{"active":true}"#);
        let r = state(&net, &api, None);
        assert_eq!(r["ok"], json!(true));
        assert_eq!(r["active"], json!(true));
        let req = seen.lock().unwrap()[0].to_ascii_lowercase();
        assert!(req.starts_with("get /api/event/state "), "{req}");
        assert!(req.contains("x-d2pfx-client: app"));
        assert!(!req.contains("authorization"));
        let r = state(&net, &api, Some("s1"));
        assert_eq!(r["ok"], json!(true));
        let req = seen.lock().unwrap()[1].to_ascii_lowercase();
        assert!(req.contains("authorization: bearer s1"));
        assert!(req.contains("x-d2pfx-client: app"));
    }

    #[test]
    fn a_broken_or_unreachable_state_is_an_error() {
        let net = Net::new(|| 0.0);
        let (api, _) = fake(200, r#"[1,2]"#);
        assert_eq!(state(&net, &api, None), json!({ "error": "broken" }));
        let (api, _) = fake(503, r#"{}"#);
        assert_eq!(state(&net, &api, None)["error"], json!("offline"));
    }

    #[test]
    fn a_move_goes_up_as_the_app_and_its_refusal_keeps_its_code() {
        let net = Net::new(|| 0.0);
        let (api, seen) = fake(409, r#"{"error":"side_chosen"}"#);
        let r = act(&net, &api, Some("s"), Some("t"), "side", &json!({ "side": "keepers" }));
        assert_eq!(r, json!({ "error": "side_chosen", "status": 409 }));
        let req = seen.lock().unwrap()[0].to_ascii_lowercase();
        assert!(req.starts_with("post /api/event/side "), "{req}");
        assert!(req.contains("content-type: application/json"));
        assert!(req.contains("authorization: bearer s"));
        assert!(req.contains("x-app-token: t"));
        assert!(req.contains("x-d2pfx-client: app"));
        assert!(req.contains(r#"{"side":"keepers"}"#));
        // a build without the app token still sends the move, without the header
        let (api, seen) = fake(200, r#"{"side":"keepers","mine":1}"#);
        let r = act(&net, &api, Some("s"), None, "side", &json!({ "side": "keepers" }));
        assert_eq!(r["ok"], json!(true));
        assert_eq!(r["side"], json!("keepers"));
        let req = seen.lock().unwrap()[0].to_ascii_lowercase();
        assert!(!req.contains("x-app-token"));
    }

    #[test]
    fn an_unknown_move_a_bad_body_or_no_session_is_not_sent() {
        let net = Net::new(|| 0.0);
        let (api, seen) = fake(200, r#"{}"#);
        let body = json!({ "side": "keepers" });
        assert_eq!(act(&net, &api, Some("s"), Some("t"), "fly", &body), json!({ "error": "bad" }));
        assert_eq!(act(&net, &api, None, Some("t"), "side", &body), json!({ "error": "signin" }));
        assert_eq!(act(&net, &api, Some("s"), Some("t"), "side", &json!("keepers")), json!({ "error": "bad" }));
        let big = json!({ "note": "x".repeat(MAX_BODY) });
        assert_eq!(act(&net, &api, Some("s"), Some("t"), "score", &big), json!({ "error": "bad" }));
        assert!(seen.lock().unwrap().is_empty());
    }

    #[test]
    fn the_workers_own_limits_and_refusals_are_named() {
        let net = Net::new(|| 0.0);
        let body = json!({ "itemId": "x" });
        let (api, _) = fake(429, r#"{"error":"slow down"}"#);
        assert_eq!(act(&net, &api, Some("s"), None, "vote", &body), json!({ "error": "slow" }));
        let (api, _) = fake(401, r#"{"error":"no session"}"#);
        assert_eq!(act(&net, &api, Some("s"), None, "vote", &body), json!({ "error": "signin" }));
        let (api, _) = fake(403, r#"{"error":"account_too_new","days":3}"#);
        assert_eq!(
            act(&net, &api, Some("s"), None, "side", &body),
            json!({ "error": "account_too_new", "status": 403 })
        );
        // a status without a code the window could read is just offline
        let (api, _) = fake(500, r#"{"error":"Internal mistake"}"#);
        assert_eq!(act(&net, &api, Some("s"), None, "seize", &body)["error"], json!("offline"));
    }
}
