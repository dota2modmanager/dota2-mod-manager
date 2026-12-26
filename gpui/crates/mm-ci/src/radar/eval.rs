//! Pure radar judgement: `evaluate`. Nothing here reads the network, the filesystem or the clock
//! except through `now_ms`.

use std::collections::{BTreeSet, HashSet};

use serde_json::Value;

use super::model::{
    AuditSource, Badge, BranchRules, CodeScanning, CodeScanningAlert, EvalResult, Item, RadarData,
    SearchReport,
};
use super::parse::{
    accepted_findings, audit_findings, badge_drift, branch_rule_gaps, AuditFinding,
};
use super::time::{fmt_age, fmt_interval, hours_since, is_yyyy_mm_dd, parse_date_ms, DAY_MS};
use super::{Policy, BADGE_PROJECT};

fn non_empty(s: Option<&str>) -> Option<&str> {
    s.filter(|v| !v.is_empty())
}

fn checks_phrase(n: usize) -> String {
    format!("{n} check{}", if n == 1 { "" } else { "s" })
}

fn item(
    title: impl Into<String>,
    url: Option<String>,
    detail: impl Into<String>,
    overdue: bool,
) -> Item {
    Item {
        title: title.into(),
        url,
        detail: Some(detail.into()),
        overdue,
    }
}

/// The whole judgement. `data` is what the IO layer gathered; nothing here reads the network or
/// the clock except through `now_ms`. Every item says whether it is overdue (`overdue: true`),
/// which is what decides whether the maintainer gets a message.
pub fn evaluate(data: &RadarData, now_ms: f64, policy: &Policy) -> EvalResult {
    let mut r = EvalResult::default();

    for pr in &data.pulls {
        let h = hours_since(&pr.created_at, now_ms);
        let author = non_empty(pr.user_login.as_deref()).unwrap_or("unknown");
        let draft = if pr.draft { ", draft" } else { "" };
        r.decide.push(item(
            format!("PR #{}: {}", pr.number, pr.title),
            pr.html_url.clone(),
            format!("by {author}{draft}, open {}", fmt_age(h)),
            !pr.draft && h > (policy.waiting_days * 24) as f64,
        ));
    }
    if data.pulls.is_empty() {
        r.fine.push("No open pull requests".into());
    }

    let mut waiting = 0usize;
    for issue in &data.issues {
        let Some(ws) = non_empty(issue.waiting_since.as_deref()) else {
            continue;
        };
        waiting += 1;
        let h = hours_since(ws, now_ms);
        r.decide.push(item(
            format!("Issue #{}: {}", issue.number, issue.title),
            issue.html_url.clone(),
            format!("no reply from the project for {}", fmt_age(h)),
            h > policy.response_hours as f64,
        ));
    }
    if waiting == 0 {
        r.fine.push("No issue is waiting on a reply".into());
    }

    /* A regression is something that worked and stopped. Closing the issue fixes it once; the write-up
    in docs/incidents/ says why nothing caught it and names what does now, and test/incidents.test.js
    keeps those names true. A closed regression that no write-up names is a job left half done. */
    let written: HashSet<u64> = data.incident_issues.iter().copied().collect();
    let mut unwritten = 0usize;
    for issue in &data.regressions {
        if issue.state != "closed" || written.contains(&issue.number) {
            continue;
        }
        unwritten += 1;
        let h = issue
            .closed_at
            .as_deref()
            .map_or(f64::NAN, |c| hours_since(c, now_ms));
        r.decide.push(item(
            format!(
                "Regression #{} has no incident write-up: {}",
                issue.number, issue.title
            ),
            issue.html_url.clone(),
            format!(
                "closed {} ago; add a file to docs/incidents/ with #{} in its Issue row",
                fmt_age(h),
                issue.number
            ),
            h > (policy.waiting_days * 24) as f64,
        ));
    }
    if !data.regressions.is_empty() && unwritten == 0 {
        r.fine
            .push("Every closed regression has an incident write-up".into());
    }

    eval_code_scanning(data, now_ms, policy, &mut r);
    eval_badge(data, &mut r);
    eval_audit(data, now_ms, &mut r);
    eval_branch_rules(data, &mut r);

    match data.private_reporting {
        Some(false) => r.red.push(item(
            "Private vulnerability reporting is switched off",
            data.security_settings_url.clone(),
            "SECURITY.md sends reporters to it",
            true,
        )),
        Some(true) => r.fine.push("Private vulnerability reporting is on".into()),
        None => {}
    }

    eval_workflows(data, now_ms, policy, &mut r);
    eval_credentials(data, now_ms, policy, &mut r);
    eval_housekeeping(data, now_ms, policy, &mut r);

    for list in [&mut r.decide, &mut r.red, &mut r.expiring, &mut r.look] {
        list.sort_by_key(|a| std::cmp::Reverse(a.overdue));
    }
    r.overdue = r
        .decide
        .iter()
        .chain(&r.red)
        .chain(&r.expiring)
        .filter(|x| x.overdue)
        .cloned()
        .collect();
    r
}

