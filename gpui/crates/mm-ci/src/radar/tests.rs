//! Parser, repository-invariant and workflow tests for the radar, ported from test/radar.test.js.

use std::path::{Path, PathBuf};

use indexmap::IndexMap;
use serde_json::{json, Map, Value};

use super::eval::evaluate;
use super::model::{
    AuditSource, Badge, BranchRules, RadarData, RegressionInfo, SearchReport, WorkflowInfo,
    WorkflowRunInfo,
};
use super::parse::{
    accepted_advisories, audit_findings, badge_drift, branch_rule_gaps, cron_interval_hours,
    incident_issues, issue_forms_valid, never_started, release_triggered, schedules_from,
    waiting_since, BadgeDrift, IssueAuthor, IssueComment, JobInfo, WorkflowFile,
};
use super::time::{
    fmt_age, fmt_interval, format_utc_minute, js_round, parse_date_ms, utf16_len, HOUR_MS,
};
use super::POLICY;

pub(super) fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

pub(super) fn now() -> f64 {
    parse_date_ms("2026-09-22T06:30:00Z")
}

pub(super) fn ago(hours: f64) -> String {
    let ms = now() - hours * HOUR_MS;
    let total_secs = (ms / 1000.0).floor() as i64;
    let rem_ms = (ms - (total_secs as f64) * 1000.0).round() as i64;
    let base = format_utc_minute((total_secs * 1000) as f64);
    let secs = total_secs.rem_euclid(60);
    format!("{}T{}:{secs:02}.{rem_ms:03}Z", &base[..10], &base[11..16])
}

#[test]
fn time_helpers_match_js() {
    assert_eq!(js_round(0.5), 1);
    assert_eq!(js_round(1.5), 2);
    assert_eq!(js_round(-0.5), 0);
    assert_eq!(js_round(-1.5), -1);
    assert_eq!(format_utc_minute(now()), "2026-09-22 06:30");
    assert_eq!(
        parse_date_ms("2026-10-08"),
        parse_date_ms("2026-10-08T00:00:00.000Z")
    );
    assert_eq!(parse_date_ms("2026-09-22T08:30:00+02:00"), now());
    assert!(parse_date_ms("not-a-date").is_nan());
    assert_eq!(fmt_age(f64::INFINITY), "ever");
    assert_eq!(fmt_age(f64::NAN), "ever");
    assert_eq!(fmt_age(0.2), "1 hours");
    assert_eq!(fmt_age(47.4), "47 hours");
    assert_eq!(fmt_age(48.0), "2 days");
    assert_eq!(fmt_interval(0.5), "30 minutes");
    assert_eq!(fmt_interval(6.0), "6 hours");
    assert_eq!(fmt_interval(24.0), "day");
    assert_eq!(fmt_interval(168.0), "week");
    assert_eq!(fmt_interval(720.0), "30 days");
    assert_eq!(utf16_len("a\u{00b7}b"), 3);
    assert_eq!(utf16_len("\u{1f600}"), 2);
}

#[test]
fn cron_expressions_become_the_interval_a_silence_is_measured_against() {
    assert_eq!(cron_interval_hours("*/30 * * * *"), Some(0.5));
    assert_eq!(cron_interval_hours("0 6 * * 1"), Some(168.0));
    assert_eq!(cron_interval_hours("17 5 * * *"), Some(24.0));
    assert_eq!(cron_interval_hours("0 */6 * * *"), Some(6.0));
    assert_eq!(cron_interval_hours("0 3,15 * * *"), Some(12.0));
    assert_eq!(cron_interval_hours("nonsense"), None);
}

