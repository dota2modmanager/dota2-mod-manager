//! The pick audit's report: the kinds of failure ranked by how many picks each breaks times how
//! badly (checks.rs KINDS), then each kind's picks.
//!
//! A kind's "causes" are the distinct files and details behind it: one base's texture missing breaks
//! every pick made over that base, and is still one thing to fix.

use std::collections::HashSet;

use mm_core::js;
use serde_json::{json, Map, Value};

use super::checks::kind;
use super::picks::AuditPick;

/// One thing wrong with a build.
#[derive(Debug, Clone, PartialEq)]
pub struct Finding {
    pub kind: &'static str,
    pub path: String,
    pub detail: String,
}

/// What a pick's build in one mode failed.
pub struct Failed<'a> {
    pub pick: &'a AuditPick,
    pub mode: &'static str,
    pub findings: Vec<Finding>,
}

struct Row<'a> {
    pick: &'a AuditPick,
    mode: &'static str,
    path: &'a str,
    detail: &'a str,
}

pub struct Kind<'a> {
    pub kind: &'static str,
    pub weight: u32,
    means: &'static str,
    pub picks: HashSet<&'a str>,
    /// the picks each mode broke, in the order the modes were met
    modes: Vec<(&'static str, HashSet<&'a str>)>,
    pub heroes: HashSet<&'a str>,
    /// (path, detail), with how many it broke, the most first
    pub causes: Vec<((&'a str, &'a str), usize)>,
    rows: Vec<Row<'a>>,
}

impl Kind<'_> {
    pub fn score(&self) -> usize {
        self.weight as usize * self.picks.len()
    }
}

