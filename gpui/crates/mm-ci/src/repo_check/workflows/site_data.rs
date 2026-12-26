//! Site deploy, Pages signpost, package-mirror timeouts, job timeouts and catalog-data rules.

use super::{all_steps, jobs_section, re, read_wf, wf_path, workflow_files, WF_DIR};
use crate::repo_check::{Problem, Repo, Rule};

pub fn rules() -> Vec<Rule> {
    vec![
        Rule {
            id: "workflows/webkit-dpkg-lock",
            run: webkit_dpkg_lock,
        },
        Rule {
            id: "workflows/pages-only-on-change",
            run: pages_only_on_change,
        },
        Rule {
            id: "workflows/apt-timeouts",
            run: apt_timeouts,
        },
        Rule {
            id: "workflows/job-timeouts",
            run: job_timeouts,
        },
        Rule {
            id: "workflows/fingerprints-branch",
            run: fingerprints_branch,
        },
    ]
}

/// A WebKit install tried again waits for the dpkg lock the last try left held.
///
/// On 2026-11-04 a slow mirror ran the first try out, and the next two failed at once on the dpkg
/// lock held by the timed-out sudo process.
fn webkit_dpkg_lock(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "workflows/webkit-dpkg-lock";
    let text = match read_wf(repo, ID, "site.yml") {
        Ok(s) => s,
        Err(p) => return vec![p],
    };
    let Some((_, after)) = text.split_once("- name: Install WebKit") else {
        return vec![Problem::new(
            ID,
            wf_path("site.yml"),
            "missing `- name: Install WebKit` step",
        )];
    };
    let step = after.split("\n      - name:").next().unwrap_or(after);
    let wait = step.find("fuser /var/lib/dpkg/lock-frontend");
    let install = step.find("playwright-core install");
    match (wait, install) {
        (None, _) => vec![Problem::new(
            ID,
            wf_path("site.yml"),
            "the retry loop does not wait for the dpkg lock",
        )],
        (_, None) => vec![Problem::new(
            ID,
            wf_path("site.yml"),
            "Install WebKit step no longer runs playwright-core install",
        )],
        (Some(w), Some(inst)) if w >= inst => vec![Problem::new(
            ID,
            wf_path("site.yml"),
            "the lock is waited for after the install, not before it",
        )],
        _ => Vec::new(),
    }
}

/// The old address is published only when `pages/` changes, and never cancelled by the next push.
///
/// GitHub's own branch build ran on every push to `main` and cancelled itself when merges landed
/// close together: #155 carries a red cross for a signpost that had not changed.
fn pages_only_on_change(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "workflows/pages-only-on-change";
    let text = match read_wf(repo, ID, "pages.yml") {
        Ok(s) => s,
        Err(p) => return vec![p],
    };
    let mut out = Vec::new();
    if !re!(r"push:\n\s+branches: \[main\]\n\s+paths:\n\s+- 'pages/\*\*'").is_match(&text) {
        out.push(Problem::new(
            ID,
            wf_path("pages.yml"),
            "the signpost is rebuilt on pushes that do not touch pages/**",
        ));
    }
    if !re!(r"concurrency:\n\s+group: pages\n\s+cancel-in-progress: false").is_match(&text) {
        out.push(Problem::new(
            ID,
            wf_path("pages.yml"),
            "a publish can cancel the one before it",
        ));
    }
    if !re!(r"actions/upload-pages-artifact@[0-9a-f]{40}[^\n]*\n\s+with:\n\s+path: pages\n").is_match(&text) {
        out.push(Problem::new(
            ID,
            wf_path("pages.yml"),
            "something other than pages/ would be published",
        ));
    }
    out
}