#[test]
fn every_scheduled_workflow_in_this_repository_gets_an_interval_from_its_own_file() {
    let dir = repo_root().join(".github/workflows");
    let mut files: Vec<WorkflowFile> = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            name.ends_with(".yml").then(|| WorkflowFile {
                file: name,
                text: std::fs::read_to_string(e.path()).unwrap(),
            })
        })
        .collect();
    files.sort_by(|a, b| a.file.cmp(&b.file));
    let mut scheduled: Vec<String> = files
        .iter()
        .filter(|f| f.text.contains("cron:"))
        .map(|f| f.file.clone())
        .collect();
    scheduled.sort();
    let found = schedules_from(&files);
    let mut found_files: Vec<String> = found.iter().map(|s| s.file.clone()).collect();
    found_files.sort();
    assert_eq!(
        found_files, scheduled,
        "a workflow with a cron line was not understood"
    );
    for s in &found {
        assert!(s.interval_hours > 0.0, "{} has no interval", s.file);
    }
    assert_eq!(
        found
            .iter()
            .find(|s| s.file == "fingerprints.yml")
            .unwrap()
            .interval_hours,
        0.5
    );
    assert_eq!(
        found
            .iter()
            .find(|s| s.file == "seo.yml")
            .unwrap()
            .interval_hours,
        168.0
    );
}

#[test]
fn an_issue_waits_on_the_project_until_the_project_has_the_last_word() {
    let reporter = IssueAuthor {
        author_association: "NONE".into(),
        created_at: ago(100.0),
        user_login: Some("player".into()),
    };
    assert_eq!(
        waiting_since(&reporter, &[]),
        Some(reporter.created_at.clone())
    );
    let owner_reply = IssueComment {
        author_association: "OWNER".into(),
        created_at: ago(50.0),
        user_login: Some("TheFleece".into()),
        body: String::new(),
    };
    assert_eq!(
        waiting_since(&reporter, std::slice::from_ref(&owner_reply)),
        None
    );
    let reply = IssueComment {
        author_association: "NONE".into(),
        created_at: ago(10.0),
        user_login: Some("player".into()),
        body: String::new(),
    };
    assert_eq!(
        waiting_since(&reporter, &[owner_reply, reply.clone()]),
        Some(reply.created_at)
    );
    let backlog = IssueAuthor {
        author_association: "OWNER".into(),
        created_at: ago(500.0),
        user_login: Some("TheFleece".into()),
    };
    assert_eq!(waiting_since(&backlog, &[]), None);
    let signed = IssueComment {
        author_association: "CONTRIBUTOR".into(),
        created_at: ago(300.0),
        user_login: Some("someone".into()),
        body: "I have read the CLA Document and I hereby sign the CLA".into(),
    };
    assert_eq!(waiting_since(&backlog, &[signed]), None);
    let with_bot = vec![IssueComment {
        author_association: "NONE".into(),
        created_at: ago(5.0),
        user_login: Some("github-actions[bot]".into()),
        body: String::new(),
    }];
    assert_eq!(
        waiting_since(&reporter, &with_bot),
        Some(reporter.created_at)
    );
}

#[test]
fn the_response_times_the_radar_enforces_are_the_ones_the_documents_promise() {
    let contributing = std::fs::read_to_string(repo_root().join("CONTRIBUTING.md")).unwrap();
    let security = std::fs::read_to_string(repo_root().join("SECURITY.md")).unwrap();
    assert!(contributing.contains("## Response times"));
    assert!(contributing.contains(&format!("within {} hours", POLICY.response_hours)));
    assert!(contributing.contains(&format!("{} days", POLICY.waiting_days)));
    assert!(security.contains(&format!("within {} hours", POLICY.security_hours)));
}

#[test]
fn the_incident_folder_the_radar_reads_names_no_issue_that_is_not_a_number() {
    let dir = repo_root().join("docs/incidents");
    let texts: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().ends_with(".md"))
        .map(|e| std::fs::read_to_string(e.path()).unwrap())
        .collect();
    assert!(texts.len() > 1, "the radar would read an empty folder");
    let refs: Vec<&str> = texts.iter().map(String::as_str).collect();
    for n in incident_issues(&refs) {
        assert!(n > 0);
    }
}

