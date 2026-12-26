//! Rules ported from `test/labels.test.js`: `.github/labels.json` entries and cross-references.

use std::collections::BTreeSet;

use serde_json::Value;

use super::{Problem, Repo, Rule};

pub fn rules() -> Vec<Rule> {
    vec![
        Rule {
            id: "labels/valid-entries",
            run: valid_entries,
        },
        Rule {
            id: "labels/used-labels-defined",
            run: used_labels_defined,
        },
    ]
}

fn load_labels(repo: &dyn Repo, rule: &'static str) -> Result<Vec<Value>, Problem> {
    let raw = repo
        .read_text(".github/labels.json")
        .map_err(|e| Problem::new(rule, ".github/labels.json", e))?;
    let val: Value = serde_json::from_str(&raw)
        .map_err(|e| Problem::new(rule, ".github/labels.json", format!("invalid JSON: {e}")))?;
    val.get("labels")
        .and_then(Value::as_array)
        .cloned()
        .ok_or_else(|| Problem::new(rule, ".github/labels.json", "missing `labels` array"))
}

fn is_six_hex(s: &str) -> bool {
    s.len() == 6 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

fn valid_entries(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "labels/valid-entries";
    let labels = match load_labels(repo, ID) {
        Ok(v) => v,
        Err(p) => return vec![p],
    };
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    for entry in &labels {
        let name = entry.get("name").and_then(Value::as_str).unwrap_or("");
        if name.is_empty() {
            out.push(Problem::new(ID, ".github/labels.json", "label entry has no name"));
            continue;
        }
        let low = name.to_lowercase();
        if !seen.insert(low) {
            out.push(Problem::new(
                ID,
                ".github/labels.json",
                format!("{name} is listed twice; remove the duplicate"),
            ));
        }
        let color = entry.get("color").and_then(Value::as_str).unwrap_or("");
        if !is_six_hex(color) {
            out.push(Problem::new(
                ID,
                ".github/labels.json",
                format!("{name} has no six-digit hex colour"),
            ));
        }
        let desc = entry.get("description").and_then(Value::as_str).unwrap_or("");
        if desc.is_empty() || desc.encode_utf16().count() > 100 {
            out.push(Problem::new(
                ID,
                ".github/labels.json",
                format!("{name} needs a description of 1 to 100 characters (GitHub's limit)"),
            ));
        }
    }
    out
}

fn parse_fix_labels(src: &str) -> Option<Vec<String>> {
    let pos = src.find("FIX_LABELS")?;
    let after = &src[pos..];
    let lb = after.find('[')?;
    let rb = after[lb + 1..].find(']')?;
    let body = &after[lb + 1..lb + 1 + rb];
    let mut out = Vec::new();
    for part in body.split(',') {
        let s = part.trim();
        let unquoted = s
            .strip_prefix('\'')
            .and_then(|x| x.strip_suffix('\''))
            .or_else(|| s.strip_prefix('"').and_then(|x| x.strip_suffix('"')));
        if let Some(label) = unquoted.filter(|x| !x.is_empty()) {
            out.push(label.to_string());
        }
    }
    (!out.is_empty()).then_some(out)
}

fn extract_add_labels(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let needle = "--add-label";
    let mut pos = 0;
    while let Some(rel) = text[pos..].find(needle) {
        let mut i = pos + rel + needle.len();
        let bytes = text.as_bytes();
        let ws_start = i;
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i == ws_start || i >= bytes.len() {
            pos = i;
            continue;
        }
        let quote = bytes[i];
        if quote == b'"' || quote == b'\'' {
            let start = i + 1;
            if let Some(end) = text[start..].find(quote as char) {
                let val = &text[start..start + end];
                if !val.is_empty() {
                    out.push(val.to_string());
                }
                pos = start + end + 1;
                continue;
            }
        } else {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || matches!(bytes[i], b'_' | b':' | b'-')) {
                i += 1;
            }
            if i > start {
                out.push(text[start..i].to_string());
            }
            pos = i;
            continue;
        }
        pos = i + 1;
    }
    out
}

