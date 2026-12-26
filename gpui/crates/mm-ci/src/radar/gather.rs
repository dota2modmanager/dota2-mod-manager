//! Reading GitHub, bestpractices.dev, npm audit and local repository files into `RadarData`.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use indexmap::IndexMap;
use serde_json::{Map, Value};

use super::io::{api, api_json, str_field, ApiReply, Auditor, RadarIssueRef};
use super::model::{
    Badge, BranchRules, CodeScanning, CodeScanningAlert, CredentialCheck, CredentialSpec,
    IssueInfo, PullInfo, RadarData, RegressionInfo, SearchReport, UnreleasedInfo, WorkflowInfo,
    WorkflowRunInfo,
};
use super::parse::{
    accepted_advisories, incident_issues, is_bot, issue_forms_valid, last_gone_over, never_started,
    release_triggered, schedules_from, waiting_since, IssueAuthor, IssueComment, JobInfo,
    WorkflowFile,
};
use super::{BADGE_PROJECT, TITLE};
use crate::dota_watch::http::Http;

fn read_text(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
}

fn read_or(path: &Path) -> Option<String> {
    std::fs::read_to_string(path).ok()
}

fn read_dir_texts(dir: &Path) -> Vec<(String, String)> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .map(|e| {
            (
                e.file_name().to_string_lossy().into_owned(),
                read_or(&e.path()).unwrap_or_default(),
            )
        })
        .collect()
}

fn is_yaml_name(name: &str) -> bool {
    name.ends_with(".yml") || name.ends_with(".yaml")
}

fn nested_str(v: &Value, a: &str, b: &str) -> Option<String> {
    v.get(a)
        .and_then(|x| x.get(b))
        .and_then(Value::as_str)
        .map(String::from)
}

fn parse_comment(c: &Value) -> IssueComment {
    IssueComment {
        author_association: str_field(c, "author_association").unwrap_or_default(),
        created_at: str_field(c, "created_at").unwrap_or_default(),
        user_login: nested_str(c, "user", "login"),
        body: str_field(c, "body").unwrap_or_default(),
    }
}

fn parse_alert(a: &Value) -> CodeScanningAlert {
    CodeScanningAlert {
        number: a.get("number").and_then(Value::as_u64).unwrap_or(0),
        tool_name: nested_str(a, "tool", "name"),
        rule_id: nested_str(a, "rule", "id"),
        rule_description: nested_str(a, "rule", "description"),
        security_severity_level: nested_str(a, "rule", "security_severity_level"),
        severity: nested_str(a, "rule", "severity"),
        html_url: str_field(a, "html_url"),
        created_at: str_field(a, "created_at").unwrap_or_default(),
        location_path: a
            .get("most_recent_instance")
            .and_then(|i| i.get("location"))
            .and_then(|l| l.get("path"))
            .and_then(Value::as_str)
            .map(String::from),
    }
}

fn parse_credentials(val: &Value) -> IndexMap<String, CredentialSpec> {
    let mut out = IndexMap::new();
    let Some(secrets) = val.get("secrets").and_then(Value::as_object) else {
        return out;
    };
    for (name, s) in secrets {
        out.insert(
            name.clone(),
            CredentialSpec {
                what: str_field(s, "what").unwrap_or_default(),
                expires: str_field(s, "expires").unwrap_or_default(),
                rotate: str_field(s, "rotate").unwrap_or_default(),
                optional: s.get("optional").and_then(Value::as_bool).unwrap_or(false),
            },
        );
    }
    out
}

fn parse_credential_status(val: &Value) -> Option<IndexMap<String, CredentialCheck>> {
    let results = val.get("results").and_then(Value::as_object)?;
    let mut out = IndexMap::new();
    for (name, c) in results {
        out.insert(
            name.clone(),
            CredentialCheck {
                state: str_field(c, "state").unwrap_or_default(),
                detail: str_field(c, "detail").unwrap_or_default(),
                expires: str_field(c, "expires"),
            },
        );
    }
    Some(out)
}

