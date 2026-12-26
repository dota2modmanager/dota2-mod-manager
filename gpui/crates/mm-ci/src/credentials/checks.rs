//! Pure credential checks and I/O seam for `mm-ci check-credentials`.
//!
//! Every secret in `.github/credentials.json` has a named check here. No secret value, and no URL
//! carrying one, is printed or written: details pass through `scrub` before leaving `check_all`.

use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD};
use base64::Engine;
use indexmap::IndexMap;
use mm_core::js::truthy;
use serde_json::{json, Map, Value};
use url::Url;

use crate::dota_watch::http::{Http, HttpError};
use crate::js::encode_uri_component;
use crate::r2::client::R2Client;

pub const DEFAULT_REPO: &str = "dota2modmanager/dota2-mod-manager";
const SITE: &str = "https://dota2modmanager.com";
const CF: &str = "https://api.cloudflare.com/client/v4";

/// Every secret name this module knows how to check.
#[cfg(test)]
pub const KNOWN_CHECKS: &[&str] = &[
    "CLOUDFLARE_API_TOKEN",
    "CLOUDFLARE_ACCOUNT_ID",
    "R2_ACCOUNT_ID",
    "R2_ACCESS_KEY_ID",
    "R2_SECRET_ACCESS_KEY",
    "MIRROR_PUSH_URL",
    "STATS_APP_TOKEN",
    "TAURI_SIGNING_PRIVATE_KEY",
    "UPLOADER_APP_TOKEN",
    "DISCORD_WEBHOOK_URL",
    "RADAR_DISCORD_WEBHOOK",
    "BING_API_KEY",
    "GOOGLE_SERVICE_ACCOUNT_JSON",
    "YANDEX_OAUTH_TOKEN",
    "VIRUSTOTAL_API_KEY",
    "FINGERPRINTS_DEPLOY_KEY",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckResult {
    pub state: String,
    pub detail: String,
    pub expires: Option<String>,
}

impl CheckResult {
    pub fn to_json(&self) -> Value {
        let mut obj = Map::new();
        obj.insert("state".into(), Value::String(self.state.clone()));
        obj.insert("detail".into(), Value::String(self.detail.clone()));
        if let Some(ref exp) = self.expires {
            obj.insert("expires".into(), Value::String(exp.clone()));
        }
        Value::Object(obj)
    }
}

#[derive(Debug, Clone)]
pub struct HttpReply {
    pub status: u16,
    pub json: Option<Value>,
}

/// External world seam for credential checks so tests can stand in for every service.
pub trait CredIo {
    fn http(
        &self,
        what: &str,
        method: &str,
        url: &str,
        headers: &[(&str, &str)],
        body: Option<&[u8]>,
    ) -> Result<HttpReply, HttpError>;

    fn google(&self, key_json: &str) -> Result<String, HttpError>;
    fn ssh(&self, private_key: &str) -> Result<String, HttpError>;
    fn r2(&self, env: &IndexMap<String, String>) -> Result<CheckResult, HttpError>;
    fn r2_workflow_text(&self) -> Option<String>;
    fn repo(&self) -> &str;
}

fn day(iso: &str) -> Option<String> {
    if iso.is_empty() {
        None
    } else {
        Some(iso.chars().take(10).collect())
    }
}

pub fn ok(detail: impl Into<String>, expires: Option<&str>) -> CheckResult {
    CheckResult {
        state: "ok".into(),
        detail: detail.into(),
        expires: expires.and_then(day),
    }
}

pub fn failed(detail: impl Into<String>) -> CheckResult {
    CheckResult {
        state: "failed".into(),
        detail: detail.into(),
        expires: None,
    }
}

pub fn missing(name: &str) -> CheckResult {
    CheckResult {
        state: "missing".into(),
        detail: format!("{name} is not set in the repository's secrets"),
        expires: None,
    }
}

/// The Cloudflare zone id lives in `.github/workflows/r2.yml`, next to the purge that needs it.
pub fn zone_id_from_workflow(text: &str) -> Option<String> {
    const NEEDLE: &str = "CLOUDFLARE_ZONE_ID:";
    let mut rest = text;
    while let Some(pos) = rest.find(NEEDLE) {
        let after = &rest[pos + NEEDLE.len()..];
        let trimmed = after.trim_start_matches([' ', '\t']);
        if trimmed.len() >= 32 {
            let candidate = &trimmed[..32];
            let valid_hex = candidate
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
            let boundary = trimmed
                .as_bytes()
                .get(32)
                .is_none_or(|b| !b.is_ascii_alphanumeric() && *b != b'_');
            if valid_hex && boundary {
                return Some(candidate.to_string());
            }
        }
        rest = after;
    }
    None
}

/// Replace every secret value (8+ UTF-16 units) with `***`, so an error quoting a URL cannot leak one.
pub fn scrub(text: &str, secrets: &IndexMap<String, String>) -> String {
    let mut out = text.to_string();
    for value in secrets.values() {
        if value.encode_utf16().count() >= 8 {
            out = out.replace(value, "***");
        }
    }
    out
}

fn env_get<'a>(env: &'a IndexMap<String, String>, name: &str) -> &'a str {
    env.get(name).map(String::as_str).unwrap_or("")
}

