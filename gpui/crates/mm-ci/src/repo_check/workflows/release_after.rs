//! Post-publish release rules: mirror, Discord announcement, antivirus dispatch, immutability,
//! job independence, preflight, release-watch repair and RELEASING.md coverage.

use std::collections::BTreeSet;

use super::{job_if, parse_jobs, re, read_wf, release_jobs, wf_path, workflow_files, RELEASE_YML, WF_DIR};
use crate::repo_check::{Problem, Repo, Rule};

const WATCH_RS: &str = "gpui/crates/mm-ci/src/release/watch.rs";

pub fn rules() -> Vec<Rule> {
    vec![
        Rule {
            id: "workflows/release-mirror-and-notify",
            run: release_mirror_and_notify,
        },
        Rule {
            id: "workflows/releasing-doc-jobs",
            run: releasing_doc_jobs,
        },
        Rule {
            id: "workflows/release-antivirus-dispatch",
            run: release_antivirus_dispatch,
        },
        Rule {
            id: "workflows/release-immutable",
            run: release_immutable,
        },
        Rule {
            id: "workflows/release-after-independent",
            run: release_after_independent,
        },
        Rule {
            id: "workflows/discord-curl-retries",
            run: discord_curl_retries,
        },
        Rule {
            id: "workflows/release-gate-preflight",
            run: release_gate_preflight,
        },
        Rule {
            id: "workflows/release-watch-repair",
            run: release_watch_repair,
        },
    ]
}

/// The update mirror is brought to what GitHub serves, a beta included, and a beta is not announced.
///
/// A tester whose GitHub is down needs the second route as much as anybody. `--current` puts the
/// whole folder in the state GitHub is in rather than uploading one version, so a run that was
/// skipped once is made good by the next one, and checks what it serves by version and size.
fn release_mirror_and_notify(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "workflows/release-mirror-and-notify";
    let (_, graph) = match release_jobs(repo, ID) {
        Ok(v) => v,
        Err(p) => return vec![p],
    };
    let mut out = Vec::new();
    match graph.jobs.get("mirror-update") {
        None => out.push(Problem::new(ID, RELEASE_YML, "no mirror-update job")),
        Some(mirror) => {
            if mirror.body.contains("needs.gate.outputs.beta != 'true'") {
                out.push(Problem::new(ID, RELEASE_YML, "a beta has no second route"));
            }
            if !mirror.body.contains("mm-ci r2-release --current") {
                out.push(Problem::new(
                    ID,
                    RELEASE_YML,
                    "the mirror is given one version rather than the state GitHub is in",
                ));
            }
            if mirror.body.contains("continue-on-error") {
                out.push(Problem::new(
                    ID,
                    RELEASE_YML,
                    "a mirror that failed would look like one that worked",
                ));
            }
        }
    }
    match graph.jobs.get("notify") {
        None => out.push(Problem::new(ID, RELEASE_YML, "no notify job")),
        Some(notify) if !notify.body.contains("needs.gate.outputs.beta != 'true'") => {
            out.push(Problem::new(ID, RELEASE_YML, "a beta would be announced to everybody"));
        }
        Some(_) => {}
    }
    out
}

/// `RELEASING.md` names every job `release.yml` runs.
///
/// The runbook gets read on the day a release went wrong, which is the worst day to find it
/// describing a workflow that has changed since.
fn releasing_doc_jobs(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "workflows/releasing-doc-jobs";
    let text = match read_wf(repo, ID, "release.yml") {
        Ok(s) => s,
        Err(p) => return vec![p],
    };
    let Some(jobs) = parse_jobs(&text) else {
        return vec![Problem::new(ID, RELEASE_YML, "release.yml has no jobs")];
    };
    if jobs.len() < 8 {
        return vec![Problem::new(
            ID,
            RELEASE_YML,
            format!("found only {} jobs in release.yml", jobs.len()),
        )];
    }
    let doc = match repo.read_lf("RELEASING.md") {
        Ok(s) => s,
        Err(e) => return vec![Problem::new(ID, "RELEASING.md", e)],
    };
    let missing: Vec<&str> = jobs
        .keys()
        .filter(|j| !doc.contains(&format!("`{j}`")))
        .map(String::as_str)
        .collect();
    if !missing.is_empty() {
        return vec![Problem::new(
            ID,
            "RELEASING.md",
            format!("RELEASING.md does not mention: {}", missing.join(", ")),
        )];
    }
    Vec::new()
}

