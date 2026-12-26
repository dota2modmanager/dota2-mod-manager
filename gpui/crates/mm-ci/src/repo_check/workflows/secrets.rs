//! Secret registry rules: every secret referenced in workflows is registered, checked daily in
//! `radar.yml`, documented with expiry and rotation, and never a personal access token.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use super::{re, read_json, read_wf, wf_path, workflow_files, CREDENTIALS_JSON, WF_DIR};
use crate::repo_check::{Problem, Repo, Rule};

pub fn rules() -> Vec<Rule> {
    vec![
        Rule {
            id: "workflows/secrets-registry",
            run: secrets_registry,
        },
        Rule {
            id: "workflows/secrets-in-radar",
            run: secrets_in_radar,
        },
        Rule {
            id: "workflows/secrets-metadata",
            run: secrets_metadata,
        },
    ]
}

fn secret_registry(repo: &dyn Repo, rule: &'static str) -> Result<serde_json::Map<String, Value>, Problem> {
    let val = read_json(repo, rule, CREDENTIALS_JSON)?;
    let obj = val
        .get("secrets")
        .and_then(Value::as_object)
        .ok_or_else(|| Problem::new(rule, CREDENTIALS_JSON, "missing `secrets` object"))?;
    if obj.is_empty() {
        return Err(Problem::new(rule, CREDENTIALS_JSON, "`secrets` object is empty"));
    }
    Ok(obj.clone())
}

/// Every secret a workflow reads is in `.github/credentials.json`, and the registry lists nothing unused.
fn secrets_registry(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "workflows/secrets-registry";
    let registry = match secret_registry(repo, ID) {
        Ok(r) => r,
        Err(p) => return vec![p],
    };
    let files = match workflow_files(repo, ID) {
        Ok(f) => f,
        Err(p) => return vec![p],
    };
    let sec_re = re!(r"secrets\.([A-Z0-9_]+)");
    let mut used: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut out = Vec::new();
    for f in files {
        let text = match read_wf(repo, ID, &f) {
            Ok(s) => s,
            Err(p) => {
                out.push(p);
                continue;
            }
        };
        for cap in sec_re.captures_iter(&text) {
            let name = &cap[1];
            if name != "GITHUB_TOKEN" {
                used.entry(name.to_string()).or_default().insert(f.clone());
            }
        }
    }
    if used.is_empty() {
        out.push(Problem::new(ID, WF_DIR, "no workflow secret references found"));
        return out;
    }
    for (name, where_used) in &used {
        if !registry.contains_key(name) {
            let list: Vec<&str> = where_used.iter().map(String::as_str).collect();
            out.push(Problem::new(
                ID,
                CREDENTIALS_JSON,
                format!(
                    "read by a workflow but missing from registry: {name} ({})",
                    list.join(", ")
                ),
            ));
        }
    }
    for name in registry.keys() {
        if !used.contains_key(name) {
            out.push(Problem::new(
                ID,
                CREDENTIALS_JSON,
                format!("listed in registry but no workflow reads it: {name}"),
            ));
        }
    }
    out
}

/// Every secret in the registry reaches the daily check in `radar.yml`, so none is reported
/// missing while it is set.
///
/// VIRUSTOTAL_API_KEY was added to the registry and to check-credentials, the secret was created,
/// and the morning check still called it missing: radar.yml passes each secret into that step by
/// hand, and this one had not been added to the list.
fn secrets_in_radar(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "workflows/secrets-in-radar";
    let registry = match secret_registry(repo, ID) {
        Ok(r) => r,
        Err(p) => return vec![p],
    };
    let radar = match read_wf(repo, ID, "radar.yml") {
        Ok(s) => s,
        Err(p) => return vec![p],
    };
    let Some((before_run, _)) = radar.split_once("run: gpui/target/release/mm-ci check-credentials") else {
        return vec![Problem::new(
            ID,
            wf_path("radar.yml"),
            "missing `run: gpui/target/release/mm-ci check-credentials` step",
        )];
    };
    let Some(env_at) = before_run.rfind("env:") else {
        return vec![Problem::new(
            ID,
            wf_path("radar.yml"),
            "missing `env:` block before `mm-ci check-credentials`",
        )];
    };
    let env = &before_run[env_at..];
    let mut out = Vec::new();
    for name in registry.keys() {
        let needle = format!("{name}: ${{{{ secrets.{name} }}}}");
        if !env.contains(&needle) {
            out.push(Problem::new(
                ID,
                wf_path("radar.yml"),
                format!("listed in {CREDENTIALS_JSON} but not handed to check-credentials: {name}"),
            ));
        }
    }
    out
}

/// The registry says what each secret is, when it expires and how to replace it, and refuses PATs.
///
/// A personal token expires on a schedule nobody watches and can do anything the account can;
/// the catalog bot's ran out on 2026-09-15.
fn secrets_metadata(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "workflows/secrets-metadata";
    let registry = match secret_registry(repo, ID) {
        Ok(r) => r,
        Err(p) => return vec![p],
    };
    let exp_re = re!(r"^(?:never|unknown|\d{4}-\d{2}-\d{2})$");
    let kind_pat = re!(r"(?i)personal");
    let name_pat = re!(r"(?:^|_)PAT$|PERSONAL");
    let mut out = Vec::new();
    for (name, val) in &registry {
        let Some(obj) = val.as_object() else {
            out.push(Problem::new(
                ID,
                CREDENTIALS_JSON,
                format!("{name}: entry is not an object"),
            ));
            continue;
        };
        for field in ["what", "kind", "expires", "rotate"] {
            let ok = obj
                .get(field)
                .and_then(Value::as_str)
                .is_some_and(|s| !s.trim().is_empty());
            if !ok {
                out.push(Problem::new(ID, CREDENTIALS_JSON, format!("{name}: no {field}")));
            }
        }
        if let Some(exp) = obj.get("expires").and_then(Value::as_str) {
            if !exp.is_empty() && !exp_re.is_match(exp) {
                out.push(Problem::new(
                    ID,
                    CREDENTIALS_JSON,
                    format!("{name}: expires \"{exp}\" is not a date, never or unknown"),
                ));
            }
        }
        let kind = obj.get("kind").and_then(Value::as_str).unwrap_or("");
        if kind_pat.is_match(kind) || name_pat.is_match(name) {
            out.push(Problem::new(
                ID,
                CREDENTIALS_JSON,
                format!("{name}: personal access tokens are not used here, use a deploy key or the workflow token"),
            ));
        }
    }
    out
}