fn eval_code_scanning(data: &RadarData, now_ms: f64, policy: &Policy, r: &mut EvalResult) {
    let CodeScanning::Alerts(all) = &data.code_scanning else {
        r.look.push(item(
            "Code scanning alerts could not be read",
            None,
            "the workflow token needs security-events: read",
            false,
        ));
        return;
    };
    /* Scorecard reports into the same list as CodeQL, but its findings are about how the project
    is run, and several describe work with a plan rather than a mistake to fix this week: no
    fuzzing, no paid signing certificate. One overdue decision each would turn the radar red
    every morning for things nobody can close by Friday, and a radar that is always red is not
    read. So they are counted on one line, and every other tool's alert stays a decision. */
    let is_scorecard = |a: &&CodeScanningAlert| {
        a.tool_name
            .as_deref()
            .is_some_and(|n| n.to_ascii_lowercase().contains("scorecard"))
    };
    let scorecard: Vec<&CodeScanningAlert> = all.iter().filter(is_scorecard).collect();
    let alerts: Vec<&CodeScanningAlert> = all.iter().filter(|a| !is_scorecard(a)).collect();
    for a in &alerts {
        let h = hours_since(&a.created_at, now_ms);
        let where_path = a.location_path.as_deref().unwrap_or("unknown file");
        let label = non_empty(a.rule_description.as_deref())
            .or_else(|| non_empty(a.rule_id.as_deref()))
            .unwrap_or("alert");
        let sev = non_empty(a.security_severity_level.as_deref())
            .or_else(|| non_empty(a.severity.as_deref()))
            .unwrap_or("unrated");
        r.decide.push(item(
            format!("Code scanning #{}: {label}", a.number),
            a.html_url.clone(),
            format!("{sev} in {where_path}, open {}", fmt_age(h)),
            h > (policy.waiting_days * 24) as f64,
        ));
    }
    if alerts.is_empty() {
        r.fine.push("No open code scanning alerts".into());
    }
    if !scorecard.is_empty() {
        let checks: Vec<&str> = scorecard
            .iter()
            .map(|a| non_empty(a.rule_id.as_deref()).unwrap_or("unknown"))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        r.look.push(item(
            format!(
                "Scorecard has {} open finding{}",
                scorecard.len(),
                if scorecard.len() == 1 { "" } else { "s" }
            ),
            data.scorecard_url.clone(),
            checks.join(", "),
            false,
        ));
    }
}