/// The release asks for the antivirus check by name, because the event never comes.
///
/// `virustotal.yml` listens for `release: published`, and that event is never raised: the release
/// is published by a workflow using `GITHUB_TOKEN`, and GitHub refuses to start workflows from
/// events its own token created. On its first chance, 2.7.0 (2026-09-20), it did not run, and the
/// changelog of that release said every release is scanned.
fn release_antivirus_dispatch(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "workflows/release-antivirus-dispatch";
    let (_, graph) = match release_jobs(repo, ID) {
        Ok(v) => v,
        Err(p) => return vec![p],
    };
    let mut out = Vec::new();
    match graph.jobs.get("antivirus") {
        None => out.push(Problem::new(ID, RELEASE_YML, "release.yml has no antivirus job")),
        Some(job) => {
            if !job
                .body
                .contains(r#"gh workflow run virustotal.yml --repo "$REPO" -f tag="$TAG""#)
            {
                out.push(Problem::new(
                    ID,
                    RELEASE_YML,
                    "nothing starts the antivirus check, or it starts it without saying which repository",
                ));
            }
            if !job.body.contains("needs: [gate, publish]") {
                out.push(Problem::new(
                    ID,
                    RELEASE_YML,
                    "the check is asked for before there is a release to check",
                ));
            }
            if !re!(r"permissions:\s*\n\s*actions: write").is_match(&job.body) {
                out.push(Problem::new(
                    ID,
                    RELEASE_YML,
                    "starting another workflow needs actions: write",
                ));
            }
        }
    }
    // Not a step of publish: a failed request there skipped mirror-update and notify on 2.7.1.
    match graph.jobs.get("publish") {
        None => out.push(Problem::new(ID, RELEASE_YML, "release.yml has no publish job")),
        Some(publish) if publish.body.contains("gh workflow run") => {
            out.push(Problem::new(
                ID,
                RELEASE_YML,
                "a failed request would fail publish and skip the mirror",
            ));
        }
        Some(_) => {}
    }
    match read_wf(repo, ID, "virustotal.yml") {
        Ok(vt) if !re!(r"workflow_dispatch:[\s\S]{0,200}tag:").is_match(&vt) => {
            out.push(Problem::new(
                ID,
                wf_path("virustotal.yml"),
                "virustotal.yml no longer takes the tag it is asked about",
            ));
        }
        Ok(_) => {}
        Err(p) => out.push(p),
    }
    out
}

/// Nothing after publishing adds, replaces or removes a file of the release.
///
/// Releases are immutable: once one is out its files and its tag are fixed, and an upload after
/// publishing fails. Two did exactly that until 2026-09-26 (the beta feed, twice). Every file goes
/// on the draft, and the draft is checked for every file before it is published.
fn release_immutable(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "workflows/release-immutable";
    let (_, graph) = match release_jobs(repo, ID) {
        Ok(v) => v,
        Err(p) => return vec![p],
    };
    let mut out = Vec::new();
    let Some(publish) = graph.jobs.get("publish") else {
        return vec![Problem::new(ID, RELEASE_YML, "release.yml has no publish job")];
    };
    let Some(out_idx) = publish.body.find("- name: Publish the draft") else {
        return vec![Problem::new(ID, RELEASE_YML, "publish has no step that publishes")];
    };
    match publish.body.find("- name: Check the draft carries every file") {
        Some(c) if c < out_idx => {
            if !publish.body[c..out_idx].contains("mm-ci release-state missing") {
                out.push(Problem::new(
                    ID,
                    RELEASE_YML,
                    "draft check step does not call mm-ci release-state missing",
                ));
            }
        }
        _ => out.push(Problem::new(
            ID,
            RELEASE_YML,
            "the draft is published without being checked for every file first",
        )),
    }
    let writes = re!(
        r"gh release (?:upload|delete-asset|delete)\b|--clobber|releases/assets/[^\n]*(?:DELETE|PATCH)|uploads\.github\.com"
    );
    for line in publish.body[out_idx..].split('\n') {
        if writes.is_match(line) {
            out.push(Problem::new(ID, RELEASE_YML, format!("publish: {}", line.trim())));
        }
    }
    for name in &graph.after {
        if let Some(job) = graph.jobs.get(name) {
            for line in job.body.split('\n') {
                if writes.is_match(line) {
                    out.push(Problem::new(ID, RELEASE_YML, format!("{name}: {}", line.trim())));
                }
            }
        }
    }
    match repo.read_lf(WATCH_RS) {
        Ok(src) if re!(r"uploads\.github\.com|releases/assets").is_match(&src) => {
            out.push(Problem::new(ID, WATCH_RS, "mm-ci release-watch touches release files"));
        }
        Ok(_) => {}
        Err(e) => out.push(Problem::new(ID, WATCH_RS, e)),
    }
    out
}

/// A job after publishing runs whatever another one did.
///
/// On 2.7.1 one failed step after publishing skipped every job after it: the mirror and the
/// Discord post never happened. A job may wait for another to finish, never for it to succeed.
fn release_after_independent(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "workflows/release-after-independent";
    let (_, graph) = match release_jobs(repo, ID) {
        Ok(v) => v,
        Err(p) => return vec![p],
    };
    let mut out = Vec::new();
    for expected in ["notify", "mirror-update", "antivirus"] {
        if !graph.after.contains(expected) {
            out.push(Problem::new(
                ID,
                RELEASE_YML,
                format!("the jobs after publishing are not where this rule looks (missing `{expected}`)"),
            ));
        }
    }
    for name in &graph.after {
        let Some(job) = graph.jobs.get(name) else { continue };
        let waits: Vec<&str> = job
            .needs
            .iter()
            .filter(|n| graph.after.contains(n.as_str()))
            .map(String::as_str)
            .collect();
        if waits.is_empty() {
            continue;
        }
        let cond = job_if(&job.body).unwrap_or_default();
        if !cond.contains("always()") || !cond.contains("needs.publish.result == 'success'") {
            out.push(Problem::new(
                ID,
                RELEASE_YML,
                format!(
                    "{name} waits for {} and is skipped when that fails: its if needs always() and needs.publish.result == 'success'",
                    waits.join(", ")
                ),
            ));
        }
    }
    out
}

/// A post to Discord fails on a refusal, and asks again before it does.
///
/// `curl` without `--fail` exits 0 on any answer, so a deleted webhook answering 404 would have
/// left the job green and the release unannounced, with nothing to say so.
fn discord_curl_retries(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "workflows/discord-curl-retries";
    let files = match workflow_files(repo, ID) {
        Ok(f) => f,
        Err(p) => return vec![p],
    };
    let curl_re = re!(r"\bcurl\b");
    let retry_re = re!(r"--retry\b");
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
        let lines: Vec<&str> = text.split('\n').collect();
        for (i, line) in lines.iter().enumerate() {
            let next = lines.get(i + 1).copied().unwrap_or("");
            if !curl_re.is_match(line) || !(line.contains("WEBHOOK") || next.contains("WEBHOOK")) {
                continue;
            }
            seen += 1;
            let call = format!("{line} {next}");
            if !call.contains("--fail") || !retry_re.is_match(&call) {
                out.push(Problem::new(
                    ID,
                    wf_path(&f),
                    format!(
                        "line {}: curl to webhook without --fail and --retry: {}",
                        i + 1,
                        line.trim()
                    ),
                ));
            }
        }
    }
    if seen == 0 {
        out.push(Problem::new(ID, WF_DIR, "no Discord webhook curl step found"));
    }
    out
}

