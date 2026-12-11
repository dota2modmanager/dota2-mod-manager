//! The account's channels beyond likes and follows: the author names a person claims, their public
//! profile page and who may see what on it, the event badges (by hand, with a proof, or the event's
//! own), and the numbers (hours, installed mods) the profile shows when its owner chooses. The account lives on the catalog's account
//! service (catalog/social.rs); the numbers on the report worker, under a key the service hands out.
//!
//! Every call reaches the network off the lock. A refusal is the service's own error code, kept in
//! `code` beside the words, the way the community channels keep it.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use base64::Engine;
use serde_json::{json, Value};

use crate::i18n::t;
use crate::js::{string, truthy};
use crate::net_fetch::Net;
use crate::owner::{arg, Owner, R};
use crate::social::{Refused, Social};

pub const CHANNELS: &[&str] = &[
    "authors:list",
    "authors:mine",
    "authors:claim",
    "authors:unclaim",
    "authors:pending",
    "authors:decide",
    "people:mine",
    "people:save",
    "people:get",
    "badges:events",
    "badges:saveEvent",
    "badges:grant",
    "badges:revoke",
    "badges:setLevel",
    "badges:claimPumpkin",
    "badges:claimEvent",
    "profile:syncStats",
    "profile:readStats",
];

/// The report worker the profile numbers go to, and the variable that points it elsewhere for a test.
pub const PROFILE_STATS_API: &str = "https://report.dota2modmanager.com";
const PROFILE_STATS_VAR: &str = "MM_PROFILE_STATS_URL";
const TIMEOUT_MS: u64 = 15_000;
const AVATAR_MAX: usize = 256 * 1024;
/// The numbers are pushed at most this often unless the caller insists.
const PUSH_EVERY_MS: f64 = 30.0 * 60.0 * 1000.0;
const DEVICE_FILE: &str = "profile-device";
const PUSHED_FILE: &str = "profile-stats-pushed";

/// The Halloween badge the pumpkin's key earns.
const PUMPKIN_EVENT: &str = "halloween-2026";
/// Set once the service has answered for the pumpkin badge in this run (given, or refused for good),
/// so that repeated profile visits do not ask again.
static PUMPKIN_SETTLED: AtomicBool = AtomicBool::new(false);

/// When the numbers were last pushed, in this run.
static LAST_PUSH: Mutex<Option<f64>> = Mutex::new(None);

pub fn handle(o: &Owner, channel: &str, args: &[Value]) -> Option<R> {
    CHANNELS.contains(&channel).then(|| {
        Ok(match answer(o, channel, args) {
            Ok(v) => v,
            Err(r) => json!({ "error": r.message, "code": r.code }),
        })
    })
}

fn plain(message: String) -> Refused {
    Refused { status: 0, code: None, message }
}

/// The service's address and client, and the network client for the calls that need no session.
fn service(o: &Owner) -> Result<(String, Arc<Social>, Arc<Net>), Refused> {
    match crate::owner_social::service(o) {
        (Some(api), social) => Ok((api, social, o.core().net.clone())),
        (None, _) => Err(plain(t("Аккаунт каталога пока выключен", &[]))),
    }
}

/// An answer's body as the service sends it: JSON, and for a refusal its `error` code.
fn read(status: u16, body: &[u8]) -> Result<Value, Refused> {
    let v: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    if (200..300).contains(&status) {
        return Ok(v);
    }
    let code = v.get("error").and_then(Value::as_str).unwrap_or("").to_string();
    let message = t("Сервис каталога ответил {0} {1}", &[json!(status), json!(code)]);
    Err(Refused { status, code: Some(code), message })
}

/// A call that needs no session: the lists everybody may read.
fn public(net: &Net, api: &str, path: &str) -> Result<Value, Refused> {
    let (status, body) =
        net.direct("GET", &format!("{api}/{path}"), &[], None, TIMEOUT_MS).map_err(|e| plain(e.message))?;
    read(status, &body)
}

fn enc(s: &str) -> String {
    url::form_urlencoded::byte_serialize(s.as_bytes()).collect()
}

