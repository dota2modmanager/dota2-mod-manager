//! Required check names, `npm run verify` parity, `actionlint`, CodeQL and Dependabot rules.

use std::collections::BTreeSet;

use super::{
    jobs_section, re, read_json, read_wf, require_job, required_checks, wf_path, workflow_files, REQUIRED_CHECKS_JSON,
};
use crate::repo_check::{Problem, Repo, Rule};

pub fn rules() -> Vec<Rule> {
    vec![
        Rule {
            id: "workflows/dependabot-auto-merge",
            run: dependabot_auto_merge,
        },
        Rule {
            id: "workflows/required-checks-exist",
            run: required_checks_exist,
        },
        Rule {
            id: "workflows/ci-matches-verify",
            run: ci_matches_verify,
        },
        Rule {
            id: "workflows/actionlint-pinned",
            run: actionlint_pinned,
        },
        Rule {
            id: "workflows/codeql-and-cargo-dependabot",
            run: codeql_and_cargo_dependabot,
        },
        Rule {
            id: "workflows/codeql-no-cancel-main",
            run: codeql_no_cancel_main,
        },
        Rule {
            id: "workflows/rust-tests-and-clippy",
            run: rust_tests_and_clippy,
        },
    ]
}

/// A dependency update queues itself to merge only when it is minor or patch, and only through the checks.
///
/// Majors changed the runtime and the site generator under the project twice in a month
/// (Electron 43 to 44, Astro 5 to 7), and the Astro one built green while the site came out
/// broken. A merge that is not limited to minor and patch, or that skips the required checks,
/// would put the next one straight into `main`.
fn dependabot_auto_merge(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "workflows/dependabot-auto-merge";
    let text = match read_wf(repo, ID, "dependency-updates.yml") {
        Ok(s) => s,
        Err(p) => return vec![p],
    };
    let mut out = Vec::new();
    if !text.contains("user.login == 'dependabot[bot]'") {
        out.push(Problem::new(
            ID,
            wf_path("dependency-updates.yml"),
            "the policy does not check that Dependabot opened the pull request",
        ));
    }
    if !text.contains("github.actor == 'dependabot[bot]'") {
        out.push(Problem::new(
            ID,
            wf_path("dependency-updates.yml"),
            "a person pushing to a Dependabot branch could set off the merge",
        ));
    }
    let step_re = re!(r"\n      - name:[^\n]*\n((?:        [^\n]*\n)*?        run: gh pr merge[^\n]*)");
    let Some(cap) = step_re.captures(&text) else {
        out.push(Problem::new(
            ID,
            wf_path("dependency-updates.yml"),
            "no step merges the update",
        ));
        return out;
    };
    let step = &cap[1];
    if !re!(r"--auto\b").is_match(step) {
        out.push(Problem::new(
            ID,
            wf_path("dependency-updates.yml"),
            "the merge does not wait for the required checks (--auto)",
        ));
    }
    if step.contains("--admin") {
        out.push(Problem::new(
            ID,
            wf_path("dependency-updates.yml"),
            "the merge goes around the required checks (--admin)",
        ));
    }
    match re!(r"if: ([^\n]*)").captures(step) {
        None => out.push(Problem::new(
            ID,
            wf_path("dependency-updates.yml"),
            "the merge step runs for every update (missing `if:`)",
        )),
        Some(cond_cap) => {
            let cond = &cond_cap[1];
            if !cond.contains("semver-minor")
                || !cond.contains("semver-patch")
                || cond.contains("semver-major")
                || cond.contains("!=")
            {
                out.push(Problem::new(
                    ID,
                    wf_path("dependency-updates.yml"),
                    format!("the merge step is not limited to minor and patch updates: {cond}"),
                ));
            }
        }
    }
    out
}

