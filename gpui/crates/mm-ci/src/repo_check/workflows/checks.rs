//! Merge queue, GPUI checks, build-failure propagation and Rust tests/clippy rules.

use std::collections::{BTreeMap, BTreeSet};

use super::{
    job_display_name, parse_jobs, re, read_wf, require_job, required_checks, steps_of, wf_path, workflow_files,
    REQUIRED_CHECKS_JSON, WF_DIR,
};
use crate::repo_check::{Problem, Repo, Rule};

pub fn rules() -> Vec<Rule> {
    vec![
        Rule {
            id: "workflows/required-in-merge-queue",
            run: required_in_merge_queue,
        },
        Rule {
            id: "workflows/gpui-always-starts",
            run: gpui_always_starts,
        },
        Rule {
            id: "workflows/no-push-duplicate-of-queue",
            run: no_push_duplicate_of_queue,
        },
        Rule {
            id: "workflows/required-fails-on-build-fail",
            run: required_fails_on_build_fail,
        },
        Rule {
            id: "workflows/gpui-scope-rules",
            run: gpui_scope_rules,
        },
        Rule {
            id: "workflows/gpui-e2e-and-crash",
            run: gpui_e2e_and_crash,
        },
    ]
}

/// Every required check also runs in the merge queue.
///
/// `main` has a merge queue since 2026-09-23. It tests a pull request again on top of the newest
/// `main` and waits for every required check there; a workflow that does not listen to
/// `merge_group` never reports, and the whole queue stalls behind it.
fn required_in_merge_queue(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "workflows/required-in-merge-queue";
    let req = match required_checks(repo, ID) {
        Ok(r) => r,
        Err(p) => return vec![p],
    };
    if req.branch.is_empty() {
        return vec![Problem::new(ID, REQUIRED_CHECKS_JSON, "`branch` checks list is empty")];
    }
    let files = match workflow_files(repo, ID) {
        Ok(f) => f,
        Err(p) => return vec![p],
    };
    let branch_set: BTreeSet<&str> = req.branch.iter().map(String::as_str).collect();
    let pr_only: BTreeSet<&str> = req.pull_request_only.iter().map(String::as_str).collect();
    let mut found: BTreeMap<String, (String, String, String)> = BTreeMap::new();
    let mut out = Vec::new();
    for f in files {
        let text = match read_wf(repo, ID, &f) {
            Ok(s) => s,
            Err(p) => {
                out.push(p);
                continue;
            }
        };
        let Some(jobs) = parse_jobs(&text) else { continue };
        for (id, job) in &jobs {
            let name = job_display_name(id, &job.body);
            if branch_set.contains(name.as_str()) {
                found.insert(name, (f.clone(), text.clone(), job.body.clone()));
            }
        }
    }
    for name in &req.branch {
        let Some((file, text, body)) = found.get(name) else {
            out.push(Problem::new(
                ID,
                REQUIRED_CHECKS_JSON,
                format!("no workflow has a job that reports \"{name}\""),
            ));
            continue;
        };
        if !text.contains("\n  merge_group:") {
            out.push(Problem::new(
                ID,
                wf_path(file),
                format!("{file} reports \"{name}\" but does not run in the merge queue"),
            ));
        }
        if pr_only.contains(name.as_str()) && !body.contains("if: github.event_name == 'pull_request'") {
            out.push(Problem::new(
                ID,
                wf_path(file),
                format!("\"{name}\" reads the pull request, so it has to skip itself in the merge queue"),
            ));
        }
    }
    out
}