/// The gate checks what publishing will need, before anything is signed.
///
/// Every secret a job after publishing reads is handed to the preflight in the gate, so a missing
/// or refused one stops the release while it is still a tag.
fn release_gate_preflight(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "workflows/release-gate-preflight";
    let (_, graph) = match release_jobs(repo, ID) {
        Ok(v) => v,
        Err(p) => return vec![p],
    };
    let Some(gate) = graph.jobs.get("gate") else {
        return vec![Problem::new(ID, RELEASE_YML, "release.yml has no gate job")];
    };
    let Some(at) = gate
        .body
        .find("- name: Check that everything after publishing will work")
    else {
        return vec![Problem::new(ID, RELEASE_YML, "gate job is missing the preflight step")];
    };
    let mut out = Vec::new();
    let step = &gate.body[at..];
    if !re!(r"run: gpui/target/(?:release|ci-tool)/mm-ci release-preflight\n").is_match(step) {
        out.push(Problem::new(ID, RELEASE_YML, "the gate does not run the preflight"));
    }
    if !gate.body.contains("actions: read") {
        out.push(Problem::new(
            ID,
            RELEASE_YML,
            "the preflight cannot see whether the workflows it relies on are switched on",
        ));
    }
    let sec_re = re!(r"secrets\.([A-Z0-9_]+)");
    let mut needed = BTreeSet::new();
    for name in &graph.after {
        if let Some(job) = graph.jobs.get(name) {
            for cap in sec_re.captures_iter(&job.body) {
                needed.insert(cap[1].to_string());
            }
        }
    }
    if needed.is_empty() {
        out.push(Problem::new(ID, RELEASE_YML, "no secrets found in post-publish jobs"));
    }
    let missing: Vec<&str> = needed
        .iter()
        .filter(|n| !step.contains(&format!("secrets.{n}")))
        .map(String::as_str)
        .collect();
    if !missing.is_empty() {
        out.push(Problem::new(
            ID,
            RELEASE_YML,
            format!(
                "read after publishing but not checked by the gate: {}",
                missing.join(", ")
            ),
        ));
    }
    out
}