fn used_labels_defined(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "labels/used-labels-defined";
    let labels = match load_labels(repo, ID) {
        Ok(v) => v,
        Err(p) => return vec![p],
    };
    let names: BTreeSet<String> = labels
        .iter()
        .filter_map(|l| l.get("name").and_then(Value::as_str).map(String::from))
        .collect();

    let mut out = Vec::new();
    let mut needed: BTreeSet<String> = BTreeSet::new();
    needed.insert("good first issue".to_string());

    match repo.read_lf("tools/pr-test-rule.mjs") {
        Ok(src) => match parse_fix_labels(&src) {
            Some(list) => needed.extend(list),
            None => out.push(Problem::new(
                ID,
                "tools/pr-test-rule.mjs",
                "could not read FIX_LABELS array",
            )),
        },
        Err(e) => out.push(Problem::new(ID, "tools/pr-test-rule.mjs", e)),
    }

    match repo.list_dir(".github/ISSUE_TEMPLATE") {
        Ok(entries) => {
            for e in entries {
                if e.is_dir || !(e.name.ends_with(".yml") || e.name.ends_with(".yaml")) {
                    continue;
                }
                let rel = format!(".github/ISSUE_TEMPLATE/{}", e.name);
                match repo.read_lf(&rel) {
                    Ok(text) => {
                        for line in text.lines() {
                            if let Some(rest) = line.strip_prefix("labels:") {
                                let rest = rest.trim();
                                if let Some(inner) = rest.strip_prefix('[').and_then(|s| s.split(']').next()) {
                                    for item in inner.split(',') {
                                        let cleaned = item.trim().trim_matches(|c| c == '\'' || c == '"');
                                        if !cleaned.is_empty() {
                                            needed.insert(cleaned.to_string());
                                        }
                                    }
                                }
                                break;
                            }
                        }
                    }
                    Err(err) => out.push(Problem::new(ID, rel, err)),
                }
            }
        }
        Err(e) => out.push(Problem::new(ID, ".github/ISSUE_TEMPLATE", e)),
    }

    match repo.list_dir(".github/workflows") {
        Ok(entries) => {
            for e in entries {
                if e.is_dir || !(e.name.ends_with(".yml") || e.name.ends_with(".yaml")) {
                    continue;
                }
                let rel = format!(".github/workflows/{}", e.name);
                match repo.read_lf(&rel) {
                    Ok(text) => needed.extend(extract_add_labels(&text)),
                    Err(err) => out.push(Problem::new(ID, rel, err)),
                }
            }
        }
        Err(e) => out.push(Problem::new(ID, ".github/workflows", e)),
    }

    for n in needed {
        if !names.contains(&n) {
            out.push(Problem::new(
                ID,
                ".github/labels.json",
                format!(
                    "label \"{n}\" is used by tools, issue forms or workflows but missing from .github/labels.json"
                ),
            ));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::repo_check::MemRepo;

    fn base_repo() -> MemRepo {
        MemRepo::new()
            .with_file(
                ".github/labels.json",
                r#"{"labels":[
                  {"name":"bug","color":"d73a4a","description":"Broken"},
                  {"name":"regression","color":"b60205","description":"Broke again"},
                  {"name":"good first issue","color":"7057ff","description":"Starter"},
                  {"name":"major-update","color":"e99695","description":"Major"}
                ]}"#,
            )
            .with_file(
                "tools/pr-test-rule.mjs",
                "export const FIX_LABELS = ['bug', 'regression'];\n",
            )
            .with_file(".github/ISSUE_TEMPLATE/bug.yml", "labels: [\"bug\"]\n")
            .with_file(
                ".github/workflows/dep.yml",
                "run: gh pr edit --add-label \"major-update\"\n",
            )
    }

    #[test]
    fn valid_entries_catches_dupes_bad_color_and_long_description() {
        let mut repo = base_repo();
        assert!(valid_entries(&repo).is_empty());

        let long_desc = "x".repeat(101);
        repo.set_file(
            ".github/labels.json",
            format!(
                r#"{{"labels":[
                  {{"name":"Bug","color":"d73a4a","description":"ok"}},
                  {{"name":"bug","color":"xyz","description":"{long_desc}"}}
                ]}}"#
            ),
        );
        let probs = valid_entries(&repo);
        assert_eq!(probs.len(), 3);
    }

    #[test]
    fn used_labels_defined_catches_missing_workflow_label() {
        let mut repo = base_repo();
        assert!(used_labels_defined(&repo).is_empty());

        repo.set_file(
            ".github/workflows/dep.yml",
            "run: gh pr edit --add-label 'missing-label'\n",
        );
        let probs = used_labels_defined(&repo);
        assert_eq!(probs.len(), 1);
        assert!(probs[0].message.contains("missing-label"));
    }
}
