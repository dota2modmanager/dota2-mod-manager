//! The account's channels beyond likes and follows: the author names a person claims, their public
//! profile page and who may see what on it, the event badges (by hand, with a proof, or the event's
//! own), and the numbers (hours, installed mods) the profile shows when its owner chooses. The account lives on the catalog's account
//! service (catalog/social.rs); the numbers on the report worker, under a key the service hands out.
//!
//! Every call reaches the network off the lock. A refusal is the service's own error code, kept in
//! `code` beside the words, the way the community channels keep it. What the service answers is
//! kept (catalog/service_kept.rs): opening mods and profiles again is not a call each time.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use base64::Engine;
use serde_json::{json, Value};

use crate::i18n::t;
use crate::js::{string, truthy};
use crate::net_fetch::Net;
use crate::owner::{arg, Owner, R};
use crate::service_kept::{person_key, MINE_PAGE, PERSON};
use crate::social::{read, Refused, Social};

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
const HOUR_MS: f64 = 60.0 * 60.0 * 1000.0;
/// How long each answer serves. The lists change when a moderator acts; a person's page, or that
/// there is none, may be a day old in a mod's window.
const LISTS_TTL_MS: f64 = 6.0 * HOUR_MS;
const PERSON_TTL_MS: f64 = 24.0 * HOUR_MS;
/// A page whose picture did not come is asked again sooner.
const NO_PICTURE_TTL_MS: f64 = 10.0 * 60.0 * 1000.0;
/// The person's own page and claims: what they change here is asked again at once.
const MINE_TTL_MS: f64 = 30.0 * 60.0 * 1000.0;
/// How often an event's own badge is asked for.
const CLAIM_TTL_MS: f64 = HOUR_MS;
const AUTHORS: &str = "authors";
const EVENTS: &str = "badge-events";
/// Which names are the person's, and whether they moderate: the profile's tabs are drawn by it.
const MINE_NAMES: &str = "mine-names";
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
    Refused { message, ..Refused::default() }
}

/// The service's address and its client.
fn service(o: &Owner) -> Result<(String, Arc<Social>), Refused> {
    match crate::owner_social::service(o) {
        (Some(api), social) => Ok((api, social)),
        (None, _) => Err(plain(t("Аккаунт каталога пока выключен", &[]))),
    }
}

fn enc(s: &str) -> String {
    url::form_urlencoded::byte_serialize(s.as_bytes()).collect()
}