/// The required checks of the program start on every change, whatever it touches.
///
/// A `paths` filter on a required check holds every pull request it does not match in "Expected"
/// forever. What a change costs is kept down by the cache instead (`mm-ci repo-check`).
fn gpui_always_starts(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "workflows/gpui-always-starts";
    let text = match read_wf(repo, ID, "gpui.yml") {
        Ok(s) => s,
        Err(p) => return vec![p],
    };
    let req = match required_checks(repo, ID) {
        Ok(r) => r,
        Err(p) => return vec![p],
    };
    let mut out = Vec::new();
    match (text.find("\non:\n"), text.find("\npermissions:\n")) {
        (Some(on_at), Some(perm_at)) if on_at < perm_at => {
            let on = &text[on_at..perm_at];
            if re!(r"paths(?:-ignore)?:").is_match(on) {
                out.push(Problem::new(
                    ID,
                    wf_path("gpui.yml"),
                    "gpui.yml `on:` block has a paths filter, which would stall required checks",
                ));
            }
            for ev in ["pull_request:", "merge_group:", "schedule:"] {
                if !on.contains(ev) {
                    out.push(Problem::new(
                        ID,
                        wf_path("gpui.yml"),
                        format!("gpui.yml `on:` block is missing `{ev}`"),
                    ));
                }
            }
        }
        _ => out.push(Problem::new(
            ID,
            wf_path("gpui.yml"),
            "missing `on:` or `permissions:` section in gpui.yml",
        )),
    }
    // The release gate reads them on the tagged commit: a merge after it must not cancel them.
    if !re!(r"group: gpui-[^\n]*github\.sha").is_match(&text) {
        out.push(Problem::new(
            ID,
            wf_path("gpui.yml"),
            "gpui.yml concurrency group does not key non-PR runs by github.sha",
        ));
    }
    if !text.contains("cancel-in-progress: ${{ github.event_name == 'pull_request' }}") {
        out.push(Problem::new(
            ID,
            wf_path("gpui.yml"),
            "gpui.yml cancel-in-progress is not restricted to pull_request",
        ));
    }
    let names = [
        ("linux", "Build the AppImage"),
        ("linux-start", "Start it against the sandbox"),
        ("linux-window", "Install a mod through the window"),
        ("windows-window", "Install a mod through the window on Windows"),
    ];
    for (job, name) in names {
        match require_job(&text, "gpui.yml", job, ID) {
            Ok(body) if !body.contains(&format!("\n    name: {name}\n")) => {
                out.push(Problem::new(
                    ID,
                    wf_path("gpui.yml"),
                    format!("job `{job}` is not named \"{name}\""),
                ));
            }
            Ok(_) => {}
            Err(p) => out.push(p),
        }
        if !req.branch.iter().any(|b| b == name) {
            out.push(Problem::new(
                ID,
                REQUIRED_CHECKS_JSON,
                format!("\"{name}\" is missing from branch required checks"),
            ));
        }
    }
    out
}

/// Nothing that the merge queue checked is run again on `main`.
///
/// The queue checks the very commit that lands, and its answers stay on it. Running all of it
/// again on the push was a third of every change's jobs.
fn no_push_duplicate_of_queue(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "workflows/no-push-duplicate-of-queue";
    let req = match required_checks(repo, ID) {
        Ok(r) => r,
        Err(p) => return vec![p],
    };
    if req.release.is_empty() {
        return vec![Problem::new(ID, REQUIRED_CHECKS_JSON, "`release` checks list is empty")];
    }
    let files = match workflow_files(repo, ID) {
        Ok(f) => f,
        Err(p) => return vec![p],
    };
    let mut out = Vec::new();
    let mut queued = String::new();
    for f in files {
        let text = match read_wf(repo, ID, &f) {
            Ok(s) => s,
            Err(p) => {
                out.push(p);
                continue;
            }
        };
        let has_queue = text.contains("\n  merge_group:");
        let has_push = text.contains("\n  push:");
        if f != "codeql.yml" && has_queue && has_push {
            out.push(Problem::new(
                ID,
                wf_path(&f),
                "runs on both merge_group and push (codeql.yml alone reads main as well, for the list of findings)",
            ));
        }
        if has_queue {
            queued.push_str(&text);
            queued.push('\n');
        }
    }
    if queued.is_empty() {
        out.push(Problem::new(ID, WF_DIR, "no workflow listens to merge_group"));
        return out;
    }
    // The queue has to give the release gate every check it asks for.
    for name in &req.release {
        if !queued.contains(&format!("name: {name}\n")) && !queued.contains(&format!("\n  {name}:\n")) {
            out.push(Problem::new(
                ID,
                REQUIRED_CHECKS_JSON,
                format!("release check \"{name}\" is not produced by any merge_group workflow"),
            ));
        }
    }
    out
}

