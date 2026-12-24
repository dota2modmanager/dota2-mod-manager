//! Likes and follows, kept by the catalog's account service: a Cloudflare Worker the catalog's
//! author runs (d2pfx-api), the one the catalog site signs in through as well.
//!
//! Signing in goes through the browser like the plain Discord sign-in (discord_auth.rs), and comes
//! back to the same loopback page: the service answers with a session token of its own, kept in
//! `cloud-session` in userData. That token is all the app holds; the Discord token never reaches
//! it. A session lives 90 days on the service and is renewed while it is used.
//!
//! None of this runs until the signed remote config names the service (`cloud.api`): until then
//! sign-in is the plain one and the window shows no likes. A like the service refuses is not retried.
//!
//! Every call to the service, with the session or without, goes through `Social::send`, which keeps
//! away from it while it rests (service_rest.rs). What it answers is kept between starts
//! (service_kept.rs) and asked again only once it is old: `Social::kept_or`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};

use crate::discord_auth::{self, Endpoints};
use crate::i18n::t;
use crate::net_fetch::{Direct, Net};
use crate::service_kept::{self, Entry, Kept};
use crate::service_rest::{within, Rest};

/// The time in milliseconds, handed in so a test can set it.
pub type Clock = Box<dyn Fn() -> f64 + Send + Sync>;

const TIMEOUT_MS: u64 = 15_000;
const MINUTE_MS: f64 = 60_000.0;
const HOUR_MS: f64 = 60.0 * MINUTE_MS;
/// How long everyone's numbers, and one's own likes and follows, serve before they are asked again.
/// A like given here changes both at once.
const COUNTS_TTL_MS: f64 = HOUR_MS;
const MARKS_TTL_MS: f64 = HOUR_MS;
/// A call that failed is not repeated on its own sooner, and a refresh button asks no oftener.
const AGAIN_MS: f64 = MINUTE_MS;
const COUNTS: &str = "counts";
const MARKS: &str = "mine-marks";
/// The service's own limits (d2pfx-api MAX_MOD_KEY, MAX_AUTHOR).
pub const MAX_MOD_KEY: usize = 200;
pub const MAX_AUTHOR: usize = 64;
/// How many author names the account keeps.
pub const MAX_ACCOUNT_AUTHORS: usize = 20;
const TOKEN_FILE: &str = "cloud-session";

/// What can be marked: a mod by its counter key, or an author by name.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Like,
    Follow,
}

impl Kind {
    pub fn parse(s: &str) -> Option<Kind> {
        match s {
            "like" => Some(Kind::Like),
            "follow" => Some(Kind::Follow),
            _ => None,
        }
    }
    fn path(self) -> &'static str {
        match self {
            Kind::Like => "likes?mod=",
            Kind::Follow => "follows?author=",
        }
    }
    fn mine(self) -> &'static str {
        match self {
            Kind::Like => "likes",
            Kind::Follow => "follows",
        }
    }
    fn counts(self) -> &'static str {
        match self {
            Kind::Like => "likes",
            Kind::Follow => "followers",
        }
    }
    fn max(self) -> usize {
        match self {
            Kind::Like => MAX_MOD_KEY,
            Kind::Follow => MAX_AUTHOR,
        }
    }
}

/// The service's reason a sign-in failed (`d2pfx_err`), in words.
pub fn sign_in_error(code: &str) -> String {
    match code {
        "denied" => t("Вход отменён", &[]),
        "not_member" => t("Войти могут только участники сервера D2PFX в Discord", &[]),
        _ => t("Вход не удался ({0})", &[json!(crate::js::slice_utf16(code, 40))]),
    }
}

/// A session token as the service writes it: base64url, 40 to 64 characters.
fn is_token(s: &str) -> bool {
    (40..=64).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// A profile handle as the service writes it: ten of 0-9 and a-z.
pub fn is_handle(s: &str) -> bool {
    s.len() == 10 && s.bytes().all(|b| b.is_ascii_digit() || b.is_ascii_lowercase())
}

/// An address a test may point the app at instead of a service: the bare origin of an https URL,
/// or of an http one only when it is this machine (127.0.0.1, [::1], localhost). Anything else is None.
pub fn accept_base(raw: &str) -> Option<String> {
    let u = url::Url::parse(raw.trim()).ok()?;
    let loopback = match u.host()? {
        url::Host::Domain(d) => d.eq_ignore_ascii_case("localhost"),
        url::Host::Ipv4(a) => a.is_loopback(),
        url::Host::Ipv6(a) => a.is_loopback(),
    };
    let scheme = match u.scheme() {
        "https" => true,
        "http" => loopback,
        _ => false,
    };
    let bare = u.username().is_empty()
        && u.password().is_none()
        && u.path() == "/"
        && u.query().is_none()
        && u.fragment().is_none();
    (scheme && bare).then(|| u.origin().ascii_serialization())
}

/// A key or a name the service would take: trimmed, within its length, no control characters.
pub fn clean_name(raw: &str, max: usize) -> Option<String> {
    let s = raw.trim();
    (!s.is_empty() && s.chars().count() <= max && !s.chars().any(char::is_control)).then(|| s.to_string())
}

/// One number per key out of the service's answer; anything else dropped.
fn clean_counts(v: Option<&Value>) -> Value {
    let mut out = serde_json::Map::new();
    if let Some(m) = v.and_then(Value::as_object) {
        for (k, n) in m.iter().take(50_000) {
            if let Some(n) = n.as_f64().filter(|n| n.is_finite() && *n >= 0.0) {
                out.insert(k.clone(), json!(n));
            }
        }
    }
    Value::Object(out)
}

fn names(v: Option<&Value>, max: usize) -> Vec<Value> {
    v.and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).filter_map(|s| clean_name(s, max)).map(Value::from).collect())
        .unwrap_or_default()
}