fn answer(o: &Owner, channel: &str, args: &[Value]) -> Result<Value, Refused> {
    if channel == "profile:readStats" {
        return read_stats(o, &string(&arg(args, 0)));
    }
    let (api, social) = service(o)?;
    let call = |method: &str, path: &str, body: Option<Value>| social.request(&api, method, path, body.as_ref());
    let list = |key: &str, path: &str| {
        social.kept_or(&api, key, false, &|| Ok((social.public(&api, path)?, LISTS_TTL_MS))).any()
    };
    match channel {
        "authors:list" => authors(&social, &api),
        "authors:mine" => {
            social.mine(&api, MINE_NAMES, "api/authors/mine", MINE_TTL_MS, false, &Value::clone).any()
        }
        "authors:claim" => {
            let v = call("POST", "api/authors/claim", Some(json!({ "name": string(&arg(args, 0)) })))?;
            names_changed(&social);
            Ok(v)
        }
        "authors:unclaim" => {
            let v = call("DELETE", &format!("api/authors/claim?name={}", enc(&string(&arg(args, 0)))), None)?;
            names_changed(&social);
            Ok(v)
        }
        "authors:pending" => call("GET", "api/authors/claims", None),
        "authors:decide" => {
            let mut body = json!({ "name": string(&arg(args, 0)), "approve": arg(args, 1) == Value::Bool(true) });
            let reason = string(&arg(args, 2));
            if !crate::js::trim(&reason).is_empty() {
                body["reason"] = json!(reason);
            }
            let v = call("POST", "api/authors/claims/decide", Some(body))?;
            names_changed(&social);
            social.outdate(&person_key(&string(&arg(args, 0))));
            Ok(v)
        }
        "people:mine" => my_page(&social, &api),
        "people:save" => {
            let v = call("PUT", "api/people/me", Some(arg(args, 0)))?;
            my_page_changed(o, &api, &social);
            Ok(v)
        }
        "people:get" => person(&social, &api, &string(&arg(args, 0))),
        "badges:events" => list(EVENTS, "api/badges/events"),
        "badges:saveEvent" => {
            let v = call("PUT", "api/badges/events", Some(arg(args, 0)))?;
            social.outdate(EVENTS);
            Ok(v)
        }
        "badges:grant" => {
            let v = call("POST", "api/badges/grant", Some(grant_body(&arg(args, 0), &arg(args, 1), &arg(args, 2))))?;
            badges_changed(&social);
            Ok(v)
        }
        "badges:revoke" => {
            let v = call("DELETE", &revoke_path(&arg(args, 0), &arg(args, 1)), None)?;
            badges_changed(&social);
            Ok(v)
        }
        "badges:setLevel" => {
            let v = call("POST", "api/badges/level", Some(level_body(&arg(args, 0), &arg(args, 1), &arg(args, 2))))?;
            badges_changed(&social);
            Ok(v)
        }
        "badges:claimPumpkin" => {
            let v = claim_pumpkin(o, &api, &social)?;
            if granted(&v) {
                my_page_changed(o, &api, &social);
            }
            Ok(v)
        }
        // an event's own badge: the service asks the event Worker what this account earned
        "badges:claimEvent" => {
            let v = claim_event(&social, &api, &string(&arg(args, 0)))?;
            if granted(&v) {
                my_page_changed(o, &api, &social);
            }
            Ok(v)
        }
        "profile:syncStats" => sync_stats(o, &api, &social, truthy(&arg(args, 0))),
        other => Err(plain(format!("no handler for {other}"))),
    }
}

/// The signed-in person's own page, with the key their numbers are written with.
fn my_page(social: &Social, api: &str) -> Result<Value, Refused> {
    social.mine(api, MINE_PAGE, "api/people/me", MINE_TTL_MS, false, &Value::clone).any()
}

/// The person's page is another one now: theirs, and the public one by each of their names.
fn my_page_changed(o: &Owner, api: &str, social: &Social) {
    let account = o.core().settings.get("account").cloned().unwrap_or(Value::Null);
    let names = social.last(api, MINE_NAMES).unwrap_or(Value::Null);
    let claims = names["claims"].as_array().into_iter().flatten().map(|c| &c["author"]);
    let known = account["authors"].as_array().into_iter().flatten().chain([&account["handle"]]);
    for who in claims.chain(known).filter_map(Value::as_str) {
        social.outdate(&person_key(who));
    }
    social.outdate(MINE_PAGE);
}

/// Somebody's name was claimed, given up or decided on.
fn names_changed(social: &Social) {
    for key in [MINE_NAMES, MINE_PAGE, AUTHORS] {
        social.outdate(key);
    }
}

/// A moderator gave or took a badge: the targets are named in several ways, so every page goes.
fn badges_changed(social: &Social) {
    for key in [PERSON, MINE_PAGE, EVENTS] {
        social.outdate(key);
    }
}

fn granted(v: &Value) -> bool {
    v.get("granted").and_then(Value::as_u64).is_some_and(|n| n > 0)
}