/// Every required check is a job that exists, under the name GitHub will show.
///
/// The ruleset waits for a check by name. Rename the job, or turn it into a matrix, and a merge
/// waits forever for a check that no longer exists.
fn required_checks_exist(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "workflows/required-checks-exist";
    let req = match required_checks(repo, ID) {
        Ok(r) => r,
        Err(p) => return vec![p],
    };
    if req.branch.is_empty() || req.release.is_empty() {
        return vec![Problem::new(
            ID,
            REQUIRED_CHECKS_JSON,
            "required-checks.json lists no checks",
        )];
    }
    let files = match workflow_files(repo, ID) {
        Ok(f) => f,
        Err(p) => return vec![p],
    };
    let id_re = re!(r"(?m)^  ([A-Za-z0-9_-]+):\s*$");
    let name_re = re!(r#"(?m)^    name:\s*['"]?(.+?)['"]?\s*$"#);
    let mut names = BTreeSet::new();
    let mut out = Vec::new();
    for f in files {
        let text = match read_wf(repo, ID, &f) {
            Ok(s) => s,
            Err(p) => {
                out.push(p);
                continue;
            }
        };
        let Some(jobs) = jobs_section(&text) else { continue };
        for cap in id_re.captures_iter(jobs) {
            names.insert(cap[1].to_string());
        }
        for cap in name_re.captures_iter(jobs) {
            names.insert(cap[1].to_string());
        }
    }
    let all_req: BTreeSet<&str> = req
        .branch
        .iter()
        .chain(req.release.iter())
        .map(String::as_str)
        .collect();
    let missing: Vec<&str> = all_req.into_iter().filter(|n| !names.contains(*n)).collect();
    if !missing.is_empty() {
        out.push(Problem::new(
            ID,
            REQUIRED_CHECKS_JSON,
            format!("required but no job is called that: {}", missing.join(", ")),
        ));
    }
    out
}

/// CI runs the same gate as a person and the commit hook.
fn ci_matches_verify(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "workflows/ci-matches-verify";
    let pkg = match read_json(repo, ID, "package.json") {
        Ok(v) => v,
        Err(p) => return vec![p],
    };
    let Some(verify) = pkg
        .get("scripts")
        .and_then(|s| s.get("verify"))
        .and_then(serde_json::Value::as_str)
        .filter(|s| !s.is_empty())
    else {
        return vec![Problem::new(ID, "package.json", "package.json has no verify script")];
    };
    let mut out = Vec::new();
    if !verify.contains("lint") {
        out.push(Problem::new(ID, "package.json", "npm run verify does not lint"));
    }
    if !verify.contains("npm test") {
        out.push(Problem::new(
            ID,
            "package.json",
            "npm run verify does not run the suite",
        ));
    }
    let parts: Vec<&str> = verify.split(" && ").collect();
    if parts.len() < 3 {
        out.push(Problem::new(
            ID,
            "package.json",
            format!("expected at least 3 commands in scripts.verify, found {}", parts.len()),
        ));
    }
    let text = match read_wf(repo, ID, "test.yml") {
        Ok(s) => s,
        Err(p) => {
            out.push(p);
            return out;
        }
    };
    // In two steps, so that mm-ci is compiled beside what does not need it: every part of the script is there.
    match require_job(&text, "test.yml", "test", ID) {
        Ok(job) => {
            let missing: Vec<&str> = parts
                .iter()
                .copied()
                .filter(|p| {
                    !job.lines().any(|line| {
                        let t = line.trim_start_matches(' ');
                        t == *p || t.strip_prefix("run: ") == Some(*p)
                    })
                })
                .collect();
            if !missing.is_empty() {
                out.push(Problem::new(
                    ID,
                    wf_path("test.yml"),
                    format!(
                        "the test job leaves out part(s) of npm run verify: {}",
                        missing.join(", ")
                    ),
                ));
            }
            if job.contains("continue-on-error") {
                out.push(Problem::new(ID, wf_path("test.yml"), "test job uses continue-on-error"));
            }
        }
        Err(p) => out.push(p),
    }
    let wait_re = re!(r#"build=\$!\n[\s\S]*wait "\$build" \|\| \{[^\n]*exit 1; \}"#);
    for name in ["test", "windows"] {
        match require_job(&text, "test.yml", name, ID) {
            Ok(job) if !wait_re.is_match(&job) => {
                out.push(Problem::new(
                    ID,
                    wf_path("test.yml"),
                    format!("{name}: an mm-ci that did not build would pass"),
                ));
            }
            Ok(_) => {}
            Err(p) => out.push(p),
        }
    }
    out
}

/// `actionlint` reads every workflow in the required job, from a download checked against its hash.
///
/// The shape check in `valid-yaml` knows one kind of break. `actionlint` parses the files as
/// GitHub does, checks expressions and `needs`, and runs `shellcheck` on each run block.
fn actionlint_pinned(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "workflows/actionlint-pinned";
    let text = match read_wf(repo, ID, "test.yml") {
        Ok(s) => s,
        Err(p) => return vec![p],
    };
    let mut out = Vec::new();
    match require_job(&text, "test.yml", "test", ID) {
        Ok(job) => {
            if !job.contains("- name: Check the workflows with actionlint") {
                out.push(Problem::new(ID, wf_path("test.yml"), "nothing runs actionlint"));
            }
            if !re!(r"ACTIONLINT_SHA256: [0-9a-f]{64}\n").is_match(&job) {
                out.push(Problem::new(
                    ID,
                    wf_path("test.yml"),
                    "the binary is not pinned by its hash",
                ));
            }
            if !job.contains("sha256sum -c -") {
                out.push(Problem::new(
                    ID,
                    wf_path("test.yml"),
                    "the download runs without being checked against the hash",
                ));
            }
            if !re!(r"\./actionlint\b").is_match(&job) {
                out.push(Problem::new(
                    ID,
                    wf_path("test.yml"),
                    "the binary is downloaded and never run",
                ));
            }
            if re!(r"-shellcheck=(?:\s|$)").is_match(&job) {
                out.push(Problem::new(
                    ID,
                    wf_path("test.yml"),
                    "the run blocks are not handed to shellcheck",
                ));
            }
        }
        Err(p) => out.push(p),
    }
    if !text.contains("\n  merge_group:") {
        out.push(Problem::new(
            ID,
            wf_path("test.yml"),
            "the merge queue would not run actionlint",
        ));
    }
    out
}

/// The program is analysed as well, and its crates are kept up to date without a new range.
///
/// In `codeql.yml`, so on every pull request: the code scanning rule holds one that lacks an
/// analysis `main` has. #1221 moved this one to the night and could not enter the merge queue.
/// The queue itself is the one place it may stay out of: it does not wait for this job, and
/// deletes its branch first.
fn codeql_and_cargo_dependabot(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "workflows/codeql-and-cargo-dependabot";
    let mut out = Vec::new();
    match read_wf(repo, ID, "codeql.yml") {
        Ok(text) => match require_job(&text, "codeql.yml", "analyze-rust", ID) {
            Ok(rust) => {
                let conds: Vec<&str> = re!(r"\n    if: ([^\n]+)")
                    .captures_iter(&rust)
                    .map(|c| c.get(1).map_or("", |m| m.as_str()))
                    .collect();
                if conds != ["github.event_name != 'merge_group'"] {
                    out.push(Problem::new(
                        ID,
                        wf_path("codeql.yml"),
                        format!("analyze-rust conditions {conds:?} differ from pull-request-safe merge_group skip"),
                    ));
                }
                if !re!(r"languages: rust\n\s+build-mode: none\n").is_match(&rust) {
                    out.push(Problem::new(
                        ID,
                        wf_path("codeql.yml"),
                        "analyze-rust does not configure languages: rust with build-mode: none",
                    ));
                }
                if !rust.contains("security-events: write") {
                    out.push(Problem::new(
                        ID,
                        wf_path("codeql.yml"),
                        "analyze-rust lacks security-events: write",
                    ));
                }
            }
            Err(p) => out.push(p),
        },
        Err(p) => out.push(p),
    }

    match repo.read_lf(".github/dependabot.yml") {
        Ok(dep) => match dep.split("\n  - ").find(|e| e.starts_with("package-ecosystem: cargo")) {
            None => out.push(Problem::new(
                ID,
                ".github/dependabot.yml",
                "missing `package-ecosystem: cargo` entry",
            )),
            Some(entry) => {
                if !entry.contains("directory: /gpui\n") {
                    out.push(Problem::new(
                        ID,
                        ".github/dependabot.yml",
                        "nothing proposes updates of the crates under /gpui",
                    ));
                }
                // A 0.x crate breaks with a minor, which merges by itself (dependency-updates.yml).
                if !entry.contains("versioning-strategy: lockfile-only") {
                    out.push(Problem::new(
                        ID,
                        ".github/dependabot.yml",
                        "cargo dependabot entry must use versioning-strategy: lockfile-only",
                    ));
                }
            }
        },
        Err(e) => out.push(Problem::new(ID, ".github/dependabot.yml", e)),
    }
    out
}

/// No commit on `main` has its analysis cancelled by the next one.
///
/// One group per ref with `cancel-in-progress` cancelled the analysis of #134 and #145 when the
/// next merge landed: a red cross on `main` that meant nothing, and a commit Scorecard's SAST
/// check counts as never analysed. A pull request may still replace its own older run.
fn codeql_no_cancel_main(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "workflows/codeql-no-cancel-main";
    let text = match read_wf(repo, ID, "codeql.yml") {
        Ok(s) => s,
        Err(p) => return vec![p],
    };
    let Some(cap) = re!(r"\nconcurrency:\n((?:  [^\n]*\n)+)").captures(&text) else {
        return vec![Problem::new(
            ID,
            wf_path("codeql.yml"),
            "codeql.yml has no concurrency block",
        )];
    };
    let block = &cap[1];
    let mut out = Vec::new();
    if !re!(r"group: [^\n]*github\.sha").is_match(block) {
        out.push(Problem::new(
            ID,
            wf_path("codeql.yml"),
            "commits on main share a group, so one waits on or cancels another",
        ));
    }
    if !block.contains("cancel-in-progress: ${{ github.event_name == 'pull_request' }}") {
        out.push(Problem::new(
            ID,
            wf_path("codeql.yml"),
            "a push to main can cancel an analysis still running",
        ));
    }
    out
}

/// The crates are tested on every system and read with clippy, beside each other.
fn rust_tests_and_clippy(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "workflows/rust-tests-and-clippy";
    let text = match read_wf(repo, ID, "rust.yml") {
        Ok(s) => s,
        Err(p) => return vec![p],
    };
    let mut out = Vec::new();
    // Whatever a pull request leaves out, the night does not.
    if !re!(r"\n  schedule:\n(?:    #[^\n]*\n)*    - cron: '\d+ \d+ \* \* \*'").is_match(&text) {
        out.push(Problem::new(ID, wf_path("rust.yml"), "rust.yml has no daily schedule"));
    }
    // The word that they passed is written by the step that ran them, after they passed.
    let test_re = re!(r#"cargo test [^\n]*--workspace[^\n]*\n\s+echo "\$GITHUB_SHA" > target/tests-passed"#);
    for name in ["rust-tests", "windows-tests", "macos-tests"] {
        match require_job(&text, "rust.yml", name, ID) {
            Ok(body) => {
                if !test_re.is_match(&body) {
                    out.push(Problem::new(
                        ID,
                        wf_path("rust.yml"),
                        format!("{name} does not run workspace tests and stamp target/tests-passed"),
                    ));
                }
                if body.contains("\n    needs:") {
                    out.push(Problem::new(
                        ID,
                        wf_path("rust.yml"),
                        format!("{name} waits on another job instead of running beside it"),
                    ));
                }
            }
            Err(p) => out.push(p),
        }
    }
    match require_job(&text, "rust.yml", "rust-clippy", ID) {
        Ok(clippy) => {
            if !re!(r#"cargo clippy [^\n]*--workspace --all-targets -- -D warnings\n\s+echo "\$GITHUB_SHA" > target/clippy-passed"#)
                .is_match(&clippy)
            {
                out.push(Problem::new(
                    ID,
                    wf_path("rust.yml"),
                    "rust-clippy does not run clippy -D warnings and stamp target/clippy-passed",
                ));
            }
            if clippy.contains("\n    needs:") {
                out.push(Problem::new(
                    ID,
                    wf_path("rust.yml"),
                    "rust-clippy waits on another job instead of running beside it",
                ));
            }
        }
        Err(p) => out.push(p),
    }
    out
}