#[test]
fn both_places_the_radar_audits_have_a_lockfile_for_npm_audit_to_read() {
    for dir in [".", "site"] {
        assert!(
            repo_root().join(dir).join("package-lock.json").exists(),
            "{dir} has no package-lock.json"
        );
    }
}

#[test]
fn a_closed_regression_wants_an_incident_write_up_and_one_that_names_it_settles_it() {
    let regression = |number: u64, state: &str, closed_hours: Option<f64>| RegressionInfo {
        number,
        state: state.into(),
        title: format!("Broke in release {number}"),
        html_url: Some(format!("https://github.com/x/y/issues/{number}")),
        closed_at: closed_hours.map(ago),
    };
    let written = incident_issues(&[
        "# One\n\n| Field | Value |\n| --- | --- |\n| Date | 2026-09-20 |\n| Issue | #41, #43 |\n",
        "# Two\n\n| Field | Value |\n| --- | --- |\n| Date | 2026-09-21 |\n",
        "An `Issue` row is described here, and this line is not one.",
    ]);
    assert_eq!(written, vec![41, 43]);

    let r = evaluate(
        &RadarData {
            regressions: vec![
                regression(40, "open", None),
                regression(41, "closed", Some(200.0)),
                regression(42, "closed", Some(100.0)),
                regression(44, "closed", Some(5.0)),
            ],
            incident_issues: written.clone(),
            ..Default::default()
        },
        now(),
        &POLICY,
    );
    let titles: Vec<&str> = r.decide.iter().map(|x| x.title.as_str()).collect();
    assert_eq!(
        titles,
        vec![
            "Regression #42 has no incident write-up: Broke in release 42",
            "Regression #44 has no incident write-up: Broke in release 44",
        ]
    );
    assert_eq!(
        r.overdue
            .iter()
            .map(|x| x.title.as_str())
            .collect::<Vec<_>>(),
        vec!["Regression #42 has no incident write-up: Broke in release 42"]
    );
    assert!(r.decide[0]
        .detail
        .as_deref()
        .unwrap()
        .contains("#42 in its Issue row"));

    let settled = evaluate(
        &RadarData {
            regressions: vec![
                regression(41, "closed", Some(200.0)),
                regression(40, "open", None),
            ],
            incident_issues: written,
            ..Default::default()
        },
        now(),
        &POLICY,
    );
    assert_eq!(settled.decide.len(), 0);
    assert!(settled
        .fine
        .iter()
        .any(|f| f == "Every closed regression has an incident write-up"));
    assert!(!evaluate(&RadarData::default(), now(), &POLICY)
        .fine
        .iter()
        .any(|f| f == "Every closed regression has an incident write-up"));
}