/// An event's own badge: the service asks the event Worker what this account earned. Every visit
/// to the profile asks for it, so an answer, a no as well, serves for an hour and is `skipped`.
fn claim_event(social: &Social, api: &str, event: &str) -> Result<Value, Refused> {
    let asked = std::cell::Cell::new(false);
    let got = social.kept_or(api, &format!("mine-badge-{event}"), false, &|| {
        asked.set(true);
        match social.request(api, "POST", "api/badges/claim", Some(&json!({ "event": event }))) {
            Err(r) if r.status < 500 && r.code.as_deref().is_some_and(|c| !c.is_empty()) => {
                Ok((json!({ "error": r.message, "code": r.code }), CLAIM_TTL_MS))
            }
            other => Ok((other?, CLAIM_TTL_MS)),
        }
    });
    match got {
        crate::social::Got { why: Some(r), .. } => Err(r),
        crate::social::Got { value: Some(v), .. } if asked.get() => Ok(v),
        _ => Ok(json!({ "skipped": true })),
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

/// A person's public profile, by handle or by an author name, with their picture as a data URI;
/// `profile` is null for an author without an account, which is an answer to keep like any other.
fn person(social: &Social, api: &str, who: &str) -> Result<Value, Refused> {
    social.kept_or(api, &person_key(who), false, &|| ask_person(social, api, who)).any()
}

/// The names whose owners are known.
fn authors(social: &Social, api: &str) -> Result<Value, Refused> {
    social.kept_or(api, AUTHORS, false, &|| Ok((social.public(api, "api/authors")?, LISTS_TTL_MS))).any()
}

/// Whether a name is on that list. A list that cannot be had rules nobody out.
fn is_author(social: &Social, api: &str, who: &str) -> bool {
    let list = authors(social, api).unwrap_or(Value::Null);
    list["authors"].as_array().is_none_or(|names| {
        names.iter().filter_map(Value::as_str).any(|n| n.trim().eq_ignore_ascii_case(who.trim()))
    })
}

fn ask_person(social: &Social, api: &str, who: &str) -> Result<(Value, f64), Refused> {
    let nobody = |r: Refused| if r.status == 404 { Ok(json!({ "profile": null })) } else { Err(r) };
    let changed = social.is_outdated(api, &person_key(who));
    let by_author = || {
        // most mods are by people without an account here: the list says so without a call for each
        if !changed && !is_author(social, api, who) {
            return Ok(json!({ "profile": null }));
        }
        social.public_or(api, &format!("api/people?author={}", enc(who)), changed).or_else(nobody)
    };
    let mut v = if crate::social::is_handle(who) {
        match social.public_or(api, &format!("api/people/{who}"), changed) {
            Err(r) if r.status == 404 => by_author()?,
            other => other?,
        }
    } else {
        by_author()?
    };
    let mut ttl = PERSON_TTL_MS;
    if let Some(p) = v.get_mut("profile").and_then(Value::as_object_mut) {
        let path = p.get("avatar").and_then(Value::as_str).unwrap_or("").to_string();
        let picture = avatar_of(social, api, &path, changed).unwrap_or_else(|_| {
            ttl = NO_PICTURE_TTL_MS;
            Value::Null
        });
        p.insert("avatar".into(), picture);
    }
    Ok((v, ttl))
}

/// `/api/people/<handle>/avatar` on the service as a data URI, null when there is none or it is
/// not a picture of a sane size; an error when it could not be asked.
fn avatar_of(social: &Social, api: &str, path: &str, changed: bool) -> Result<Value, Refused> {
    let ok =
        path.strip_prefix("/api/people/").and_then(|r| r.strip_suffix("/avatar")).is_some_and(crate::social::is_handle);
    if !ok {
        return Ok(Value::Null);
    }
    let a = social.shared_file(api, path.trim_start_matches('/'), changed)?;
    Ok(match (a.status, a.kind, a.body) {
        (200, Some(kind), body) if body.len() <= AVATAR_MAX && !body.is_empty() => {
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
    })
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
    let me = my_page(social, api)?;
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
        let dir = std::env::temp_dir().join(format!("mm-account-{}", uuid::Uuid::new_v4().simple()));
        let social = Social::new(&dir, Arc::new(Net::new(|| 0.0)), Box::new(|| 0.0), Box::new(|_| {}));
        for bad in ["", "https://evil.example/a.png", "/api/people/ABC/avatar", "/api/people/abc0123xyz/avatar/x"] {
            assert_eq!(avatar_of(&social, "http://127.0.0.1:1", bad, false), Ok(Value::Null));
        }
    }

    /// A service with one author, Alice, and nobody else.
    fn alices() -> (String, Arc<Mutex<Vec<String>>>) {
        crate::social::tests::serve(|req| {
            let json = "Content-Type: application/json\r\n".to_string();
            let path = req.split(' ').nth(1).unwrap_or("");
            match path {
                "/api/people?author=Alice" => (
                    200,
                    json,
                    json!({ "profile": { "handle": "abc0123xyz", "avatar": "/api/people/abc0123xyz/avatar" } }).to_string(),
                ),
                "/api/people/abc0123xyz/avatar" => (200, "Content-Type: image/png\r\n".into(), "png".into()),
                "/api/authors" => (200, json, json!({ "authors": ["alice"] }).to_string()),
                "/api/presets" => (200, json, json!({ "presets": [] }).to_string()),
                "/api/counts" | "/api/social" | "/api/presets/mine" => (200, json, "{}".into()),
                "/api/badges/claim" => (403, json, r#"{"error":"not_earned"}"#.into()),
                "/api/authors/mine" => (200, json, json!({ "claims": [], "moderator": true }).to_string()),
                _ => (404, json, r#"{"error":"not_found"}"#.into()),
            }
        })
    }

    #[test]
    fn two_starts_and_ten_mods_of_one_author_are_five_calls() {
        use crate::social::tests::{run, NOW};
        let (api, asked) = alices();
        let dir = std::env::temp_dir().join(format!("mm-account-{}", uuid::Uuid::new_v4().simple()));
        let now = Arc::new(Mutex::new(NOW));
        for _start in 0..2 {
            let social = run(&dir, &now);
            social.snapshot(Some(&api), false);
            for _mod in 0..10 {
                let v = person(&social, &api, "Alice").unwrap();
                assert_eq!(v["profile"]["avatar"], "data:image/png;base64,cG5n");
            }
            let com = crate::community_presets::CommunityPresets::new(&dir);
            for _visit in 0..3 {
                assert_eq!(com.refresh(&social, &api, false, &mut |_| {}).1, None);
            }
            *now.lock().unwrap() += 10.0 * 60_000.0;
        }
        assert_eq!(
            *asked.lock().unwrap(),
            [
                "GET /api/counts",
                "GET /api/authors",
                "GET /api/people?author=Alice",
                "GET /api/people/abc0123xyz/avatar",
                "GET /api/presets"
            ]
        );
        // a name that is not on the list has no page, and that costs no call
        asked.lock().unwrap().clear();
        let social = run(&dir, &now);
        for _ in 0..3 {
            assert_eq!(person(&social, &api, "Nobody").unwrap()["profile"], Value::Null);
        }
        assert_eq!(asked.lock().unwrap().len(), 0);
        // a page changed here is asked again by its name, on the list or not
        social.outdate(&person_key("Nobody"));
        assert_eq!(person(&social, &api, "Nobody").unwrap()["profile"], Value::Null);
        assert_eq!(*asked.lock().unwrap(), ["GET /api/people?author=Nobody"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_role_is_known_while_the_service_rests_and_a_badge_is_claimed_once_an_hour() {
        use crate::social::tests::{run, NOW};
        let (api, asked) = alices();
        let dir = std::env::temp_dir().join(format!("mm-account-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("cloud-session"), "s".repeat(43)).unwrap();
        let now = Arc::new(Mutex::new(NOW));
        let social = run(&dir, &now);
        let names = |s: &Social| s.mine(&api, MINE_NAMES, "api/authors/mine", MINE_TTL_MS, false, &Value::clone).any();
        assert_eq!(names(&social).unwrap()["moderator"], true);
        assert_eq!(claim_event(&social, &api, "season-2-road").unwrap()["code"], "not_earned");
        assert_eq!(claim_event(&social, &api, "season-2-road").unwrap()["skipped"], true);
        assert_eq!(asked.lock().unwrap().len(), 2);

        // a claim just made has outdated it, the service is out of requests, the app starts again
        names_changed(&social);
        let (spent, _) = crate::social::tests::serve(|_| (429, String::new(), "error code: 1027".into()));
        let file = dir.join("catalog-service").join(format!("{MINE_NAMES}.json"));
        std::fs::write(&file, std::fs::read_to_string(&file).unwrap().replace(&api, &spent)).unwrap();
        let social = run(&dir, &now);
        let got = social.mine(&spent, MINE_NAMES, "api/authors/mine", MINE_TTL_MS, false, &Value::clone);
        assert!(got.why.is_some_and(|r| r.resting));
        assert_eq!(got.value.unwrap()["moderator"], true);
        assert!(social.signed_in());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
