//! HTTP clients for Bing Webmaster, Google Search Console, Yandex Webmaster, GitHub Releases and
//! the site's sitemaps. Every network call goes through `Http` so tests can feed canned answers,
//! and no API key, OAuth token or service account key is ever placed in an error message.

use std::cell::RefCell;

use serde_json::Value;
use url::Url;

use super::fmt::js_slice_prefix;
use super::report::SeoEnv;
use super::state::count_locs;
use crate::dota_watch::http::Http;
use crate::google_auth::google_access_token_at;

const GOOGLE_SCOPE: &str = "https://www.googleapis.com/auth/webmasters.readonly";

pub struct SeoClients<'a> {
    pub http: &'a dyn Http,
    pub env: &'a SeoEnv,
    pub now_ms: i64,
    google_token: RefCell<Option<String>>,
}

impl<'a> SeoClients<'a> {
    pub fn new(http: &'a dyn Http, env: &'a SeoEnv, now_ms: i64) -> Self {
        Self {
            http,
            env,
            now_ms,
            google_token: RefCell::new(None),
        }
    }

    /// Bing's JSON API: one key, one site, everything as a GET.
    pub fn bing(&self, method: &str, params: &[(&str, &str)]) -> Result<Value, String> {
        if self.env.bing_key.is_empty() {
            return Err("BING_API_KEY is not set".into());
        }
        let mut url = Url::parse(&format!(
            "https://ssl.bing.com/webmaster/api.svc/json/{method}"
        ))
        .map_err(|_| format!("{method}: invalid URL"))?;
        {
            let mut q = url.query_pairs_mut();
            q.append_pair("apikey", &self.env.bing_key);
            q.append_pair("siteUrl", &self.env.site);
            for (k, v) in params {
                q.append_pair(k, v);
            }
        }
        // The key rides in the query string, so `what` is only the method name and never the URL.
        let res = self
            .http
            .request(
                method,
                "GET",
                url.as_str(),
                &[("Accept", "application/json")],
                None,
            )
            .map_err(|e| redact_secret(&e, &self.env.bing_key))?;
        let body = String::from_utf8_lossy(&res.body);
        if !res.ok() {
            return Err(format!(
                "{method}: HTTP {} {}",
                res.status,
                js_slice_prefix(&body, 200)
            ));
        }
        let json: Value = serde_json::from_str(&body).map_err(|_| {
            format!(
                "{method}: answer was not JSON ({})",
                js_slice_prefix(&body, 120)
            )
        })?;
        // Bing wraps everything in { d: ... }, and d is sometimes a list and sometimes an object.
        if let Some(d) = json.get("d").filter(|v| !v.is_null()) {
            Ok(d.clone())
        } else {
            Ok(json)
        }
    }

    /// Cached Google Search Console OAuth2 access token for this run.
    fn google_token(&self) -> Result<String, String> {
        if let Some(tok) = self.google_token.borrow().as_ref() {
            return Ok(tok.clone());
        }
        let iat = u64::try_from(self.now_ms.div_euclid(1000)).unwrap_or(0);
        let tok = google_access_token_at(self.http, &self.env.google_key, GOOGLE_SCOPE, iat)?;
        *self.google_token.borrow_mut() = Some(tok.clone());
        Ok(tok)
    }

    /// Any Google API with the token. A body makes it a POST.
    pub fn google_call(&self, url: &str, body: Option<&Value>) -> Result<Value, String> {
        let token = self.google_token()?;
        let where_label = google_where(url);
        let auth = format!("Bearer {token}");
        let payload = match body {
            Some(v) => Some(serde_json::to_vec(v).map_err(|e| e.to_string())?),
            None => None,
        };
        let mut headers = vec![
            ("Authorization", auth.as_str()),
            ("Accept", "application/json"),
        ];
        let method = if payload.is_some() {
            headers.push(("Content-Type", "application/json"));
            "POST"
        } else {
            "GET"
        };
        let res = self
            .http
            .request(&where_label, method, url, &headers, payload.as_deref())
            .map_err(|e| redact_secret(&e, &token))?;
        let text = String::from_utf8_lossy(&res.body);
        if !res.ok() {
            return Err(format!(
                "{where_label}: HTTP {} {}",
                res.status,
                js_slice_prefix(&text, 200)
            ));
        }
        serde_json::from_str(&text).map_err(|_| {
            format!(
                "{where_label}: answer was not JSON ({})",
                js_slice_prefix(&text, 120)
            )
        })
    }

