//! Tests for `mm-ci pr-test-rule`: every case from `test/pr-test-rule.test.js` plus Rust inline
//! test-module detection, git integration edge cases and error refusals.

use std::collections::HashMap;

use super::rule::{
    changed_lines, find_trailer, has_fix_word, inside_rust_tests, is_rust_test_file, judge,
    JudgeInput, FIX_LABELS,
};
use super::{run_with, Git, PrRuleEnv};

struct MockGit {
    replies: HashMap<Vec<String>, Result<String, String>>,
}

impl MockGit {
    fn new() -> Self {
        Self {
            replies: HashMap::new(),
        }
    }

    fn on(&mut self, args: &[&str], reply: Result<&str, &str>) {
        self.replies.insert(
            args.iter().map(|s| (*s).to_string()).collect(),
            reply.map(str::to_string).map_err(str::to_string),
        );
    }
}

impl Git for MockGit {
    fn run(&self, args: &[&str]) -> Result<String, String> {
        let key: Vec<String> = args.iter().map(|s| (*s).to_string()).collect();
        self.replies
            .get(&key)
            .cloned()
            .unwrap_or_else(|| Err(format!("unexpected git call: {}", args.join(" "))))
    }
}

fn input(title: &str, commits: &[&str], files: &[&str]) -> JudgeInput {
    JudgeInput {
        title: title.into(),
        commits: commits.iter().map(|s| (*s).into()).collect(),
        files: files.iter().map(|s| (*s).into()).collect(),
        ..Default::default()
    }
}

// --- Ported from test/pr-test-rule.test.js ---

#[test]
fn a_fix_that_changes_no_test_is_refused_with_what_to_do_about_it() {
    let r = judge(&input(
        "Fix the install handler after the IPC split",
        &["Fix the install handler after the IPC split"],
        &["src/ipc-mods.ts"],
    ));
    assert!(!r.ok);
    assert!(r
        .reason
        .contains("nothing under test/ or site/test/ changed"));
    assert!(r.reason.contains("No-Test-Because:"));
}

#[test]
fn the_same_fix_with_its_test_passes() {
    let r = judge(&input(
        "Fix the install handler after the IPC split",
        &["Fix the install handler after the IPC split"],
        &["src/ipc-mods.ts", "test/ipc-contract.test.js"],
    ));
    assert!(r.ok);
    assert_eq!(r.reason, "a fix, and it changes 1 test file");
}

#[test]
fn a_fix_to_the_site_counts_the_site_tests_in_site_test() {
    let r = judge(&input(
        "Fix the download menu cut off at the foot of the landing",
        &["Fix the download menu cut off at the foot of the landing"],
        &["site/src/styles/site.css", "site/test/landing.test.mjs"],
    ));
    assert!(r.ok);

    let off = judge(&input(
        "Fix the menu",
        &["Fix the menu"],
        &["site/src/test.ts"],
    ));
    assert!(!off.ok);
}

#[test]
fn a_fix_with_nothing_to_test_says_why_in_a_commit_or_in_the_description() {
    let in_commit = judge(&input(
        "Fix a typo in the Russian changelog",
        &["Fix a typo in the Russian changelog\n\nNo-Test-Because: a spelling change in prose"],
        &["CHANGELOG.ru.md"],
    ));
    assert!(in_commit.ok);
    assert!(in_commit.reason.contains("a spelling change in prose"));

    let mut in_body_in = input("Fix a typo", &["Fix a typo"], &["README.md"]);
    in_body_in.body = "No-Test-Because: text only".into();
    assert!(judge(&in_body_in).ok);

    let mut empty_in = input("Fix a typo", &["Fix a typo"], &["README.md"]);
    empty_in.body = "No-Test-Because:   ".into();
    assert!(
        !judge(&empty_in).ok,
        "a trailer with no reason is not a reason"
    );
}

#[test]
fn a_label_marks_a_fix_even_when_the_words_do_not() {
    let mut inp = input(
        "Put the signature list back together from the live file",
        &["Put the signature list back together"],
        &["src/patcher.ts"],
    );
    inp.labels = vec!["regression".into()];
    let r = judge(&inp);
    assert!(!r.ok);
    assert!(r.reason.contains("labelled regression"));
}

#[test]
fn a_change_that_is_not_a_fix_is_not_asked_for_a_test_by_this_rule() {
    let r = judge(&input(
        "List where the project is mentioned",
        &["List where the project is mentioned"],
        &["MENTIONS.md"],
    ));
    assert!(r.ok);
    assert_eq!(r.reason, "not described as a fix");
}

#[test]
fn a_word_inside_another_word_is_not_a_fix_and_dependabot_is_left_alone() {
    assert!(
        judge(&input(
            "Prefix every log line with the time",
            &["Prefix every log line with the time"],
            &["src/log.js"],
        ))
        .ok
    );
    let mut dep = input(
        "deps: bump electron from 43.4.0 to 44.3.0",
        &["fix: bump"],
        &["package.json"],
    );
    dep.author = "dependabot[bot]".into();
    assert!(judge(&dep).ok);
}

