//! Release gate, check-name collision and reusable night-check call rules.

use std::collections::BTreeSet;

use super::{
    job_display_name, job_if, re, read_wf, release_jobs, require_job, required_checks, wf_path, ReleaseGraph,
    RELEASE_YML,
};
use crate::repo_check::{Problem, Repo, Rule};

pub fn rules() -> Vec<Rule> {
    vec![
        Rule {
            id: "workflows/release-gate-first",
            run: release_gate_first,
        },
        Rule {
            id: "workflows/release-no-shadowed-checks",
            run: release_no_shadowed_checks,
        },
        Rule {
            id: "workflows/release-runs-night-checks",
            run: release_runs_night_checks,
        },
    ]
}

fn transitive_needs<'a>(graph: &'a ReleaseGraph, name: &str, seen: &mut BTreeSet<&'a str>) {
    if let Some(job) = graph.jobs.get(name) {
        for n in &job.needs {
            if seen.insert(n.as_str()) {
                transitive_needs(graph, n, seen);
            }
        }
    }
}

/// `release.yml` signs and releases nothing before the gate says the commit passed.
///
/// The builds run beside the gate, to save their time. So what they may do is held instead: read
/// the repository and leave artifacts. Whatever writes, signs or names the project's key comes
/// after it. (2026-09-15 incident: 2.6.11 was built from a commit with a failing test.)
fn release_gate_first(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "workflows/release-gate-first";
    let (text, graph) = match release_jobs(repo, ID) {
        Ok(v) => v,
        Err(p) => return vec![p],
    };
    let mut out = Vec::new();
    if text.split("\njobs:\n").next().unwrap_or("").contains(": write") {
        out.push(Problem::new(
            ID,
            RELEASE_YML,
            "top-level workflow grants write permission",
        ));
    }
    let early: Vec<&str> = graph
        .jobs
        .keys()
        .filter(|n| {
            if n.as_str() == "gate" {
                return false;
            }
            let mut seen = BTreeSet::new();
            transitive_needs(&graph, n, &mut seen);
            !seen.contains("gate")
        })
        .map(String::as_str)
        .collect();
    let expected_early = ["passed", "windows", "linux", "macos", "rust", "program"];
    if early != expected_early {
        out.push(Problem::new(
            ID,
            RELEASE_YML,
            format!("only the builds and checks may start without gate (expected {expected_early:?}, got {early:?})"),
        ));
    }
    let write_re = re!(r": write\b|write-all");
    let sign_re =
        re!(r"TAURI_SIGNING|signer sign|attest|gh release (?:create|upload|edit)|--method (?:PATCH|POST|PUT|DELETE)");
    for name in early.iter().copied().chain(std::iter::once("gate")) {
        if let Some(job) = graph.jobs.get(name) {
            if write_re.is_match(&job.body) {
                out.push(Problem::new(
                    ID,
                    RELEASE_YML,
                    format!("{name} can write before the commit passed"),
                ));
            }
            if sign_re.is_match(&job.body) {
                out.push(Problem::new(
                    ID,
                    RELEASE_YML,
                    format!("{name} signs or releases before the commit passed"),
                ));
            }
        }
    }
    // A `needs` of a job that failed skips it, unless its own condition says otherwise.
    // `draft` uses `always()` only so a verified skip of `rust`/`program` does not skip `draft`,
    // and must explicitly require `gate`, `passed`, `windows`, `linux` and both checks (or verified skip).
    let after_draft = |name: &str| {
        let mut seen = BTreeSet::new();
        transitive_needs(&graph, name, &mut seen);
        seen.contains("draft")
    };
    let bad_if = re!(r"always\(\)|cancelled\(\)|failure\(\)");
    for (name, job) in &graph.jobs {
        if name == "notify" {
            continue;
        }
        if let Some(cond) = job_if(&job.body) {
            if name == "draft" {
                let required_guards = [
                    "startsWith(github.ref, 'refs/tags/')",
                    "needs.gate.result == 'success'",
                    "needs.passed.result == 'success'",
                    "needs.windows.result == 'success'",
                    "needs.linux.result == 'success'",
                    "(needs.rust.result == 'success' || (needs.rust.result == 'skipped' && needs.passed.outputs.rust == 'skip'))",
                    "(needs.program.result == 'success' || (needs.program.result == 'skipped' && needs.passed.outputs.program == 'skip'))",
                ];
                let ok = required_guards.iter().all(|g| cond.contains(g));
                if !ok {
                    out.push(Problem::new(
                        ID,
                        RELEASE_YML,
                        format!("draft `if:` could run after a failed gate, build or check (if: {cond})"),
                    ));
                }
            } else if after_draft(name) {
                // `rust` and `program` may be skipped behind `draft`, and a condition without
                // `always()` is skipped with them: 6.11.1 stopped at its draft
                let named = job.needs.iter().all(|n| cond.contains(&format!("needs.{n}.result == 'success'")));
                if !named || !cond.contains("always()") || !cond.contains("startsWith(github.ref, 'refs/tags/')") {
                    out.push(Problem::new(
                        ID,
                        RELEASE_YML,
                        format!("{name} needs always() and the success of each job it waits for (if: {cond})"),
                    ));
                }
            } else if bad_if.is_match(&cond) {
                out.push(Problem::new(
                    ID,
                    RELEASE_YML,
                    format!("{name} would run after a gate that refused (if: {cond})"),
                ));
            }
        }
    }
    match graph.jobs.get("gate") {
        None => out.push(Problem::new(ID, RELEASE_YML, "release.yml has no gate job")),
        Some(gate) => {
            if !re!(r#"mm-ci release-gate "\$GITHUB_SHA""#).is_match(&gate.body) {
                out.push(Problem::new(
                    ID,
                    RELEASE_YML,
                    "the gate job does not run mm-ci release-gate",
                ));
            }
            if !re!(r"checks:\s*read").is_match(&gate.body) {
                out.push(Problem::new(
                    ID,
                    RELEASE_YML,
                    "the gate cannot read check runs without checks: read",
                ));
            }
        }
    }
    out
}

