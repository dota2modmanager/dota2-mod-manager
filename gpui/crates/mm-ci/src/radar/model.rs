//! Data types passed into and returned by `radar::eval::evaluate`.

use indexmap::IndexMap;
use serde_json::{Map, Value};

use super::parse::AcceptedAdvisory;

#[derive(Debug, Clone, Default)]
pub struct PullInfo {
    pub number: u64,
    pub title: String,
    pub html_url: Option<String>,
    pub created_at: String,
    pub user_login: Option<String>,
    pub draft: bool,
}

#[derive(Debug, Clone, Default)]
pub struct IssueInfo {
    pub number: u64,
    pub title: String,
    pub html_url: Option<String>,
    pub waiting_since: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct RegressionInfo {
    pub number: u64,
    pub state: String,
    pub title: String,
    pub html_url: Option<String>,
    pub closed_at: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct CodeScanningAlert {
    pub number: u64,
    pub tool_name: Option<String>,
    pub rule_id: Option<String>,
    pub rule_description: Option<String>,
    pub security_severity_level: Option<String>,
    pub severity: Option<String>,
    pub html_url: Option<String>,
    pub created_at: String,
    pub location_path: Option<String>,
}

#[derive(Debug, Clone)]
pub enum CodeScanning {
    Unreadable,
    Alerts(Vec<CodeScanningAlert>),
}

impl Default for CodeScanning {
    fn default() -> Self {
        Self::Alerts(Vec::new())
    }
}

#[derive(Debug, Clone, Default)]
pub enum Badge {
    #[default]
    Absent,
    Unreadable,
    Entry(Map<String, Value>),
}

#[derive(Debug, Clone)]
pub enum AuditSource {
    Unreadable,
    Report(Value),
}

#[derive(Debug, Clone, Default)]
pub enum BranchRules {
    #[default]
    Absent,
    Unreadable,
    Rules(Vec<Value>),
}

#[derive(Debug, Clone, Default)]
pub struct WorkflowRunInfo {
    pub conclusion: String,
    pub created_at: String,
    pub url: Option<String>,
    pub branch: Option<String>,
    pub no_runner: Option<Vec<String>>,
}

#[derive(Debug, Clone, Default)]
pub struct WorkflowInfo {
    pub name: String,
    pub state: Option<String>,
    pub url: Option<String>,
    pub interval_hours: Option<f64>,
    pub on_release: bool,
    pub created_at: Option<String>,
    pub last_run: Option<WorkflowRunInfo>,
}

#[derive(Debug, Clone, Default)]
pub struct CredentialSpec {
    pub what: String,
    pub expires: String,
    pub rotate: String,
    pub optional: bool,
}

#[derive(Debug, Clone, Default)]
pub struct CredentialCheck {
    pub state: String,
    pub detail: String,
    pub expires: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub enum SearchReport {
    #[default]
    Absent,
    NoneFound,
    At(String),
}

#[derive(Debug, Clone, Default)]
pub struct UnreleasedInfo {
    pub tag: String,
    pub count: usize,
    pub oldest: String,
}

#[derive(Debug, Clone, Default)]
pub struct RadarData {
    pub pulls: Vec<PullInfo>,
    pub issues: Vec<IssueInfo>,
    pub regressions: Vec<RegressionInfo>,
    pub incident_issues: Vec<u64>,
    pub branch_rules: BranchRules,
    pub required_checks: Vec<String>,
    pub rules_url: Option<String>,
    pub code_scanning: CodeScanning,
    pub audit: IndexMap<String, AuditSource>,
    pub accepted: IndexMap<String, Vec<AcceptedAdvisory>>,
    pub scorecard_url: Option<String>,
    pub badge: Badge,
    pub answers: Map<String, Value>,
    pub private_reporting: Option<bool>,
    pub security_settings_url: Option<String>,
    pub community_health: Option<f64>,
    pub community_missing: Option<Vec<String>>,
    pub issue_forms: bool,
    pub workflows: Vec<WorkflowInfo>,
    pub credentials: IndexMap<String, CredentialSpec>,
    pub credential_status: Option<IndexMap<String, CredentialCheck>>,
    pub search_report_at: SearchReport,
    pub search_issue_url: Option<String>,
    pub unreleased: Option<UnreleasedInfo>,
    pub decisions_reviewed: Option<String>,
    pub good_first_issues: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub title: String,
    pub url: Option<String>,
    pub detail: Option<String>,
    pub overdue: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EvalResult {
    pub decide: Vec<Item>,
    pub red: Vec<Item>,
    pub expiring: Vec<Item>,
    pub look: Vec<Item>,
    pub fine: Vec<String>,
    pub overdue: Vec<Item>,
}

#[derive(Debug, Clone, Default)]
pub struct RenderMeta {
    pub workflow_url: Option<String>,
    pub issue_url: Option<String>,
}