// --- Rust tests, diff hunks, inline #[cfg(test)] modules and CLI ---

#[test]
fn rust_test_files_and_inline_cfg_test_modules_are_recognized() {
    assert!(is_rust_test_file("gpui/crates/mm-core/tests/vpk.rs"));
    assert!(is_rust_test_file("gpui/crates/mm-ci/src/tests.rs"));
    assert!(is_rust_test_file("gpui/crates/mm-ci/src/tools_tests.rs"));
    assert!(is_rust_test_file("gpui/crates/mm-ci/src/foo_test.rs"));
    assert!(!is_rust_test_file("gpui/tests/top.rs"));
    assert!(!is_rust_test_file("gpui/crates/mm-ci/src/main.rs"));
    assert!(!is_rust_test_file("gpui/crates/mm-ci/src/my-tests.rs"));

    let diff = "@@ -10,0 +11,3 @@ fn a()\n@@ -20,2 +23,0 @@ fn b()\n@@ -30 +31 @@ fn c()\n";
    assert_eq!(changed_lines(diff), vec![11, 12, 13, 31]);

    let src = "\
fn prod() {}

#[cfg(test)]
#[allow(dead_code)]
mod tests {
    #[test]
    fn works() {
        assert!(true);
    }
}
";
    assert!(!inside_rust_tests(src, &[1]));
    assert!(!inside_rust_tests(src, &[5]));
    assert!(inside_rust_tests(src, &[6]));
    assert!(inside_rust_tests(src, &[9]));
    assert!(!inside_rust_tests(src, &[10]));

    let all_cfg = "#[cfg(all(test, not(windows)))]\npub(crate) mod t {\n    fn a() {}\n}\n";
    assert!(inside_rust_tests(all_cfg, &[3]));
}

#[test]
fn fix_words_and_trailers_match_js_edge_cases() {
    assert!(has_fix_word("fix: edge"));
    assert!(has_fix_word("Fixes #12"));
    assert!(has_fix_word("BROKEN build"));
    assert!(!has_fix_word("bug_fix"));
    assert!(!has_fix_word("prefix"));

    assert_eq!(
        find_trailer("line1\r\nno-test-because:\tprose only\r\n"),
        Some("prose only".into())
    );
    assert_eq!(find_trailer("No-Test-Because:   \nnext"), None);
    assert_eq!(find_trailer("No-Test-Because:\u{00A0}nbsp"), None);
}

#[test]
fn run_with_handles_missing_base_head_rust_inline_test_and_deleted_rs() {
    let mut git = MockGit::new();
    let empty_env = PrRuleEnv {
        base: String::new(),
        head: "abc".into(),
        title: String::new(),
        body: String::new(),
        labels: String::new(),
        author: String::new(),
    };
    let mut out = Vec::new();
    let mut err = Vec::new();
    assert_eq!(run_with(&git, &empty_env, &mut out, &mut err).unwrap(), 64);
    assert!(String::from_utf8(err).unwrap().contains("BASE and HEAD"));

    git.on(&["log", "--format=%B%x00", "b..h"], Ok("Fix parser\0"));
    git.on(
        &["diff", "--name-only", "b...h"],
        Ok("gpui/crates/mm-core/src/a.rs\ngpui/crates/mm-core/src/gone.rs\n"),
    );
    git.on(
        &["show", "h:gpui/crates/mm-core/src/a.rs"],
        Ok("fn a() {}\n#[cfg(test)]\nmod tests {\n    fn t() {}\n}\n"),
    );
    git.on(
        &["diff", "-U0", "b...h", "--", "gpui/crates/mm-core/src/a.rs"],
        Ok("@@ -3,0 +4 @@\n"),
    );
    git.on(
        &["show", "h:gpui/crates/mm-core/src/gone.rs"],
        Err("deleted"),
    );

    let env = PrRuleEnv {
        base: "b".into(),
        head: "h".into(),
        title: "Fix parser".into(),
        body: String::new(),
        labels: String::new(),
        author: "alice".into(),
    };
    let mut out = Vec::new();
    let mut err = Vec::new();
    assert_eq!(run_with(&git, &env, &mut out, &mut err).unwrap(), 0);
    assert_eq!(
        String::from_utf8(out).unwrap(),
        "ok: a fix, and it changes 1 test file\n"
    );

    // Git error fails hard instead of passing.
    let bad_git = MockGit::new();
    assert!(run_with(&bad_git, &env, &mut Vec::new(), &mut Vec::new()).is_err());
}

#[test]
fn fix_labels_exist_in_github_labels_json() {
    let root = crate::repo::repo_root().unwrap();
    let raw = std::fs::read_to_string(root.join(".github/labels.json")).unwrap();
    let val: serde_json::Value = serde_json::from_str(&raw).unwrap();
    let names: Vec<&str> = val["labels"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|l| l["name"].as_str())
        .collect();
    for label in FIX_LABELS {
        assert!(
            names.contains(label),
            "FIX_LABELS entry {label} missing from .github/labels.json"
        );
    }
}
