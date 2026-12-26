//! Formatting the pinned "Project status" issue body and the Discord alert.

use super::model::{EvalResult, Item, RenderMeta};
use super::time::{format_utc_minute, utf16_len};
use super::{MARK, POLICY};

fn non_empty(s: Option<&str>) -> Option<&str> {
    s.filter(|v| !v.is_empty())
}

fn bullet(x: &Item) -> String {
    let label = match non_empty(x.url.as_deref()) {
        Some(url) => format!("[{}]({url})", x.title),
        None => x.title.clone(),
    };
    let detail = match non_empty(x.detail.as_deref()) {
        Some(d) => format!(" \u{00b7} {d}"),
        None => String::new(),
    };
    let overdue = if x.overdue {
        " \u{00b7} **overdue**"
    } else {
        ""
    };
    format!("- {label}{detail}{overdue}")
}

/// The body of the pinned issue.
pub fn render_issue(result: &EvalResult, now_ms: f64, meta: &RenderMeta) -> String {
    let when = format_utc_minute(now_ms);
    let wf_url =
        non_empty(meta.workflow_url.as_deref()).unwrap_or("../actions/workflows/radar.yml");
    let mut lines = vec![
        MARK.to_string(),
        format!(
            "Updated **{when} UTC** by [radar.yml]({wf_url}). Everything here is read from GitHub and from files in this repository; nobody edits this text by hand."
        ),
        String::new(),
        format!(
            "The project answers an issue within {} hours and a vulnerability report within {} ([CONTRIBUTING.md](../blob/main/CONTRIBUTING.md#response-times), [SECURITY.md](../blob/main/SECURITY.md)). A pull request or security alert open longer than {} days is marked overdue, and the maintainer is messaged about it.",
            POLICY.response_hours, POLICY.security_hours, POLICY.waiting_days
        ),
        String::new(),
    ];
    let mut push_section = |title: &str, items: &[Item], empty: &str| {
        lines.push(format!("### {title} ({})", items.len()));
        lines.push(String::new());
        if items.is_empty() {
            lines.push(format!("_{empty}_"));
        } else {
            lines.extend(items.iter().map(bullet));
        }
        lines.push(String::new());
    };
    push_section("Needs a decision", &result.decide, "Nothing is waiting.");
    push_section("Red", &result.red, "Nothing is failing.");
    push_section("Expiring", &result.expiring, "Nothing expires soon.");
    push_section("Worth a look", &result.look, "Nothing else.");
    lines.push("### In order".into());
    lines.push(String::new());
    if result.fine.is_empty() {
        lines.push("_Nothing to report._".into());
    } else {
        lines.extend(result.fine.iter().map(|x| format!("- {x}")));
    }
    lines.push(String::new());
    lines.join("\n")
}

/// The Discord message, or None when nothing is overdue. Discord caps content at 2000 characters.
pub fn render_discord(result: &EvalResult, meta: &RenderMeta) -> Option<String> {
    if result.overdue.is_empty() {
        return None;
    }
    let head = match non_empty(meta.issue_url.as_deref()) {
        Some(url) => format!("**Radar: {} overdue** \u{00b7} {url}", result.overdue.len()),
        None => format!("**Radar: {} overdue**", result.overdue.len()),
    };
    let mut lines: Vec<String> = Vec::new();
    let mut used = utf16_len(&head);
    for (i, x) in result.overdue.iter().enumerate() {
        let detail = match non_empty(x.detail.as_deref()) {
            Some(d) => format!(" ({d})"),
            None => String::new(),
        };
        let url = match non_empty(x.url.as_deref()) {
            Some(u) => format!(" <{u}>"),
            None => String::new(),
        };
        let line = format!("- {}{detail}{url}", x.title);
        let line_len = utf16_len(&line);
        if used + line_len + 40 > 1900 {
            lines.push(format!(
                "- and {} more on the issue",
                result.overdue.len() - i
            ));
            break;
        }
        lines.push(line);
        used += line_len + 1;
    }
    let mut out = Vec::with_capacity(lines.len() + 1);
    out.push(head);
    out.extend(lines);
    Some(out.join("\n"))
}