fn answer(o: &Owner, channel: &str, args: &[Value]) -> Result<Value, Refused> {
    if channel == "profile:readStats" {
        return read_stats(o, &string(&arg(args, 0)));
    }
    let (api, social, net) = service(o)?;
    let call = |method: &str, path: &str, body: Option<Value>| social.request(&api, method, path, body.as_ref());
    match channel {
        "authors:list" => public(&net, &api, "api/authors"),
        "authors:mine" => call("GET", "api/authors/mine", None),
        "authors:claim" => call("POST", "api/authors/claim", Some(json!({ "name": string(&arg(args, 0)) }))),
        "authors:unclaim" => call("DELETE", &format!("api/authors/claim?name={}", enc(&string(&arg(args, 0)))), None),
        "authors:pending" => call("GET", "api/authors/claims", None),
        "authors:decide" => {
            let mut body = json!({ "name": string(&arg(args, 0)), "approve": arg(args, 1) == Value::Bool(true) });
            let reason = string(&arg(args, 2));
            if !crate::js::trim(&reason).is_empty() {
                body["reason"] = json!(reason);
            }
            call("POST", "api/authors/claims/decide", Some(body))
        }
        "people:mine" => call("GET", "api/people/me", None),
        "people:save" => call("PUT", "api/people/me", Some(arg(args, 0))),
        "people:get" => person(&net, &api, &string(&arg(args, 0))),
        "badges:events" => public(&net, &api, "api/badges/events"),
        "badges:saveEvent" => call("PUT", "api/badges/events", Some(arg(args, 0))),
        "badges:grant" => {
            call("POST", "api/badges/grant", Some(grant_body(&arg(args, 0), &arg(args, 1), &arg(args, 2))))
        }
        "badges:revoke" => call("DELETE", &revoke_path(&arg(args, 0), &arg(args, 1)), None),
        "badges:setLevel" => {
            call("POST", "api/badges/level", Some(level_body(&arg(args, 0), &arg(args, 1), &arg(args, 2))))
        }
        "badges:claimPumpkin" => claim_pumpkin(o, &api, &social),
        // an event's own badge: the service asks the event Worker what this account earned
        "badges:claimEvent" => call("POST", "api/badges/claim", Some(json!({ "event": string(&arg(args, 0)) }))),
        "profile:syncStats" => sync_stats(o, &api, &social, truthy(&arg(args, 0))),
        other => Err(plain(format!("no handler for {other}"))),
    }
}

/// The key this install spent and its name for the pumpkin worker, when both are on record.
fn pumpkin_proof(o: &Owner) -> Option<(String, String)> {
    // one lock of the core, dropped before anything else asks for it
    let core = o.core();
    let text = |k: &str| core.settings.get(k).and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string);
    text("bloodKey").zip(text("pumpkinInstall"))
}

fn claim_body(key: &str, install: &str) -> Value {
    json!({ "event": PUMPKIN_EVENT, "key": key, "install": install })
}

/// Ask the service for the Halloween badge this install's key earned. Quiet by design: no key, or an
/// answer already had in this run, is `skipped`; a refusal that cannot change (the proof is used or
/// rejected) is not asked again either.
fn claim_pumpkin(o: &Owner, api: &str, social: &Social) -> Result<Value, Refused> {
    if PUMPKIN_SETTLED.load(Ordering::Relaxed) {
        return Ok(json!({ "skipped": true }));
    }
    let Some((key, install)) = pumpkin_proof(o) else {
        return Ok(json!({ "skipped": true }));
    };
    match social.request(api, "POST", "api/badges/claim", Some(&claim_body(&key, &install))) {
        Ok(v) => {
            PUMPKIN_SETTLED.store(true, Ordering::Relaxed);
            Ok(v)
        }
        Err(r) => {
            if matches!(r.code.as_deref(), Some("proof_used" | "proof_rejected")) {
                PUMPKIN_SETTLED.store(true, Ordering::Relaxed);
            }
            Err(r)
        }
    }
}

/// A person's public profile, by handle or by an author name; their picture comes along as a data URI.
fn person(net: &Net, api: &str, who: &str) -> Result<Value, Refused> {
    let by_author = || public(net, api, &format!("api/people?author={}", enc(who)));
    let mut v = if crate::social::is_handle(who) {
        match public(net, api, &format!("api/people/{who}")) {
            Err(r) if r.status == 404 => by_author()?,
            other => other?,
        }
    } else {
        by_author()?
    };
    if let Some(p) = v.get_mut("profile").and_then(Value::as_object_mut) {
        let path = p.get("avatar").and_then(Value::as_str).unwrap_or("").to_string();
        p.insert("avatar".into(), avatar_of(net, api, &path));
    }
    Ok(v)
}

/// `/api/people/<handle>/avatar` on the service as a data URI, when it is a picture of a sane size.
fn avatar_of(net: &Net, api: &str, path: &str) -> Value {
    let ok =
        path.strip_prefix("/api/people/").and_then(|r| r.strip_suffix("/avatar")).is_some_and(crate::social::is_handle);
    if !ok {
        return Value::Null;
    }
    match net.direct_typed("GET", &format!("{api}{path}"), &[], None, TIMEOUT_MS) {
        Ok((200, Some(kind), body)) if body.len() <= AVATAR_MAX && !body.is_empty() => {
            let kind = kind.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
            let image = kind.strip_prefix("image/").is_some_and(|k| {
                !k.is_empty() && k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'+' || b == b'-')
            });
            if image {
                let data = base64::engine::general_purpose::STANDARD.encode(body);
                json!(format!("data:{kind};base64,{data}"))
            } else {
                Value::Null
            }
        }
        _ => Value::Null,
    }
}