/// A call the service or the network refused: the HTTP status (0 when it never answered), the
/// service's error code when it gave one, and the refusal in general words.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Refused {
    pub status: u16,
    pub code: Option<String>,
    pub message: String,
    /// the service is not to be asked for a while (service_rest.rs); the message says until when
    pub resting: bool,
}

/// An answer's body as the service sends it: JSON, and for a refusal its `error` code.
pub fn read(status: u16, body: &[u8]) -> Result<Value, Refused> {
    let v: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    if (200..300).contains(&status) {
        return Ok(v);
    }
    let code = v.get("error").and_then(Value::as_str).unwrap_or("").to_string();
    let message = t("Сервис каталога ответил {0} {1}", &[json!(status), json!(code)]);
    Err(Refused { status, code: Some(code), message, resting: false })
}

/// What there is to show: the answer, the last one kept when the service could not be asked, and
/// then why it could not.
pub struct Got {
    pub value: Option<Value>,
    pub why: Option<Refused>,
}

impl Got {
    /// The answer, a kept one too; the refusal only when there is none.
    pub fn any(self) -> Result<Value, Refused> {
        self.value.ok_or_else(|| self.why.unwrap_or_default())
    }
}

#[derive(Default)]
struct State {
    /// whether the account was asked of the service to be filled in, this run
    account_tried: bool,
    /// the calls that failed in this run, by whose and which answer: when, and why
    failed: HashMap<String, (f64, Refused)>,
    /// one turn for each answer, so two screens wanting it at once make one call
    turns: HashMap<String, Arc<Mutex<()>>>,
}

pub struct Social {
    token_file: PathBuf,
    net: Arc<Net>,
    now: Clock,
    log: Box<dyn Fn(&str) + Send + Sync>,
    rest: Rest,
    kept: Kept,
    state: Mutex<State>,
}

impl Social {
    pub fn new(user_data: &Path, net: Arc<Net>, now: Clock, log: Box<dyn Fn(&str) + Send + Sync>) -> Arc<Social> {
        let dir = user_data.join(service_kept::DIR);
        Arc::new(Social {
            token_file: user_data.join(TOKEN_FILE),
            net,
            now,
            log,
            rest: Rest::new(&dir),
            kept: Kept::new(dir),
            state: Mutex::new(State::default()),
        })
    }

    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn token(&self) -> Option<String> {
        std::fs::read_to_string(&self.token_file).ok().map(|t| t.trim().to_string()).filter(|t| is_token(t))
    }

    /// Whether a session is kept.
    pub fn signed_in(&self) -> bool {
        self.token().is_some()
    }

    /// The session token itself, for another service that signs in through the same account
    /// (the event's gift redeem, catalog/event_gift.rs). None when no session is kept.
    pub fn session_token(&self) -> Option<String> {
        self.token()
    }

    pub fn now(&self) -> f64 {
        (self.now)()
    }

    /// The session is over: it goes, and with it everything kept about the person.
    fn forget(&self) {
        let _ = std::fs::remove_file(&self.token_file);
        self.kept.wipe(service_kept::MINE);
    }

    /// Every call to the service: not made while it rests, and what it answers may start a rest.
    /// The status, the content type and the body.
    pub fn send(
        &self,
        api: &str,
        method: &str,
        path: &str,
        headers: &[(&str, &str)],
        body: Option<&[u8]>,
    ) -> Result<(u16, Option<String>, Vec<u8>), Refused> {
        self.answer(api, method, path, headers, body).map(|a| (a.status, a.kind, a.body))
    }

    fn answer(
        &self,
        api: &str,
        method: &str,
        path: &str,
        headers: &[(&str, &str)],
        body: Option<&[u8]>,
    ) -> Result<Direct, Refused> {
        if let Some(r) = self.rest.refusal(api, self.now()) {
            return Err(r);
        }
        let a = self
            .net
            .direct_answer(method, &format!("{api}/{path}"), headers, body, TIMEOUT_MS)
            .map_err(|e| Refused { message: e.message, ..Refused::default() })?;
        match self.rest.note(api, self.now(), a.status, a.retry_after.as_deref(), &a.body) {
            Some(r) => {
                (self.log)(&format!("catalog service: HTTP {}, {}", a.status, r.message));
                Err(r)
            }
            None => Ok(a),
        }
    }

    /// A call that needs no session: what everybody may read.
    pub fn public(&self, api: &str, path: &str) -> Result<Value, Refused> {
        self.public_or(api, path, false)
    }

    /// `public`, asking the service before the copy when `pressed`.
    pub fn public_or(&self, api: &str, path: &str, pressed: bool) -> Result<Value, Refused> {
        let (status, body) = self.shared(api, path, pressed)?;
        read(status, &body)
    }