    /// Search Console v3, which is where searchAnalytics and sitemaps live.
    pub fn google(&self, pathname: &str, body: Option<&Value>) -> Result<Value, String> {
        self.google_call(
            &format!("https://www.googleapis.com/webmasters/v3/{pathname}"),
            body,
        )
    }

    /// Which property to read. Search Console keeps a domain property as "sc-domain:example.com"
    /// and a URL property as the address with its trailing slash, and asking for the wrong one is
    /// a 403, so the list of what the account can see decides rather than a guess in a constant.
    pub fn google_property(&self) -> Result<String, String> {
        let res = self.google("sites", None)?;
        let entries = res
            .get("siteEntry")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        let exact = [
            format!("sc-domain:{}", self.env.host),
            format!("{}/", self.env.site),
            self.env.site.clone(),
        ];
        let found = entries
            .iter()
            .filter_map(|s| s.get("siteUrl").and_then(Value::as_str))
            .find(|u| exact.iter().any(|e| e == u))
            .or_else(|| {
                entries
                    .iter()
                    .filter_map(|s| s.get("siteUrl").and_then(Value::as_str))
                    .find(|u| u.contains(&self.env.host))
            });
        match found {
            Some(url) => Ok(url.to_string()),
            None => Err(format!(
                "the service account can see {} properties and none of them is {}. Add it under Settings, Users and permissions",
                entries.len(),
                self.env.host
            )),
        }
    }

    /// Yandex Webmaster v4. The token is a header, so nothing secret can end up in a logged URL.
    /// `what` names the request in an error: the path itself carries the account's number, and the
    /// log of a run is public.
    pub fn yandex(&self, what: &str, pathname: &str, params: &[(&str, &str)]) -> Result<Value, String> {
        if self.env.yandex_token.is_empty() {
            return Err("YANDEX_OAUTH_TOKEN is not set".into());
        }
        let mut url = Url::parse(&format!("https://api.webmaster.yandex.net/v4/{pathname}"))
            .map_err(|_| format!("{what}: invalid URL"))?;
        if !params.is_empty() {
            let mut q = url.query_pairs_mut();
            for (k, v) in params {
                q.append_pair(k, v);
            }
        }
        let auth = format!("OAuth {}", self.env.yandex_token);
        let res = self
            .http
            .request(
                what,
                "GET",
                url.as_str(),
                &[("Authorization", &auth), ("Accept", "application/json")],
                None,
            )
            .map_err(|e| redact_secret(&e, &self.env.yandex_token))?;
        let text = String::from_utf8_lossy(&res.body);
        if !res.ok() {
            return Err(format!(
                "{what}: HTTP {} {}",
                res.status,
                js_slice_prefix(&text, 200)
            ));
        }
        serde_json::from_str(&text).map_err(|_| {
            format!(
                "{what}: answer was not JSON ({})",
                js_slice_prefix(&text, 120)
            )
        })
    }