/// The numbers store's address: the test variable when it is acceptable, else the production one.
fn stats_base(o: &Owner) -> String {
    crate::owner_social::env_base(o, PROFILE_STATS_VAR).unwrap_or_else(|| PROFILE_STATS_API.to_string())
}

fn read_stats(o: &Owner, id: &str) -> Result<Value, Refused> {
    if id.len() != 24 || !id.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
        return Ok(Value::Null);
    }
    let net = o.core().net.clone();
    let url = format!("{}/profile-stats/{id}", stats_base(o));
    match net.direct("GET", &url, &[], None, TIMEOUT_MS) {
        Ok((200, body)) => {
            let v: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
            let n = |k: &str| v.get(k).and_then(Value::as_f64).filter(|n| n.is_finite() && *n >= 0.0);
            Ok(match (n("hours"), n("installed")) {
                (Some(hours), Some(installed)) => {
                    json!({ "hours": hours, "installed": installed, "at": v.get("at").cloned().unwrap_or(Value::Null) })
                }
                _ => Value::Null,
            })
        }
        Ok(_) => Ok(Value::Null),
        Err(e) => Err(plain(e.message)),
    }
}

/// This install's id on the numbers store: random, made once, kept in userData.
fn device_id(dir: &std::path::Path) -> String {
    let file = dir.join(DEVICE_FILE);
    let ok =
        |s: &str| (16..=32).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    if let Some(id) = std::fs::read_to_string(&file).ok().map(|s| s.trim().to_string()).filter(|s| ok(s)) {
        return id;
    }
    let id = uuid::Uuid::new_v4().simple().to_string();
    let _ = std::fs::write(&file, &id);
    id
}

fn stats_call(net: &Net, method: &str, url: &str, key: &str, body: Option<&Value>) -> Result<Value, Refused> {
    let auth = format!("Bearer {key}");
    let mut headers = vec![("Authorization", auth.as_str())];
    let payload = body.map(|b| b.to_string().into_bytes());
    if payload.is_some() {
        headers.push(("Content-Type", "application/json"));
    }
    let (status, answer) =
        net.direct(method, url, &headers, payload.as_deref(), TIMEOUT_MS).map_err(|e| plain(e.message))?;
    read(status, &answer)
}

/// Put the numbers where the profile reads them, or take them down, as the person chose.
fn sync_stats(o: &Owner, api: &str, social: &Social, force: bool) -> Result<Value, Refused> {
    let me = social.request(api, "GET", "api/people/me", None)?;
    let choice = &me["choice"];
    let key = me.get("statsKey").and_then(Value::as_str).unwrap_or("").to_string();
    let stats_id = me.get("statsId").cloned().unwrap_or(Value::Null);
    // one lock of the core at a time: two guards in one expression wait on each other for good
    let (net, dir) = {
        let core = o.core();
        (core.net.clone(), core.user_data.clone())
    };
    let now = (o.opts.now)();
    let base = stats_base(o);
    let shown = choice["visibility"] == "public" && choice["show"]["stats"] == Value::Bool(true);
    let pushed_file = dir.join(PUSHED_FILE);
    let skipped =
        || json!({ "status": "skipped", "pushed": false, "removed": false, "skipped": true, "statsId": stats_id });

    if shown && !key.is_empty() {
        let last = *LAST_PUSH.lock().unwrap_or_else(|e| e.into_inner());
        if !force && last.is_some_and(|at| now - at < PUSH_EVERY_MS) {
            return Ok(skipped());
        }
        let snap = crate::usage_stats::snapshot(&dir);
        let number =
            |k: &str| snap.get(k).and_then(Value::as_f64).filter(|n| n.is_finite() && *n >= 0.0).unwrap_or(0.0);
        let body = json!({
            "device": device_id(&dir),
            "hours": (number("playedHours") * 10.0).round() / 10.0,
            "installed": number("installs").round() as u64,
        });
        stats_call(&net, "PUT", &format!("{base}/profile-stats"), &key, Some(&body))?;
        *LAST_PUSH.lock().unwrap_or_else(|e| e.into_inner()) = Some(now);
        if let Some(id) = stats_id.as_str() {
            let _ = std::fs::write(&pushed_file, id);
        }
        return Ok(
            json!({ "status": "pushed", "pushed": true, "removed": false, "skipped": false, "statsId": stats_id }),
        );
    }

    // not shown (any more): take down what was put up, once
    if pushed_file.exists() {
        if !key.is_empty() {
            match stats_call(&net, "DELETE", &format!("{base}/profile-stats"), &key, None) {
                // already gone is as good as deleted
                Err(r) if r.status != 404 => return Err(r),
                _ => {}
            }
        }
        let _ = std::fs::remove_file(&pushed_file);
        *LAST_PUSH.lock().unwrap_or_else(|e| e.into_inner()) = None;
        return Ok(
            json!({ "status": "removed", "pushed": false, "removed": true, "skipped": false, "statsId": stats_id }),
        );
    }
    Ok(skipped())
}

