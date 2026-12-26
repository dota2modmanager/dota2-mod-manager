//! Rule ported from `test/error-help.test.ts`: every troubleshooting anchor `toast_help.rs`
//! can link to exists in `site/src/i18n/docs.ts` in both English and Russian.

use std::collections::BTreeSet;

use super::{Problem, Repo, Rule};

const TOAST_FILE: &str = "gpui/app/src/toast_help.rs";
const DOCS_FILE: &str = "site/src/i18n/docs.ts";

pub fn rules() -> Vec<Rule> {
    vec![Rule {
        id: "error-help/troubleshooting-anchors",
        run: troubleshooting_anchors,
    }]
}

fn parse_toast_anchors(rust: &str) -> Option<Vec<String>> {
    let start = rust.find("const SECTIONS:")?;
    let eq = rust[start..].find("= &[\n")?;
    let body_start = start + eq + "= &[\n".len();
    let body_end = rust[body_start..].find("\n];")?;
    let table = &rust[body_start..body_start + body_end];
    let mut anchors = Vec::new();
    for line in table.lines() {
        if let Some(rest) = line.strip_prefix("    (\"") {
            if let Some((anchor, after)) = rest.split_once("\", &[") {
                if !anchor.is_empty()
                    && anchor
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
                    && !after.is_empty()
                {
                    anchors.push(anchor.to_string());
                }
            }
        }
    }
    Some(anchors)
}

/// Extract block `id` strings from the `en` and `ru` `troubleshooting` entries in `site/src/i18n/docs.ts`.
fn parse_troubleshooting_ids(ts: &str) -> Option<(BTreeSet<String>, BTreeSet<String>)> {
    let mut sections: Vec<BTreeSet<String>> = Vec::new();
    let mut search = 0;
    while let Some(rel) = ts[search..].find("troubleshooting: {") {
        let start = search + rel + "troubleshooting: {".len();
        let Some(blocks_rel) = ts[start..].find("blocks: [") else {
            break;
        };
        let mut i = start + blocks_rel + "blocks: [".len();
        let bytes = ts.as_bytes();
        let mut depth = 1usize;
        let mut in_str: Option<u8> = None;
        let block_start = i;
        while i < bytes.len() && depth > 0 {
            let b = bytes[i];
            if let Some(q) = in_str {
                if b == b'\\' {
                    i += 2;
                    continue;
                }
                if b == q {
                    in_str = None;
                }
            } else {
                match b {
                    b'\'' | b'"' | b'`' => in_str = Some(b),
                    b'[' => depth += 1,
                    b']' => depth -= 1,
                    _ => {}
                }
            }
            i += 1;
        }
        let slice = &ts[block_start..i.saturating_sub(1)];
        let mut ids = BTreeSet::new();
        let mut pos = 0;
        while let Some(id_rel) = slice[pos..].find("id:") {
            let at = pos + id_rel;
            let prev_ok =
                at == 0 || !(slice.as_bytes()[at - 1].is_ascii_alphanumeric() || slice.as_bytes()[at - 1] == b'_');
            if !prev_ok {
                pos = at + 3;
                continue;
            }
            let after = slice[at + 3..].trim_start();
            let q = after.as_bytes().first().copied();
            if q == Some(b'\'') || q == Some(b'"') {
                let qch = q.unwrap() as char;
                if let Some(end) = after[1..].find(qch) {
                    ids.insert(after[1..1 + end].to_string());
                }
            }
            pos = at + 3;
        }
        sections.push(ids);
        search = i;
    }
    if sections.len() < 2 {
        return None;
    }
    Some((sections.remove(0), sections.remove(0)))
}

fn troubleshooting_anchors(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "error-help/troubleshooting-anchors";
    let rust = match repo.read_lf(TOAST_FILE) {
        Ok(s) => s,
        Err(e) => return vec![Problem::new(ID, TOAST_FILE, e)],
    };
    let docs_ts = match repo.read_lf(DOCS_FILE) {
        Ok(s) => s,
        Err(e) => return vec![Problem::new(ID, DOCS_FILE, e)],
    };

    let mut out = Vec::new();
    if !rust.contains("docs/troubleshooting/") {
        out.push(Problem::new(
            ID,
            TOAST_FILE,
            "toast_help.rs no longer points at docs/troubleshooting/",
        ));
    }

    let anchors = match parse_toast_anchors(&rust) {
        Some(a) => a,
        None => {
            out.push(Problem::new(ID, TOAST_FILE, "could not find `const SECTIONS` table"));
            return out;
        }
    };
    if anchors.len() < 5 {
        out.push(Problem::new(
            ID,
            TOAST_FILE,
            format!(
                "expected at least 5 troubleshooting sections in SECTIONS, found {}",
                anchors.len()
            ),
        ));
    }
    if anchors.first().map(String::as_str) != Some("workshop-tools") {
        out.push(Problem::new(
            ID,
            TOAST_FILE,
            "expected \"workshop-tools\" to be the first entry in SECTIONS",
        ));
    }

    let Some((en_ids, ru_ids)) = parse_troubleshooting_ids(&docs_ts) else {
        out.push(Problem::new(
            ID,
            DOCS_FILE,
            "could not parse both en and ru troubleshooting block lists",
        ));
        return out;
    };

    for (lang, ids) in [("en", &en_ids), ("ru", &ru_ids)] {
        for anchor in &anchors {
            if !ids.contains(anchor) {
                out.push(Problem::new(
                    ID,
                    DOCS_FILE,
                    format!("{lang}: troubleshooting guide has no #{anchor} section"),
                ));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::repo_check::MemRepo;

    fn base_repo() -> MemRepo {
        let rust = r#"
const SECTIONS: &[(&str, &[&str])] = &[
    ("workshop-tools", &["workshop tools"]),
    ("patch", &["patch"]),
    ("crash", &["crash"]),
    ("conflict", &["conflict"]),
    ("nothing", &["nothing"]),
];
fn url() { let _ = "docs/troubleshooting/"; }
"#;
        let docs = r#"
const en = {
  troubleshooting: {
    blocks: [
      { k: 'h2', t: 'A', id: 'workshop-tools' },
      { k: 'h2', t: 'B', id: 'patch' },
      { k: 'h2', t: 'C', id: 'crash' },
      { k: 'h2', t: 'D', id: 'conflict' },
      { k: 'h2', t: 'E', id: 'nothing' },
    ],
  },
};
const ru = {
  troubleshooting: {
    blocks: [
      { k: 'h2', t: 'A', id: 'workshop-tools' },
      { k: 'h2', t: 'B', id: 'patch' },
      { k: 'h2', t: 'C', id: 'crash' },
      { k: 'h2', t: 'D', id: 'conflict' },
      { k: 'h2', t: 'E', id: 'nothing' },
    ],
  },
};
"#;
        MemRepo::new().with_file(TOAST_FILE, rust).with_file(DOCS_FILE, docs)
    }

    #[test]
    fn troubleshooting_anchors_passes_and_catches_missing_ru_anchor() {
        let mut repo = base_repo();
        assert!(troubleshooting_anchors(&repo).is_empty());

        let broken = repo
            .read_lf(DOCS_FILE)
            .unwrap()
            .replacen("id: 'crash'", "id: 'other'", 1);
        repo.set_file(DOCS_FILE, broken);
        let probs = troubleshooting_anchors(&repo);
        assert_eq!(probs.len(), 1);
        assert!(probs[0].message.contains("#crash"));
    }
}