/// What a release left undone is put right without anybody starting it.
///
/// 2.7.1 left the mirror on 2.7.0 for days: the run was red and nobody re-ran the job.
fn release_watch_repair(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "workflows/release-watch-repair";
    let mut out = Vec::new();
    match read_wf(repo, ID, "release-watch.yml") {
        Ok(text) => {
            if !re!(r"workflow_run:\n\s+workflows: \[Release\]\n\s+types: \[completed\]").is_match(&text) {
                out.push(Problem::new(
                    ID,
                    wf_path("release-watch.yml"),
                    "the watch does not run when a release run ends",
                ));
            }
            if !re!(r"schedule:\n\s+- cron:").is_match(&text) {
                out.push(Problem::new(
                    ID,
                    wf_path("release-watch.yml"),
                    "the watch does not run on its own either",
                ));
            }
            if !re!(r"concurrency:\n\s+group: release-watch\n\s+cancel-in-progress: false").is_match(&text) {
                out.push(Problem::new(
                    ID,
                    wf_path("release-watch.yml"),
                    "two watches could repair the mirror at once",
                ));
            }
            if !text.contains("mm-ci release-watch --repair") {
                out.push(Problem::new(
                    ID,
                    wf_path("release-watch.yml"),
                    "the watch looks and repairs nothing",
                ));
            }
        }
        Err(p) => out.push(p),
    }
    match repo.read_lf(WATCH_RS) {
        Ok(watch) => {
            for (needle, msg) in [
                (
                    r#"behind("--current""#,
                    "the watch does not bring the mirror up to date",
                ),
                (
                    "post_to_discord(w, stable)",
                    "the watch does not send a post the release run did not",
                ),
                (
                    "virustotal.yml/dispatches",
                    "the watch does not ask for an antivirus check nothing ran",
                ),
            ] {
                if !watch.contains(needle) {
                    out.push(Problem::new(ID, WATCH_RS, msg));
                }
            }
        }
        Err(e) => out.push(Problem::new(ID, WATCH_RS, e)),
    }
    match read_wf(repo, ID, "virustotal.yml") {
        Ok(vt) if !vt.contains("run-name: VirusTotal ${{ inputs.tag") => {
            out.push(Problem::new(
                ID,
                wf_path("virustotal.yml"),
                "the watch cannot tell which release an antivirus run was for",
            ));
        }
        Ok(_) => {}
        Err(p) => out.push(p),
    }
    out
}