/// No job of the release passes for a check the release waits for.
///
/// The gate reads the checks of the tagged commit by name and takes the newest, and this
/// workflow's own jobs are checks of that commit too. One named "windows" would stand in for the
/// tests on Windows.
fn release_no_shadowed_checks(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "workflows/release-no-shadowed-checks";
    let (_, graph) = match release_jobs(repo, ID) {
        Ok(v) => v,
        Err(p) => return vec![p],
    };
    let req = match required_checks(repo, ID) {
        Ok(r) => r,
        Err(p) => return vec![p],
    };
    let all_req: BTreeSet<&str> = req
        .branch
        .iter()
        .chain(req.release.iter())
        .map(String::as_str)
        .collect();
    let mut out = Vec::new();
    for (id, job) in &graph.jobs {
        let name = job_display_name(id, &job.body);
        if all_req.contains(name.as_str()) {
            out.push(Problem::new(
                ID,
                RELEASE_YML,
                format!("release job `{id}` is named \"{name}\", shadowing a required check"),
            ));
        }
    }
    out
}

/// A release runs by itself every check a pull request leaves to the night, unless this exact git
/// tree already has a verified passed record from this repository.
fn release_runs_night_checks(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "workflows/release-runs-night-checks";
    let (_, graph) = match release_jobs(repo, ID) {
        Ok(v) => v,
        Err(p) => return vec![p],
    };
    let mut out = Vec::new();
    match graph.jobs.get("passed") {
        None => out.push(Problem::new(ID, RELEASE_YML, "release.yml has no `passed` job")),
        Some(passed) => {
            for (needle, msg) in [
                ("actions: read", "passed job needs actions: read"),
                ("passed-gpui-all-$tree", "passed job does not require scope=all for program"),
                ("passed-rust-$tree", "passed job does not check passed-rust for rust"),
                ("and .expired == false", "passed job does not reject expired artifacts"),
                (
                    "((.workflow_run.head_repository_id | tostring) == $repo_id)",
                    "passed job does not reject fork artifacts",
                ),
                (
                    "elif .status != \"completed\" or .conclusion != \"success\" then empty",
                    "passed job does not require a completed successful run",
                ),
            ] {
                if !passed.body.contains(needle) {
                    out.push(Problem::new(ID, RELEASE_YML, msg));
                }
            }
        }
    }
    let bad_extra = re!(r"secrets|continue-on-error|: write\b|write-all");
    for (job_name, file) in [("rust", "rust.yml"), ("program", "gpui.yml")] {
        match graph.jobs.get(job_name) {
            None => out.push(Problem::new(
                ID,
                RELEASE_YML,
                format!("release.yml has no `{job_name}` job"),
            )),
            Some(job) => {
                if !job.body.contains(&format!("\n    uses: ./.github/workflows/{file}\n")) {
                    out.push(Problem::new(
                        ID,
                        RELEASE_YML,
                        format!("{job_name} does not call ./.github/workflows/{file}"),
                    ));
                }
                if !job.needs.iter().any(|n| n == "passed")
                    || !job
                        .body
                        .contains(&format!("needs.passed.outputs.{job_name} != 'skip'"))
                {
                    out.push(Problem::new(
                        ID,
                        RELEASE_YML,
                        format!("{job_name} does not gate skipping on `passed`"),
                    ));
                }
                if bad_extra.is_match(&job.body) {
                    out.push(Problem::new(
                        ID,
                        RELEASE_YML,
                        format!("{job_name} is handed more than it needs, or may fail"),
                    ));
                }
            }
        }
        match read_wf(repo, ID, file) {
            Ok(wf) => {
                if !wf.contains("\n  workflow_call:\n") {
                    out.push(Problem::new(ID, wf_path(file), format!("{file} cannot be called")));
                }
                // The draft takes every artifact of the run whose name starts with `release-`.
                if wf.contains("name: release-") {
                    out.push(Problem::new(
                        ID,
                        wf_path(file),
                        format!("{file} would put its own build on the draft"),
                    ));
                }
            }
            Err(p) => out.push(p),
        }
    }
    match read_wf(repo, ID, "rust.yml") {
        Ok(rust_yml) => {
            match require_job(&rust_yml, "rust.yml", "macos-tests", ID) {
                Ok(mac_tests) => {
                    if !mac_tests.contains(
                        "\n    if: github.event_name != 'pull_request' && !startsWith(github.ref, 'refs/tags/')\n",
                    ) {
                        out.push(Problem::new(
                            ID,
                            wf_path("rust.yml"),
                            "macos-tests does not skip pull requests and tags",
                        ));
                    }
                }
                Err(p) => out.push(p),
            }
            match require_job(&rust_yml, "rust.yml", "record", ID) {
                Ok(rec) => {
                    if !rec.contains("name: passed-rust-${{ steps.tree.outputs.tree }}")
                        || !rec.contains("github.event.pull_request.head.repo.full_name == github.repository")
                    {
                        out.push(Problem::new(
                            ID,
                            wf_path("rust.yml"),
                            "rust.yml record job does not upload passed-rust-<tree> for same-repo runs only",
                        ));
                    }
                }
                Err(p) => out.push(p),
            }
        }
        Err(p) => out.push(p),
    }
    // The Macs' .dmg is built and tried by the release itself.
    match graph.jobs.get("macos") {
        None => out.push(Problem::new(ID, RELEASE_YML, "release.yml has no `macos` job")),
        Some(mac) if !mac.body.contains("mm-ci e2e --app") => {
            out.push(Problem::new(
                ID,
                RELEASE_YML,
                "release.yml macos job does not run mm-ci e2e --app",
            ));
        }
        Some(_) => {}
    }
    out
}