fn eval_badge(data: &RadarData, r: &mut EvalResult) {
    /* The badge questionnaire against the file this repository keeps it in. Nothing here is red:
    an entry a couple of answers behind is a form nobody pressed Save on, not an outage. */
    match &data.badge {
        Badge::Absent => {}
        Badge::Unreadable => r.look.push(item(
            "The OpenSSF badge entry could not be read",
            None,
            "bestpractices.dev did not answer",
            false,
        )),
        Badge::Entry(entry) => {
            let drift = badge_drift(&data.answers, entry);
            let url = format!("https://www.bestpractices.dev/en/projects/{BADGE_PROJECT}");
            if !drift.behind.is_empty() {
                let n = drift.behind.len();
                r.decide.push(item(
                    format!(
                        "{n} answer{} in .bestpractices.json {} not on the badge entry",
                        if n == 1 { "" } else { "s" },
                        if n == 1 { "is" } else { "are" }
                    ),
                    Some(format!("{url}/edit")),
                    format!(
                        "{}: open the form and press \"Save (and continue)\" with the robot, which fills answers the entry does not have",
                        drift.behind.join(", ")
                    ),
                    false,
                ));
            }
            if !drift.disagree.is_empty() {
                let n = drift.disagree.len();
                r.decide.push(item(
                    format!(
                        "The badge entry and this repository disagree about {n} criteri{}",
                        if n == 1 { "on" } else { "a" }
                    ),
                    Some(format!("{url}/edit")),
                    format!(
                        "{}: the robot never overwrites a saved answer, so one of the two was edited by hand",
                        drift.disagree.join("; ")
                    ),
                    false,
                ));
            }
            if drift.behind.is_empty() && drift.disagree.is_empty() {
                let level = entry
                    .get("badge_level")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .unwrap_or("none");
                let silver = entry
                    .get("badge_percentage_1")
                    .and_then(Value::as_number)
                    .map_or_else(String::new, |n| format!(", silver at {n}%"));
                r.fine.push(format!(
                    "Badge entry matches this repository: {level}{silver}"
                ));
            }
        }
    }
}

fn eval_audit(data: &RadarData, now_ms: f64, r: &mut EvalResult) {
    /* Known vulnerabilities in what the app and the site install, from npm audit (the top of this
    module says why not from Dependabot's list). A report carries no dates, so nothing here goes
    overdue on its own: Dependabot opens a pull request for anything with a fixed version, and
    that pull request is listed above with its own clock. What stays here is a decision. */
    for (where_name, report) in &data.audit {
        let AuditSource::Report(val) = report else {
            r.look.push(item(
                format!("npm audit could not run for the {where_name}"),
                None,
                "the registry did not answer, or the lockfile is missing",
                false,
            ));
            continue;
        };
        let found = audit_findings(val);
        let is_minor = |f: &AuditFinding| f.severity == "low" || f.severity == "info";
        let minor: Vec<&AuditFinding> = found.iter().filter(|f| is_minor(f)).collect();
        let accepted_list = data
            .accepted
            .get(where_name)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        let covered = accepted_findings(&found, accepted_list, now_ms);
        for f in found.iter().filter(|f| !is_minor(f)) {
            let ok = covered.get(&f.name);
            if let Some(c) = ok.filter(|c| !c.expired) {
                let until = non_empty(c.until.as_deref()).unwrap_or("further notice");
                r.fine.push(format!(
                    "{} ({where_name}): {} accepted until {until} in osv-scanner.toml",
                    f.name, c.id
                ));
                continue;
            }
            let what = non_empty(f.title.as_deref())
                .map(String::from)
                .unwrap_or_else(|| format!("through {}", f.through.join(", ")));
            let dep = if f.direct {
                "a direct dependency"
            } else {
                "pulled in by another package"
            };
            let fix = match non_empty(f.fix.as_deref()) {
                Some(s) => format!("fixed by {s}"),
                None => "no fixed version yet".into(),
            };
            let passed = match ok {
                Some(c) => format!(
                    "; accepted in osv-scanner.toml until {}, which has passed",
                    c.until.as_deref().unwrap_or("null")
                ),
                None => String::new(),
            };
            r.decide.push(item(
                format!(
                    "{} has a {} vulnerability ({where_name})",
                    f.name, f.severity
                ),
                f.url.clone(),
                format!("{what}; {dep}; {fix}{passed}"),
                false,
            ));
        }
        if !minor.is_empty() {
            let names: Vec<&str> = minor.iter().map(|f| f.name.as_str()).collect();
            r.look.push(item(
                format!(
                    "{} low-severity advisor{} in the {where_name}",
                    minor.len(),
                    if minor.len() == 1 { "y" } else { "ies" }
                ),
                None,
                names.join(", "),
                false,
            ));
        }
        if found.is_empty() {
            r.fine
                .push(format!("npm audit finds nothing in the {where_name}"));
        }
    }
}

