//! Tests for `doc-facts` and `incidents`, porting the unit cases from `test/doc-facts.test.js`
//! and `test/incidents.test.js`.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::json;

use super::doc_facts;
use super::incidents;

static SEQ: AtomicU64 = AtomicU64::new(0);

fn temp_dir(tag: &str) -> PathBuf {
    let id = SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("mm-ci-{tag}-{}-{id}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

struct TempGuard(PathBuf);

impl Drop for TempGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn doc_facts_sentence_follows_package_json() {
    let three = doc_facts::render(&json!({
        "dependencies": { "adm-zip": "1" },
        "devDependencies": { "typescript": "1", "eslint": "1" }
    }));
    assert!(
        three["deps-en"]
            .starts_with("`package.json` lists three: `adm-zip`, `eslint` and `typescript`."),
        "{}",
        three["deps-en"]
    );
    assert!(
        three["deps-ru"].contains("их три: `adm-zip`, `eslint` и `typescript`."),
        "{}",
        three["deps-ru"]
    );

    let one = doc_facts::render(&json!({ "devDependencies": { "eslint": "1" } }));
    assert!(
        one["deps-en"].contains("lists one: `eslint`."),
        "{}",
        one["deps-en"]
    );
    assert!(
        one["deps-ru"].contains("их одна: `eslint`."),
        "{}",
        one["deps-ru"]
    );

    let zero = doc_facts::render(&json!({}));
    assert!(
        zero["deps-en"].contains("lists none: ."),
        "{}",
        zero["deps-en"]
    );
    assert!(
        zero["deps-ru"].contains("их ни одной: ."),
        "{}",
        zero["deps-ru"]
    );

    // Overlapping key across dependencies and devDependencies is counted once.
    let overlap = doc_facts::render(&json!({
        "dependencies": { "a": "1", "a-b": "1" },
        "devDependencies": { "a": "2" }
    }));
    assert!(
        overlap["deps-en"].contains("lists two: `a` and `a-b`."),
        "{}",
        overlap["deps-en"]
    );

    // Counts above twelve fall back to digits.
    let mut deps = serde_json::Map::new();
    for i in 0..13 {
        deps.insert(format!("p{i:02}"), json!("1"));
    }
    let thirteen = doc_facts::render(&json!({ "devDependencies": deps }));
    assert!(
        thirteen["deps-en"].contains("lists 13: "),
        "{}",
        thirteen["deps-en"]
    );
    assert!(
        thirteen["deps-ru"].contains("их 13: "),
        "{}",
        thirteen["deps-ru"]
    );
}

#[test]
fn doc_facts_crlf_readme_is_read_not_skipped() {
    let facts = doc_facts::render(&json!({
        "devDependencies": { "adm-zip": "1", "eslint": "1", "typescript": "1" }
    }));
    let stale = "# x\r\n<!-- facts:deps-en -->\r\nold words\r\n<!-- /facts:deps-en -->\r\nmore\r\n";
    let out = doc_facts::apply(stale, &facts);
    assert_ne!(out, stale, "a CRLF block was not recognised");
    assert!(
        out.contains(&format!(
            "<!-- facts:deps-en -->\r\n{}\r\n<!-- /facts:deps-en -->",
            facts["deps-en"]
        )),
        "the block was not rewritten with the file's own line endings"
    );
    assert_eq!(
        doc_facts::apply(&out, &facts),
        out,
        "rewriting a current block changed it again"
    );
}

#[test]
fn doc_facts_apply_leaves_unknown_and_malformed_blocks_alone() {
    let mut facts = BTreeMap::new();
    facts.insert("deps-en", "NEW".to_string());

    let text = concat!(
        "<!-- facts:unknown -->\nkeep\n<!-- /facts:unknown -->\n",
        "<!-- facts:deps-en -->\nold\n<!-- /facts:deps-en -->\n",
        "<!-- facts:deps-en -->\nunclosed\n",
    );
    let out = doc_facts::apply(text, &facts);
    assert!(out.contains("<!-- facts:unknown -->\nkeep\n<!-- /facts:unknown -->"));
    assert!(out.contains("<!-- facts:deps-en -->\nNEW\n<!-- /facts:deps-en -->"));
    assert!(out.contains("<!-- facts:deps-en -->\nunclosed\n"));
}

#[test]
fn doc_facts_cli_check_and_write() {
    let guard = TempGuard(temp_dir("doc-facts"));
    let root = &guard.0;
    fs::write(
        root.join("package.json"),
        r#"{"devDependencies":{"eslint":"1","adm-zip":"1"}}"#,
    )
    .unwrap();
    fs::write(
        root.join("README.md"),
        "<!-- facts:deps-en -->\nstale\n<!-- /facts:deps-en -->\n",
    )
    .unwrap();
    fs::write(
        root.join("README.ru.md"),
        "<!-- facts:deps-ru -->\nstale\n<!-- /facts:deps-ru -->\n",
    )
    .unwrap();

    // --check fails with exit 1 and writes nothing.
    let mut out = Vec::new();
    let mut err = Vec::new();
    let code = doc_facts::run_in(root, &["--check".into()], &mut out, &mut err).unwrap();
    assert_eq!(code, 1);
    assert!(out.is_empty());
    let err_text = String::from_utf8(err).unwrap();
    assert!(err_text.contains("README.md: a facts block is out of date"));
    assert!(err_text.contains("README.ru.md: a facts block is out of date"));
    assert!(fs::read_to_string(root.join("README.md"))
        .unwrap()
        .contains("stale"));

    // Write updates both files.
    let mut out = Vec::new();
    let mut err = Vec::new();
    let code = doc_facts::run_in(root, &[], &mut out, &mut err).unwrap();
    assert_eq!(code, 0);
    assert_eq!(
        String::from_utf8(out).unwrap(),
        "facts blocks written (2 files changed)\n"
    );
    assert!(err.is_empty());

    // Running again reports 0 files changed and --check exits 0.
    let mut out = Vec::new();
    let mut err = Vec::new();
    assert_eq!(doc_facts::run_in(root, &[], &mut out, &mut err).unwrap(), 0);
    assert_eq!(
        String::from_utf8(out).unwrap(),
        "facts blocks written (0 files changed)\n"
    );

    let mut out = Vec::new();
    let mut err = Vec::new();
    assert_eq!(
        doc_facts::run_in(root, &["--check".into()], &mut out, &mut err).unwrap(),
        0
    );
    assert_eq!(
        String::from_utf8(out).unwrap(),
        "facts blocks are current\n"
    );
}

#[test]
fn incidents_build_sorts_by_date_and_keeps_blank_line() {
    let guard = TempGuard(temp_dir("incidents"));
    let root = &guard.0;
    let dir = root.join("docs").join("incidents");
    fs::create_dir_all(&dir).unwrap();

    fs::write(
        dir.join("2026-09-10-b.md"),
        "# Second on same day\n\n| Field | Value |\n| --- | --- |\n| Date | 2026-09-10 |\n| Versions | 2.6.5 |\n| Fixed in | 2.6.6 |\n\n## What happened\n",
    )
    .unwrap();
    fs::write(
        dir.join("2026-09-10-a.md"),
        "# First on same day\n\n| Field | Value |\n| --- | --- |\n| Date | 2026-09-10 |\n| Versions | 2.6.4 |\n| Fixed in | 2.6.5 |\n\n## What happened\n",
    )
    .unwrap();
    fs::write(
        dir.join("2026-08-31-early.md"),
        "# Earlier\r\n\r\n| Field | Value |\r\n| --- | --- |\r\n| Date | 2026-08-31 |\r\n| Versions | 2.6.1 |\r\n| Fixed in | 2.6.2 |\r\n\r\n## What happened\r\n",
    )
    .unwrap();
    fs::write(
        dir.join("README.md"),
        "# Incidents\n\n| Found | Incident | Versions | Fixed in |\n| --- | --- | --- | --- |\n| old |\n\n## Writing one\n\nDetails.\n",
    )
    .unwrap();

    let built =
        incidents::build(&fs::read_to_string(dir.join("README.md")).unwrap(), &dir).unwrap();
    assert!(
        built.contains("|\n\n## Writing one"),
        "blank line before heading lost:\n{built}"
    );
    let lines: Vec<&str> = built.lines().filter(|l| l.starts_with("| 2026-")).collect();
    assert_eq!(
        lines,
        vec![
            "| 2026-08-31 | [Earlier](2026-08-31-early.md) | 2.6.1 | 2.6.2 |",
            "| 2026-09-10 | [First on same day](2026-09-10-a.md) | 2.6.4 | 2.6.5 |",
            "| 2026-09-10 | [Second on same day](2026-09-10-b.md) | 2.6.5 | 2.6.6 |",
        ]
    );

    // --check fails when stale, then passes after write.
    let mut out = Vec::new();
    let mut err = Vec::new();
    assert_eq!(
        incidents::run_in(root, &["--check".into()], &mut out, &mut err).unwrap(),
        1
    );
    assert!(String::from_utf8(err).unwrap().contains("out of date"));

    let mut out = Vec::new();
    let mut err = Vec::new();
    assert_eq!(incidents::run_in(root, &[], &mut out, &mut err).unwrap(), 0);
    assert_eq!(
        String::from_utf8(out).unwrap(),
        "wrote docs/incidents/README.md\n"
    );

    let mut out = Vec::new();
    let mut err = Vec::new();
    assert_eq!(
        incidents::run_in(root, &["--check".into()], &mut out, &mut err).unwrap(),
        0
    );
    assert_eq!(
        String::from_utf8(out).unwrap(),
        "docs/incidents/README.md is current\n"
    );
}

#[test]
fn incidents_refuses_readme_without_table() {
    let guard = TempGuard(temp_dir("incidents-bad"));
    let dir = guard.0.join("docs").join("incidents");
    fs::create_dir_all(&dir).unwrap();
    let err = incidents::build("# Incidents\n\n## Writing one\n", &dir).unwrap_err();
    assert!(err.contains("no incident table"), "{err}");
}