    /// The same, as it came: from the CDN's copy when there is one, even while the service rests
    /// (`Net::shared`). `pressed` asks the service itself first.
    pub fn shared(&self, api: &str, path: &str, pressed: bool) -> Result<(u16, Vec<u8>), Refused> {
        self.shared_file(api, path, pressed).map(|a| (a.status, a.body))
    }

    /// `shared` with the content type, for a picture.
    pub fn shared_file(&self, api: &str, path: &str, pressed: bool) -> Result<Direct, Refused> {
        let live = || self.answer(api, "GET", path, &[], None);
        self.net.shared(&format!("{api}/{path}"), pressed, live)
    }

    /// One call with the session. A 401 means the service ended it: the session is dropped.
    fn call(&self, api: &str, method: &str, path: &str) -> Result<Value, String> {
        self.request(api, method, path, None).map_err(|r| r.message)
    }

    /// `call` with a JSON body, and the service's own error code kept apart, for a caller that
    /// says each refusal in its own words (the community presets, owner_community.rs).
    pub fn request(&self, api: &str, method: &str, path: &str, body: Option<&Value>) -> Result<Value, Refused> {
        let token = self
            .token()
            .ok_or_else(|| Refused { message: t("Сначала войди через Discord", &[]), ..Refused::default() })?;
        self.request_as(&token, api, method, path, body)
    }

    fn request_as(
        &self,
        token: &str,
        api: &str,
        method: &str,
        path: &str,
        body: Option<&Value>,
    ) -> Result<Value, Refused> {
        let auth = format!("Bearer {token}");
        let mut headers = vec![("Authorization", auth.as_str()), ("X-D2PFX-Client", "app")];
        let payload = body.map(|b| b.to_string().into_bytes());
        if payload.is_some() {
            headers.push(("Content-Type", "application/json"));
        }
        let (status, _, answer) = self.send(api, method, path, &headers, payload.as_deref())?;
        if status == 401 {
            // another account may have signed in since this was asked: only the refused one goes
            if self.token().as_deref() == Some(token) {
                self.forget();
            }
            let message = t("Вход истёк: войди через Discord ещё раз", &[]);
            return Err(Refused { status, message, ..Refused::default() });
        }
        read(status, &answer)
    }

    /// Whose kept answers may be read: the mark of the session for the person's own, none for the
    /// ones everybody may read. None when they are the person's and nobody is signed in.
    fn whose(&self, key: &str) -> Option<String> {
        if key.starts_with(service_kept::MINE) {
            self.token().map(|t| service_kept::session_mark(&t))
        } else {
            Some(String::new())
        }
    }

    /// An answer of the service, kept: as it is while it is fresh, else asked again, and when it
    /// cannot be had the last one, however old, with the reason. `ask` says how long its answer
    /// serves. `pressed` is a refresh button: it asks whatever is kept, but once a minute.
    pub fn kept_or(
        &self,
        api: &str,
        key: &str,
        pressed: bool,
        ask: &dyn Fn() -> Result<(Value, f64), Refused>,
    ) -> Got {
        let Some(who) = self.whose(key) else {
            let message = t("Сначала войди через Discord", &[]);
            return Got { value: None, why: Some(Refused { message, ..Refused::default() }) };
        };
        let id = format!("{api} {who} {key}");
        let turn = self.state().turns.entry(id.clone()).or_default().clone();
        let _turn = turn.lock().unwrap_or_else(|e| e.into_inner());
        let now = self.now();
        if let Some(e) = self.kept.get(api, &who, key) {
            if if pressed { within(e.at, AGAIN_MS, now) } else { e.fresh(now) } {
                return Got { value: Some(e.value), why: None };
            }
        }
        let last = self.state().failed.get(&id).filter(|(at, _)| within(*at, AGAIN_MS, now)).map(|(_, r)| r.clone());
        let again = last.is_none();
        let r = match last.map_or_else(ask, Err) {
            Ok((value, ttl)) => {
                self.state().failed.remove(&id);
                let entry = Entry { api: api.into(), who: who.clone(), at: self.now(), ttl, value: value.clone() };
                self.kept.put(key, entry, || self.whose(key).as_ref() == Some(&who));
                return Got { value: Some(value), why: None };
            }
            Err(r) => r,
        };
        // a rest has a time of its own
        if again && !r.resting {
            self.state().failed.insert(id, (now, r.clone()));
        }
        // read again: a session the service has just ended took what was kept with it
        let value = self.whose(key).filter(|w| *w == who).and_then(|w| self.kept.get(api, &w, key)).map(|e| e.value);
        Got { value, why: Some(r) }
    }

    /// `kept_or` for a page of the signed-in person's own, read with the session.
    pub fn mine(
        &self,
        api: &str,
        key: &str,
        path: &str,
        ttl: f64,
        pressed: bool,
        clean: &dyn Fn(&Value) -> Value,
    ) -> Got {
        self.kept_or(api, key, pressed, &|| Ok((clean(&self.request(api, "GET", path, None)?), ttl)))
    }

    /// What is kept under a key, however old, without asking the service.
    pub fn last(&self, api: &str, key: &str) -> Option<Value> {
        self.kept.get(api, &self.whose(key)?, key).map(|e| e.value)
    }

    /// Something done here changes what is kept, before the service is asked again.
    pub fn edit(&self, api: &str, key: &str, change: impl FnOnce(&mut Value)) {
        if let Some(who) = self.whose(key) {
            self.kept.edit(api, &who, key, change);
        }
    }