fn eval_branch_rules(data: &RadarData, r: &mut EvalResult) {
    /* The branch rule is GitHub's copy of .github/required-checks.json, and nothing held the two
    together: a check dropped from the rule stops blocking merges without a word. The rule also
    said nothing about what CodeQL finds, only that it ran, so on 2026-09-16 pull request #62
    merged with a new high-severity alert and its fix landed on a branch nobody would merge. */
    match &data.branch_rules {
        BranchRules::Absent => {}
        BranchRules::Unreadable => r.look.push(item(
            "The branch rule on main could not be read",
            None,
            "GET rules/branches/main did not answer",
            false,
        )),
        BranchRules::Rules(rules) => {
            let gaps = branch_rule_gaps(rules, &data.required_checks);
            if !gaps.missing.is_empty() {
                r.red.push(item(
                    format!(
                        "main merges without {} the repository requires",
                        checks_phrase(gaps.missing.len())
                    ),
                    data.rules_url.clone(),
                    format!("{}: add them to the main ruleset", gaps.missing.join(", ")),
                    true,
                ));
            }
            if !gaps.extra.is_empty() {
                r.red.push(item(
                    format!(
                        "main waits for {} the repository does not list",
                        checks_phrase(gaps.extra.len())
                    ),
                    data.rules_url.clone(),
                    format!(
                        "{}: no job reports it, so no pull request can merge",
                        gaps.extra.join(", ")
                    ),
                    true,
                ));
            }
            if !gaps.code_scanning {
                r.decide.push(item(
                    "main merges pull requests that add high-severity code scanning alerts",
                    data.rules_url.clone(),
                    "add \"Require code scanning results\" to the main ruleset: CodeQL, security alerts High or higher",
                    false,
                ));
            }
            if gaps.missing.is_empty() && gaps.extra.is_empty() {
                r.fine.push(format!(
                    "main requires the {} the repository lists{}",
                    checks_phrase(data.required_checks.len()),
                    if gaps.code_scanning {
                        ", and a CodeQL result with no new high alert"
                    } else {
                        ""
                    }
                ));
            }
        }
    }
}

fn eval_workflows(data: &RadarData, now_ms: f64, policy: &Policy, r: &mut EvalResult) {
    let mut late = 0usize;
    for w in &data.workflows {
        if let Some(state) = non_empty(w.state.as_deref()).filter(|&s| s != "active") {
            r.red.push(item(
                format!("{} is {}", w.name, state.replace('_', " ")),
                w.url.clone(),
                "GitHub stopped running it",
                true,
            ));
            continue;
        }
        if let Some(lr) = &w.last_run {
            if lr.conclusion == "failure" {
                if let Some(no_runner) = &lr.no_runner {
                    r.look.push(item(
                        format!("{} did not finish: GitHub had no machine for it", w.name),
                        lr.url.clone(),
                        format!(
                            "{}: never started, everything else passed; the next run asks again",
                            no_runner.join(", ")
                        ),
                        false,
                    ));
                } else {
                    let where_branch = match non_empty(lr.branch.as_deref()) {
                        Some(b) if b != "main" => format!(" on {b}"),
                        _ => " on main".into(),
                    };
                    let date: String = lr.created_at.chars().take(10).collect();
                    r.red.push(item(
                        format!("{} failed{where_branch}", w.name),
                        lr.url.clone(),
                        format!("last run {date}"),
                        true,
                    ));
                }
            }
        }
        /* A workflow nothing schedules is only ever started by something else, and when that
        something is an event GitHub refuses to raise (a release published by a workflow token, for
        one) the file sits active and correct and never runs. Nothing above notices: it has no
        schedule to be late for and no failed run to report. */
        let interval = w.interval_hours.filter(|&h| h != 0.0);
        if interval.is_none() && w.on_release && w.last_run.is_none() {
            r.red.push(item(
                format!("{} has never run, and it is meant to run on a release", w.name),
                w.url.clone(),
                "a release published by a workflow raises no event: start it by name from release.yml",
                true,
            ));
        }
        if let Some(interval_hours) = interval {
            /* GitHub starts scheduled runs when it can, not when the cron says: in September 2026 the
            30-minute catalog job actually ran every five or six hours. Twice the interval is the
            allowance, but never less than a day, or a busy afternoon at GitHub reads as a dead job
            and the radar cries wolf every morning until nobody reads it. A workflow with no run yet
            is measured from when it was added, so one committed today is new rather than silent: on
            its own first run the radar reported itself as never having run. */
            let allowance = (interval_hours * 2.0).max(policy.silence_floor_hours as f64) + 1.0;
            let from = match &w.last_run {
                Some(lr) => non_empty(Some(lr.created_at.as_str())),
                None => non_empty(w.created_at.as_deref()),
            };
            let since = from.map_or(f64::INFINITY, |f| hours_since(f, now_ms));
            if since > allowance {
                late += 1;
                let title = if w.last_run.is_some() {
                    format!("{} has not run for {}", w.name, fmt_age(since))
                } else {
                    format!(
                        "{} has not run once in the {} since it was added",
                        w.name,
                        fmt_age(since)
                    )
                };
                r.red.push(item(
                    title,
                    w.url.clone(),
                    format!("it is scheduled every {}", fmt_interval(interval_hours)),
                    true,
                ));
            }
        }
    }
    if !data.workflows.is_empty() && late == 0 {
        r.fine.push("Every scheduled workflow ran on time".into());
    }
}