fn json_success(json: Option<&Value>) -> bool {
    json.and_then(|v| v.get("success")).is_some_and(truthy)
}

fn check_webhook(name: &str, url: &str, io: &dyn CredIo) -> Result<CheckResult, HttpError> {
    if url.is_empty() {
        return Ok(missing(name));
    }
    let res = io.http(name, "GET", url, &[], None)?;
    let has_id = res
        .json
        .as_ref()
        .and_then(|v| v.get("id"))
        .is_some_and(truthy);
    if res.status == 200 && has_id {
        Ok(ok("the webhook exists", None))
    } else {
        Ok(failed(format!(
            "Discord answers HTTP {}: the webhook was deleted or the address is wrong",
            res.status
        )))
    }
}

fn decode_base64_lenient(raw: &str) -> Vec<u8> {
    let cleaned: String = raw.chars().filter(|c| !c.is_ascii_whitespace()).collect();
    if cleaned.is_empty() {
        return Vec::new();
    }
    STANDARD
        .decode(&cleaned)
        .or_else(|_| STANDARD_NO_PAD.decode(cleaned.trim_end_matches('=')))
        .unwrap_or_default()
}

fn check_cloudflare_token(
    env: &IndexMap<String, String>,
    io: &dyn CredIo,
) -> Result<CheckResult, HttpError> {
    let token = env_get(env, "CLOUDFLARE_API_TOKEN");
    if token.is_empty() {
        return Ok(missing("CLOUDFLARE_API_TOKEN"));
    }
    let auth = format!("Bearer {token}");
    let headers = [
        ("Authorization", auth.as_str()),
        ("Content-Type", "application/json"),
    ];

    let verify = io.http(
        "cloudflare verify",
        "GET",
        &format!("{CF}/user/tokens/verify"),
        &headers,
        None,
    )?;
    let status = verify
        .json
        .as_ref()
        .and_then(|v| v.get("result"))
        .and_then(|r| r.get("status"))
        .and_then(Value::as_str);
    if verify.status != 200 || !json_success(verify.json.as_ref()) || status != Some("active") {
        let status_note = status.map_or(String::new(), |s| format!(", status {s}"));
        return Ok(failed(format!(
            "Cloudflare rejects the token (HTTP {}{status_note})",
            verify.status
        )));
    }

    let mut problems: Vec<String> = Vec::new();
    let acct = env_get(env, "CLOUDFLARE_ACCOUNT_ID");
    if acct.is_empty() {
        problems.push("CLOUDFLARE_ACCOUNT_ID is not set, so Pages could not be checked".into());
    } else {
        let pages = io.http(
            "cloudflare pages",
            "GET",
            &format!("{CF}/accounts/{acct}/pages/projects"),
            &headers,
            None,
        )?;
        if pages.status != 200 || !json_success(pages.json.as_ref()) {
            problems.push(format!(
                "it cannot reach Cloudflare Pages (HTTP {}), so the site cannot be deployed; it needs Account, Cloudflare Pages, Edit",
                pages.status
            ));
        }
    }

    let zone = {
        let from_env = env_get(env, "CLOUDFLARE_ZONE_ID");
        if !from_env.is_empty() {
            Some(from_env.to_string())
        } else {
            io.r2_workflow_text()
                .as_deref()
                .and_then(zone_id_from_workflow)
        }
    };
    match zone {
        None => {
            problems.push("r2.yml has no zone id, so the cache purge could not be checked".into())
        }
        Some(zone) => {
            let body = serde_json::to_vec(&json!({
                "files": [format!("{SITE}/.well-known/radar-purge-probe")]
            }))
            .unwrap_or_default();
            let purge = io.http(
                "cloudflare purge_cache",
                "POST",
                &format!("{CF}/zones/{zone}/purge_cache"),
                &headers,
                Some(&body),
            )?;
            if purge.status != 200 || !json_success(purge.json.as_ref()) {
                problems.push(format!(
                    "it cannot purge the cache (HTTP {}), so replaced mirror files stay stale; it needs Zone, Cache Purge, Purge on dota2modmanager.com",
                    purge.status
                ));
            }
        }
    }

    if !problems.is_empty() {
        return Ok(failed(format!(
            "the token is active, but {}",
            problems.join("; and ")
        )));
    }
    let expires = verify
        .json
        .as_ref()
        .and_then(|v| v.get("result"))
        .and_then(|r| r.get("expires_on"))
        .and_then(Value::as_str);
    Ok(ok("active, reaches Pages and purges the zone", expires))
}

