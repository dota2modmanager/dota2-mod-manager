//! Discord REST API client, snowflake arithmetic and channel discovery for `mm-ci jc`.
//!
//! Never exposes the bot token in logs or errors.

use std::cmp::Ordering;

use serde_json::{json, Value};

use crate::dota_watch::http::Http;

pub const API_BASE: &str = "https://discord.com/api/v10";
pub const DISCORD_EPOCH_MS: i64 = 1_420_070_400_000;
/// View Channel + Send Messages + Send in Threads + Read History + Attach Files + Add Reactions + Change Nickname
pub const PERMS: u64 = 1024 + 2048 + 274_877_906_944 + 65536 + 32768 + 64 + 67_108_864;

pub fn is_textual(ch_type: i64) -> bool {
    matches!(ch_type, 0 | 5 | 10 | 11 | 12)
}

pub fn is_forum(ch_type: i64) -> bool {
    matches!(ch_type, 15 | 16)
}

/// Convert Unix epoch milliseconds to a Discord snowflake string (64-bit unsigned integer).
pub fn id_at(ms: i64) -> String {
    let delta = (ms - DISCORD_EPOCH_MS).max(0) as u64;
    (delta << 22).to_string()
}

/// Compare two Discord snowflake IDs as unsigned 64-bit integers (never `f64`).
pub fn cmp_id(a: &str, b: &str) -> Ordering {
    match (a.parse::<u64>(), b.parse::<u64>()) {
        (Ok(x), Ok(y)) => x.cmp(&y),
        _ => a.len().cmp(&b.len()).then_with(|| a.cmp(b)),
    }
}

pub fn scrub_token(msg: String, token: &str) -> String {
    if token.is_empty() {
        msg
    } else {
        msg.replace(token, "[redacted]")
    }
}

pub struct DiscordApi<'a> {
    pub http: &'a dyn Http,
    pub token: &'a str,
    pub sleep_ms: &'a dyn Fn(u64),
}

impl<'a> DiscordApi<'a> {
    /// Call a Discord REST route with up to 6 attempts on HTTP 429 (`retry_after`).
    /// Returns `Ok(None)` on 204, 403, or (when `quiet404` is set) 404.
    pub fn request(
        &self,
        method: &str,
        route: &str,
        body: Option<&Value>,
        quiet404: bool,
    ) -> Result<Option<Value>, String> {
        let auth = format!("Bot {}", self.token);
        let url = format!("{API_BASE}{route}");
        let what = format!("{method} {route}");
        let payload = match body {
            Some(v) => Some(serde_json::to_vec(v).map_err(|e| e.to_string())?),
            None => None,
        };
        for _attempt in 0..6 {
            let mut headers: Vec<(&str, &str)> = vec![
                ("Authorization", auth.as_str()),
                ("User-Agent", "DiscordBot (local-cli, 1.0)"),
            ];
            if payload.is_some() {
                headers.push(("Content-Type", "application/json"));
            }
            let res = self
                .http
                .request(&what, method, &url, &headers, payload.as_deref())
                .map_err(|e| scrub_token(e, self.token))?;
            if res.status == 429 {
                let retry_after = res
                    .json()
                    .ok()
                    .and_then(|j| j.get("retry_after").and_then(Value::as_f64))
                    .filter(|&v| v.is_finite() && v > 0.0)
                    .unwrap_or(1.0);
                let wait = (retry_after * 1000.0).ceil() as u64 + 100;
                (self.sleep_ms)(wait);
                continue;
            }
            if res.status == 403 || (res.status == 404 && quiet404) {
                return Ok(None);
            }
            if !res.ok() {
                let text = scrub_token(String::from_utf8_lossy(&res.body).into_owned(), self.token);
                return Err(format!("{method} {route} -> {} {text}", res.status));
            }
            if res.status == 204 || res.body.is_empty() {
                return Ok(None);
            }
            let parsed = res.json().map_err(|e| scrub_token(e, self.token))?;
            return Ok(Some(parsed));
        }
        Err(format!("{method} {route}: rate limited too long"))
    }