#[test]
fn known_vulnerabilities_in_the_app_and_the_site_reach_the_radar_and_a_failed_audit_is_not_a_clean_one(
) {
    let report = json!({
        "auditReportVersion": 2,
        "vulnerabilities": {
            "adm-zip": {
                "name": "adm-zip", "severity": "high", "isDirect": true,
                "via": [{ "source": 1, "name": "adm-zip", "title": "Path traversal on extract", "url": "https://github.com/advisories/GHSA-0000-0000-0000", "severity": "high" }],
                "fixAvailable": { "name": "adm-zip", "version": "0.6.1", "isSemVerMajor": false }
            },
            "some-wrapper": { "name": "some-wrapper", "severity": "high", "isDirect": false, "via": ["adm-zip"], "fixAvailable": false },
            "old-helper": { "name": "old-helper", "severity": "low", "isDirect": false, "via": [{ "title": "Prototype pollution", "url": "u" }], "fixAvailable": true }
        }
    });
    let found = audit_findings(&report);
    let summary: Vec<(&str, &str, Option<&str>)> = found
        .iter()
        .map(|f| (f.name.as_str(), f.severity.as_str(), f.fix.as_deref()))
        .collect();
    assert_eq!(
        summary,
        vec![
            ("adm-zip", "high", Some("adm-zip 0.6.1")),
            ("old-helper", "low", Some("npm audit fix")),
            ("some-wrapper", "high", None),
        ]
    );
    assert_eq!(found[2].through, vec!["adm-zip"]);

    let mut audit = IndexMap::new();
    audit.insert("app".into(), AuditSource::Report(report));
    audit.insert(
        "site".into(),
        AuditSource::Report(json!({ "auditReportVersion": 2, "vulnerabilities": {} })),
    );
    let r = evaluate(
        &RadarData {
            audit,
            ..Default::default()
        },
        now(),
        &POLICY,
    );
    assert_eq!(
        r.decide
            .iter()
            .map(|x| x.title.as_str())
            .collect::<Vec<_>>(),
        vec![
            "adm-zip has a high vulnerability (app)",
            "some-wrapper has a high vulnerability (app)"
        ]
    );
    assert_eq!(
        r.decide[0].detail.as_deref(),
        Some("Path traversal on extract; a direct dependency; fixed by adm-zip 0.6.1")
    );
    assert_eq!(
        r.decide[0].url.as_deref(),
        Some("https://github.com/advisories/GHSA-0000-0000-0000")
    );
    assert_eq!(
        r.decide[1].detail.as_deref(),
        Some("through adm-zip; pulled in by another package; no fixed version yet")
    );
    assert_eq!(r.overdue.len(), 0);
    assert_eq!(
        r.look
            .iter()
            .map(|x| (x.title.as_str(), x.detail.as_deref()))
            .collect::<Vec<_>>(),
        vec![("1 low-severity advisory in the app", Some("old-helper"))]
    );
    assert!(r
        .fine
        .iter()
        .any(|f| f == "npm audit finds nothing in the site"));
    assert!(!r
        .fine
        .iter()
        .any(|f| f == "npm audit finds nothing in the app"));

    let mut blind_audit = IndexMap::new();
    blind_audit.insert("app".into(), AuditSource::Unreadable);
    blind_audit.insert(
        "site".into(),
        AuditSource::Report(json!({ "vulnerabilities": {} })),
    );
    let blind = evaluate(
        &RadarData {
            audit: blind_audit,
            ..Default::default()
        },
        now(),
        &POLICY,
    );
    assert_eq!(
        blind
            .look
            .iter()
            .map(|x| x.title.as_str())
            .collect::<Vec<_>>(),
        vec!["npm audit could not run for the app"]
    );
    assert!(!blind
        .fine
        .iter()
        .any(|f| f == "npm audit finds nothing in the app"));
}

#[test]
fn an_advisory_accepted_in_osv_scanner_toml_is_settled_until_its_date_the_chain_above_it_with_it() {
    let report = json!({
        "auditReportVersion": 2,
        "vulnerabilities": {
            "sprintf-js": { "name": "sprintf-js", "severity": "moderate", "isDirect": false, "via": [{ "title": "DoS through precision specifiers", "url": "https://github.com/advisories/GHSA-hp3w-g68c-fv3c" }], "fixAvailable": false },
            "roarr": { "name": "roarr", "severity": "moderate", "isDirect": false, "via": ["sprintf-js"], "fixAvailable": false },
            "global-agent": { "name": "global-agent", "severity": "moderate", "isDirect": false, "via": ["roarr"], "fixAvailable": false },
            "app-builder-lib": { "name": "app-builder-lib", "severity": "moderate", "isDirect": false, "via": ["global-agent", "dmg-builder"], "fixAvailable": false },
            "dmg-builder": { "name": "dmg-builder", "severity": "moderate", "isDirect": false, "via": ["app-builder-lib"], "fixAvailable": false },
            "mixed-up": { "name": "mixed-up", "severity": "high", "isDirect": false, "via": ["roarr", "something-else"], "fixAvailable": false },
            "something-else": { "name": "something-else", "severity": "high", "isDirect": false, "via": [{ "title": "Not accepted", "url": "https://github.com/advisories/GHSA-1111-1111-1111" }], "fixAvailable": true }
        }
    });
    let toml = "# why\n[[IgnoredVulns]]\nid = \"GHSA-hp3w-g68c-fv3c\"\nignoreUntil = 2027-01-08\nreason = \"Build-time only.\"\n";
    let accepted = accepted_advisories(Some(toml));
    assert_eq!(accepted.len(), 1);
    assert_eq!(accepted[0].id, "GHSA-hp3w-g68c-fv3c");
    assert_eq!(accepted[0].until.as_deref(), Some("2027-01-08"));
    assert_eq!(accepted[0].reason, "Build-time only.");

    let mut audit = IndexMap::new();
    audit.insert("app".into(), AuditSource::Report(report));
    let mut acc = IndexMap::new();
    acc.insert("app".into(), accepted);
    let data = RadarData {
        audit,
        accepted: acc,
        ..Default::default()
    };

    let before = evaluate(&data, parse_date_ms("2026-10-08"), &POLICY);
    assert_eq!(
        before
            .decide
            .iter()
            .map(|x| x.title.as_str())
            .collect::<Vec<_>>(),
        vec![
            "mixed-up has a high vulnerability (app)",
            "something-else has a high vulnerability (app)"
        ]
    );
    assert_eq!(
        before
            .fine
            .iter()
            .filter(|l| l.contains("accepted"))
            .count(),
        5
    );

    let after = evaluate(&data, parse_date_ms("2027-02-01"), &POLICY);
    assert!(after.decide.iter().any(|x| {
        x.title == "sprintf-js has a moderate vulnerability (app)"
            && x.detail
                .as_deref()
                .is_some_and(|d| d.contains("which has passed"))
    }));
}

