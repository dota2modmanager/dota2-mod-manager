//! The radar: everything that is waiting on a person, in one place that keeps itself current.
//!
//! On 2026-09-15 an outside review read this repository as half abandoned. Nothing was broken
//! that day; things were simply waiting and nobody was reminded. Four pull requests had sat for
//! days, six CodeQL alerts were open, issue #3 had said "first week" for a month because its
//! script lost its memory, SECURITY.md sent reporters to a feature that was switched off, and the
//! personal token the catalog bot pushed with expired the same evening. Each of those was
//! visible to anyone who looked. None of them told anybody.
//!
//! So once a day this reads what GitHub and the repository know, rewrites the body of one pinned
//! issue ("Project status") with what needs a decision, what is red, what is about to expire and
//! what is worth a look, and, when something has waited longer than CONTRIBUTING.md and
//! SECURITY.md promise, sends the maintainer one Discord message. It never closes, labels or
//! comments on anybody's issue: a bot closing people's reports reads worse than silence.
//!
//! Two security lists stay out of reach. The workflow token cannot read Dependabot or secret
//! scanning alerts: a dry run on 2026-09-16 got neither, and the credential registry refuses
//! personal tokens. Vulnerable dependencies come from `npm audit` instead, which reads the same
//! advisory database from the lockfile and needs no token. Leaked secrets have no substitute here:
//! push protection refuses the known kinds at the door, and GitHub emails the owner about the rest.

pub mod eval;
pub mod gather;
pub mod io;
pub mod model;
pub mod parse;
pub mod render;
pub mod time;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_eval;
#[cfg(test)]
mod tests_net;

use crate::Out;

pub const TITLE: &str = "Project status";
/// The OpenSSF Best Practices entry this repository answers, see docs/openssf-answers.md. The
/// site fills a criterion whose answer is still a question mark from .bestpractices.json and
/// never touches one that is already saved, so the file and the entry drift apart silently and
/// the only sign is a percentage nobody is watching.
pub const BADGE_PROJECT: u64 = 14721;
pub const MARK: &str = "<!-- radar:v1 -->";
pub const DEFAULT_REPO: &str = "dota2modmanager/dota2-mod-manager";

/// What the project promises, in one place. CONTRIBUTING.md and SECURITY.md state the two
/// response times in words, and our tests fail when the words and these numbers differ.
#[derive(Debug, Clone, Copy)]
pub struct Policy {
    /// first maintainer reply on an issue
    pub response_hours: u64,
    /// first reply on a vulnerability report
    pub security_hours: u64,
    /// a pull request or a security alert open this long wants a decision
    pub waiting_days: u64,
    pub expiry_warn_days: u64,
    pub expiry_alert_days: u64,
    pub docs_review_days: u64,
    pub unreleased_days: u64,
    pub good_first_issues: usize,
    pub search_report_days: u64,
    /// never call a scheduled job silent sooner than this; see the silence check
    pub silence_floor_hours: u64,
}

pub const POLICY: Policy = Policy {
    response_hours: 72,
    security_hours: 48,
    waiting_days: 3,
    expiry_warn_days: 14,
    expiry_alert_days: 3,
    docs_review_days: 30,
    unreleased_days: 7,
    good_first_issues: 3,
    search_report_days: 8,
    silence_floor_hours: 24,
};

pub fn run(args: &[String], out: Out) -> Result<u8, String> {
    io::run(args, out)
}