    /// The host id is "https:example.com:443", colons and all, and it travels inside a path.
    pub fn yandex_host(&self) -> Result<(String, String), String> {
        let user = self.yandex("user", "user", &[])?;
        let user_id = match user.get("user_id") {
            Some(Value::Number(n)) if n.as_u64() != Some(0) => n.to_string(),
            Some(Value::String(s)) if !s.is_empty() => s.clone(),
            _ => return Err("the token did not resolve to a user".into()),
        };
        let hosts_val = self.yandex("user/hosts", &format!("user/{user_id}/hosts"), &[])?;
        let hosts = hosts_val
            .get("hosts")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        let mine: Vec<&Value> = hosts
            .iter()
            .filter(|h| {
                h.get("ascii_host_url")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .contains(&self.env.host)
            })
            .collect();
        // A site is usually listed under several addresses; the main mirror is the one with the data.
        let main = mine
            .iter()
            .copied()
            .find(|h| {
                let id = h.get("host_id").and_then(Value::as_str);
                let mirror = h
                    .get("main_mirror")
                    .and_then(|m| m.get("host_id"))
                    .and_then(Value::as_str);
                id.is_some() && id == mirror
            })
            .or_else(|| mine.first().copied());
        let Some(main) = main else {
            return Err(format!(
                "the token sees {} sites and none of them is {}",
                hosts.len(),
                self.env.host
            ));
        };
        if main.get("verified").and_then(Value::as_bool) != Some(true) {
            return Err(format!(
                "{} is in the account but not verified",
                self.env.host
            ));
        }
        let host_id = main
            .get("host_id")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        Ok((user_id, host_id))
    }

    /// GitHub's REST API. Public data, so a token only buys a higher rate limit.
    pub fn github(&self, pathname: &str) -> Result<Value, String> {
        let url = format!("https://api.github.com/{pathname}");
        let auth = format!("Bearer {}", self.env.gh_token);
        let mut headers = vec![
            ("Accept", "application/vnd.github+json"),
            ("User-Agent", "dota2-mod-manager-seo-report"),
        ];
        if !self.env.gh_token.is_empty() {
            headers.push(("Authorization", auth.as_str()));
        }
        let res = self
            .http
            .request(pathname, "GET", &url, &headers, None)
            .map_err(|e| redact_secret(&e, &self.env.gh_token))?;
        let text = String::from_utf8_lossy(&res.body);
        if !res.ok() {
            return Err(format!(
                "{pathname}: HTTP {} {}",
                res.status,
                js_slice_prefix(&text, 160)
            ));
        }
        serde_json::from_str(&text).map_err(|e| e.to_string())
    }

    /// How many pages the site asks to be indexed, read off its own sitemaps rather than typed in.
    pub fn sitemap_pages(&self) -> Option<usize> {
        let index_url = format!("{}/sitemap-index.xml", self.env.site);
        let index = match self
            .http
            .request("sitemap-index.xml", "GET", &index_url, &[], None)
        {
            Ok(r) if r.ok() => String::from_utf8_lossy(&r.body).into_owned(),
            Ok(_) => String::new(),
            Err(_) => return None,
        };
        let children = extract_loc_values(&index);
        if children.is_empty() {
            let n = count_locs(&index);
            return (n > 0).then_some(n);
        }
        let mut total = 0usize;
        for child in children {
            let body = match self.http.request("sitemap", "GET", &child, &[], None) {
                Ok(r) if r.ok() => String::from_utf8_lossy(&r.body).into_owned(),
                Ok(_) => String::new(),
                Err(_) => return None,
            };
            total += count_locs(&body);
        }
        (total > 0).then_some(total)
    }
}

/// Last two path segments of a Google URL, matching `new URL(url).pathname.split('/').slice(-2).join('/')`.
fn google_where(url: &str) -> String {
    let path = Url::parse(url)
        .map(|u| u.path().to_string())
        .unwrap_or_else(|_| url.to_string());
    let parts: Vec<&str> = path.split('/').collect();
    parts[parts.len().saturating_sub(2)..].join("/")
}

/// Matches `/<loc>([^<]+)<\/loc>/g`.
fn extract_loc_values(xml: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = xml;
    while let Some(pos) = rest.find("<loc>") {
        let after = &rest[pos + 5..];
        if let Some(close) = after.find("</loc>") {
            let inner = &after[..close];
            if !inner.is_empty() && !inner.contains('<') {
                out.push(inner.to_string());
            }
            rest = &after[close + 6..];
        } else {
            break;
        }
    }
    out
}

fn redact_secret(msg: &str, secret: &str) -> String {
    if !secret.is_empty() && msg.contains(secret) {
        msg.replace(secret, "[redacted]")
    } else {
        msg.to_string()
    }
}