#[test]
fn the_branch_rule_on_main_is_held_to_the_checks_the_repository_lists_and_to_a_clean_codeql_result()
{
    let listed: Vec<String> = ["test", "windows", "Analyse JavaScript and TypeScript"]
        .map(String::from)
        .into();
    let status_rule = |names: &[&str]| {
        json!({
            "type": "required_status_checks",
            "parameters": { "required_status_checks": names.iter().map(|c| json!({ "context": c })).collect::<Vec<_>>() }
        })
    };
    let codeql = json!({
        "type": "code_scanning",
        "parameters": { "code_scanning_tools": [{ "tool": "CodeQL", "security_alerts_threshold": "high_or_higher", "alerts_threshold": "errors" }] }
    });

    let gaps = branch_rule_gaps(
        &[
            json!({ "type": "deletion" }),
            status_rule(&["test", "windows", "Old job"]),
        ],
        &listed,
    );
    assert_eq!(gaps.missing, vec!["Analyse JavaScript and TypeScript"]);
    assert_eq!(gaps.extra, vec!["Old job"]);
    assert!(!gaps.code_scanning);

    let drifted = evaluate(
        &RadarData {
            branch_rules: BranchRules::Rules(vec![status_rule(&["test", "windows", "Old job"])]),
            required_checks: listed.clone(),
            rules_url: Some("u".into()),
            ..Default::default()
        },
        now(),
        &POLICY,
    );
    assert_eq!(
        drifted
            .red
            .iter()
            .map(|x| x.title.as_str())
            .collect::<Vec<_>>(),
        vec![
            "main merges without 1 check the repository requires",
            "main waits for 1 check the repository does not list",
        ]
    );
    assert!(drifted.red[0]
        .detail
        .as_deref()
        .unwrap()
        .contains("Analyse JavaScript and TypeScript"));
    assert!(drifted.overdue.len() >= 2);
    assert_eq!(
        drifted
            .decide
            .iter()
            .map(|x| x.title.as_str())
            .collect::<Vec<_>>(),
        vec!["main merges pull requests that add high-severity code scanning alerts"]
    );
    assert!(!drifted.decide[0].overdue);

    let listed_refs: Vec<&str> = listed.iter().map(String::as_str).collect();
    let whole = evaluate(
        &RadarData {
            branch_rules: BranchRules::Rules(vec![status_rule(&listed_refs), codeql]),
            required_checks: listed.clone(),
            rules_url: Some("u".into()),
            ..Default::default()
        },
        now(),
        &POLICY,
    );
    assert!(whole.red.is_empty());
    assert!(whole.decide.is_empty());
    assert!(whole
        .fine
        .iter()
        .any(|f| f == "main requires the 3 checks the repository lists, and a CodeQL result with no new high alert"));

    let blind = evaluate(
        &RadarData {
            branch_rules: BranchRules::Unreadable,
            required_checks: listed,
            ..Default::default()
        },
        now(),
        &POLICY,
    );
    assert_eq!(
        blind
            .look
            .iter()
            .map(|x| x.title.as_str())
            .collect::<Vec<_>>(),
        vec!["The branch rule on main could not be read"]
    );
    assert!(!blind.fine.iter().any(|l| l.starts_with("main requires")));
}