    /// Something done here made these answers old: every key that starts with `prefix`.
    pub fn outdate(&self, prefix: &str) {
        self.kept.expire(prefix);
    }

    /// Whether `outdate` made this answer old: the CDN's copy may be from before the change too.
    pub fn is_outdated(&self, api: &str, key: &str) -> bool {
        self.whose(key).and_then(|w| self.kept.get(api, &w, key)).is_some_and(|e| e.ttl < 0.0)
    }

    /// Sign in through the service: the browser, then the loopback, then who signed in. The
    /// session is kept only once the service has said who it belongs to, and until then the one
    /// before it stays: a service that breaks off here signs nobody out.
    pub fn sign_in(
        &self,
        api: &str,
        at: &Endpoints,
        open: &dyn Fn(&str) -> Result<(), String>,
    ) -> Result<Value, String> {
        // while the service rests its login page answers nobody: say so instead of opening it
        if let Some(r) = self.rest.refusal(api, self.now()) {
            return Err(r.message);
        }
        let state = uuid::Uuid::new_v4().simple().to_string();
        let listener = discord_auth::listen(at.port)?;
        open(&login_url(api, &state, at.port))?;
        let token = discord_auth::await_token(listener, &state, at.timeout)?;
        if !is_token(&token) {
            return Err(t("Сервис каталога выдал не тот токен", &[]));
        }
        let account = self.account_of(api, &token)?;
        std::fs::write(&self.token_file, &token).map_err(|e| e.to_string())?;
        // whoever was signed in before, nothing of theirs is shown to this one
        self.kept.wipe(service_kept::MINE);
        Ok(account)
    }

    /// Who the kept session belongs to, as settings.account keeps it.
    pub fn fetch_account(&self, api: &str) -> Result<Value, String> {
        let token = self.token().ok_or_else(|| t("Сначала войди через Discord", &[]))?;
        self.account_of(api, &token)
    }

    /// The service's `/api/me` for a session, with the picture as a data URI (Discord's CDN only),
    /// the author names the person confirmed and the public handle of their profile page.
    fn account_of(&self, api: &str, token: &str) -> Result<Value, String> {
        let me = self.request_as(token, api, "GET", "api/me", None).map_err(|r| r.message)?;
        let picture = me.get("avatar").and_then(Value::as_str).unwrap_or("");
        let avatar = if picture.starts_with("https://cdn.discordapp.com/") {
            discord_auth::picture_data_uri(&self.net, picture)
        } else {
            Value::Null
        };
        let name = me.get("name").and_then(Value::as_str).unwrap_or("");
        let text = |k: &str| me.get(k).and_then(Value::as_str).map(|s| crate::js::slice_utf16(s, 32));
        let authors: Vec<Value> = names(me.get("authors"), MAX_AUTHOR).into_iter().take(MAX_ACCOUNT_AUTHORS).collect();
        let handle = me.get("handle").and_then(Value::as_str).filter(|h| is_handle(h));
        Ok(json!({
            "id": crate::js::string(me.get("id").unwrap_or(&Value::Null)),
            "username": crate::js::slice_utf16(name, 80),
            "avatar": avatar,
            "frame": text("frame"),
            "label": text("label"),
            "cloud": true,
            "authors": authors,
            "handle": handle,
        }))
    }

    /// Whether the settings' account is missing, or was written before the service named authors
    /// and a handle, while a session is kept: `fetch_account` should be asked to fill it. True
    /// once per run, so a service that is down is not asked at every call.
    pub fn account_wanted(&self, account: Option<&Value>) -> bool {
        let stale = account.and_then(Value::as_object).is_none_or(|a| !a.contains_key("handle"));
        if !stale || !self.signed_in() {
            return false;
        }
        !std::mem::replace(&mut self.state().account_tried, true)
    }

    /// End the session on the service too; it is forgotten here whatever the service says.
    pub fn sign_out(&self, api: Option<&str>) {
        if let (Some(api), true) = (api, self.signed_in()) {
            if let Err(e) = self.call(api, "POST", "auth/logout") {
                (self.log)(&format!("cloud sign-out: {e}"));
            }
        }
        self.forget();
    }

    /// Everyone's numbers, and the last ones when the service cannot be had.
    fn counts(&self, api: &str, pressed: bool) -> Value {
        let got = self.kept_or(api, COUNTS, pressed, &|| {
            let (status, body) = self.shared(api, "api/counts", pressed)?;
            let v = read(status, &body)?;
            let counts =
                json!({ "likes": clean_counts(v.get("likes")), "followers": clean_counts(v.get("followers")) });
            Ok((counts, COUNTS_TTL_MS))
        });
        self.unless_said("counts", &got);
        got.value.unwrap_or_else(|| json!({ "likes": {}, "followers": {} }))
    }

    /// A failure to the log. A rest was said once, when it began.
    fn unless_said(&self, what: &str, got: &Got) {
        if let Some(r) = got.why.as_ref().filter(|r| !r.resting) {
            (self.log)(&format!("cloud {what}: {}", r.message));
        }
    }