fn gather_workflows(
    http: &dyn Http,
    repo: &str,
    token: &str,
    schedules: &HashMap<String, f64>,
    on_release: &HashSet<String>,
) -> Result<Vec<WorkflowInfo>, String> {
    let mut workflows = Vec::new();
    let listed = api_json(
        http,
        &format!("repos/{repo}/actions/workflows?per_page=100"),
        "GET",
        None,
        token,
    )?;
    let Some(arr) = listed.get("workflows").and_then(Value::as_array) else {
        return Ok(workflows);
    };
    for w in arr {
        let Some(path) = w.get("path").and_then(Value::as_str) else {
            continue;
        };
        if !path.starts_with(".github/workflows/") {
            continue; // Dependabot and Pages run as dynamic workflows
        }
        let id = w.get("id").and_then(Value::as_u64).unwrap_or(0);
        let runs = api_json(
            http,
            &format!(
                "repos/{repo}/actions/workflows/{id}/runs?branch=main&status=completed&per_page=1"
            ),
            "GET",
            None,
            token,
        )?;
        let mut last = runs
            .get("workflow_runs")
            .and_then(Value::as_array)
            .and_then(|a| a.first())
            .cloned();
        if last.is_none() && on_release.contains(path) {
            // published from a tag, so nothing of it is ever on main
            let any = api_json(
                http,
                &format!("repos/{repo}/actions/workflows/{id}/runs?status=completed&per_page=1"),
                "GET",
                None,
                token,
            )?;
            last = any
                .get("workflow_runs")
                .and_then(Value::as_array)
                .and_then(|a| a.first())
                .cloned();
        }
        let last_run = match last {
            Some(ref lr) => {
                let conclusion = str_field(lr, "conclusion").unwrap_or_default();
                let no_runner = if conclusion == "failure" {
                    let run_id = lr.get("id").and_then(Value::as_u64).unwrap_or(0);
                    let ran = api_json(
                        http,
                        &format!("repos/{repo}/actions/runs/{run_id}/jobs?per_page=100"),
                        "GET",
                        None,
                        token,
                    )?;
                    let jobs: Vec<JobInfo> = ran
                        .get("jobs")
                        .and_then(Value::as_array)
                        .map(|ja| {
                            ja.iter()
                                .map(|j| JobInfo {
                                    name: str_field(j, "name").unwrap_or_default(),
                                    conclusion: str_field(j, "conclusion").unwrap_or_default(),
                                    runner_id: j.get("runner_id").and_then(Value::as_u64),
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    never_started(&jobs)
                } else {
                    None
                };
                Some(WorkflowRunInfo {
                    conclusion,
                    created_at: str_field(lr, "created_at").unwrap_or_default(),
                    url: str_field(lr, "html_url"),
                    branch: str_field(lr, "head_branch"),
                    no_runner,
                })
            }
            None => None,
        };
        workflows.push(WorkflowInfo {
            name: str_field(w, "name").unwrap_or_default(),
            state: str_field(w, "state"),
            url: str_field(w, "html_url"),
            interval_hours: schedules.get(path).copied(),
            on_release: on_release.contains(path),
            created_at: str_field(w, "created_at"),
            last_run,
        });
    }
    Ok(workflows)
}

pub fn gather(
    root: &Path,
    http: &dyn Http,
    auditor: &dyn Auditor,
    repo: &str,
    token: &str,
) -> Result<(Option<RadarIssueRef>, RadarData), String> {
    let wf_dir = root.join(".github").join("workflows");
    let mut wf_files = Vec::new();
    for entry in std::fs::read_dir(&wf_dir).map_err(|e| format!("{}: {e}", wf_dir.display()))? {
        let entry = entry.map_err(|e| e.to_string())?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if is_yaml_name(&name) {
            wf_files.push(WorkflowFile {
                file: format!(".github/workflows/{name}"),
                text: read_text(&entry.path())?,
            });
        }
    }
    let schedules: HashMap<String, f64> = schedules_from(&wf_files)
        .into_iter()
        .map(|s| (s.file, s.interval_hours))
        .collect();
    let on_release: HashSet<String> = release_triggered(&wf_files).into_iter().collect();

    let pulls_val = api_json(
        http,
        &format!("repos/{repo}/pulls?state=open&per_page=100"),
        "GET",
        None,
        token,
    )?;
    let pulls: Vec<PullInfo> = pulls_val
        .as_array()
        .map(|arr| {
            arr.iter()
                .map(|p| PullInfo {
                    number: p.get("number").and_then(Value::as_u64).unwrap_or(0),
                    title: str_field(p, "title").unwrap_or_default(),
                    html_url: str_field(p, "html_url"),
                    created_at: str_field(p, "created_at").unwrap_or_default(),
                    user_login: nested_str(p, "user", "login"),
                    draft: p.get("draft").and_then(Value::as_bool).unwrap_or(false),
                })
                .collect()
        })
        .unwrap_or_default();

    let open_issues_val = api_json(
        http,
        &format!("repos/{repo}/issues?state=open&per_page=100"),
        "GET",
        None,
        token,
    )?;
    let open_issues: Vec<&Value> = open_issues_val
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter(|i| i.get("pull_request").is_none_or(Value::is_null))
                .collect()
        })
        .unwrap_or_default();

    let rules_reply = api(
        http,
        &format!("repos/{repo}/rules/branches/main"),
        "GET",
        None,
        token,
        &[403, 404],
    )?;
    let branch_rules = match rules_reply {
        ApiReply::Json(Value::Array(arr)) => BranchRules::Rules(arr),
        _ => BranchRules::Unreadable,
    };

    let regressions_val = api_json(
        http,
        &format!("repos/{repo}/issues?labels=regression&state=all&per_page=100"),
        "GET",
        None,
        token,
    )?;
    let regressions: Vec<RegressionInfo> = regressions_val
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter(|i| i.get("pull_request").is_none_or(Value::is_null))
                .map(|i| RegressionInfo {
                    number: i.get("number").and_then(Value::as_u64).unwrap_or(0),
                    state: str_field(i, "state").unwrap_or_default(),
                    title: str_field(i, "title").unwrap_or_default(),
                    html_url: str_field(i, "html_url"),
                    closed_at: str_field(i, "closed_at"),
                })
                .collect()
        })
        .unwrap_or_default();

    let incidents_dir = root.join("docs").join("incidents");
    let mut incident_texts = Vec::new();
    for entry in std::fs::read_dir(&incidents_dir)
        .map_err(|e| format!("{}: {e}", incidents_dir.display()))?
    {
        let entry = entry.map_err(|e| e.to_string())?;
        if entry.file_name().to_string_lossy().ends_with(".md") {
            incident_texts.push(read_text(&entry.path())?);
        }
    }
    let incident_refs: Vec<&str> = incident_texts.iter().map(String::as_str).collect();
    let incident_nums = incident_issues(&incident_refs);

    let mut issues = Vec::new();
    let mut search_issue: Option<(u64, String)> = None;
    let mut radar_issue: Option<RadarIssueRef> = None;
    for issue in &open_issues {
        let title = str_field(issue, "title").unwrap_or_default();
        let number = issue.get("number").and_then(Value::as_u64).unwrap_or(0);
        let html_url = str_field(issue, "html_url").unwrap_or_default();
        if title == TITLE {
            radar_issue = Some(RadarIssueRef {
                number,
                html_url,
                node_id: str_field(issue, "node_id").unwrap_or_default(),
            });
            continue;
        }
        if title == "Search visibility" {
            search_issue = Some((number, html_url));
            continue;
        }
        let comments: Vec<IssueComment> =
            if issue.get("comments").and_then(Value::as_u64).unwrap_or(0) > 0 {
                let v = api_json(
                    http,
                    &format!("repos/{repo}/issues/{number}/comments?per_page=100"),
                    "GET",
                    None,
                    token,
                )?;
                v.as_array()
                    .map(|a| a.iter().map(parse_comment).collect())
                    .unwrap_or_default()
            } else {
                Vec::new()
            };
        let author = IssueAuthor {
            author_association: str_field(issue, "author_association").unwrap_or_default(),
            created_at: str_field(issue, "created_at").unwrap_or_default(),
            user_login: nested_str(issue, "user", "login"),
        };
        issues.push(IssueInfo {
            number,
            title,
            html_url: str_field(issue, "html_url"),
            waiting_since: waiting_since(&author, &comments),
        });
    }

    let mut search_report_at = SearchReport::Absent;
    if let Some((num, _)) = &search_issue {
        let comments_val = api_json(
            http,
            &format!("repos/{repo}/issues/{num}/comments?per_page=100"),
            "GET",
            None,
            token,
        )?;
        let last_report = comments_val.as_array().and_then(|arr| {
            arr.iter()
                .rfind(|c| {
                    is_bot(nested_str(c, "user", "login").as_deref())
                        && str_field(c, "body").is_some_and(|b| b.starts_with("## Search, week of"))
                })
                .and_then(|c| str_field(c, "created_at"))
        });
        search_report_at = match last_report {
            Some(at) => SearchReport::At(at),
            None => SearchReport::NoneFound,
        };
    }

    /* The badge entry, from the site rather than from GitHub: no token, and a failure is a line to
    look at rather than a run that dies. */
    let badge_url = format!("https://www.bestpractices.dev/projects/{BADGE_PROJECT}.json");
    let badge = match http.request(
        "the OpenSSF badge entry",
        "GET",
        &badge_url,
        &[("User-Agent", "dota2-mod-manager-radar")],
        None,
    ) {
        Ok(res) if res.ok() => match res.json() {
            Ok(Value::Object(map)) => Badge::Entry(map),
            _ => Badge::Unreadable,
        },
        _ => Badge::Unreadable,
    };
    let answers_val: Value = serde_json::from_str(&read_text(&root.join(".bestpractices.json"))?)
        .map_err(|e| format!(".bestpractices.json: {e}"))?;
    let answers: Map<String, Value> = answers_val.as_object().cloned().unwrap_or_default();

    let scanning = api(
        http,
        &format!("repos/{repo}/code-scanning/alerts?state=open&per_page=100"),
        "GET",
        None,
        token,
        &[403, 404],
    )?;
    let code_scanning = match scanning {
        ApiReply::Json(Value::Array(arr)) => {
            CodeScanning::Alerts(arr.iter().map(parse_alert).collect())
        }
        _ => CodeScanning::Unreadable,
    };

    let pvr = api(
        http,
        &format!("repos/{repo}/private-vulnerability-reporting"),
        "GET",
        None,
        token,
        &[403, 404],
    )?;
    let private_reporting = match pvr {
        ApiReply::Json(v) => v.get("enabled").and_then(Value::as_bool),
        ApiReply::Allowed => None,
    };

    let community = api(
        http,
        &format!("repos/{repo}/community/profile"),
        "GET",
        None,
        token,
        &[403, 404],
    )?;
    let (community_health, community_missing) = match community {
        ApiReply::Json(v) => {
            let health = v.get("health_percentage").and_then(Value::as_f64);
            let missing = v.get("files").and_then(Value::as_object).map(|files| {
                files
                    .iter()
                    .filter(|(_, val)| val.is_null())
                    .map(|(k, _)| k.clone())
                    .collect()
            });
            (health, missing)
        }
        ApiReply::Allowed => (None, None),
    };

    let workflows = gather_workflows(http, repo, token, &schedules, &on_release)?;

    let mut unreleased = None;
    if let ApiReply::Json(latest) = api(
        http,
        &format!("repos/{repo}/releases/latest"),
        "GET",
        None,
        token,
        &[404],
    )? {
        if let Some(tag) = str_field(&latest, "tag_name").filter(|t| !t.is_empty()) {
            let cmp = api_json(
                http,
                &format!("repos/{repo}/compare/{tag}...main"),
                "GET",
                None,
                token,
            )?;
            let own: Vec<&Value> = cmp
                .get("commits")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter(|c| {
                            !is_bot(nested_str(c, "author", "login").as_deref())
                                && !nested_str(c, "commit", "message")
                                    .is_some_and(|m| m.contains("[skip ci]"))
                        })
                        .collect()
                })
                .unwrap_or_default();
            if !own.is_empty() {
                let oldest = own[0]
                    .get("commit")
                    .and_then(|c| c.get("committer"))
                    .and_then(|c| c.get("date"))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                unreleased = Some(UnreleasedInfo {
                    tag,
                    count: own.len(),
                    oldest,
                });
            }
        }
    }

    let creds_val: Value =
        serde_json::from_str(&read_text(&root.join(".github").join("credentials.json"))?)
            .map_err(|e| format!(".github/credentials.json: {e}"))?;
    let credentials = parse_credentials(&creds_val);
    // written a step earlier by tools/check-credentials.mjs; absent on a run without it
    let status_file = root.join("credentials-status.json");
    let credential_status = if status_file.exists() {
        let v: Value = serde_json::from_str(&read_text(&status_file)?)
            .map_err(|e| format!("credentials-status.json: {e}"))?;
        parse_credential_status(&v)
    } else {
        None
    };
    let decisions_reviewed = last_gone_over(&read_text(&root.join("DECISIONS.md"))?);

    let req_checks_val: Value = serde_json::from_str(&read_text(
        &root.join(".github").join("required-checks.json"),
    )?)
    .map_err(|e| format!(".github/required-checks.json: {e}"))?;
    let required_checks: Vec<String> = req_checks_val
        .get("branch")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(String::from)
                .collect()
        })
        .unwrap_or_default();

    let mut audit = IndexMap::new();
    audit.insert("app".into(), auditor.audit(root));
    audit.insert("site".into(), auditor.audit(&root.join("site")));

    let mut accepted = IndexMap::new();
    accepted.insert(
        "app".into(),
        accepted_advisories(read_or(&root.join("osv-scanner.toml")).as_deref()),
    );
    accepted.insert(
        "site".into(),
        accepted_advisories(read_or(&root.join("site").join("osv-scanner.toml")).as_deref()),
    );

    let good_first_issues = open_issues
        .iter()
        .filter(|i| {
            i.get("labels")
                .and_then(Value::as_array)
                .is_some_and(|labels| {
                    labels
                        .iter()
                        .any(|l| l.get("name").and_then(Value::as_str) == Some("good first issue"))
                })
        })
        .count();

    let data = RadarData {
        pulls,
        issues,
        regressions,
        incident_issues: incident_nums,
        branch_rules,
        required_checks,
        rules_url: Some(format!("https://github.com/{repo}/settings/rules")),
        code_scanning,
        audit,
        accepted,
        scorecard_url: Some(format!(
            "https://github.com/{repo}/security/code-scanning?query=tool%3AScorecard+is%3Aopen"
        )),
        badge,
        answers,
        private_reporting,
        security_settings_url: Some(format!(
            "https://github.com/{repo}/settings/security_analysis"
        )),
        community_health,
        community_missing,
        issue_forms: issue_forms_valid(&read_dir_texts(
            &root.join(".github").join("ISSUE_TEMPLATE"),
        )),
        workflows,
        credentials,
        credential_status,
        search_report_at,
        search_issue_url: search_issue.map(|(_, url)| url),
        unreleased,
        decisions_reviewed,
        good_first_issues: Some(good_first_issues),
    };
    Ok((radar_issue, data))
}