pub fn rank_kinds<'a>(results: &'a [Failed<'a>]) -> Vec<Kind<'a>> {
    let mut kinds: Vec<Kind> = Vec::new();
    for r in results {
        let key = r.pick.key.as_str();
        for f in &r.findings {
            let at = kinds.iter().position(|k| k.kind == f.kind).unwrap_or_else(|| {
                let (weight, means) = kind(f.kind);
                kinds.push(Kind {
                    kind: f.kind,
                    weight,
                    means,
                    picks: HashSet::new(),
                    modes: vec![],
                    heroes: HashSet::new(),
                    causes: vec![],
                    rows: vec![],
                });
                kinds.len() - 1
            });
            let k = &mut kinds[at];
            k.picks.insert(key);
            match k.modes.iter_mut().find(|(m, _)| *m == r.mode) {
                Some((_, picks)) => drop(picks.insert(key)),
                None => k.modes.push((r.mode, HashSet::from([key]))),
            }
            k.heroes.insert(&r.pick.hero);
            let cause = (f.path.as_str(), f.detail.as_str());
            match k.causes.iter_mut().find(|(c, _)| *c == cause) {
                Some((_, n)) => *n += 1,
                None => k.causes.push((cause, 1)),
            }
            k.rows.push(Row { pick: r.pick, mode: r.mode, path: &f.path, detail: &f.detail });
        }
    }
    for k in &mut kinds {
        k.causes.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    }
    kinds.sort_by(|a, b| b.score().cmp(&a.score()).then_with(|| js::locale_compare(a.kind, b.kind)));
    kinds
}

/// Text in a table's cell: a backslash first, so one written before a pipe cannot escape the pipe's
/// own escape (CodeQL), and a line break does not split the row.
fn cell(s: &str) -> String {
    s.replace('\\', "\\\\").replace('|', "\\|").replace('\n', " ")
}

/// A pick as the report names it.
fn label(p: &AuditPick) -> String {
    let focus = p.focus();
    let style = if focus.style > 0 { format!(", style {}", focus.style) } else { String::new() };
    let name = if p.name.is_empty() { &focus.item } else { &p.name };
    format!("{name} ({}){style}", focus.item)
}

/// Rows of a kind the Markdown lists; the rest are in the JSON.
const ROWS: usize = 40;

pub fn markdown(ranked: &[Kind], facts: &[String]) -> String {
    let mut out = vec!["# Item builder pick audit".to_string(), String::new()];
    out.extend(facts.iter().map(|f| format!("- {f}")));
    out.push(String::new());
    if ranked.is_empty() {
        out.extend(["No pick failed a check.".into(), String::new()]);
        return out.join("\n");
    }
    out.extend([
        "## Ranked".into(),
        String::new(),
        "| # | Failure | Weight | Picks | By mode | Heroes | Causes | What it means in game |".into(),
        "|---|---|---|---|---|---|---|---|".into(),
    ]);
    for (i, k) in ranked.iter().enumerate() {
        let by: Vec<String> = k.modes.iter().map(|(m, p)| format!("{m} {}", p.len())).collect();
        out.push(format!(
            "| {} | `{}` | {} | {} | {} | {} | {} | {} |",
            i + 1,
            k.kind,
            k.weight,
            k.picks.len(),
            by.join(", "),
            k.heroes.len(),
            k.causes.len(),
            cell(k.means)
        ));
    }
    for (i, k) in ranked.iter().enumerate() {
        out.extend([
            String::new(),
            format!("## {}. `{}`: {} picks, {} heroes", i + 1, k.kind, k.picks.len(), k.heroes.len()),
            String::new(),
            cell(k.means),
            String::new(),
            "Most common causes:".into(),
            String::new(),
        ]);
        for ((path, detail), n) in k.causes.iter().take(10) {
            let path = if path.is_empty() { String::new() } else { format!("`{path}` ") };
            out.push(format!("- {n} × {path}{detail}"));
        }
        out.extend([String::new(), "| Hero | Pick | With | Mode | Path | Detail |".into(), "|---|---|---|---|---|---|".into()]);
        let mut rows: Vec<&Row> = k.rows.iter().collect();
        rows.sort_by(|a, b| {
            js::locale_compare(&a.pick.hero, &b.pick.hero)
                .then_with(|| js::locale_compare(&a.pick.key, &b.pick.key))
                .then_with(|| js::locale_compare(a.mode, b.mode))
        });
        for r in rows.iter().take(ROWS) {
            out.push(format!(
                "| {} | {} | {} | {} | {} | {} |",
                r.pick.hero,
                cell(&label(r.pick)),
                cell(r.pick.context.as_deref().unwrap_or("")),
                r.mode,
                cell(r.path),
                cell(r.detail)
            ));
        }
        if rows.len() > ROWS {
            out.extend([String::new(), format!("… and {} more in report.json.", rows.len() - ROWS)]);
        }
    }
    out.push(String::new());
    out.join("\n")
}

/// The report as data: every failure of every pick.
pub fn json(ranked: &[Kind], facts: &[String]) -> Value {
    let kinds: Vec<Value> = ranked
        .iter()
        .map(|k| {
            let mut heroes: Vec<&str> = k.heroes.iter().copied().collect();
            heroes.sort_unstable();
            let by_mode: Map<String, Value> = k.modes.iter().map(|(m, p)| (m.to_string(), json!(p.len()))).collect();
            let causes: Vec<Value> =
                k.causes.iter().map(|((p, d), n)| json!({ "path": p, "detail": d, "picks": n })).collect();
            let rows: Vec<Value> = k
                .rows
                .iter()
                .map(|r| {
                    let focus = r.pick.focus();
                    json!({ "hero": r.pick.hero, "item": focus.item, "name": r.pick.name, "style": focus.style,
                        "with": r.pick.context, "mode": r.mode, "path": r.path, "detail": r.detail })
                })
                .collect();
            json!({ "kind": k.kind, "weight": k.weight, "means": k.means, "picks": k.picks.len(), "heroes": heroes,
                "byMode": by_mode, "causes": causes, "rows": rows })
        })
        .collect();
    json!({ "facts": facts, "kinds": kinds })
}