    pub fn get(&self, route: &str) -> Result<Option<Value>, String> {
        self.request("GET", route, None, false)
    }

    pub fn get_quiet404(&self, route: &str) -> Result<Option<Value>, String> {
        self.request("GET", route, None, true)
    }

    pub fn post(&self, route: &str, body: Option<&Value>) -> Result<Option<Value>, String> {
        self.request("POST", route, body, false)
    }

    pub fn put(&self, route: &str) -> Result<Option<Value>, String> {
        self.request("PUT", route, None, false)
    }

    pub fn patch(&self, route: &str, body: &Value) -> Result<Option<Value>, String> {
        self.request("PATCH", route, Some(body), false)
    }

    /// Fetch raw bytes from an external CDN URL (no Bot auth header, URL redacted on error).
    pub fn download_cdn(&self, url: &str) -> Result<Vec<u8>, String> {
        let res = self
            .http
            .request("discord attachment", "GET", url, &[], None)
            .map_err(|e| scrub_token(e, self.token))?;
        if !res.ok() {
            return Err(format!("attachment download -> HTTP {}", res.status));
        }
        Ok(res.body)
    }
}

/// Discover guilds, channels, active threads and recently archived public threads.
pub fn discover_channels(api: &DiscordApi) -> Result<Vec<Value>, String> {
    let guilds = api
        .get("/users/@me/guilds")?
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default();
    let mut list: Vec<Value> = Vec::new();
    for g in &guilds {
        let gid = g.get("id").and_then(Value::as_str).unwrap_or("");
        let gname = g.get("name").and_then(Value::as_str).unwrap_or("");
        let chans = api
            .get(&format!("/guilds/{gid}/channels"))?
            .and_then(|v| v.as_array().cloned())
            .unwrap_or_default();
        let name_of = |id: &str| -> Option<String> {
            chans
                .iter()
                .find(|c| c.get("id").and_then(Value::as_str) == Some(id))
                .and_then(|c| c.get("name").and_then(Value::as_str))
                .map(str::to_string)
        };
        let push = |list: &mut Vec<Value>, c: &Value, parent: Option<String>| {
            let parent_val = parent
                .or_else(|| c.get("parent_id").and_then(Value::as_str).and_then(name_of))
                .map(Value::String)
                .unwrap_or(Value::Null);
            list.push(json!({
                "id": c.get("id").cloned().unwrap_or(Value::Null),
                "name": c.get("name").cloned().unwrap_or(Value::Null),
                "type": c.get("type").cloned().unwrap_or(json!(0)),
                "guild": gid,
                "guildName": gname,
                "parent": parent_val,
            }));
        };
        for c in &chans {
            let t = c.get("type").and_then(Value::as_i64).unwrap_or(-1);
            if is_textual(t) || is_forum(t) {
                push(&mut list, c, None);
            }
        }
        if let Some(active) = api.get(&format!("/guilds/{gid}/threads/active"))? {
            for t in active
                .get("threads")
                .and_then(Value::as_array)
                .map(Vec::as_slice)
                .unwrap_or(&[])
            {
                let parent = t.get("parent_id").and_then(Value::as_str).and_then(name_of);
                push(&mut list, t, parent);
            }
        }
        for c in &chans {
            let t = c.get("type").and_then(Value::as_i64).unwrap_or(-1);
            if is_forum(t) || t == 0 || t == 5 {
                let cid = c.get("id").and_then(Value::as_str).unwrap_or("");
                let cname = c.get("name").and_then(Value::as_str).map(str::to_string);
                if let Some(arch) = api.get(&format!("/channels/{cid}/threads/archived/public?limit=50"))? {
                    for th in arch
                        .get("threads")
                        .and_then(Value::as_array)
                        .map(Vec::as_slice)
                        .unwrap_or(&[])
                    {
                        let tid = th.get("id").and_then(Value::as_str).unwrap_or("");
                        if !list.iter().any(|x| x.get("id").and_then(Value::as_str) == Some(tid)) {
                            push(&mut list, th, cname.clone());
                        }
                    }
                }
            }
        }
    }
    Ok(list)
}