#[test]
fn a_workflow_that_only_runs_when_a_release_is_published_is_watched_wherever_it_ran() {
    let dir = repo_root().join(".github/workflows");
    let mut files: Vec<WorkflowFile> = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            (name.ends_with(".yml") || name.ends_with(".yaml")).then(|| WorkflowFile {
                file: format!(".github/workflows/{name}"),
                text: std::fs::read_to_string(e.path()).unwrap(),
            })
        })
        .collect();
    files.sort_by(|a, b| a.file.cmp(&b.file));
    assert_eq!(
        release_triggered(&files),
        vec![".github/workflows/virustotal.yml"]
    );
    assert_eq!(
        release_triggered(&[WorkflowFile {
            file: "x.yml".into(),
            text: "on:\n  push:\n    branches: [main]\njobs:\n  a:\n    release: no\n".into(),
        }]),
        Vec::<String>::new()
    );

    let red = evaluate(
        &RadarData {
            workflows: vec![WorkflowInfo {
                name: "VirusTotal".into(),
                state: Some("active".into()),
                url: Some("u".into()),
                last_run: Some(WorkflowRunInfo {
                    conclusion: "failure".into(),
                    created_at: ago(10.0),
                    url: Some("r".into()),
                    branch: Some("v2.6.13".into()),
                    no_runner: None,
                }),
                ..Default::default()
            }],
            ..Default::default()
        },
        now(),
        &POLICY,
    );
    assert_eq!(
        red.red.iter().map(|x| x.title.as_str()).collect::<Vec<_>>(),
        vec!["VirusTotal failed on v2.6.13"]
    );
    assert!(red.red[0].overdue);

    let on_main = evaluate(
        &RadarData {
            workflows: vec![WorkflowInfo {
                name: "Tests".into(),
                state: Some("active".into()),
                url: Some("u".into()),
                last_run: Some(WorkflowRunInfo {
                    conclusion: "failure".into(),
                    created_at: ago(10.0),
                    url: Some("r".into()),
                    branch: Some("main".into()),
                    no_runner: None,
                }),
                ..Default::default()
            }],
            ..Default::default()
        },
        now(),
        &POLICY,
    );
    assert_eq!(
        on_main
            .red
            .iter()
            .map(|x| x.title.as_str())
            .collect::<Vec<_>>(),
        vec!["Tests failed on main"]
    );
}

