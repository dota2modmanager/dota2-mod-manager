//! Dropping replaced objects from Cloudflare's edge cache.
//!
//! Replacing an object in R2 does not replace what Cloudflare already cached. Needs
//! `CLOUDFLARE_ZONE_ID` and a token (`CLOUDFLARE_PURGE_TOKEN` or `CLOUDFLARE_API_TOKEN`) allowed
//! to purge that zone. Never returns Err: missing credentials come back as `skipped`, refused or
//! failed batches are counted in `failed`, and `r2-sync` turns either into a red job.

use std::collections::HashSet;

use serde_json::{json, Value};

use crate::dota_watch::http::Http;

#[derive(Debug, Clone, Default)]
pub struct PurgeEnv {
    pub zone_id: String,
    pub purge_token: String,
}

impl PurgeEnv {
    pub fn from_env() -> Self {
        let zone_id = std::env::var("CLOUDFLARE_ZONE_ID").unwrap_or_default();
        let purge_token = std::env::var("CLOUDFLARE_PURGE_TOKEN")
            .ok()
            .filter(|s| !s.is_empty())
            .or_else(|| std::env::var("CLOUDFLARE_API_TOKEN").ok())
            .unwrap_or_default();
        Self {
            zone_id,
            purge_token,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PurgeResult {
    pub purged: usize,
    pub failed: usize,
    pub skipped: Option<String>,
}

pub fn purge_cache(
    http: &dyn Http,
    urls: &[String],
    env: &PurgeEnv,
    log: &mut dyn FnMut(&str),
) -> PurgeResult {
    let mut seen = HashSet::new();
    let mut unique: Vec<&str> = Vec::new();
    for u in urls {
        if !u.is_empty() && seen.insert(u.as_str()) {
            unique.push(u.as_str());
        }
    }
    if unique.is_empty() {
        return PurgeResult {
            purged: 0,
            failed: 0,
            skipped: None,
        };
    }

    if env.zone_id.is_empty() || env.purge_token.is_empty() {
        log(&format!(
            "cache: {} replaced object(s) want purging, and CLOUDFLARE_ZONE_ID / a token with Cache Purge are not set",
            unique.len()
        ));
        return PurgeResult {
            purged: 0,
            failed: 0,
            skipped: Some("no credentials".into()),
        };
    }

    let endpoint = format!(
        "https://api.cloudflare.com/client/v4/zones/{}/purge_cache",
        env.zone_id
    );
    let auth = format!("Bearer {}", env.purge_token);
    let mut purged = 0usize;
    let mut failed = 0usize;

    // The Cloudflare API takes at most 30 URLs per call.
    for batch in unique.chunks(30) {
        let payload = serde_json::to_vec(&json!({ "files": batch })).unwrap_or_default();
        let headers = [
            ("authorization", auth.as_str()),
            ("content-type", "application/json"),
        ];
        match http.request(
            "cloudflare purge_cache",
            "POST",
            &endpoint,
            &headers,
            Some(&payload),
        ) {
            Ok(res) => {
                let body: Value = res.json().unwrap_or_else(|_| json!({}));
                let success_false = body.get("success") == Some(&Value::Bool(false));
                if !res.ok() || success_false {
                    let why = body
                        .get("errors")
                        .and_then(Value::as_array)
                        .map(|errs| {
                            errs.iter()
                                .filter_map(|e| e.get("message").and_then(Value::as_str))
                                .collect::<Vec<_>>()
                                .join("; ")
                        })
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| format!("HTTP {}", res.status));
                    log(&format!(
                        "cache: purge refused for {} url(s): {why}",
                        batch.len()
                    ));
                    failed += batch.len();
                    continue;
                }
                purged += batch.len();
            }
            Err(err) => {
                let safe = if env.purge_token.len() >= 8 {
                    err.replace(&env.purge_token, "***")
                } else {
                    err
                };
                log(&format!(
                    "cache: purge failed for {} url(s): {safe}",
                    batch.len()
                ));
                failed += batch.len();
            }
        }
    }

    if purged > 0 {
        log(&format!(
            "cache: purged {purged} of {} replaced object(s)",
            unique.len()
        ));
    }
    PurgeResult {
        purged,
        failed,
        skipped: None,
    }
}