fn eval_credentials(data: &RadarData, now_ms: f64, policy: &Policy, r: &mut EvalResult) {
    /* What tools/check-credentials.mjs found this morning, when it ran: a secret that fails or is
    missing is red whatever its date says, and a date a service reports wins over a typed one. A
    secret proven to work today is not a question to answer, even with no date on record: if it
    stops, it is red here the same morning. */
    let live = data.credential_status.as_ref();
    let mut unknown: Vec<String> = Vec::new();
    let mut next: Option<(String, String)> = None;
    let mut working = 0usize;
    for (name, s) in &data.credentials {
        let check = live.and_then(|m| m.get(name));
        if let Some(c) = check {
            if c.state == "failed" {
                r.red.push(item(
                    format!("{name} no longer works"),
                    None,
                    format!("{}. To replace it: {}", c.detail, s.rotate),
                    true,
                ));
                continue;
            }
            // the service never answered, so nothing is known about the secret: worth a look, not a rotation
            if c.state == "unreachable" {
                r.look.push(item(
                    format!("{name} could not be checked"),
                    None,
                    format!("{}; the secret may be fine, and the job that uses it will hit the same wall", c.detail),
                    false,
                ));
                continue;
            }
            if c.state == "missing" {
                /* A secret marked optional in the registry is one the job that reads it can do without: it
                says so and skips. That is a decision for whoever can create the key, not a breakage to
                be messaged about every morning until they do. */
                let detail = format!("{}. To set it: {}", s.what, s.rotate);
                if s.optional {
                    r.decide.push(item(
                        format!("{name} is not set, and the job that reads it skips"),
                        None,
                        detail,
                        false,
                    ));
                } else {
                    r.red
                        .push(item(format!("{name} is not set"), None, detail, true));
                }
                continue;
            }
            if c.state == "ok" {
                working += 1;
            }
        }
        let expires = check
            .and_then(|c| non_empty(c.expires.as_deref()))
            .unwrap_or(s.expires.as_str());
        if expires == "unknown" {
            if check.is_none_or(|c| c.state != "ok") {
                unknown.push(name.clone());
            }
        } else if is_yyyy_mm_dd(expires) {
            let days = (parse_date_ms(&format!("{expires}T00:00:00Z")) - now_ms) / DAY_MS;
            if days <= policy.expiry_warn_days as f64 {
                r.expiring.push(item(
                    format!(
                        "{name} {} {expires}",
                        if days < 0.0 {
                            "expired on"
                        } else {
                            "expires on"
                        }
                    ),
                    None,
                    format!("{}. To replace it: {}", s.what, s.rotate),
                    days <= policy.expiry_alert_days as f64,
                ));
            } else if next.as_ref().is_none_or(|(_, ne)| expires < ne.as_str()) {
                next = Some((name.clone(), expires.to_string()));
            }
        }
    }
    if live.is_some() {
        r.fine.push(format!(
            "{working} of {} secrets checked today and working",
            data.credentials.len()
        ));
    }
    if !unknown.is_empty() {
        r.look.push(item(
            format!(
                "No expiry date recorded for {} secret{}",
                unknown.len(),
                if unknown.len() == 1 { "" } else { "s" }
            ),
            None,
            format!(
                "{}: check each dashboard and write the date into .github/credentials.json",
                unknown.join(", ")
            ),
            false,
        ));
    }
    if let Some((name, expires)) = next {
        if r.expiring.is_empty() {
            r.fine.push(format!(
                "Nothing expires within {} days; next is {name} on {expires}",
                policy.expiry_warn_days
            ));
        }
    }
}