    /// What the window draws: whether the service is on, who is signed in to it, their likes and
    /// follows, and everyone's numbers. `pressed` is a person asking for the numbers now.
    pub fn snapshot(&self, api: Option<&str>, pressed: bool) -> Value {
        let Some(api) = api else {
            return json!({ "enabled": false, "signedIn": false, "likes": [], "follows": [], "counts": { "likes": {}, "followers": {} } });
        };
        let counts = self.counts(api, pressed);
        let mut mine = None;
        if self.signed_in() {
            let got = self.mine(api, MARKS, "api/social", MARKS_TTL_MS, pressed, &|v| {
                json!({ "likes": names(v.get("likes"), MAX_MOD_KEY), "follows": names(v.get("follows"), MAX_AUTHOR) })
            });
            self.unless_said("social", &got);
            mine = got.value;
        }
        let mine = mine.unwrap_or_else(|| json!({ "likes": [], "follows": [] }));
        json!({
            "enabled": true,
            "signedIn": self.signed_in(),
            "likes": mine["likes"],
            "follows": mine["follows"],
            "counts": counts,
        })
    }

    /// Like or unlike a mod, follow or unfollow an author. The answer is the count after it.
    pub fn mark(&self, api: &str, kind: Kind, name: &str, on: bool) -> Result<Value, String> {
        let name = clean_name(name, kind.max()).ok_or_else(|| t("Такое имя сервис не примет", &[]))?;
        let q: String = url::form_urlencoded::byte_serialize(name.as_bytes()).collect();
        let v = self.call(api, if on { "PUT" } else { "DELETE" }, &format!("api/{}{q}", kind.path()))?;
        let count = v.get("count").and_then(Value::as_f64).filter(|n| n.is_finite() && *n >= 0.0).unwrap_or(0.0);
        self.edit(api, MARKS, |m| {
            if let Some(list) = m[kind.mine()].as_array_mut() {
                list.retain(|x| x.as_str() != Some(name.as_str()));
                if on {
                    list.push(json!(name));
                }
            }
        });
        self.edit(api, COUNTS, |c| {
            if let Some(c) = c[kind.counts()].as_object_mut() {
                c.insert(name.clone(), json!(count));
            }
        });
        Ok(json!({ "ok": true, "on": on, "count": count }))
    }
}

