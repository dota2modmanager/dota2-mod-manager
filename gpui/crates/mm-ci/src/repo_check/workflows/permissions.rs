//! Workflow security, permissions, pinned actions, YAML validity, `gh --repo` and PR judges.

use super::{all_steps, parse_jobs, re, read_wf, wf_path, workflow_files, yaml_shape_problems, WF_DIR};
use crate::repo_check::{Problem, Repo, Rule};

pub fn rules() -> Vec<Rule> {
    vec![
        Rule {
            id: "workflows/present",
            run: present,
        },
        Rule {
            id: "workflows/pinned-actions",
            run: pinned_actions,
        },
        Rule {
            id: "workflows/top-level-permissions",
            run: top_level_permissions,
        },
        Rule {
            id: "workflows/no-workflow-write",
            run: no_workflow_write,
        },
        Rule {
            id: "workflows/gh-repo-without-checkout",
            run: gh_repo_without_checkout,
        },
        Rule {
            id: "workflows/valid-yaml",
            run: valid_yaml,
        },
        Rule {
            id: "workflows/pr-judges",
            run: pr_judges,
        },
    ]
}

fn present(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "workflows/present";
    let files = match workflow_files(repo, ID) {
        Ok(f) => f,
        Err(p) => return vec![p],
    };
    if files.len() < 9 {
        return vec![Problem::new(
            ID,
            WF_DIR,
            format!("found only {} workflow files (expected at least 9)", files.len()),
        )];
    }
    Vec::new()
}

/// Every action is pinned to a full commit SHA, with its version beside it.
///
/// A tag like v7 can be moved to other code by whoever controls the action, and the next run
/// executes it with this repository's secrets. A SHA cannot move. The comment keeps it readable
/// and is what Dependabot updates the pin by. (2026-09-15: 33 of 33 actions were referenced by a
/// movable tag.)
fn pinned_actions(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "workflows/pinned-actions";
    let files = match workflow_files(repo, ID) {
        Ok(f) => f,
        Err(p) => return vec![p],
    };
    let uses_re = re!(r"^\s*(?:-\s*)?uses:\s*([^\s#]+)\s*(?:#\s*(\S+))?");
    let sha_re = re!(r"@[0-9a-f]{40}$");
    let mut out = Vec::new();
    let mut seen = 0usize;
    for f in files {
        let text = match read_wf(repo, ID, &f) {
            Ok(s) => s,
            Err(p) => {
                out.push(p);
                continue;
            }
        };
        for (i, line) in text.split('\n').enumerate() {
            let Some(cap) = uses_re.captures(line) else { continue };
            let target = &cap[1];
            if target.starts_with("./") || target.starts_with("docker://") {
                continue;
            }
            seen += 1;
            if !sha_re.is_match(target) {
                out.push(Problem::new(
                    ID,
                    wf_path(&f),
                    format!("line {}: {target} is not pinned to a commit", i + 1),
                ));
            } else if cap.get(2).is_none() {
                out.push(Problem::new(
                    ID,
                    wf_path(&f),
                    format!("line {}: {target} has no \"# vX\" comment naming the version", i + 1),
                ));
            }
        }
    }
    if seen == 0 {
        out.push(Problem::new(ID, WF_DIR, "no external action `uses:` found to check"));
    }
    out
}

/// Every workflow says what its token may do.
///
/// Without a top-level permissions block the token gets whatever the repository default is, and
/// the next step somebody adds inherits it. A job that needs more asks for it by itself.
/// (2026-09-15: 4 of 9 workflows had no top-level permissions.)
fn top_level_permissions(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "workflows/top-level-permissions";
    let files = match workflow_files(repo, ID) {
        Ok(f) => f,
        Err(p) => return vec![p],
    };
    let perm_re = re!(r"(?m)^permissions:");
    let mut out = Vec::new();
    for f in files {
        match read_wf(repo, ID, &f) {
            Ok(text) if !perm_re.is_match(&text) => {
                out.push(Problem::new(ID, wf_path(&f), "no top-level permissions block"));
            }
            Ok(_) => {}
            Err(p) => out.push(p),
        }
    }
    out
}