fn eval_housekeeping(data: &RadarData, now_ms: f64, policy: &Policy, r: &mut EvalResult) {
    match &data.search_report_at {
        SearchReport::Absent => {}
        SearchReport::NoneFound => r.look.push(item(
            "No weekly search report found on issue #3",
            None,
            "seo.yml posts it every Monday",
            false,
        )),
        SearchReport::At(at) if !at.is_empty() => {
            let h = hours_since(at, now_ms);
            if h > (policy.search_report_days * 24) as f64 {
                r.red.push(item(
                    format!("The weekly search report is {} old", fmt_age(h)),
                    data.search_issue_url.clone(),
                    "seo.yml posts one every Monday",
                    true,
                ));
            } else {
                let day: String = at.chars().take(10).collect();
                r.fine.push(format!("Search report posted {day}"));
            }
        }
        SearchReport::At(_) => {}
    }

    if let Some(u) = &data.unreleased {
        if u.count > 0 {
            let h = hours_since(&u.oldest, now_ms);
            let line = format!(
                "{} commit{} on main since {}, the oldest {} old",
                u.count,
                if u.count == 1 { "" } else { "s" },
                u.tag,
                fmt_age(h)
            );
            if h > (policy.unreleased_days * 24) as f64 {
                r.look.push(item("Unreleased work", None, line, false));
            } else {
                r.fine.push(line);
            }
        }
    }

    if let Some(reviewed) = non_empty(data.decisions_reviewed.as_deref()) {
        let h = hours_since(&format!("{reviewed}T00:00:00Z"), now_ms);
        if h > (policy.docs_review_days * 24) as f64 {
            r.look.push(item(
                "DECISIONS.md is due a read-through",
                None,
                format!("last gone over on {reviewed}"),
                false,
            ));
        }
    }

    if let Some(n) = data.good_first_issues {
        if n < policy.good_first_issues {
            r.look.push(item(
                format!(
                    "Only {n} good first issue{} open",
                    if n == 1 { "" } else { "s" }
                ),
                None,
                format!(
                    "keep at least {}, so a newcomer has somewhere to start",
                    policy.good_first_issues
                ),
                false,
            ));
        }
    }

    // the files GitHub's profile finds missing, less issue_template when the issue forms are fine
    let missing: Vec<&str> = data
        .community_missing
        .as_deref()
        .unwrap_or(&[])
        .iter()
        .map(String::as_str)
        .filter(|&f| !(f == "issue_template" && data.issue_forms))
        .collect();
    if let Some(health) = data.community_health {
        if health < 100.0 && (data.community_missing.is_none() || !missing.is_empty()) {
            let detail = if !missing.is_empty() {
                format!("GitHub finds no {}", missing.join(", "))
            } else {
                "a file GitHub looks for is missing".into()
            };
            r.look.push(item(
                format!("Community profile at {health}%"),
                None,
                detail,
                false,
            ));
        }
    }
}
