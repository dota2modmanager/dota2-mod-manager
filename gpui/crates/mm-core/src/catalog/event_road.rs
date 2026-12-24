//! The event's road: one count of the catalog mods everybody downloaded from the app while the
//! event runs, kept by the event's Worker (d2pfx-event, the same one the gift's key comes from).
//!
//! GET /event/downloads is public and cached by the Worker for half a minute: the count, the last
//! downloads as {n, m, c, t} (who, which mod, its category, when), the marks and the event's dates.
//! POST /event/download adds one mod for the signed-in account: the d2pfx-api session as a Bearer,
//! the build's app token, X-D2PFX-Client: app. A user and a mod count once, however often the mod
//! is installed again. A hit that fails is dropped: nothing here ever fails an install.

use serde_json::{json, Value};

use crate::net_fetch::Net;

const TIMEOUT_MS: u64 = 8_000;
const MAX_FEED: usize = 50;
const MAX_KEY: usize = 400;

/// The road as the window draws it, or `{error}`: the count, the last downloads and the dates.
pub fn road(net: &Net, api: &str) -> Value {
    let url = format!("{api}/event/downloads");
    let res = net.shared(&url, false, || net.direct_answer("GET", &url, &[], None, TIMEOUT_MS));
    let (status, bytes) = match res {
        Ok(a) => (a.status, a.body),
        Err(e) => return json!({ "error": "offline", "detail": e.message }),
    };
    if status != 200 {
        return json!({ "error": "offline", "detail": format!("HTTP {status}") });
    }
    let v: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    let Some(downloads) = v.get("downloads").and_then(Value::as_f64).filter(|n| n.is_finite() && *n >= 0.0) else {
        return json!({ "error": "broken" });
    };
    let text = |e: &Value, k: &str| e.get(k).and_then(Value::as_str).map(|s| s.chars().take(120).collect::<String>());
    let feed: Vec<Value> = v
        .get("feed")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .take(MAX_FEED)
                .filter_map(|e| {
                    let t = e.get("t").and_then(Value::as_f64)?;
                    Some(json!({ "who": text(e, "n")?, "title": text(e, "m")?, "cat": text(e, "c").unwrap_or_default(), "at": t }))
                })
                .collect()
        })
        .unwrap_or_default();
    json!({
        "ok": true,
        "downloads": downloads.floor(),
        "feed": feed,
        "startsAt": v.get("startsAt").and_then(Value::as_str),
        "endsAt": v.get("endsAt").and_then(Value::as_str),
    })
}

/// One catalog mod downloaded by the signed-in account. `{counted, downloads}` from the Worker, or
/// `{error}`: signin (no session, or the Worker refused it), notoken (a build without the token),
/// slow, offline.
pub fn hit(net: &Net, api: &str, session: Option<&str>, app_token: Option<&str>, mod_key: &str) -> Value {
    let Some(session) = session else { return json!({ "error": "signin" }) };
    let Some(app_token) = app_token else { return json!({ "error": "notoken" }) };
    let key = mod_key.trim();
    if key.is_empty() || key.len() > MAX_KEY {
        return json!({ "error": "bad" });
    }
    let auth = format!("Bearer {session}");
    let body = json!({ "modKey": key }).to_string();
    let res = net.direct(
        "POST",
        &format!("{api}/event/download"),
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
        200 => json!({
            "ok": true,
            "counted": v.get("counted").and_then(Value::as_bool).unwrap_or(false),
            "downloads": v.get("downloads").and_then(Value::as_f64),
        }),
        401 | 403 => json!({ "error": "signin" }),
        429 => json!({ "error": "slow" }),
        _ => json!({ "error": "offline", "detail": format!("HTTP {status}") }),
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
    fn the_road_is_read_and_its_feed_kept_short_and_named() {
        let net = Net::new(|| 0.0);
        let (api, _) = fake(
            200,
            r#"{"downloads":5012.7,"feed":[{"n":"anna","m":"Frost Ward","c":"wards","t":1797000000000},{"m":"no name","t":1}],"milestones":[5000],"startsAt":"2026-12-11T15:00:00Z","endsAt":"2027-01-15T21:00:00Z"}"#,
        );
        let r = road(&net, &api);
        assert_eq!(r["ok"], json!(true));
        assert_eq!(r["downloads"], json!(5012.0));
        assert_eq!(r["feed"], json!([{ "who": "anna", "title": "Frost Ward", "cat": "wards", "at": 1797000000000.0 }]));
        assert_eq!(r["startsAt"], json!("2026-12-11T15:00:00Z"));
    }

    #[test]
    fn a_broken_or_missing_road_is_an_error_not_a_zero() {
        let net = Net::new(|| 0.0);
        let (api, _) = fake(200, r#"{"feed":[]}"#);
        assert_eq!(road(&net, &api), json!({ "error": "broken" }));
        let (api, _) = fake(503, r#"{}"#);
        assert_eq!(road(&net, &api)["error"], json!("offline"));
    }

    #[test]
    fn a_download_goes_up_as_the_app_with_the_session() {
        let net = Net::new(|| 0.0);
        let (api, seen) = fake(200, r#"{"counted":true,"downloads":12,"mine":1}"#);
        let r = hit(&net, &api, Some("sess"), Some("tok"), "wards/Frost Ward");
        assert_eq!(r, json!({ "ok": true, "counted": true, "downloads": 12.0 }));
        let req = seen.lock().unwrap()[0].to_ascii_lowercase();
        assert!(req.starts_with("post /event/download "), "{req}");
        assert!(req.contains("authorization: bearer sess"));
        assert!(req.contains("x-app-token: tok"));
        assert!(req.contains("x-d2pfx-client: app"));
        assert!(req.contains(r#"{"modkey":"wards/frost ward"}"#));
    }

    #[test]
    fn a_download_without_a_session_or_token_is_not_sent() {
        let net = Net::new(|| 0.0);
        let (api, seen) = fake(200, r#"{"counted":true}"#);
        assert_eq!(hit(&net, &api, None, Some("t"), "wards/x"), json!({ "error": "signin" }));
        assert_eq!(hit(&net, &api, Some("s"), None, "wards/x"), json!({ "error": "notoken" }));
        assert_eq!(hit(&net, &api, Some("s"), Some("t"), "  "), json!({ "error": "bad" }));
        assert!(seen.lock().unwrap().is_empty());
        let (api, _) = fake(403, r#"{"error":"forbidden"}"#);
        assert_eq!(hit(&net, &api, Some("s"), Some("t"), "wards/x"), json!({ "error": "signin" }));
        let (api, _) = fake(429, r#"{"error":"slow down"}"#);
        assert_eq!(hit(&net, &api, Some("s"), Some("t"), "wards/x"), json!({ "error": "slow" }));
    }
}