#[test]
fn a_run_github_had_no_machine_for_is_told_and_is_not_a_failure_of_ours() {
    let passed = JobInfo {
        name: "Linux".into(),
        conclusion: "success".into(),
        runner_id: Some(7),
    };
    let starved = JobInfo {
        name: "macOS".into(),
        conclusion: "cancelled".into(),
        runner_id: Some(0),
    };
    assert_eq!(
        never_started(&[passed.clone(), starved.clone()]),
        Some(vec!["macOS".into()])
    );
    assert_eq!(
        never_started(&[
            passed.clone(),
            starved,
            JobInfo {
                name: "Windows".into(),
                conclusion: "failure".into(),
                runner_id: Some(8)
            }
        ]),
        None
    );
    assert_eq!(
        never_started(&[
            passed.clone(),
            JobInfo {
                name: "Slow".into(),
                conclusion: "cancelled".into(),
                runner_id: Some(9)
            }
        ]),
        None
    );
    assert_eq!(never_started(&[passed]), None);

    let run = |no_runner: Option<Vec<String>>| {
        evaluate(
            &RadarData {
                workflows: vec![WorkflowInfo {
                    name: "macOS".into(),
                    state: Some("active".into()),
                    url: Some("u".into()),
                    last_run: Some(WorkflowRunInfo {
                        conclusion: "failure".into(),
                        created_at: ago(10.0),
                        url: Some("r".into()),
                        branch: Some("main".into()),
                        no_runner,
                    }),
                    ..Default::default()
                }],
                ..Default::default()
            },
            now(),
            &POLICY,
        )
    };
    let starved_res = run(Some(vec!["macOS".into()]));
    assert!(starved_res.red.is_empty());
    assert!(starved_res.look[0].title.contains("GitHub had no machine"));
    assert_eq!(
        run(None)
            .red
            .iter()
            .map(|x| x.title.as_str())
            .collect::<Vec<_>>(),
        vec!["macOS failed on main"]
    );
}

#[test]
fn the_badge_entry_is_watched_for_the_answers_it_never_took() {
    let map_of = |v: Value| -> Map<String, Value> { v.as_object().unwrap().clone() };
    let ours = map_of(json!({ "a_status": "Met", "b_status": "Unmet", "c_status": "N/A" }));

    assert_eq!(
        badge_drift(
            &ours,
            &map_of(json!({ "a_status": "Met", "b_status": "Unmet", "c_status": "N/A" }))
        ),
        BadgeDrift {
            behind: vec![],
            disagree: vec![]
        }
    );
    assert_eq!(
        badge_drift(
            &ours,
            &map_of(json!({ "a_status": "?", "b_status": "Unmet", "c_status": null }))
        )
        .behind,
        vec!["a", "c"]
    );
    assert_eq!(
        badge_drift(
            &ours,
            &map_of(json!({ "a_status": "Unmet", "b_status": "Unmet", "c_status": "N/A" }))
        )
        .disagree,
        vec!["a: the entry says Unmet, this repository says Met"]
    );
    assert_eq!(
        badge_drift(&ours, &map_of(json!({ "a_status": "Met" }))),
        BadgeDrift {
            behind: vec![],
            disagree: vec![]
        }
    );

    let behind = evaluate(
        &RadarData {
            answers: ours.clone(),
            badge: Badge::Entry(map_of(
                json!({ "badge_level": "passing", "a_status": "?", "b_status": "Unmet", "c_status": "N/A" }),
            )),
            ..Default::default()
        },
        now(),
        &POLICY,
    );
    let line = behind
        .decide
        .iter()
        .find(|x| x.title.contains("not on the badge entry"))
        .unwrap();
    assert!(line
        .detail
        .as_deref()
        .unwrap()
        .contains("press \"Save (and continue)\""));
    assert!(!line.overdue);

    let matching = evaluate(
        &RadarData {
            answers: ours.clone(),
            badge: Badge::Entry(map_of(
                json!({ "badge_level": "passing", "badge_percentage_1": 98, "a_status": "Met", "b_status": "Unmet", "c_status": "N/A" }),
            )),
            ..Default::default()
        },
        now(),
        &POLICY,
    );
    assert!(matching
        .fine
        .iter()
        .any(|f| f.contains("Badge entry matches this repository: passing, silver at 98%")));
    assert_eq!(
        matching
            .decide
            .iter()
            .filter(|x| x.title.to_ascii_lowercase().contains("badge"))
            .count(),
        0
    );

    let down = evaluate(
        &RadarData {
            answers: ours,
            badge: Badge::Unreadable,
            ..Default::default()
        },
        now(),
        &POLICY,
    );
    assert!(down
        .look
        .iter()
        .any(|x| x.title.contains("badge entry could not be read")));
}

