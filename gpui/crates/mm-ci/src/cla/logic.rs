//! Pure CLA rules: signature matching, unsigned commit author detection, base64 ledger codec
//! and reminder message formatting.

use std::collections::HashSet;

use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use serde_json::{json, Value};

pub const SENTENCE: &str = "I have read the CLA Document and I hereby sign the CLA";
pub const SIGNING_ISSUE: u64 = 1026;
pub const BRANCH: &str = "cla-signatures";
pub const FILE: &str = "signatures/cla.json";
// TheFleece owns the copyright he writes; the bots write nothing anybody could own.
pub const ALLOWED: &[&str] = &["TheFleece", "dependabot[bot]", "github-actions[bot]"];
pub const MARK: &str = "<!-- cla-reminder -->";
pub const DOC: &str = "https://github.com/dota2modmanager/dota2-mod-manager/blob/main/docs/CLA.md";

/// The comment is a signature only if it is the sentence and nothing else.
pub fn is_signature(body: Option<&str>) -> bool {
    body.is_some_and(|s| s.trim_matches(|c: char| c.is_whitespace() || c == '\u{FEFF}') == SENTENCE)
}

/// Who still has to sign: commit authors without a GitHub account are listed by their git name,
/// because nobody can sign for an address. Preserves first-seen order and fails on malformed
/// GitHub commit objects rather than silently treating them as signed.
pub fn unsigned(commits: &[Value], signed: &[Value]) -> Result<Vec<String>, String> {
    let mut ids: HashSet<i64> = HashSet::with_capacity(signed.len());
    for entry in signed {
        if let Some(id) = entry.get("id").and_then(Value::as_i64) {
            ids.insert(id);
        }
    }

    let mut seen: HashSet<String> = HashSet::new();
    let mut missing: Vec<String> = Vec::new();
    let mut push_unique = |label: String| {
        if seen.insert(label.clone()) {
            missing.push(label);
        }
    };

    for c in commits {
        let author = c.get("author");
        if author.is_none() || author == Some(&Value::Null) {
            let name = c
                .get("commit")
                .and_then(|x| x.get("author"))
                .and_then(|x| x.get("name"))
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .unwrap_or("unknown");
            push_unique(format!("{name} (no GitHub account on this commit's email)"));
        } else {
            let a = author.ok_or_else(|| "commit author missing".to_string())?;
            let login = a
                .get("login")
                .and_then(Value::as_str)
                .ok_or_else(|| "commit author missing login".to_string())?;
            let id = a
                .get("id")
                .and_then(Value::as_i64)
                .ok_or_else(|| format!("commit author @{login} missing id"))?;
            if !ALLOWED.contains(&login) && !ids.contains(&id) {
                push_unique(format!("@{login}"));
            }
        }
    }
    Ok(missing)
}

/// Decode `signatures/cla.json` from a GitHub `/contents/` response object.
pub fn decode_signatures_file(file: &Value) -> Result<(String, Vec<Value>), String> {
    let sha = file
        .get("sha")
        .and_then(Value::as_str)
        .ok_or_else(|| "CLA file response missing sha".to_string())?
        .to_string();
    let content_b64 = file
        .get("content")
        .and_then(Value::as_str)
        .ok_or_else(|| "CLA file response missing content".to_string())?;
    let compact: String = content_b64
        .chars()
        .filter(|c| !c.is_ascii_whitespace())
        .collect();
    let raw = STANDARD
        .decode(compact.as_bytes())
        .map_err(|e| format!("invalid base64 in {FILE}: {e}"))?;
    let json: Value =
        serde_json::from_slice(&raw).map_err(|e| format!("invalid JSON in {FILE}: {e}"))?;
    let list = match json.get("signedContributors") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(arr)) => arr.clone(),
        Some(_) => return Err(format!("{FILE}: signedContributors is not an array")),
    };
    Ok((sha, list))
}

/// Encode the updated signature list as base64 of pretty-printed JSON with a trailing newline,
/// matching `Buffer.from(\`${JSON.stringify({ signedContributors: list }, null, 2)}\n\`).toString('base64')`.
pub fn encode_signatures_b64(list: &[Value]) -> Result<String, String> {
    let body = json!({ "signedContributors": list });
    let mut text = serde_json::to_string_pretty(&body).map_err(|e| e.to_string())?;
    text.push('\n');
    Ok(STANDARD.encode(text.as_bytes()))
}

pub fn reminder_body(missing: &[String]) -> String {
    format!(
        "{MARK}\nThank you for the pull request. Before it can merge, {} need to sign the [Contributor Licence Agreement]({DOC}). You keep your copyright; the agreement lets the maintainers take down stolen and repacked copies of your code. To sign, post this comment here:\n\n```\n{SENTENCE}\n```\n\nOne signature covers all your contributions, earlier and later.",
        missing.join(", ")
    )
}
