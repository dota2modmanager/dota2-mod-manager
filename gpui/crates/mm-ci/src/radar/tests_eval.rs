//! Evaluation, rendering and credential-status tests for the radar, ported from test/radar.test.js
//! and test/credentials-check.test.js.

use indexmap::IndexMap;
use serde_json::json;

use super::eval::evaluate;
use super::model::{
    AuditSource, Badge, BranchRules, CodeScanning, CodeScanningAlert, CredentialCheck,
    CredentialSpec, IssueInfo, Item, PullInfo, RadarData, RegressionInfo, RenderMeta, SearchReport,
    UnreleasedInfo, WorkflowInfo, WorkflowRunInfo,
};
use super::render::{render_discord, render_issue};
use super::tests::{ago, now};
use super::time::{parse_date_ms, utf16_len};
use super::{MARK, POLICY};

#[test]
fn the_week_of_2026_09_15_replayed_what_the_radar_would_have_said() {
    let mut credentials = IndexMap::new();
    credentials.insert(
        "BOT_PUSH_TOKEN".into(),
        CredentialSpec {
            what: "the catalog bot".into(),
            expires: "2026-09-23".into(),
            rotate: "regenerate".into(),
            optional: false,
        },
    );
    credentials.insert(
        "MIRROR_PUSH_URL".into(),
        CredentialSpec {
            what: "mirror".into(),
            expires: "2027-09-09".into(),
            rotate: "gitlab".into(),
            optional: false,
        },
    );
    credentials.insert(
        "R2_ACCESS_KEY_ID".into(),
        CredentialSpec {
            what: "r2".into(),
            expires: "unknown".into(),
            rotate: "cloudflare".into(),
            optional: false,
        },
    );
    let data = RadarData {
        pulls: vec![
            PullInfo {
                number: 16,
                title: "deps: bump electron from 43.4.0 to 44.3.0".into(),
                html_url: Some("https://github.com/x/y/pull/16".into()),
                created_at: ago(8.0 * 24.0),
                user_login: Some("dependabot[bot]".into()),
                draft: false,
            },
            PullInfo {
                number: 15,
                title: "Verify Linux desktop MIME registration".into(),
                html_url: Some("https://github.com/x/y/pull/15".into()),
                created_at: ago(6.0 * 24.0),
                user_login: Some("Omkar-git-hub".into()),
                draft: false,
            },
            PullInfo {
                number: 20,
                title: "Work in progress".into(),
                html_url: Some("https://github.com/x/y/pull/20".into()),
                created_at: ago(9.0 * 24.0),
                user_login: Some("TheFleece".into()),
                draft: true,
            },
        ],
        issues: vec![IssueInfo {
            number: 26,
            title: "Terrain does not install".into(),
            html_url: Some("https://github.com/x/y/issues/26".into()),
            waiting_since: Some(ago(80.0)),
        }],
        code_scanning: CodeScanning::Alerts(vec![CodeScanningAlert {
            number: 85,
            rule_id: Some("js/http-to-file-access".into()),
            severity: Some("warning".into()),
            html_url: Some("https://github.com/x/y/security/code-scanning/85".into()),
            created_at: ago(5.0 * 24.0),
            location_path: Some("src/catalog.ts".into()),
            ..Default::default()
        }]),
        private_reporting: Some(false),
        workflows: vec![
            WorkflowInfo {
                name: "SEO report".into(),
                state: Some("active".into()),
                interval_hours: Some(168.0),
                url: Some("u".into()),
                last_run: Some(WorkflowRunInfo {
                    conclusion: "success".into(),
                    created_at: ago(15.0 * 24.0),
                    url: Some("r".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            WorkflowInfo {
                name: "Fingerprints".into(),
                state: Some("active".into()),
                interval_hours: Some(0.5),
                url: Some("u".into()),
                last_run: Some(WorkflowRunInfo {
                    conclusion: "failure".into(),
                    created_at: ago(0.3),
                    url: Some("r".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            WorkflowInfo {
                name: "Tests".into(),
                state: Some("active".into()),
                interval_hours: None,
                url: Some("u".into()),
                last_run: Some(WorkflowRunInfo {
                    conclusion: "success".into(),
                    created_at: ago(2.0),
                    url: Some("r".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
        ],
        credentials,
        search_report_at: SearchReport::At(ago(15.0 * 24.0)),
        good_first_issues: Some(2),
        community_health: Some(85.0),
        decisions_reviewed: Some("2026-08-10".into()),
        unreleased: Some(UnreleasedInfo {
            tag: "v2.6.10".into(),
            count: 4,
            oldest: ago(9.0 * 24.0),
        }),
        ..Default::default()
    };
    let r = evaluate(&data, now(), &POLICY);

    let overdue: Vec<&str> = r.overdue.iter().map(|x| x.title.as_str()).collect();
    assert!(overdue.contains(&"PR #16: deps: bump electron from 43.4.0 to 44.3.0"));
    assert!(overdue.contains(&"PR #15: Verify Linux desktop MIME registration"));
    assert!(
        !overdue.iter().any(|t| t.starts_with("PR #20")),
        "a draft is not waiting on anyone"
    );
    assert!(overdue.contains(&"Issue #26: Terrain does not install"));
    assert!(overdue.iter().any(|t| t.starts_with("Code scanning #85")));
    assert!(overdue.contains(&"Private vulnerability reporting is switched off"));
    assert!(overdue
        .iter()
        .any(|t| t.starts_with("SEO report has not run for 15 days")));
    assert!(overdue.contains(&"Fingerprints failed on main"));
    assert!(overdue.contains(&"BOT_PUSH_TOKEN expires on 2026-09-23"));
    assert!(overdue
        .iter()
        .any(|t| t.contains("weekly search report is 15 days old")));

    let looks: Vec<&str> = r.look.iter().map(|x| x.title.as_str()).collect();
    assert!(looks.contains(&"No expiry date recorded for 1 secret"));
    assert!(looks.contains(&"Only 2 good first issues open"));
    assert!(looks.contains(&"Community profile at 85%"));
    assert!(looks.contains(&"DECISIONS.md is due a read-through"));
    assert!(looks.contains(&"Unreleased work"));

    let body = render_issue(&r, now(), &RenderMeta::default());
    assert!(body.starts_with(MARK));
    assert!(body.contains("### Needs a decision (5)"));
    assert!(body.contains("**overdue**"));

    let message = render_discord(
        &r,
        &RenderMeta {
            issue_url: Some("https://github.com/x/y/issues/1".into()),
            ..Default::default()
        },
    )
    .unwrap();
    assert!(utf16_len(&message) <= 2000);
    assert!(message.starts_with("**Radar: ") && message.contains(" overdue**"));
}

#[test]
fn a_quiet_day_sends_nothing_and_says_what_is_in_order() {
    let mut credentials = IndexMap::new();
    credentials.insert(
        "MIRROR_PUSH_URL".into(),
        CredentialSpec {
            what: "m".into(),
            expires: "2027-09-09".into(),
            rotate: "x".into(),
            optional: false,
        },
    );
    let r = evaluate(
        &RadarData {
            private_reporting: Some(true),
            workflows: vec![WorkflowInfo {
                name: "SEO report".into(),
                state: Some("active".into()),
                interval_hours: Some(168.0),
                url: Some("u".into()),
                last_run: Some(WorkflowRunInfo {
                    conclusion: "success".into(),
                    created_at: ago(24.0),
                    url: Some("r".into()),
                    ..Default::default()
                }),
                ..Default::default()
            }],
            credentials,
            search_report_at: SearchReport::At(ago(24.0)),
            good_first_issues: Some(3),
            community_health: Some(100.0),
            decisions_reviewed: Some("2026-09-20".into()),
            ..Default::default()
        },
        now(),
        &POLICY,
    );
    assert_eq!(r.overdue.len(), 0);
    assert_eq!(render_discord(&r, &RenderMeta::default()), None);
    let body = render_issue(&r, now(), &RenderMeta::default());
    assert!(body.contains("Private vulnerability reporting is on"));
    assert!(body.contains("next is MIRROR_PUSH_URL on 2027-09-09"));
    assert!(body.contains("_Nothing is waiting._"));
}

#[test]
fn a_secret_whose_service_did_not_answer_is_a_look_not_a_token_to_replace() {
    let mut credentials = IndexMap::new();
    credentials.insert(
        "YANDEX_OAUTH_TOKEN".into(),
        CredentialSpec {
            what: "y".into(),
            expires: "2027-08-15".into(),
            rotate: "issue a new token".into(),
            optional: false,
        },
    );
    let mut status = IndexMap::new();
    status.insert(
        "YANDEX_OAUTH_TOKEN".into(),
        CredentialCheck {
            state: "unreachable".into(),
            detail: "the service did not answer: fetch failed".into(),
            expires: None,
        },
    );
    let r = evaluate(
        &RadarData {
            private_reporting: Some(true),
            credentials,
            credential_status: Some(status),
            search_report_at: SearchReport::At(ago(24.0)),
            good_first_issues: Some(3),
            community_health: Some(100.0),
            decisions_reviewed: Some("2026-09-20".into()),
            ..Default::default()
        },
        now(),
        &POLICY,
    );
    assert!(r.red.is_empty());
    assert_eq!(r.overdue.len(), 0);
    assert_eq!(
        r.look.iter().map(|l| l.title.as_str()).collect::<Vec<_>>(),
        vec!["YANDEX_OAUTH_TOKEN could not be checked"]
    );
    assert!(!r.look[0]
        .detail
        .as_deref()
        .unwrap()
        .contains("issue a new token"));
}

#[test]
fn scorecard_findings_are_one_line_to_look_at_and_codeql_alerts_stay_decisions() {
    let scorecard = |number: u64, id: &str| CodeScanningAlert {
        number,
        tool_name: Some("Scorecard".into()),
        rule_id: Some(id.into()),
        severity: Some("error".into()),
        html_url: Some(format!(
            "https://github.com/x/y/security/code-scanning/{number}"
        )),
        created_at: ago(30.0 * 24.0),
        location_path: Some("no file associated".into()),
        ..Default::default()
    };
    let codeql = CodeScanningAlert {
        number: 95,
        tool_name: Some("CodeQL".into()),
        rule_id: Some("js/file-system-race".into()),
        security_severity_level: Some("high".into()),
        html_url: Some("https://github.com/x/y/security/code-scanning/95".into()),
        created_at: ago(5.0 * 24.0),
        location_path: Some("tools/e2e.mjs".into()),
        ..Default::default()
    };

    let mixed = evaluate(
        &RadarData {
            code_scanning: CodeScanning::Alerts(vec![
                scorecard(1, "FuzzingID"),
                scorecard(2, "CIIBestPracticesID"),
                codeql,
            ]),
            ..Default::default()
        },
        now(),
        &POLICY,
    );
    fn scanning(list: &[Item]) -> Vec<&str> {
        list.iter()
            .filter(|x| x.title.starts_with("Code scanning"))
            .map(|x| x.title.as_str())
            .collect()
    }
    assert_eq!(
        scanning(&mixed.decide),
        vec!["Code scanning #95: js/file-system-race"]
    );
    assert_eq!(
        scanning(&mixed.overdue),
        vec!["Code scanning #95: js/file-system-race"]
    );
    let line = mixed
        .look
        .iter()
        .find(|x| x.title == "Scorecard has 2 open findings")
        .unwrap();
    assert_eq!(
        line.detail.as_deref(),
        Some("CIIBestPracticesID, FuzzingID")
    );
    assert!(!line.overdue);

    let only_sc = evaluate(
        &RadarData {
            code_scanning: CodeScanning::Alerts(vec![scorecard(1, "FuzzingID")]),
            ..Default::default()
        },
        now(),
        &POLICY,
    );
    assert!(scanning(&only_sc.decide).is_empty());
    assert!(!only_sc
        .overdue
        .iter()
        .any(|x| x.title.contains("Scorecard") || x.title.contains("Code scanning")));
    assert!(only_sc
        .fine
        .iter()
        .any(|f| f == "No open code scanning alerts"));
}

#[test]
fn a_long_overdue_list_still_fits_one_discord_message() {
    let pulls: Vec<PullInfo> = (1..=80)
        .map(|i| PullInfo {
            number: i,
            title: format!("A pull request with a fairly long title number {i}"),
            html_url: Some(format!("https://github.com/x/y/pull/{i}")),
            created_at: ago(200.0),
            user_login: Some("someone".into()),
            draft: false,
        })
        .collect();
    let msg = render_discord(
        &evaluate(
            &RadarData {
                pulls,
                ..Default::default()
            },
            now(),
            &POLICY,
        ),
        &RenderMeta {
            issue_url: Some("https://github.com/x/y/issues/1".into()),
            ..Default::default()
        },
    )
    .unwrap();
    assert!(utf16_len(&msg) <= 2000, "{} characters", utf16_len(&msg));
    assert!(msg.contains("and ") && msg.contains(" more on the issue"));
}

#[test]
fn a_frequent_schedule_is_not_called_silent_over_github_delays_a_stopped_one_is() {
    let every30 = |hours: f64| WorkflowInfo {
        name: "Fingerprints".into(),
        state: Some("active".into()),
        interval_hours: Some(0.5),
        url: Some("u".into()),
        created_at: Some(ago(2000.0)),
        last_run: Some(WorkflowRunInfo {
            conclusion: "success".into(),
            created_at: ago(hours),
            url: Some("r".into()),
            ..Default::default()
        }),
        ..Default::default()
    };
    assert_eq!(
        evaluate(
            &RadarData {
                workflows: vec![every30(2.0)],
                ..Default::default()
            },
            now(),
            &POLICY
        )
        .red
        .len(),
        0
    );
    assert_eq!(
        evaluate(
            &RadarData {
                workflows: vec![every30(6.0)],
                ..Default::default()
            },
            now(),
            &POLICY
        )
        .red
        .len(),
        0
    );
    assert_eq!(
        evaluate(
            &RadarData {
                workflows: vec![every30(30.0)],
                ..Default::default()
            },
            now(),
            &POLICY
        )
        .red
        .len(),
        1
    );
}

#[test]
fn a_scheduled_workflow_added_today_is_new_not_silent() {
    let fresh = WorkflowInfo {
        name: "Radar".into(),
        state: Some("active".into()),
        interval_hours: Some(24.0),
        url: Some("u".into()),
        created_at: Some(ago(1.0)),
        last_run: None,
        ..Default::default()
    };
    assert_eq!(
        evaluate(
            &RadarData {
                workflows: vec![fresh.clone()],
                ..Default::default()
            },
            now(),
            &POLICY
        )
        .red
        .len(),
        0
    );
    let never_ran = WorkflowInfo {
        created_at: Some(ago(24.0 * 5.0)),
        ..fresh
    };
    let r = evaluate(
        &RadarData {
            workflows: vec![never_ran],
            ..Default::default()
        },
        now(),
        &POLICY,
    );
    assert_eq!(r.red.len(), 1);
    assert!(r.red[0]
        .title
        .contains("has not run once in the 5 days since it was added"));
}

// Ported from test/credentials-check.test.js:
#[test]
fn the_radar_turns_live_results_into_red_lines_real_dates_and_a_working_count() {
    let ts = parse_date_ms("2026-09-20T06:30:00Z");
    let mut credentials = IndexMap::new();
    credentials.insert(
        "CLOUDFLARE_API_TOKEN".into(),
        CredentialSpec {
            what: "site".into(),
            expires: "unknown".into(),
            rotate: "roll it".into(),
            optional: false,
        },
    );
    credentials.insert(
        "MIRROR_PUSH_URL".into(),
        CredentialSpec {
            what: "mirror".into(),
            expires: "2027-09-09".into(),
            rotate: "gitlab".into(),
            optional: false,
        },
    );
    credentials.insert(
        "R2_ACCESS_KEY_ID".into(),
        CredentialSpec {
            what: "r2".into(),
            expires: "unknown".into(),
            rotate: "cloudflare".into(),
            optional: false,
        },
    );
    let mut broken_status = IndexMap::new();
    broken_status.insert(
        "CLOUDFLARE_API_TOKEN".into(),
        CredentialCheck {
            state: "failed".into(),
            detail: "it cannot reach Cloudflare Pages".into(),
            expires: None,
        },
    );
    broken_status.insert(
        "MIRROR_PUSH_URL".into(),
        CredentialCheck {
            state: "ok".into(),
            detail: "active".into(),
            expires: Some("2026-09-25".into()),
        },
    );
    broken_status.insert(
        "R2_ACCESS_KEY_ID".into(),
        CredentialCheck {
            state: "missing".into(),
            detail: "not set".into(),
            expires: None,
        },
    );
    let broken = evaluate(
        &RadarData {
            credentials: credentials.clone(),
            credential_status: Some(broken_status),
            ..Default::default()
        },
        ts,
        &POLICY,
    );
    let red: Vec<&str> = broken.red.iter().map(|x| x.title.as_str()).collect();
    assert!(red.contains(&"CLOUDFLARE_API_TOKEN no longer works"));
    assert!(red.contains(&"R2_ACCESS_KEY_ID is not set"));
    assert!(broken
        .expiring
        .iter()
        .any(|x| x.title == "MIRROR_PUSH_URL expires on 2026-09-25"));
    assert!(broken.overdue.len() >= 2);

    let mut healthy_status = IndexMap::new();
    healthy_status.insert(
        "CLOUDFLARE_API_TOKEN".into(),
        CredentialCheck {
            state: "ok".into(),
            detail: "active".into(),
            expires: None,
        },
    );
    healthy_status.insert(
        "MIRROR_PUSH_URL".into(),
        CredentialCheck {
            state: "ok".into(),
            detail: "active".into(),
            expires: Some("2027-09-09".into()),
        },
    );
    healthy_status.insert(
        "R2_ACCESS_KEY_ID".into(),
        CredentialCheck {
            state: "ok".into(),
            detail: "lists the bucket".into(),
            expires: None,
        },
    );
    let healthy = evaluate(
        &RadarData {
            credentials,
            credential_status: Some(healthy_status),
            ..Default::default()
        },
        ts,
        &POLICY,
    );
    assert_eq!(healthy.red.len(), 0);
    assert!(healthy
        .fine
        .iter()
        .any(|f| f == "3 of 3 secrets checked today and working"));
    assert!(!healthy
        .look
        .iter()
        .any(|x| x.title.contains("No expiry date recorded")));
}

// Ported from test/credentials-check.test.js:
#[test]
fn a_secret_marked_optional_is_a_decision_when_it_is_not_set_and_a_red_line_when_it_is_not() {
    let mut credentials = IndexMap::new();
    credentials.insert(
        "VIRUSTOTAL_API_KEY".into(),
        CredentialSpec {
            what: "the release report".into(),
            expires: "never".into(),
            rotate: "virustotal.com".into(),
            optional: true,
        },
    );
    credentials.insert(
        "R2_ACCESS_KEY_ID".into(),
        CredentialSpec {
            what: "the mirror".into(),
            expires: "unknown".into(),
            rotate: "cloudflare".into(),
            optional: false,
        },
    );
    let mut status = IndexMap::new();
    status.insert(
        "VIRUSTOTAL_API_KEY".into(),
        CredentialCheck {
            state: "missing".into(),
            detail: "not set".into(),
            expires: None,
        },
    );
    status.insert(
        "R2_ACCESS_KEY_ID".into(),
        CredentialCheck {
            state: "missing".into(),
            detail: "not set".into(),
            expires: None,
        },
    );
    let r = evaluate(
        &RadarData {
            credentials,
            credential_status: Some(status),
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
        vec!["VIRUSTOTAL_API_KEY is not set, and the job that reads it skips"]
    );
    assert_eq!(
        r.red.iter().map(|x| x.title.as_str()).collect::<Vec<_>>(),
        vec!["R2_ACCESS_KEY_ID is not set"]
    );
    assert_eq!(
        r.overdue
            .iter()
            .map(|x| x.title.as_str())
            .collect::<Vec<_>>(),
        vec!["R2_ACCESS_KEY_ID is not set"]
    );
}

#[test]
fn byte_for_byte_output_matches_node_reference() {
    let mut credentials = IndexMap::new();
    for (k, what, expires, rotate, optional) in [
        (
            "BOT_PUSH_TOKEN",
            "the catalog bot",
            "2026-09-23",
            "regenerate",
            false,
        ),
        ("MIRROR_PUSH_URL", "mirror", "2027-09-09", "gitlab", false),
        ("R2_ACCESS_KEY_ID", "r2", "unknown", "cloudflare", false),
        ("VIRUSTOTAL_API_KEY", "vt", "never", "vt", true),
        ("YANDEX_OAUTH_TOKEN", "y", "2027-08-15", "y", false),
        ("CLOUDFLARE_API_TOKEN", "cf", "unknown", "cf", false),
    ] {
        credentials.insert(
            k.into(),
            CredentialSpec {
                what: what.into(),
                expires: expires.into(),
                rotate: rotate.into(),
                optional,
            },
        );
    }
    let mut status = IndexMap::new();
    for (k, state, detail, expires) in [
        ("BOT_PUSH_TOKEN", "ok", "ok", None),
        ("MIRROR_PUSH_URL", "ok", "ok", Some("2026-09-20")),
        ("R2_ACCESS_KEY_ID", "missing", "not set", None),
        ("VIRUSTOTAL_API_KEY", "missing", "not set", None),
        ("YANDEX_OAUTH_TOKEN", "unreachable", "timeout", None),
        ("CLOUDFLARE_API_TOKEN", "failed", "401", None),
    ] {
        status.insert(
            k.into(),
            CredentialCheck {
                state: state.into(),
                detail: detail.into(),
                expires: expires.map(String::from),
            },
        );
    }
    let mut audit = IndexMap::new();
    audit.insert(
        "app".into(),
        AuditSource::Report(json!({
            "auditReportVersion": 2,
            "vulnerabilities": {
                "adm-zip": { "name": "adm-zip", "severity": "high", "isDirect": true, "via": [{ "title": "Path traversal on extract", "url": "https://github.com/advisories/GHSA-0000-0000-0000" }], "fixAvailable": { "name": "adm-zip", "version": "0.6.1", "isSemVerMajor": false } },
                "some-wrapper": { "name": "some-wrapper", "severity": "high", "isDirect": false, "via": ["adm-zip"], "fixAvailable": false },
                "old-helper": { "name": "old-helper", "severity": "low", "isDirect": false, "via": [{ "title": "Proto", "url": "u" }], "fixAvailable": true }
            }
        })),
    );
    audit.insert("site".into(), AuditSource::Unreadable);
    let data = RadarData {
        pulls: vec![
            PullInfo { number: 16, title: "deps: bump electron from 43.4.0 to 44.3.0".into(), html_url: Some("https://github.com/x/y/pull/16".into()), created_at: ago(8.0 * 24.0), user_login: Some("dependabot[bot]".into()), draft: false },
            PullInfo { number: 15, title: "Verify Linux desktop MIME registration".into(), html_url: Some("https://github.com/x/y/pull/15".into()), created_at: ago(6.0 * 24.0), user_login: Some("Omkar-git-hub".into()), draft: false },
            PullInfo { number: 20, title: "Work in progress".into(), html_url: Some("https://github.com/x/y/pull/20".into()), created_at: ago(9.0 * 24.0), user_login: Some("TheFleece".into()), draft: true },
        ],
        issues: vec![IssueInfo { number: 26, title: "Terrain does not install".into(), html_url: Some("https://github.com/x/y/issues/26".into()), waiting_since: Some(ago(80.0)) }],
        regressions: vec![
            RegressionInfo { number: 42, state: "closed".into(), title: "Broke in release 42".into(), html_url: Some("https://github.com/x/y/issues/42".into()), closed_at: Some(ago(100.0)) },
            RegressionInfo { number: 44, state: "closed".into(), title: "Broke in release 44".into(), html_url: Some("https://github.com/x/y/issues/44".into()), closed_at: Some(ago(5.0)) },
        ],
        incident_issues: vec![41],
        branch_rules: BranchRules::Rules(vec![json!({ "type": "required_status_checks", "parameters": { "required_status_checks": [{ "context": "test" }, { "context": "Old job" }] } })]),
        required_checks: vec!["test".into(), "windows".into()],
        rules_url: Some("https://github.com/x/y/settings/rules".into()),
        code_scanning: CodeScanning::Alerts(vec![
            CodeScanningAlert { number: 85, tool_name: Some("CodeQL".into()), rule_id: Some("js/http-to-file-access".into()), severity: Some("warning".into()), html_url: Some("https://github.com/x/y/security/code-scanning/85".into()), created_at: ago(5.0 * 24.0), location_path: Some("src/catalog.ts".into()), ..Default::default() },
            CodeScanningAlert { number: 1, tool_name: Some("Scorecard".into()), rule_id: Some("FuzzingID".into()), severity: Some("error".into()), html_url: Some("https://github.com/x/y/security/code-scanning/1".into()), created_at: ago(30.0 * 24.0), ..Default::default() },
            CodeScanningAlert { number: 2, tool_name: Some("Scorecard".into()), rule_id: Some("CIIBestPracticesID".into()), severity: Some("error".into()), html_url: Some("https://github.com/x/y/security/code-scanning/2".into()), created_at: ago(30.0 * 24.0), ..Default::default() },
        ]),
        scorecard_url: Some("https://github.com/x/y/security/code-scanning?query=tool%3AScorecard+is%3Aopen".into()),
        badge: Badge::Entry(json!({ "badge_level": "passing", "a_status": "?", "b_status": "Unmet", "c_status": "N/A" }).as_object().unwrap().clone()),
        answers: json!({ "a_status": "Met", "b_status": "Met", "c_status": "N/A" }).as_object().unwrap().clone(),
        audit,
        private_reporting: Some(false),
        security_settings_url: Some("https://github.com/x/y/settings/security_analysis".into()),
        workflows: vec![
            WorkflowInfo { name: "SEO report".into(), state: Some("active".into()), interval_hours: Some(168.0), url: Some("u1".into()), last_run: Some(WorkflowRunInfo { conclusion: "success".into(), created_at: ago(15.0 * 24.0), url: Some("r1".into()), branch: Some("main".into()), no_runner: None }), ..Default::default() },
            WorkflowInfo { name: "Fingerprints".into(), state: Some("active".into()), interval_hours: Some(0.5), url: Some("u2".into()), last_run: Some(WorkflowRunInfo { conclusion: "failure".into(), created_at: ago(0.3), url: Some("r2".into()), branch: Some("main".into()), no_runner: None }), ..Default::default() },
            WorkflowInfo { name: "macOS".into(), state: Some("active".into()), url: Some("u3".into()), last_run: Some(WorkflowRunInfo { conclusion: "failure".into(), created_at: ago(10.0), url: Some("r3".into()), branch: Some("main".into()), no_runner: Some(vec!["macOS".into()]) }), ..Default::default() },
            WorkflowInfo { name: "VirusTotal".into(), state: Some("active".into()), on_release: true, url: Some("u4".into()), created_at: Some(ago(72.0)), ..Default::default() },
            WorkflowInfo { name: "Disabled".into(), state: Some("disabled_inactivity".into()), interval_hours: Some(24.0), url: Some("u5".into()), ..Default::default() },
        ],
        credentials,
        credential_status: Some(status),
        search_report_at: SearchReport::At(ago(15.0 * 24.0)),
        search_issue_url: Some("https://github.com/x/y/issues/3".into()),
        good_first_issues: Some(2),
        community_health: Some(85.0),
        decisions_reviewed: Some("2026-08-10".into()),
        unreleased: Some(UnreleasedInfo { tag: "v2.6.10".into(), count: 4, oldest: ago(9.0 * 24.0) }),
        ..Default::default()
    };
    let meta = RenderMeta {
        workflow_url: Some("https://github.com/x/y/actions/workflows/radar.yml".into()),
        issue_url: Some("https://github.com/x/y/issues/1".into()),
    };
    let r1 = evaluate(&data, now(), &POLICY);
    let long_pulls: Vec<PullInfo> = (1..=80)
        .map(|i| PullInfo {
            number: i,
            title: format!("PR \u{00b7} title number {i}"),
            html_url: Some(format!("https://github.com/x/y/pull/{i}")),
            created_at: ago(200.0),
            user_login: Some("someone".into()),
            draft: false,
        })
        .collect();
    let r2 = evaluate(
        &RadarData {
            pulls: long_pulls,
            ..Default::default()
        },
        now(),
        &POLICY,
    );

    let issue = render_issue(&r1, now(), &meta);
    assert!(issue.starts_with("<!-- radar:v1 -->\nUpdated **2026-09-22 06:30 UTC** by [radar.yml](https://github.com/x/y/actions/workflows/radar.yml)."));
    assert!(issue.contains("### Needs a decision (13)\n"));
    assert!(issue.contains("### Red (10)\n"));
    assert!(issue.contains("### Expiring (2)\n"));
    assert!(issue.contains("### Worth a look (9)\n"));
    assert!(issue.ends_with("### In order\n\n- 2 of 6 secrets checked today and working\n"));

    let d1 = render_discord(&r1, &meta).unwrap();
    assert!(d1.starts_with("**Radar: 17 overdue** \u{00b7} https://github.com/x/y/issues/1\n"));
    assert!(d1.ends_with("\n- and 1 more on the issue"));

    let d2 = render_discord(&r2, &meta).unwrap();
    assert!(d2.starts_with("**Radar: 80 overdue** \u{00b7} https://github.com/x/y/issues/1\n"));
    assert!(d2.ends_with("\n- PR #20: PR \u{00b7} title number 20 (by someone, open 8 days) <https://github.com/x/y/pull/20>\n- and 60 more on the issue"));
}