#[test]
fn a_workflow_that_only_runs_on_a_release_and_never_has_is_red() {
    let vt = || WorkflowInfo {
        name: "VirusTotal".into(),
        state: Some("active".into()),
        url: Some("u".into()),
        interval_hours: None,
        on_release: true,
        last_run: None,
        created_at: Some(ago(72.0)),
    };
    let never = evaluate(
        &RadarData {
            workflows: vec![vt()],
            ..Default::default()
        },
        now(),
        &POLICY,
    );
    assert_eq!(
        never
            .red
            .iter()
            .map(|x| x.title.as_str())
            .collect::<Vec<_>>(),
        vec!["VirusTotal has never run, and it is meant to run on a release"]
    );
    assert_eq!(never.overdue.len(), 1);

    let ran = evaluate(
        &RadarData {
            workflows: vec![WorkflowInfo {
                last_run: Some(WorkflowRunInfo {
                    conclusion: "success".into(),
                    created_at: ago(2.0),
                    url: Some("r".into()),
                    branch: Some("v2.7.0".into()),
                    no_runner: None,
                }),
                ..vt()
            }],
            ..Default::default()
        },
        now(),
        &POLICY,
    );
    assert!(ran.red.is_empty());

    let other = evaluate(
        &RadarData {
            workflows: vec![WorkflowInfo {
                on_release: false,
                ..vt()
            }],
            ..Default::default()
        },
        now(),
        &POLICY,
    );
    assert!(other.red.is_empty());
}

#[test]
fn issue_forms_count_as_the_issue_template_though_the_community_profile_api_says_there_is_none() {
    assert!(issue_forms_valid(&[
        (
            "bug.yml".into(),
            "name: Bug\ndescription: Something broke\nbody: []\n".into()
        ),
        ("config.yml".into(), "blank_issues_enabled: true\n".into()),
    ]));
    assert!(!issue_forms_valid(&[(
        "config.yml".into(),
        "name: x\ndescription: y\n".into()
    )]));
    assert!(!issue_forms_valid(&[(
        "bug.yml".into(),
        "name: Bug\nbody: []\n".into()
    )]));
    let dir = repo_root().join(".github/ISSUE_TEMPLATE");
    let repo_forms: Vec<(String, String)> = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .map(|e| {
            (
                e.file_name().to_string_lossy().into_owned(),
                std::fs::read_to_string(e.path()).unwrap(),
            )
        })
        .collect();
    assert!(
        issue_forms_valid(&repo_forms),
        "this repository's own forms are ones GitHub counts"
    );

    let quiet = || RadarData {
        private_reporting: Some(true),
        search_report_at: SearchReport::At(ago(24.0)),
        good_first_issues: Some(3),
        decisions_reviewed: Some("2026-09-20".into()),
        ..Default::default()
    };
    let looks = |d: RadarData| -> Vec<String> {
        evaluate(&d, now(), &POLICY)
            .look
            .into_iter()
            .map(|l| format!("{} / {}", l.title, l.detail.unwrap_or_default()))
            .collect()
    };
    assert_eq!(
        looks(RadarData {
            community_health: Some(87.0),
            community_missing: Some(vec!["issue_template".into()]),
            issue_forms: true,
            ..quiet()
        }),
        Vec::<String>::new()
    );
    assert_eq!(
        looks(RadarData {
            community_health: Some(87.0),
            community_missing: Some(vec!["issue_template".into()]),
            issue_forms: false,
            ..quiet()
        }),
        vec!["Community profile at 87% / GitHub finds no issue_template"]
    );
    assert_eq!(
        looks(RadarData {
            community_health: Some(75.0),
            community_missing: Some(vec!["issue_template".into(), "code_of_conduct".into()]),
            issue_forms: true,
            ..quiet()
        }),
        vec!["Community profile at 75% / GitHub finds no code_of_conduct"]
    );
    assert_eq!(
        looks(RadarData {
            community_health: Some(87.0),
            ..quiet()
        }),
        vec!["Community profile at 87% / a file GitHub looks for is missing"]
    );
}