/// No workflow lets every job write: a job that needs to write asks for it itself.
///
/// OpenSSF Scorecard's first run on 2026-09-15 found two: codeql.yml gave security-events: write
/// and fingerprints.yml gave contents: write to the whole workflow. Every job added to either file
/// would have inherited it without anybody deciding so.
fn no_workflow_write(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "workflows/no-workflow-write";
    let files = match workflow_files(repo, ID) {
        Ok(f) => f,
        Err(p) => return vec![p],
    };
    let block_re = re!(r"(?m)^permissions:([^\n]*)\n((?:[ \t]+[^\n]*\n|[ \t]*#[^\n]*\n)*)");
    let inline_ok = re!(r"^(?:read-all|\{\s*\})$");
    let write_re = re!(r"^\s+[\w-]+:\s*write\b");
    let mut out = Vec::new();
    for f in files {
        let mut text = match read_wf(repo, ID, &f) {
            Ok(s) => s,
            Err(p) => {
                out.push(p);
                continue;
            }
        };
        if !text.ends_with('\n') {
            text.push('\n');
        }
        let Some(cap) = block_re.captures(&text) else {
            out.push(Problem::new(ID, wf_path(&f), "no top-level permissions block"));
            continue;
        };
        let inline = cap[1].trim();
        if !inline.is_empty() && !inline_ok.is_match(inline) {
            out.push(Problem::new(ID, wf_path(&f), format!("permissions: {inline}")));
        }
        for line in cap[2].split('\n') {
            if write_re.is_match(line) {
                out.push(Problem::new(ID, wf_path(&f), format!("top-level {}", line.trim())));
            }
        }
    }
    out
}

/// A job with no checkout tells `gh` which repository it means.
///
/// `gh` finds the repository in the `.git` of the working directory, and a job that never checked
/// the code out has none: "fatal: not a git repository". That failed the publish job of 2.7.1
/// and of 2.8.0-beta.1 on its last step, after the release was public, and everything after it
/// was skipped. `gh pr` takes the pull request's own address, which carries the repository.
fn gh_repo_without_checkout(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "workflows/gh-repo-without-checkout";
    let files = match workflow_files(repo, ID) {
        Ok(f) => f,
        Err(p) => return vec![p],
    };
    let gh_re = re!(r"\bgh (?:workflow|release|run|issue|label|secret|variable|cache)\b");
    let repo_flag = re!(r"--repo\b|\s-R\s");
    let mut out = Vec::new();
    let mut inspected_no_checkout = 0usize;
    for f in files {
        let text = match read_wf(repo, ID, &f) {
            Ok(s) => s,
            Err(p) => {
                out.push(p);
                continue;
            }
        };
        let Some(jobs) = parse_jobs(&text) else {
            out.push(Problem::new(ID, wf_path(&f), "workflow has no jobs section"));
            continue;
        };
        for (name, job) in &jobs {
            if job.body.contains("uses: actions/checkout@") {
                continue;
            }
            inspected_no_checkout += 1;
            for line in job.body.split('\n') {
                if line.trim_start().starts_with('#') || !gh_re.is_match(line) {
                    continue;
                }
                if !repo_flag.is_match(line) {
                    out.push(Problem::new(
                        ID,
                        wf_path(&f),
                        format!("{name}: gh command without --repo/-R: {}", line.trim()),
                    ));
                }
            }
        }
    }
    if inspected_no_checkout == 0 {
        out.push(Problem::new(ID, WF_DIR, "no checkout-less jobs found to inspect"));
    }
    out
}

/// Every workflow is YAML GitHub can read.
///
/// On 2026-09-26 an edit put a printf with real line breaks into release.yml: two lines at column
/// zero in the middle of a run block. Every text check passed; OpenSSF Scorecard could not parse
/// it, and the next tag would have started no release at all.
fn valid_yaml(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "workflows/valid-yaml";
    let files = match workflow_files(repo, ID) {
        Ok(f) => f,
        Err(p) => return vec![p],
    };
    let mut out = Vec::new();
    for f in files {
        match read_wf(repo, ID, &f) {
            Ok(text) => {
                for p in yaml_shape_problems(&text) {
                    out.push(Problem::new(ID, wf_path(&f), p));
                }
            }
            Err(p) => out.push(p),
        }
    }
    out
}

