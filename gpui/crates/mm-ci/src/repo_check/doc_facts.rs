//! Rules ported from `test/doc-facts.test.js`: generated facts blocks in README.md and README.ru.md.

use serde_json::Value;

use super::{Problem, Repo, Rule};
use crate::repo_docs::doc_facts::{apply, render, FILES};

pub fn rules() -> Vec<Rule> {
    vec![
        Rule {
            id: "doc-facts/blocks-current",
            run: blocks_current,
        },
        Rule {
            id: "doc-facts/markers-present",
            run: markers_present,
        },
    ]
}

fn blocks_current(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "doc-facts/blocks-current";
    let raw = match repo.read_text("package.json") {
        Ok(s) => s,
        Err(e) => return vec![Problem::new(ID, "package.json", e)],
    };
    let pkg: Value = match serde_json::from_str(&raw) {
        Ok(v) => v,
        Err(e) => return vec![Problem::new(ID, "package.json", format!("invalid JSON: {e}"))],
    };
    let facts = render(&pkg);
    let mut out = Vec::new();
    for rel in FILES {
        let text = match repo.read_text(rel) {
            Ok(s) => s,
            Err(e) => {
                out.push(Problem::new(ID, rel, e));
                continue;
            }
        };
        if apply(&text, &facts) != text {
            out.push(Problem::new(
                ID,
                rel,
                "a facts block is out of date; run `npm run docs`",
            ));
        }
    }
    out
}

fn markers_present(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "doc-facts/markers-present";
    let mut out = Vec::new();
    let checks = [
        ("README.md", "<!-- facts:deps-en -->", "exactly four"),
        ("README.ru.md", "<!-- facts:deps-ru -->", "ровно четыре"),
    ];
    for (file, marker, stale_phrase) in checks {
        let text = match repo.read_text(file) {
            Ok(s) => s,
            Err(e) => {
                out.push(Problem::new(ID, file, e));
                continue;
            }
        };
        if !text.contains(marker) {
            out.push(Problem::new(
                ID,
                file,
                format!("missing generated block marker {marker}"),
            ));
        }
        if text.contains(stale_phrase) {
            out.push(Problem::new(
                ID,
                file,
                format!("the hand-typed sentence \"{stale_phrase}\" is back; use {marker}"),
            ));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::repo_check::MemRepo;

    fn good_repo() -> MemRepo {
        let pkg = r#"{"devDependencies":{"adm-zip":"1","eslint":"1","typescript":"1"}}"#;
        let en = "<!-- facts:deps-en -->\n`package.json` lists three: `adm-zip`, `eslint` and `typescript`. They run and check the scripts around the app, and nothing of them is inside it.\n<!-- /facts:deps-en -->\n";
        let ru = "<!-- facts:deps-ru -->\nВ `package.json` их три: `adm-zip`, `eslint` и `typescript`. На них работают и ими проверяются скрипты вокруг приложения, внутри него ничего из этого нет.\n<!-- /facts:deps-ru -->\n";
        MemRepo::new()
            .with_file("package.json", pkg)
            .with_file("README.md", en)
            .with_file("README.ru.md", ru)
    }

    #[test]
    fn blocks_current_passes_and_catches_drift() {
        let mut repo = good_repo();
        assert!(blocks_current(&repo).is_empty());

        repo.set_file("README.md", "<!-- facts:deps-en -->\nstale\n<!-- /facts:deps-en -->\n");
        let probs = blocks_current(&repo);
        assert_eq!(probs.len(), 1);
        assert_eq!(probs[0].file, "README.md");
    }

    #[test]
    fn markers_present_passes_and_catches_missing_marker_or_typed_sentence() {
        let mut repo = good_repo();
        assert!(markers_present(&repo).is_empty());

        repo.set_file("README.md", "package.json lists exactly four deps");
        let probs = markers_present(&repo);
        assert_eq!(probs.len(), 2);
    }
}