fn check_mirror_push_url(
    env: &IndexMap<String, String>,
    io: &dyn CredIo,
) -> Result<CheckResult, HttpError> {
    let raw = env_get(env, "MIRROR_PUSH_URL");
    if raw.is_empty() {
        return Ok(missing("MIRROR_PUSH_URL"));
    }
    let Ok(parsed) = Url::parse(raw) else {
        return Ok(failed("MIRROR_PUSH_URL is not a URL"));
    };
    let password = parsed.password().unwrap_or("");
    let token = percent_decode(password);
    if token.is_empty() {
        return Ok(failed("MIRROR_PUSH_URL carries no token"));
    }
    let res = io.http(
        "gitlab self token",
        "GET",
        "https://gitlab.com/api/v4/personal_access_tokens/self",
        &[("PRIVATE-TOKEN", token.as_str())],
        None,
    )?;
    let Some(ref json) = res.json else {
        return Ok(failed(format!(
            "GitLab rejects the token (HTTP {})",
            res.status
        )));
    };
    if res.status != 200 {
        return Ok(failed(format!(
            "GitLab rejects the token (HTTP {})",
            res.status
        )));
    }
    let revoked = json.get("revoked").is_some_and(truthy);
    let inactive = json.get("active") == Some(&Value::Bool(false));
    if revoked || inactive {
        return Ok(failed(
            "GitLab reports the token as revoked or no longer active",
        ));
    }
    let expires = json.get("expires_at").and_then(Value::as_str);
    Ok(ok("active", expires))
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn check_tauri_key(env: &IndexMap<String, String>) -> CheckResult {
    let raw = env_get(env, "TAURI_SIGNING_PRIVATE_KEY");
    if raw.is_empty() {
        return missing("TAURI_SIGNING_PRIVATE_KEY");
    }
    let decoded = decode_base64_lenient(raw.trim());
    let text = String::from_utf8_lossy(&decoded);
    let mut lines = text.split('\n');
    let first = lines.next().unwrap_or("");
    let second = lines.next().unwrap_or("");
    let key = decode_base64_lenient(second);
    if !first.starts_with("untrusted comment:") || !key.starts_with(b"Ed") || key.len() < 150 {
        return failed(
            "TAURI_SIGNING_PRIVATE_KEY is not a minisign secret key as `tauri signer generate` writes it",
        );
    }
    ok(
        "a minisign secret key; each release checks it against the key the Rust copies hold",
        None,
    )
}

/// Extract a 4xx/5xx status code token (`\b([45]\d\d)\b`) from an R2 list error.
fn find_http_error_code(msg: &str) -> Option<&str> {
    let b = msg.as_bytes();
    if b.len() < 3 {
        return None;
    }
    for i in 0..=b.len() - 3 {
        let is_code =
            matches!(b[i], b'4' | b'5') && b[i + 1].is_ascii_digit() && b[i + 2].is_ascii_digit();
        if !is_code {
            continue;
        }
        let left_ok = i == 0 || (!b[i - 1].is_ascii_alphanumeric() && b[i - 1] != b'_');
        let right_ok = i + 3 == b.len() || (!b[i + 3].is_ascii_alphanumeric() && b[i + 3] != b'_');
        if left_ok && right_ok {
            return Some(&msg[i..i + 3]);
        }
    }
    None
}

/// List the bucket under one key (`index.json`) to prove the R2 credentials work.
pub fn check_r2(
    r2: &R2Client,
    http: &dyn Http,
    clock: &dyn Fn() -> i64,
) -> Result<CheckResult, HttpError> {
    if !r2.configured() {
        return Ok(failed("the R2 key pair or account id is incomplete"));
    }
    match r2.list(http, "index.json", clock) {
        Ok(_) => Ok(ok("lists the mirror bucket", None)),
        Err(HttpError::Unreachable(why)) => Err(HttpError::Unreachable(why)),
        Err(HttpError::Other(msg)) => {
            let code_note =
                find_http_error_code(&msg).map_or(String::new(), |c| format!(" (HTTP {c})"));
            Ok(failed(format!(
                "the R2 key can no longer list the bucket{code_note}"
            )))
        }
    }
}

/// Run a single named check. Returns `None` if no check exists for `name`.
pub fn check_one(
    name: &str,
    env: &IndexMap<String, String>,
    io: &dyn CredIo,
) -> Option<Result<CheckResult, HttpError>> {
    Some(match name {
        "CLOUDFLARE_API_TOKEN" => check_cloudflare_token(env, io),
        "CLOUDFLARE_ACCOUNT_ID" => Ok(if !env_get(env, "CLOUDFLARE_ACCOUNT_ID").is_empty() {
            ok("set; used by the Pages check above", None)
        } else {
            missing("CLOUDFLARE_ACCOUNT_ID")
        }),
        "R2_ACCOUNT_ID" | "R2_ACCESS_KEY_ID" | "R2_SECRET_ACCESS_KEY" => {
            if env_get(env, name).is_empty() {
                Ok(missing(name))
            } else {
                io.r2(env)
            }
        }
        "MIRROR_PUSH_URL" => check_mirror_push_url(env, io),
        "STATS_APP_TOKEN" => {
            let tok = env_get(env, "STATS_APP_TOKEN");
            if tok.is_empty() {
                return Some(Ok(missing("STATS_APP_TOKEN")));
            }
            let body = br#"{"hits":{}}"#;
            io.http(
                "stats counter",
                "POST",
                "https://d2pfx-counter.hrdqfck.workers.dev/hit",
                &[
                    ("Content-Type", "text/plain;charset=UTF-8"),
                    ("X-Source", "app"),
                    ("X-App-Token", tok),
                ],
                Some(body),
            )
            .map(|res| {
                if (200..300).contains(&res.status) {
                    ok("the counter accepts the token", None)
                } else if res.status == 401 || res.status == 403 {
                    failed("the counter refuses the token: it was changed on the Worker")
                } else {
                    failed(format!("the counter answers HTTP {}", res.status))
                }
            })
        }
        "TAURI_SIGNING_PRIVATE_KEY" => Ok(check_tauri_key(env)),
        "UPLOADER_APP_TOKEN" => {
            let tok = env_get(env, "UPLOADER_APP_TOKEN");
            if tok.is_empty() {
                return Some(Ok(missing("UPLOADER_APP_TOKEN")));
            }
            let auth = format!("Bearer {tok}");
            io.http(
                "uploader status",
                "GET",
                "https://uploader.hrdq.workers.dev/api/status",
                &[("Authorization", auth.as_str())],
                None,
            )
            .map(|res| {
                if (200..300).contains(&res.status) {
                    ok("the upload worker accepts the token", None)
                } else if res.status == 401 || res.status == 403 {
                    failed("the upload worker refuses the token: it was changed on the Worker")
                } else {
                    failed(format!("the upload worker answers HTTP {}", res.status))
                }
            })
        }
        "DISCORD_WEBHOOK_URL" => check_webhook(
            "DISCORD_WEBHOOK_URL",
            env_get(env, "DISCORD_WEBHOOK_URL"),
            io,
        ),
        "RADAR_DISCORD_WEBHOOK" => check_webhook(
            "RADAR_DISCORD_WEBHOOK",
            env_get(env, "RADAR_DISCORD_WEBHOOK"),
            io,
        ),
        "BING_API_KEY" => {
            let key = env_get(env, "BING_API_KEY");
            if key.is_empty() {
                return Some(Ok(missing("BING_API_KEY")));
            }
            let url = format!(
                "https://ssl.bing.com/webmaster/api.svc/json/GetUserSites?apikey={}",
                encode_uri_component(key)
            );
            io.http(
                "BING_API_KEY",
                "GET",
                &url,
                &[("Accept", "application/json")],
                None,
            )
            .map(|res| {
                if res.status == 200 {
                    ok("Bing accepts the key", None)
                } else {
                    failed(format!("Bing rejects the key (HTTP {})", res.status))
                }
            })
        }
        "GOOGLE_SERVICE_ACCOUNT_JSON" => {
            let key_json = env_get(env, "GOOGLE_SERVICE_ACCOUNT_JSON");
            if key_json.is_empty() {
                return Some(Ok(missing("GOOGLE_SERVICE_ACCOUNT_JSON")));
            }
            match io.google(key_json) {
                Ok(_) => Ok(ok("Google issues an access token for it", None)),
                Err(HttpError::Unreachable(why)) => Err(HttpError::Unreachable(why)),
                Err(HttpError::Other(why)) => Ok(failed(format!("Google refuses the key: {why}"))),
            }
        }
        "YANDEX_OAUTH_TOKEN" => {
            let tok = env_get(env, "YANDEX_OAUTH_TOKEN");
            if tok.is_empty() {
                return Some(Ok(missing("YANDEX_OAUTH_TOKEN")));
            }
            let auth = format!("OAuth {tok}");
            io.http(
                "yandex webmaster",
                "GET",
                "https://api.webmaster.yandex.net/v4/user",
                &[("Authorization", auth.as_str())],
                None,
            )
            .map(|res| {
                if res.status == 200 {
                    ok("Yandex accepts the token", None)
                } else {
                    failed(format!("Yandex rejects the token (HTTP {})", res.status))
                }
            })
        }
        "VIRUSTOTAL_API_KEY" => {
            let key = env_get(env, "VIRUSTOTAL_API_KEY");
            if key.is_empty() {
                return Some(Ok(missing("VIRUSTOTAL_API_KEY")));
            }
            io.http(
                "virustotal",
                "GET",
                "https://www.virustotal.com/api/v3/files/44d88612fea8a8f36de82e1278abb02f",
                &[("x-apikey", key)],
                None,
            )
            .map(|res| {
                if res.status == 200 {
                    ok("VirusTotal accepts the key", None)
                } else if res.status == 401 || res.status == 403 {
                    failed("VirusTotal rejects the key: it was revoked, or the secret holds something else")
                } else {
                    failed(format!("VirusTotal answers HTTP {}", res.status))
                }
            })
        }
        "FINGERPRINTS_DEPLOY_KEY" => {
            let key = env_get(env, "FINGERPRINTS_DEPLOY_KEY");
            if key.is_empty() {
                return Some(Ok(missing("FINGERPRINTS_DEPLOY_KEY")));
            }
            io.ssh(key).map(|said| {
                if said.contains(&format!("Hi {}!", io.repo())) {
                    ok("opens this repository over SSH", None)
                } else {
                    failed("GitHub does not accept the key over SSH: it was removed from the repository, or the secret holds something else")
                }
            })
        }
        _ => return None,
    })
}

/// Run every named check, caching R2 across the three R2 secrets and scrubbing every secret value
/// from every detail string.
pub fn check_all(
    names: &[String],
    env: &IndexMap<String, String>,
    io: &dyn CredIo,
) -> IndexMap<String, CheckResult> {
    let mut results = IndexMap::new();
    let mut r2_cached: Option<Result<CheckResult, HttpError>> = None;

    for name in names {
        let outcome = match name.as_str() {
            "R2_ACCOUNT_ID" | "R2_ACCESS_KEY_ID" | "R2_SECRET_ACCESS_KEY" => {
                if env_get(env, name).is_empty() {
                    Some(Ok(missing(name)))
                } else {
                    let cached = r2_cached.get_or_insert_with(|| io.r2(env));
                    Some(cached.clone())
                }
            }
            _ => check_one(name, env, io),
        };
        let mut res = match outcome {
            None => CheckResult {
                state: "unchecked".into(),
                detail: "no check exists for this secret yet".into(),
                expires: None,
            },
            Some(Ok(r)) => r,
            Some(Err(HttpError::Unreachable(why))) => CheckResult {
                state: "unreachable".into(),
                detail: format!("the service did not answer: {why}"),
                expires: None,
            },
            Some(Err(HttpError::Other(why))) => failed(format!("the check itself failed: {why}")),
        };
        res.detail = scrub(&res.detail, env);
        results.insert(name.clone(), res);
    }
    results
}