/// Where the browser is sent: the service's login, asked to come back to the loopback page with
/// this sign-in's state in the query.
pub fn login_url(api: &str, state: &str, port: u16) -> String {
    let ret = format!("http://127.0.0.1:{port}/callback?state={state}");
    let q: String = url::form_urlencoded::byte_serialize(ret.as_bytes()).collect();
    format!("{api}/auth/login?return={q}")
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn the_browser_goes_to_the_service_and_comes_back_to_the_loopback_with_the_state() {
        assert_eq!(
            login_url("https://api.example.dev", "ab12", 53174),
            "https://api.example.dev/auth/login?return=http%3A%2F%2F127.0.0.1%3A53174%2Fcallback%3Fstate%3Dab12"
        );
    }

    #[test]
    fn a_test_address_is_https_or_this_machine() {
        assert_eq!(accept_base("https://api.example.dev").as_deref(), Some("https://api.example.dev"));
        assert_eq!(accept_base("https://api.example.dev/").as_deref(), Some("https://api.example.dev"));
        assert_eq!(accept_base("http://127.0.0.1:8799").as_deref(), Some("http://127.0.0.1:8799"));
        assert_eq!(accept_base("http://localhost:8799/").as_deref(), Some("http://localhost:8799"));
        assert_eq!(accept_base("http://[::1]:8799").as_deref(), Some("http://[::1]:8799"));
        assert_eq!(accept_base("http://example.com"), None);
        assert_eq!(accept_base("http://127.0.0.1.example.com"), None);
        assert_eq!(accept_base("ftp://127.0.0.1"), None);
        assert_eq!(accept_base("https://u:p@example.com"), None);
        assert_eq!(accept_base("https://example.com/x?y=1"), None);
        assert_eq!(accept_base("not a url"), None);
        assert!(is_handle("abc0123xyz"));
        assert!(!is_handle("ABC0123xyz") && !is_handle("abc"));
    }

    #[test]
    fn a_token_names_and_counts_are_what_the_service_writes() {
        assert!(is_token(&"a".repeat(43)));
        assert!(!is_token("short"));
        assert!(!is_token(&format!("{}/", "a".repeat(42))));
        assert_eq!(clean_name("  heroes/Juggernaut/Bare  ", MAX_MOD_KEY).as_deref(), Some("heroes/Juggernaut/Bare"));
        assert_eq!(clean_name("a\nb", MAX_AUTHOR), None);
        assert_eq!(clean_name(&"й".repeat(65), MAX_AUTHOR), None);
        assert_eq!(clean_name(&"й".repeat(64), MAX_AUTHOR).map(|s| s.chars().count()), Some(64));
        assert_eq!(clean_counts(Some(&json!({ "a": 2, "b": -1, "c": "x" }))), json!({ "a": 2.0 }));
    }

    #[test]
    fn without_the_service_nothing_is_asked_and_nothing_is_on() {
        let dir = std::env::temp_dir().join(format!("mm-social-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        let s = Social::new(&dir, Arc::new(Net::new(|| 0.0)), Box::new(|| 0.0), Box::new(|_| {}));
        assert_eq!(s.snapshot(None, false)["enabled"], json!(false));
        assert!(!s.signed_in());
        std::fs::write(dir.join(TOKEN_FILE), "not a token").unwrap();
        assert!(!s.signed_in(), "a file that is not a token is no session");
        std::fs::write(dir.join(TOKEN_FILE), "b".repeat(43)).unwrap();
        assert!(s.signed_in());
        s.sign_out(None);
        assert!(!dir.join(TOKEN_FILE).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A service on a local port that answers what `answer` says to a request's head: the status,
    /// extra header lines, and the body. Beside its address, the request lines it was sent.
    pub(crate) fn serve(
        mut answer: impl FnMut(&str) -> (u16, String, String) + Send + 'static,
    ) -> (String, Arc<Mutex<Vec<String>>>) {
        use std::io::{Read, Write};
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let api = format!("http://{}", server.local_addr().unwrap());
        let asked = Arc::new(Mutex::new(Vec::new()));
        let seen = asked.clone();
        std::thread::spawn(move || {
            for sock in server.incoming() {
                let Ok(mut sock) = sock else { continue };
                // all of the request: a socket closed with a body unread breaks the answer off
                let (mut got, mut buf) = (Vec::new(), [0u8; 8192]);
                let req = loop {
                    let n = sock.read(&mut buf).unwrap_or(0);
                    got.extend_from_slice(&buf[..n]);
                    let req = String::from_utf8_lossy(&got).to_string();
                    let whole = req.split_once("\r\n\r\n").is_some_and(|(head, body)| {
                        let length = head.lines().filter_map(|l| l.split_once(':'));
                        let mut length = length.filter(|(k, _)| k.eq_ignore_ascii_case("content-length"));
                        body.len() >= length.next().and_then(|(_, v)| v.trim().parse().ok()).unwrap_or(0)
                    });
                    if whole || n == 0 {
                        break req;
                    }
                };
                let line = req.lines().next().unwrap_or("").trim_end_matches(" HTTP/1.1").to_string();
                seen.lock().unwrap().push(line);
                let (status, extra, body) = answer(&req);
                let _ = write!(sock, "HTTP/1.1 {status} X\r\n{extra}Content-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
            }
        });
        (api, asked)
    }

    /// A run of the app over `dir`, its clock in `now`.
    pub(crate) fn run(dir: &Path, now: &Arc<Mutex<f64>>) -> Arc<Social> {
        let now = now.clone();
        Social::new(dir, Arc::new(Net::new(|| 0.0)), Box::new(move || *now.lock().unwrap()), Box::new(|_| {}))
    }

    /// 2026-12-22 21:00 UTC.
    pub(crate) const NOW: f64 = 1_797_973_200_000.0;
    const JSON: &str = "Content-Type: application/json\r\n";

    /// The status and body everything is answered with; 200 is each route's own answer.
    type Mood = Arc<Mutex<(u16, &'static str)>>;

    /// What the service says to everything while it has a day's requests left, and then does not.
    fn counted_service() -> (String, Arc<Mutex<Vec<String>>>, Mood) {
        let mood = Arc::new(Mutex::new((200, "")));
        let says = mood.clone();
        let (api, asked) = serve(move |req| {
            let (status, body) = *says.lock().unwrap();
            if status != 200 {
                return (status, String::new(), body.to_string());
            }
            let who = if req.contains(TOKEN) { "mine" } else { "other" };
            let body = match req.split(' ').nth(1).unwrap_or("") {
                "/api/counts" => json!({ "likes": { "a/b": 1 }, "followers": {} }),
                "/api/social" => json!({ "likes": [who], "follows": [] }),
                "/api/me" => json!({ "id": "1", "name": who, "authors": [], "handle": null }),
                p if p.starts_with("/api/likes") => json!({ "ok": true, "count": 7 }),
                _ => json!({ "ok": true }),
            };
            (200, JSON.into(), body.to_string())
        });
        (api, asked, mood)
    }

    fn take(asked: &Mutex<Vec<String>>) -> Vec<String> {
        std::mem::take(&mut *asked.lock().unwrap())
    }

    #[test]
    fn a_second_start_asks_nothing_and_an_old_answer_is_asked_again() {
        let (api, asked, _) = counted_service();
        let (dir, now) = (temp(), Arc::new(Mutex::new(NOW)));
        std::fs::write(dir.join(TOKEN_FILE), TOKEN).unwrap();
        let s = run(&dir, &now);
        s.snapshot(Some(&api), false);
        assert_eq!(take(&asked), ["GET /api/counts", "GET /api/social"]);
        s.mark(&api, Kind::Like, "a/b", true).unwrap();
        take(&asked);
        *now.lock().unwrap() += 59.0 * MINUTE_MS;
        let snap = run(&dir, &now).snapshot(Some(&api), false);
        assert_eq!((&snap["likes"], &snap["counts"]["likes"]["a/b"]), (&json!(["mine", "a/b"]), &json!(7.0)));
        assert!(take(&asked).is_empty());
        // the button asks, but once a minute
        let s = run(&dir, &now);
        s.snapshot(Some(&api), true);
        s.snapshot(Some(&api), true);
        assert_eq!(take(&asked).len(), 2);
        // an hour on, and a clock set a year back
        for moved in [61.0 * MINUTE_MS, -365.0 * 24.0 * HOUR_MS] {
            *now.lock().unwrap() += moved;
            run(&dir, &now).snapshot(Some(&api), false);
            assert_eq!(take(&asked).len(), 2, "{moved}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn two_screens_at_once_make_one_call() {
        let (api, asked) = serve(|_| {
            std::thread::sleep(std::time::Duration::from_millis(100));
            (200, JSON.into(), "{}".into())
        });
        let (dir, now) = (temp(), Arc::new(Mutex::new(NOW)));
        std::fs::write(dir.join(TOKEN_FILE), TOKEN).unwrap();
        let s = run(&dir, &now);
        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| s.snapshot(Some(&api), false));
            }
        });
        assert_eq!(asked.lock().unwrap().len(), 2, "the counts and the person's own, once each");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_spent_day_is_not_asked_again_and_signs_nobody_out() {
        let (api, asked, mood) = counted_service();
        let (dir, now) = (temp(), Arc::new(Mutex::new(NOW)));
        std::fs::write(dir.join(TOKEN_FILE), TOKEN).unwrap();
        run(&dir, &now).snapshot(Some(&api), false);
        take(&asked);
        *mood.lock().unwrap() = (429, "error code: 1027");
        *now.lock().unwrap() += 2.0 * HOUR_MS;
        let snap = run(&dir, &now).snapshot(Some(&api), false);
        assert_eq!(take(&asked).len(), 1, "the person's own part is not tried after the first refusal");
        assert_eq!((&snap["signedIn"], &snap["likes"]), (&json!(true), &json!(["mine"])));
        // another start, a press of the button, a like and a sign-in: an answer at once, no call
        let s = run(&dir, &now);
        s.snapshot(Some(&api), true);
        let said = s.mark(&api, Kind::Like, "a/b", true).unwrap_err();
        assert!(said.contains(':') && !said.contains("429"), "{said}");
        let opened = std::cell::Cell::new(false);
        let at = endpoints();
        let e = s.sign_in(&api, &at, &|_| { opened.set(true); Ok(()) }).unwrap_err();
        assert_eq!((e, opened.get()), (said, false));
        assert!(take(&asked).is_empty());
        assert!(s.signed_in());
        // past midnight UTC it is asked again
        *mood.lock().unwrap() = (200, "");
        *now.lock().unwrap() += 1.0 * HOUR_MS + 11.0 * MINUTE_MS;
        assert!(s.mark(&api, Kind::Like, "a/b", true).is_ok());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_failed_call_waits_a_minute_and_a_broken_sign_in_keeps_the_session() {
        let (api, asked, mood) = counted_service();
        let (dir, now) = (temp(), Arc::new(Mutex::new(NOW)));
        *mood.lock().unwrap() = (404, "{}");
        let s = run(&dir, &now);
        s.snapshot(Some(&api), false);
        s.snapshot(Some(&api), false);
        assert_eq!(take(&asked).len(), 1);
        *now.lock().unwrap() += 61_000.0;
        s.snapshot(Some(&api), false);
        assert_eq!(take(&asked).len(), 1);

        std::fs::write(dir.join(TOKEN_FILE), TOKEN).unwrap();
        *mood.lock().unwrap() = (500, "");
        let other = "z".repeat(43);
        assert!(s.sign_in(&api, &endpoints(), &browser(format!("d2pfx_token={other}").leak())).is_err());
        assert_eq!(s.session_token().as_deref(), Some(TOKEN));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn another_account_sees_nothing_of_the_one_before() {
        let (api, _, mood) = counted_service();
        let (dir, now) = (temp(), Arc::new(Mutex::new(NOW)));
        std::fs::write(dir.join(TOKEN_FILE), TOKEN).unwrap();
        let s = run(&dir, &now);
        assert_eq!(s.snapshot(Some(&api), false)["likes"], json!(["mine"]));
        let other = "z".repeat(43);
        s.sign_in(&api, &endpoints(), &browser(format!("d2pfx_token={other}").leak())).unwrap();
        *mood.lock().unwrap() = (500, "");
        assert_eq!(s.snapshot(Some(&api), false)["likes"], json!([]), "not even when the service is down");
        // an answer that comes after its session ended is not kept
        *mood.lock().unwrap() = (200, "");
        *now.lock().unwrap() += 2.0 * HOUR_MS;
        let got = s.kept_or(&api, MARKS, false, &|| {
            s.sign_out(None);
            Ok((json!({ "likes": ["late"] }), HOUR_MS))
        });
        assert!(got.why.is_none());
        assert!(s.last(&api, MARKS).is_none());
        assert!(!dir.join(service_kept::DIR).join(format!("{MARKS}.json")).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A worker on a local port: answers like d2pfx-api for one session token, and says what it was asked.
    fn fake_service(token: &'static str) -> (String, Arc<Mutex<Vec<String>>>) {
        use std::io::{Read, Write};
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let api = format!("http://{}", server.local_addr().unwrap());
        let asked = Arc::new(Mutex::new(Vec::new()));
        let seen = asked.clone();
        std::thread::spawn(move || {
            let mut likes = 0;
            for sock in server.incoming() {
                let Ok(mut sock) = sock else { continue };
                let mut buf = vec![0u8; 8192];
                let n = sock.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                let line = req.lines().next().unwrap_or("").to_string();
                let authed =
                    req.contains(&format!("Bearer {token}")) && req.to_lowercase().contains("x-d2pfx-client: app");
                seen.lock().unwrap().push(line.clone());
                let (status, body) = match line.split(' ').take(2).collect::<Vec<_>>()[..] {
                    ["GET", "/api/counts"] => (200, format!(r#"{{"likes":{{"heroes/Jugg/Bare":{likes}}},"followers":{{"hrdq":3}}}}"#)),
                    [_, _] if !authed => (401, r#"{"error":"unauthorized"}"#.to_string()),
                    ["GET", "/api/me"] => (200, r#"{"id":"123456789012345678","name":"Bob","avatar":"https://evil.example/x.png","frame":"modmanager","label":"Developer","authors":["hrdq"],"handle":"abc0123xyz"}"#.into()),
                    ["GET", "/api/social"] => (200, r#"{"likes":[],"follows":["hrdq"]}"#.into()),
                    ["PUT", p] if p.starts_with("/api/likes?mod=heroes%2FJugg%2FBare") => {
                        likes += 1;
                        (200, format!(r#"{{"ok":true,"on":true,"count":{likes}}}"#))
                    }
                    ["POST", "/auth/logout"] => (200, r#"{"ok":true}"#.into()),
                    _ => (404, r#"{"error":"not_found"}"#.into()),
                };
                let _ = write!(sock, "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
            }
        });
        (api, asked)
    }

    /// The browser: follows the login address back to the loopback page and posts what the page would.
    fn browser(answer: &'static str) -> impl Fn(&str) -> Result<(), String> {
        move |url: &str| {
            let ret = url::Url::parse(url).unwrap().query_pairs().find(|(k, _)| k == "return").unwrap().1.to_string();
            let ret = url::Url::parse(&ret).unwrap();
            let state = ret.query_pairs().find(|(k, _)| k == "state").unwrap().1.to_string();
            let port = ret.port().unwrap();
            let body = format!("state={state}&{answer}");
            std::thread::spawn(move || {
                use std::io::Write;
                for _ in 0..100 {
                    if let Ok(mut s) = std::net::TcpStream::connect(("127.0.0.1", port)) {
                        let _ = write!(
                            s,
                            "POST /token HTTP/1.1\r\nHost: x\r\nContent-Length: {}\r\n\r\n{body}",
                            body.len()
                        );
                        return;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
            });
            Ok(())
        }
    }

    fn endpoints() -> Endpoints {
        let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        Endpoints { port, timeout: std::time::Duration::from_secs(10), ..Endpoints::default() }
    }

    fn temp() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("mm-social-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    const TOKEN: &str = "tok_0123456789abcdefghijklmnopqrstuvwxyzABCD";

    #[test]
    fn signing_in_keeps_the_service_session_and_a_like_counts() {
        let (api, asked) = fake_service(TOKEN);
        let dir = temp();
        let s = Social::new(&dir, Arc::new(Net::new(|| 0.0)), Box::new(|| 0.0), Box::new(|_| {}));
        let account = s.sign_in(&api, &endpoints(), &browser(format!("d2pfx_token={TOKEN}").leak())).unwrap();
        assert_eq!(account["id"], "123456789012345678");
        assert_eq!(account["username"], "Bob");
        assert_eq!(account["label"], "Developer");
        assert_eq!(account["authors"], json!(["hrdq"]));
        assert_eq!(account["handle"], "abc0123xyz");
        assert_eq!(account["avatar"], Value::Null, "a picture off Discord's CDN only");
        assert!(s.signed_in());

        let snap = s.snapshot(Some(&api), false);
        assert_eq!(snap["follows"], json!(["hrdq"]));
        assert_eq!(snap["counts"]["followers"]["hrdq"], json!(3.0));

        let r = s.mark(&api, Kind::Like, "heroes/Jugg/Bare", true).unwrap();
        assert_eq!(r["count"], json!(1.0));
        let snap = s.snapshot(Some(&api), false);
        assert_eq!(snap["likes"], json!(["heroes/Jugg/Bare"]));
        assert_eq!(
            snap["counts"]["likes"]["heroes/Jugg/Bare"],
            json!(1.0),
            "the count after the like, not a minute later"
        );

        s.sign_out(Some(&api));
        assert!(!s.signed_in());
        assert!(asked.lock().unwrap().iter().any(|l| l.starts_with("POST /auth/logout")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_refused_sign_in_says_why_and_keeps_nothing() {
        let (api, _) = fake_service(TOKEN);
        let dir = temp();
        let s = Social::new(&dir, Arc::new(Net::new(|| 0.0)), Box::new(|| 0.0), Box::new(|_| {}));
        let e = s.sign_in(&api, &endpoints(), &browser("d2pfx_auth=error&d2pfx_err=not_member")).unwrap_err();
        assert_eq!(e, sign_in_error("not_member"));
        assert!(!s.signed_in());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_session_the_service_ended_is_dropped() {
        let (api, _) = fake_service(TOKEN);
        let dir = temp();
        std::fs::write(dir.join(TOKEN_FILE), "x".repeat(43)).unwrap();
        let s = Social::new(&dir, Arc::new(Net::new(|| 0.0)), Box::new(|| 0.0), Box::new(|_| {}));
        assert!(s.mark(&api, Kind::Follow, "hrdq", true).is_err());
        assert!(!s.signed_in());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