/// A required check that waits for a build fails when the build does, and is not skipped.
///
/// GitHub skips a job whose `needs` failed, and the ruleset takes a skipped check for a passed
/// one: a program that does not compile on Windows would have merged.
fn required_fails_on_build_fail(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "workflows/required-fails-on-build-fail";
    let req = match required_checks(repo, ID) {
        Ok(r) => r,
        Err(p) => return vec![p],
    };
    let required: BTreeSet<&str> = req.branch.iter().map(String::as_str).collect();
    let files = match workflow_files(repo, ID) {
        Ok(f) => f,
        Err(p) => return vec![p],
    };
    let scope_check = re!(r#"\[ "\$SCOPE" = success \] \|\| \{[^\n]*exit 1; \}"#);
    let record_check = re!(r#"\[ -n "\$RECORD" \] \|\| \{[^\n]*exit 1; \}"#);
    let built_check = re!(r#"\[ "\$BUILT" = success \] \|\| \{[^\n]*exit 1; \}"#);
    let mut out = Vec::new();
    let mut seen = 0usize;
    for f in files.into_iter().filter(|w| w != "release.yml") {
        let text = match read_wf(repo, ID, &f) {
            Ok(s) => s,
            Err(p) => {
                out.push(p);
                continue;
            }
        };
        let Some(jobs) = parse_jobs(&text) else { continue };
        for (id, job) in &jobs {
            let name = job_display_name(id, &job.body);
            if !required.contains(name.as_str()) || job.needs.is_empty() {
                continue;
            }
            let first = steps_of(&job.body).into_iter().next().unwrap_or_default();
            let Some(need) = job.needs.iter().find(|n| n.as_str() != "scope") else {
                // The build itself waits only for scope: always runs so a failed scope fails it,
                // and a merge_group skip-by-record still reports success with a verified record URL.
                if !job.body.contains("\n    if: always()\n")
                    || !first.contains("SCOPE: ${{ needs.scope.result }}")
                    || !scope_check.is_match(&first)
                    || !record_check.is_match(&first)
                {
                    out.push(Problem::new(
                        ID,
                        wf_path(&f),
                        format!("{name}: skipped when scope failed, or may skip without a record URL"),
                    ));
                }
                continue;
            };
            seen += 1;
            let built_env = format!("BUILT: ${{{{ needs.{need}.result }}}}");
            if !job.body.contains("\n    if: always()\n")
                || !first.contains("SCOPE: ${{ needs.scope.result }}")
                || !scope_check.is_match(&first)
                || !record_check.is_match(&first)
                || !first.contains(&built_env)
                || !built_check.is_match(&first)
            {
                out.push(Problem::new(
                    ID,
                    wf_path(&f),
                    format!("{name}: skipped, and so passed, when `{need}` or `scope` failed"),
                ));
            }
        }
    }
    if seen != 3 {
        out.push(Problem::new(
            ID,
            WF_DIR,
            format!("expected 3 required checks waiting on a build (two windows + sandbox start), found {seen}"),
        ));
    }
    out
}

/// Pull requests, the night and a release build and try the program; the merge queue skips only
/// when this exact git tree already has a verified passed record from this repository.
///
/// A pull request that changes package.json's version also runs every install so a release of that
/// tree can reuse the `all` record.
fn gpui_scope_rules(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "workflows/gpui-scope-rules";
    let text = match read_wf(repo, ID, "gpui.yml") {
        Ok(s) => s,
        Err(p) => return vec![p],
    };
    let scope_job = match require_job(&text, "gpui.yml", "scope", ID) {
        Ok(b) => b,
        Err(p) => return vec![p],
    };
    let Some(step) = steps_of(&scope_job).into_iter().find(|s| s.contains("id: scope")) else {
        return vec![Problem::new(
            ID,
            wf_path("gpui.yml"),
            "scope job is missing the `id: scope` step",
        )];
    };
    let mut out = Vec::new();
    if !re!(r"actions:\s*read").is_match(&scope_job) {
        out.push(Problem::new(
            ID,
            wf_path("gpui.yml"),
            "scope job needs actions: read to check passed-gpui-* artifacts",
        ));
    }
    if !step.contains("installs=true here=true record=\n") {
        out.push(Problem::new(
            ID,
            wf_path("gpui.yml"),
            "scope step does not default to `installs=true here=true record=`",
        ));
    }
    let off: Vec<&str> = step
        .split('\n')
        .filter(|l| l.contains("here=") && !l.contains("here=true") && !l.contains("printf"))
        .map(str::trim)
        .collect();
    if off != ["here=false"] {
        out.push(Problem::new(
            ID,
            wf_path("gpui.yml"),
            format!("unexpected `here=` override in scope step: {off:?}"),
        ));
    }
    for (needle, msg) in [
        (
            r#"if record=$(find_passed ".github/workflows/gpui.yml" "passed-gpui-all-$tree" "passed-gpui-use-$tree"); then"#,
            "merge_group does not verify a passed-gpui record before setting here=false",
        ),
        (
            "and .expired == false",
            "passed-record reader does not reject expired artifacts",
        ),
        (
            "((.workflow_run.head_repository_id | tostring) == $repo_id)",
            "passed-record reader does not reject fork artifacts",
        ),
        (
            "elif .status != \"completed\" or .conclusion != \"success\" then empty",
            "passed-record reader does not require a completed successful run",
        ),
        (
            "HEAD^1:package.json",
            "pull_request scope does not check package.json version changes for installs=true",
        ),
    ] {
        if !step.contains(needle) {
            out.push(Problem::new(ID, wf_path("gpui.yml"), msg));
        }
    }
    match require_job(&text, "gpui.yml", "record", ID) {
        Ok(rec) => {
            for (needle, msg) in [
                (
                    "needs.scope.outputs.here == 'true'",
                    "record job could upload a record on a skipped run",
                ),
                (
                    "github.event.pull_request.head.repo.full_name == github.repository",
                    "record job does not skip fork pull requests",
                ),
                (
                    "name: passed-gpui-${{ needs.scope.outputs.installs == 'true' && 'all' || 'use' }}-${{ needs.scope.outputs.tree }}",
                    "record job does not upload passed-gpui-<scope>-<tree>",
                ),
            ] {
                if !rec.contains(needle) {
                    out.push(Problem::new(ID, wf_path("gpui.yml"), msg));
                }
            }
        }
        Err(p) => out.push(p),
    }
    out
}

/// The checks click through what they packed, and look at the start for a crash.
fn gpui_e2e_and_crash(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "workflows/gpui-e2e-and-crash";
    let text = match read_wf(repo, ID, "gpui.yml") {
        Ok(s) => s,
        Err(p) => return vec![p],
    };
    let mut out = Vec::new();
    let job = |name: &str, out: &mut Vec<Problem>| match require_job(&text, "gpui.yml", name, ID) {
        Ok(b) => Some(b),
        Err(p) => {
            out.push(p);
            None
        }
    };
    if let Some(b) = job("windows-window", &mut out) {
        if !re!(r#"Dota-2-Mod-Manager-Setup\.exe -ArgumentList '/S'[\s\S]*mm-ci\.exe e2e --app "\$env:APP""#)
            .is_match(&b)
        {
            out.push(Problem::new(
                ID,
                wf_path("gpui.yml"),
                "windows-window does not install Setup.exe silently and run mm-ci e2e",
            ));
        }
    }
    if let Some(b) = job("linux-window", &mut out) {
        if !b.contains("openbox & sleep 1; gpui/target/release/mm-ci e2e --app squashfs-root/AppRun") {
            out.push(Problem::new(
                ID,
                wf_path("gpui.yml"),
                "linux-window does not run mm-ci e2e against squashfs-root/AppRun under openbox",
            ));
        }
    }
    if let Some(b) = job("update", &mut out) {
        if !b.contains(r#"mm-ci.exe e2e --app "$env:APP" --upgrade setup.exe"#) {
            out.push(Problem::new(
                ID,
                wf_path("gpui.yml"),
                "update job does not rehearse the upgrade with mm-ci e2e --upgrade setup.exe",
            ));
        }
    }
    if let Some(b) = job("linux-start", &mut out) {
        for (needle, msg) in [
            ("panicked at", "a panic behind a standing window would pass"),
            ("crashes.json", "linux-start does not check for crashes.json"),
            ("--write-jail=$JAIL", "the start could write outside the sandbox"),
            (
                "xdg-mime query default",
                "#229: linux-start does not verify xdg-mime default",
            ),
        ] {
            if !b.contains(needle) {
                out.push(Problem::new(ID, wf_path("gpui.yml"), msg));
            }
        }
    }
    // #229: the claim in the entry, and the desktop naming the app for it after one start.
    if let Some(b) = job("linux", &mut out) {
        if !b.contains("x-scheme-handler/d2mm") {
            out.push(Problem::new(
                ID,
                wf_path("gpui.yml"),
                "linux job does not check desktop entry for x-scheme-handler/d2mm",
            ));
        }
    }
    out
}
