//! Pure decisions of `mm-ci r2-sync`: stale copies, published checksums, budget math,
//! repository tree preview extraction, content types and credential shape checks.

use std::collections::{HashMap, HashSet};

use indexmap::IndexMap;
use mm_core::js::to_fixed;
use serde_json::{Map, Value};

use super::client::sha256_hex;
use crate::js::slice_utf16;

const GB: f64 = 1024.0 * 1024.0 * 1024.0;
const NEARLY_FULL: f64 = 0.95;

/// Objects in the bucket whose size differs from what upstream now reports.
/// An object whose upstream size is unknown (the HEAD failed) is left alone.
pub fn stale_copies(
    present: &[&str],
    upstream: &HashMap<String, u64>,
    have: &IndexMap<String, u64>,
) -> HashSet<String> {
    present
        .iter()
        .filter(|path| {
            upstream
                .get(**path)
                .is_some_and(|up| have.get(**path) != Some(up))
        })
        .map(|p| (*p).to_string())
        .collect()
}

/// The SHA-256 the catalog publishes for a mirrored archive, or None when absent or malformed.
pub fn published_hash(published: &Map<String, Value>, object_path: &str) -> Option<String> {
    let rest = object_path.strip_prefix("assets/files/")?;
    let (cat, file) = rest.rsplit_once('/')?;
    if cat.is_empty() || file.is_empty() {
        return None;
    }
    let key = format!("{cat}/{file}");
    let val = published.get(&key)?.as_str()?;
    if val.len() == 64 && val.bytes().all(|b| b.is_ascii_hexdigit()) {
        Some(val.to_ascii_lowercase())
    } else {
        None
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BodyCheck {
    pub ok: bool,
    pub got: Option<String>,
}

/// Measure fetched bytes against the catalog's published hash when one exists.
pub fn check_body(body: &[u8], want: Option<&str>) -> BodyCheck {
    let Some(want) = want.filter(|s| !s.is_empty()) else {
        return BodyCheck {
            ok: true,
            got: None,
        };
    };
    let got = sha256_hex(body);
    BodyCheck {
        ok: got == want,
        got: Some(got),
    }
}

/// Whether an object of `size` bytes fits inside `budget`, accounting for the copy it replaces.
pub fn fits(used: u64, budget: u64, already: u64, size: u64) -> bool {
    (used as i128) - (already as i128) + (size as i128) <= (budget as i128)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BudgetNote {
    pub warn: bool,
    pub text: String,
}

/// Whether the size of the bucket needs saying out loud as a GitHub Actions warning.
pub fn budget_note(used: u64, budget: u64, stopped: &str) -> BudgetNote {
    let gb = |n: f64| to_fixed(n / GB, 2);
    if stopped == "budget" {
        return BudgetNote {
            warn: true,
            text: format!(
                "the mirror is full at {} GB of {} and stopped copying, so new mods are not being mirrored. Give it more room where the bucket has it (--budget), lower the cap on one archive (--max-file), or take the heaviest archives out.",
                gb(used as f64),
                gb(budget as f64)
            ),
        };
    }
    let left = (budget as f64) - (used as f64);
    if left <= (budget as f64) * (1.0 - NEARLY_FULL) {
        return BudgetNote {
            warn: true,
            text: format!(
                "the mirror has {} GB left of {}. The catalog grows by roughly 50 MB a day, so this is weeks away, not months.",
                gb(left),
                gb(budget as f64)
            ),
        };
    }
    BudgetNote {
        warn: false,
        text: format!("{} GB of the budget still free", gb(left)),
    }
}

/// Every preview blob in a GitHub git/trees listing, with its path as the bucket stores it.
pub fn preview_paths(listing: &Value) -> Vec<String> {
    let Some(tree) = listing.get("tree").and_then(Value::as_array) else {
        return Vec::new();
    };
    tree.iter()
        .filter_map(|entry| {
            let kind = entry.get("type").and_then(Value::as_str)?;
            let path = entry.get("path").and_then(Value::as_str)?;
            if kind == "blob" && path.starts_with("assets/previews/") {
                Some(path.to_string())
            } else {
                None
            }
        })
        .collect()
}

pub fn content_type_of(key: &str) -> &'static str {
    let ext = key.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "ico" => "image/x-icon",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "ogg" => "audio/ogg",
        _ => "application/octet-stream",
    }
}

/// Mask a credential into its character-class shape (`0` digit, `x` a-f, `a` g-z, `A` A-Z)
/// so misformatted secrets can be diagnosed without ever printing a value.
pub fn shape_of(v: &str) -> String {
    v.chars()
        .map(|c| match c {
            '0'..='9' => '0',
            'a'..='f' => 'x',
            'g'..='z' => 'a',
            'A'..='Z' => 'A',
            other => other,
        })
        .collect()
}

fn is_lower_hex(s: &str, len: usize) -> bool {
    s.len() == len
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Validate R2 credential presence and hex shapes without ever including secret values in errors.
pub fn validate_sync_credentials(account: &str, key: &str, secret: &str) -> Result<(), String> {
    if account.is_empty() || key.is_empty() || secret.is_empty() {
        return Err("needs R2_ACCOUNT_ID, R2_ACCESS_KEY_ID and R2_SECRET_ACCESS_KEY".into());
    }
    let mut wrong: Vec<(&str, &str, &str)> = Vec::new();
    if !is_lower_hex(account, 32) {
        wrong.push((
            "R2_ACCOUNT_ID",
            account,
            "32 hex characters, the id in the dashboard URL right after dash.cloudflare.com/",
        ));
    }
    if !is_lower_hex(key, 32) {
        wrong.push((
            "R2_ACCESS_KEY_ID",
            key,
            "32 hex characters, shown once when the R2 API token is created",
        ));
    }
    if !is_lower_hex(secret, 64) {
        wrong.push((
            "R2_SECRET_ACCESS_KEY",
            secret,
            "64 hex characters, shown next to the access key id",
        ));
    }
    if wrong.is_empty() {
        return Ok(());
    }
    let mut lines = Vec::with_capacity(wrong.len() + 1);
    for (name, value, want) in wrong {
        let shape = shape_of(value);
        let shown = slice_utf16(&shape, 60);
        let len = value.encode_utf16().count();
        lines.push(format!(
            "{name}: {len} characters, shaped like \"{shown}\" - expected {want}"
        ));
    }
    lines.push(
        "Shapes only, no values. 0 is a digit, x is a-f, a is any other letter, A is uppercase."
            .into(),
    );
    Err(lines.join("\n"))
}