/// A step that waits on a package mirror gives up on its own.
///
/// On 2026-10-01 "Install xvfb" sat in `apt-get update` for two hours: a mirror took the
/// connection and never answered, and a step with no limit waits for the job's six-hour one. The
/// pull request looked stuck rather than failed, so nobody knew to run it again.
fn apt_timeouts(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "workflows/apt-timeouts";
    let script = match repo.read_lf("tools/apt-missing.sh") {
        Ok(s) => s,
        Err(e) => return vec![Problem::new(ID, "tools/apt-missing.sh", e)],
    };
    let mut out = Vec::new();
    let sudo_apt = re!(r"^\s*sudo apt-get");
    let http_timeout = re!(r"Acquire::http::Timeout=\d+");
    let mut script_apt_lines = 0usize;
    for line in script.split('\n') {
        if sudo_apt.is_match(line) {
            script_apt_lines += 1;
            if !http_timeout.is_match(line) {
                out.push(Problem::new(
                    ID,
                    "tools/apt-missing.sh",
                    format!("apt-get line lacks Acquire::http::Timeout: {}", line.trim()),
                ));
            }
        }
    }
    if script_apt_lines == 0 {
        out.push(Problem::new(
            ID,
            "tools/apt-missing.sh",
            "expected at least one `sudo apt-get` line in tools/apt-missing.sh",
        ));
    }

    let files = match workflow_files(repo, ID) {
        Ok(f) => f,
        Err(p) => {
            out.push(p);
            return out;
        }
    };
    let uses_apt = re!(r"\bapt-get\b|apt-missing\.sh");
    let step_timeout = re!(r"\n\s*timeout-minutes: \d+");
    let name_re = re!(r"^name: ([^\n]*)");
    let mut seen = 0usize;
    for f in files {
        let text = match read_wf(repo, ID, &f) {
            Ok(s) => s,
            Err(p) => {
                out.push(p);
                continue;
            }
        };
        for step in all_steps(&text) {
            if !uses_apt.is_match(&step) {
                continue;
            }
            seen += 1;
            let name = name_re
                .captures(&step)
                .map(|c| c[1].to_string())
                .unwrap_or_else(|| step.lines().next().unwrap_or("").to_string());
            if !step_timeout.is_match(&step) {
                out.push(Problem::new(
                    ID,
                    wf_path(&f),
                    format!("{name}: give apt step a timeout-minutes"),
                ));
            }
            let expanded = step.replace("tools/apt-missing.sh", &script);
            if !http_timeout.is_match(&expanded) {
                out.push(Problem::new(
                    ID,
                    wf_path(&f),
                    format!("{name}: apt waits on a silent mirror forever (missing Acquire::http::Timeout)"),
                ));
            }
        }
    }
    if seen < 4 {
        out.push(Problem::new(
            ID,
            WF_DIR,
            format!("only {seen} apt-get steps found (expected at least 4)"),
        ));
    }
    out
}

/// Every job gives up on its own, well before the six hours GitHub would wait.
///
/// Every job used to run with GitHub's default of 360 minutes, so anything that hung left a check
/// "pending" for six hours, blocking the merge queue behind it.
fn job_timeouts(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "workflows/job-timeouts";
    let files = match workflow_files(repo, ID) {
        Ok(f) => f,
        Err(p) => return vec![p],
    };
    let id_re = re!(r"^  ([\w-]+):\s*$");
    let timeout_re = re!(r"^    timeout-minutes: (\d+)");
    let uses_re = re!(r"^    uses:");
    let mut out = Vec::new();
    let mut jobs = 0usize;

    for f in files {
        let text = match read_wf(repo, ID, &f) {
            Ok(s) => s,
            Err(p) => {
                out.push(p);
                continue;
            }
        };
        let Some(section) = jobs_section(&text) else {
            out.push(Problem::new(ID, wf_path(&f), "workflow has no jobs section"));
            continue;
        };
        let mut current: Option<(String, Option<u64>, bool)> = None;
        let check = |cur: Option<(String, Option<u64>, bool)>, jobs: &mut usize, out: &mut Vec<Problem>| {
            let Some((id, minutes, reusable)) = cur else {
                return;
            };
            if reusable {
                return;
            }
            *jobs += 1;
            match minutes {
                None => out.push(Problem::new(ID, wf_path(&f), format!("{id} has no timeout-minutes"))),
                Some(m) if !(1..=360).contains(&m) => {
                    out.push(Problem::new(ID, wf_path(&f), format!("{id} waits {m} minutes")))
                }
                _ => {}
            }
        };
        for line in section.split('\n') {
            if let Some(cap) = id_re.captures(line) {
                check(current.take(), &mut jobs, &mut out);
                current = Some((cap[1].to_string(), None, false));
                continue;
            }
            let Some((_, ref mut minutes, ref mut reusable)) = current else {
                continue;
            };
            if let Some(cap) = timeout_re.captures(line) {
                *minutes = cap[1].parse::<u64>().ok();
            }
            if uses_re.is_match(line) {
                // A reusable workflow takes no timeout of its own.
                *reusable = true;
            }
        }
        check(current, &mut jobs, &mut out);
    }
    if jobs < 30 {
        out.push(Problem::new(
            ID,
            WF_DIR,
            format!("only {jobs} jobs found (expected at least 30)"),
        ));
    }
    out
}