/// The targets a moderator named (ids, authors, handles), the empty lists left out.
fn with_targets(mut body: Value, targets: &Value) -> Value {
    for key in ["ids", "authors", "handles"] {
        if let Some(list) = targets.get(key).and_then(Value::as_array).filter(|l| !l.is_empty()) {
            body[key] = json!(list);
        }
    }
    body
}

fn grant_body(event: &Value, targets: &Value, tier: &Value) -> Value {
    let mut body = with_targets(json!({ "event": string(event) }), targets);
    if let Some(t) = tier.as_u64().filter(|t| *t > 0) {
        body["tier"] = json!(t);
    }
    body
}

fn level_body(badge: &Value, tier: &Value, targets: &Value) -> Value {
    with_targets(json!({ "badge": string(badge), "tier": tier.as_u64().unwrap_or(0) }), targets)
}

fn revoke_path(event: &Value, target: &Value) -> String {
    let mut path = format!("api/badges/grant?event={}", enc(&string(event)));
    for key in ["id", "handle", "author"] {
        if let Some(v) = target.get(key).and_then(Value::as_str) {
            path.push_str(&format!("&{key}={}", enc(v)));
        }
    }
    path
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_grant_carries_its_targets_and_a_level_only_when_there_is_one() {
        let who = json!({ "ids": [], "handles": ["abc"], "authors": ["A B"] });
        assert_eq!(
            grant_body(&json!("verified"), &who, &json!(null)),
            json!({ "event": "verified", "handles": ["abc"], "authors": ["A B"] })
        );
        assert_eq!(grant_body(&json!("x"), &who, &json!(2))["tier"], json!(2));
        assert_eq!(level_body(&json!("reach"), &json!(0), &who)["tier"], json!(0));
    }

    #[test]
    fn a_revoke_names_its_person_in_the_address() {
        assert_eq!(
            revoke_path(&json!("verified"), &json!({ "handle": "abc" })),
            "api/badges/grant?event=verified&handle=abc"
        );
        assert!(revoke_path(&json!("verified"), &json!({ "author": "A B" })).contains("&author=A+B"));
    }

    #[test]
    fn the_services_refusal_keeps_its_code() {
        let r = read(403, br#"{"error":"not_a_moderator"}"#).unwrap_err();
        assert_eq!((r.status, r.code.as_deref()), (403, Some("not_a_moderator")));
        assert_eq!(read(200, br#"{"ok":true}"#).unwrap(), json!({ "ok": true }));
        assert_eq!(read(500, b"oops").unwrap_err().code.as_deref(), Some(""));
    }

    #[test]
    fn the_claim_carries_the_event_the_key_and_the_install() {
        assert_eq!(claim_body("k1", "abc"), json!({ "event": "halloween-2026", "key": "k1", "install": "abc" }));
    }

    #[test]
    fn a_refusal_that_cannot_change_is_not_asked_again() {
        let r = read(409, br#"{"error":"proof_used"}"#).unwrap_err();
        assert!(matches!(r.code.as_deref(), Some("proof_used" | "proof_rejected")));
        let r = read(502, br#"{"error":"proof_unavailable"}"#).unwrap_err();
        assert!(!matches!(r.code.as_deref(), Some("proof_used" | "proof_rejected")));
    }

    #[test]
    fn a_device_id_is_made_once_and_kept() {
        let dir = std::env::temp_dir().join(format!("mm-account-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        let id = device_id(&dir);
        assert_eq!(id.len(), 32);
        assert_eq!(device_id(&dir), id);
        std::fs::write(dir.join(DEVICE_FILE), "NOT HEX").unwrap();
        assert_ne!(device_id(&dir), "NOT HEX");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn only_a_services_own_avatar_path_is_fetched() {
        let net = Net::new(|| 0.0);
        for bad in ["", "https://evil.example/a.png", "/api/people/ABC/avatar", "/api/people/abc0123xyz/avatar/x"] {
            assert_eq!(avatar_of(&net, "http://127.0.0.1:1", bad), Value::Null);
        }
    }
}