/// The pull request judges run from the default branch and never hold a write token on `pull_request`.
fn pr_judges(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "workflows/pr-judges";
    let mut out = Vec::new();
    let pr_trigger = re!(r"\n  pull_request(?:_target)?:");
    let pr_head_ref = re!(r"ref: \$\{\{ github\.event\.(?:pull_request|workflow_run)\.head");
    for f in ["cla-sign.yml", "cla-remind.yml"] {
        match read_wf(repo, ID, f) {
            Ok(text) => {
                if pr_trigger.is_match(&text) {
                    out.push(Problem::new(
                        ID,
                        wf_path(f),
                        "runs on a pull request with a token that can write",
                    ));
                }
                if pr_head_ref.is_match(&text) {
                    out.push(Problem::new(ID, wf_path(f), "checks out the pull request"));
                }
            }
            Err(p) => out.push(p),
        }
    }

    let default_judge = re!(r"ref: \$\{\{ github\.event\.repository\.default_branch \}\}\n\s+path: judge\n");
    match read_wf(repo, ID, "cla.yml") {
        Ok(cla) => {
            if re!(r"contents: write|pull-requests: write").is_match(&cla) {
                out.push(Problem::new(
                    ID,
                    wf_path("cla.yml"),
                    "the check on the pull request has a token that can write",
                ));
            }
            if !default_judge.is_match(&cla) {
                out.push(Problem::new(
                    ID,
                    wf_path("cla.yml"),
                    "cla.yml does not build its judge from the default branch",
                ));
            }
            if !cla.contains("run: judge/gpui/target/release/mm-ci cla check\n") {
                out.push(Problem::new(
                    ID,
                    wf_path("cla.yml"),
                    "cla.yml does not run the judge built from the default branch",
                ));
            }
        }
        Err(p) => out.push(p),
    }

    match read_wf(repo, ID, "pull-request.yml") {
        Ok(pr) => {
            if !default_judge.is_match(&pr) {
                out.push(Problem::new(
                    ID,
                    wf_path("pull-request.yml"),
                    "pull-request.yml does not build its judge from the default branch",
                ));
            }
            if !pr.contains("run: judge/gpui/target/release/mm-ci pr-test-rule\n") {
                out.push(Problem::new(
                    ID,
                    wf_path("pull-request.yml"),
                    "pull-request.yml does not run the judge built from the default branch",
                ));
            }
        }
        Err(p) => out.push(p),
    }

    // A job that runs a pull request's code could leave a program of its own under a key it can write.
    let files = match workflow_files(repo, ID) {
        Ok(f) => f,
        Err(p) => {
            out.push(p);
            return out;
        }
    };
    let cache_uses = re!(r"uses: (actions/cache\S*)@");
    let mut judge_steps = 0usize;
    let mut main_has_judge = false;
    for f in files {
        let text = match read_wf(repo, ID, &f) {
            Ok(s) => s,
            Err(p) => {
                out.push(p);
                continue;
            }
        };
        if f == "main-cache.yml" && text.contains("mm-ci-judge-") {
            main_has_judge = true;
        }
        for step in all_steps(&text).into_iter().filter(|s| s.contains("mm-ci-judge-")) {
            judge_steps += 1;
            let expected = if f == "main-cache.yml" {
                "actions/cache"
            } else {
                "actions/cache/restore"
            };
            let got = cache_uses.captures(&step).map(|c| c[1].to_string());
            if got.as_deref() != Some(expected) {
                out.push(Problem::new(
                    ID,
                    wf_path(&f),
                    format!("mm-ci-judge cache uses {:?}, expected {expected}", got),
                ));
            }
        }
    }
    if !main_has_judge {
        out.push(Problem::new(
            ID,
            wf_path("main-cache.yml"),
            "nothing keeps the judges a program, and every pull request builds it",
        ));
    }
    if judge_steps < 2 {
        out.push(Problem::new(
            ID,
            WF_DIR,
            format!("expected at least 2 mm-ci-judge cache steps, found {judge_steps}"),
        ));
    }
    out
}