/// The fingerprint job writes to the branch the app reads, and to nothing else.
fn fingerprints_branch(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "workflows/fingerprints-branch";
    let mut out = Vec::new();
    const FP_RS: &str = "gpui/crates/mm-core/src/catalog/fingerprints.rs";
    match repo.read_lf(FP_RS) {
        Ok(src) => {
            if !re!(r"FP_URL[^;]*/catalog-data/fingerprints\.json").is_match(&src) {
                out.push(Problem::new(
                    ID,
                    FP_RS,
                    "the app reads another branch than catalog-data",
                ));
            }
        }
        Err(e) => out.push(Problem::new(ID, FP_RS, e)),
    }
    let job = match read_wf(repo, ID, "fingerprints.yml") {
        Ok(s) => s,
        Err(p) => {
            out.push(p);
            return out;
        }
    };
    if !job.contains("ref: catalog-data") {
        out.push(Problem::new(
            ID,
            wf_path("fingerprints.yml"),
            "the job no longer checks out the branch the app reads",
        ));
    }
    let push_re = re!(r"^\s*git push\b");
    let pushes = job.split('\n').filter(|l| push_re.is_match(l)).count();
    if pushes != 1 {
        out.push(Problem::new(
            ID,
            wf_path("fingerprints.yml"),
            format!("expected exactly 1 `git push` line, found {pushes}"),
        ));
    }
    match job.find("git push") {
        None => out.push(Problem::new(ID, wf_path("fingerprints.yml"), "missing `git push` step")),
        Some(push_at) => match job[..push_at].rfind("- name:") {
            None => out.push(Problem::new(
                ID,
                wf_path("fingerprints.yml"),
                "no `- name:` step before `git push`",
            )),
            Some(name_at) => {
                if !job[name_at..push_at].contains("working-directory: data\n") {
                    out.push(Problem::new(
                        ID,
                        wf_path("fingerprints.yml"),
                        "the push is not made from the catalog-data checkout",
                    ));
                }
            }
        },
    }
    match (job.find("uses: actions/checkout"), job.find("ref: catalog-data")) {
        (Some(co_at), Some(ref_at)) if co_at < ref_at => {
            let code_checkout = &job[co_at..ref_at];
            if !code_checkout.contains("persist-credentials: false") {
                out.push(Problem::new(
                    ID,
                    wf_path("fingerprints.yml"),
                    "the code checkout keeps credentials a push to main could use",
                ));
            }
            if code_checkout.contains("ssh-key") {
                out.push(Problem::new(
                    ID,
                    wf_path("fingerprints.yml"),
                    "the code checkout carries the deploy key",
                ));
            }
        }
        _ => out.push(Problem::new(
            ID,
            wf_path("fingerprints.yml"),
            "missing actions/checkout before ref: catalog-data",
        )),
    }
    out
}
