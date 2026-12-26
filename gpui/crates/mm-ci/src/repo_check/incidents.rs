//! Rules ported from `test/incidents.test.js`: incident write-ups in `docs/incidents/` keep
//! their shape, point at existing guards and titles, and stay in sync with `docs/incidents/README.md`.

use std::collections::BTreeMap;

use super::{is_ymd, Problem, Repo, Rule};
use crate::repo_docs::incidents::build_from;

const DIR: &str = "docs/incidents";
const FIELDS: [&str; 4] = ["Date", "Versions", "Fixed in", "Impact"];
const SECTIONS: [&str; 4] = ["What happened", "Why", "Why nothing caught it", "What catches it now"];

pub fn rules() -> Vec<Rule> {
    vec![
        Rule {
            id: "incidents/count-floor",
            run: count_floor,
        },
        Rule {
            id: "incidents/shape",
            run: shape,
        },
        Rule {
            id: "incidents/guards-exist",
            run: guards_exist,
        },
        Rule {
            id: "incidents/guards-executable",
            run: guards_executable,
        },
        Rule {
            id: "incidents/index-current",
            run: index_current,
        },
        Rule {
            id: "incidents/index-blank-line",
            run: index_blank_line,
        },
    ]
}

struct Guard {
    bullet: String,
    file: Option<String>,
    title: Option<String>,
}

struct ParsedIncident {
    title: Option<String>,
    fields: BTreeMap<String, String>,
    sections: Vec<String>,
    guards: Vec<Guard>,
}

fn flat(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn incident_files(repo: &dyn Repo, rule: &'static str) -> Result<Vec<String>, Problem> {
    let entries = repo.list_dir(DIR).map_err(|e| Problem::new(rule, DIR, e))?;
    let mut files: Vec<String> = entries
        .into_iter()
        .filter(|e| !e.is_dir && e.name.ends_with(".md") && e.name != "README.md")
        .map(|e| e.name)
        .collect();
    files.sort();
    Ok(files)
}

fn parse_writeup(text: &str) -> ParsedIncident {
    let mut title = None;
    let mut fields = BTreeMap::new();
    let mut sections = Vec::new();
    for line in text.lines() {
        if title.is_none() {
            if let Some(t) = line.strip_prefix("# ").filter(|s| !s.is_empty()) {
                title = Some(t.to_string());
            }
        }
        if let Some(sec) = line.strip_prefix("## ").filter(|s| !s.is_empty()) {
            sections.push(sec.to_string());
        }
        if let Some(inner) = line.strip_prefix("| ").and_then(|l| l.strip_suffix(" |")) {
            if let Some((k, v)) = inner.split_once(" | ") {
                if !k.contains('|') && !k.is_empty() && !v.is_empty() {
                    fields.insert(k.trim().to_string(), v.to_string());
                }
            }
        }
    }

    let catches = text
        .split("\n## What catches it now\n")
        .nth(1)
        .or_else(|| text.strip_prefix("## What catches it now\n"))
        .unwrap_or("");

    let mut raw_bullets: Vec<String> = Vec::new();
    for line in catches.lines() {
        if line.starts_with("- ") {
            raw_bullets.push(line.to_string());
        } else if let Some(last) = raw_bullets.last_mut() {
            last.push('\n');
            last.push_str(line);
        }
    }

    let guards = raw_bullets
        .into_iter()
        .map(|raw| {
            let bullet = flat(&raw);
            let (file, title) = match bullet.strip_prefix("- `") {
                Some(rest) => match rest.find('`') {
                    Some(end) if end > 0 => {
                        let f = rest[..end].to_string();
                        let after = &rest[end + 1..];
                        let t = after.strip_prefix(" \"").and_then(|s| {
                            let q = s.find('"')?;
                            (q > 0).then(|| s[..q].to_string())
                        });
                        (Some(f), t)
                    }
                    _ => (None, None),
                },
                None => (None, None),
            };
            Guard { bullet, file, title }
        })
        .collect();

    ParsedIncident {
        title,
        fields,
        sections,
        guards,
    }
}

/// Every `test(...)` title in a JS/TS file, the way `node:test` prints it.
pub(crate) fn test_titles(text: &str) -> Vec<String> {
    let mut titles = Vec::new();
    let bytes = text.as_bytes();
    let mut pos = 0;
    while let Some(rel) = text[pos..].find("test(") {
        let at = pos + rel;
        pos = at + 5;
        if at > 0 && (bytes[at - 1].is_ascii_alphanumeric() || bytes[at - 1] == b'_') {
            continue;
        }
        let mut i = at + 5;
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let quote = bytes[i];
        if !matches!(quote, b'\'' | b'"' | b'`') {
            continue;
        }
        i += 1;
        let mut buf = String::new();
        let mut closed = false;
        while i < bytes.len() {
            let b = bytes[i];
            if b == b'\\' && i + 1 < bytes.len() {
                let next = text[i + 1..].chars().next().unwrap();
                buf.push(next);
                i += 1 + next.len_utf8();
                continue;
            }
            if b == quote {
                closed = true;
                i += 1;
                break;
            }
            let ch = text[i..].chars().next().unwrap();
            buf.push(ch);
            i += ch.len_utf8();
        }
        if closed {
            titles.push(buf);
            pos = i;
        }
    }
    titles
}

fn is_issue_list(s: &str) -> bool {
    !s.is_empty()
        && s.split(", ").all(|part| {
            part.strip_prefix('#')
                .is_some_and(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()))
        })
}

fn count_floor(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "incidents/count-floor";
    let files = match incident_files(repo, ID) {
        Ok(f) => f,
        Err(p) => return vec![p],
    };
    if files.len() < 7 {
        return vec![Problem::new(
            ID,
            DIR,
            format!("only {} write-ups in {DIR} (expected at least 7)", files.len()),
        )];
    }
    Vec::new()
}

fn shape(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "incidents/shape";
    let files = match incident_files(repo, ID) {
        Ok(f) => f,
        Err(p) => return vec![p],
    };
    let mut out = Vec::new();
    for name in files {
        let rel = format!("{DIR}/{name}");
        let text = match repo.read_lf(&rel) {
            Ok(s) => s,
            Err(e) => {
                out.push(Problem::new(ID, rel, e));
                continue;
            }
        };
        let parsed = parse_writeup(&text);
        if parsed.title.is_none() {
            out.push(Problem::new(ID, &rel, "missing `# <title>` heading"));
        }
        for field in FIELDS {
            if parsed.fields.get(field).is_none_or(|v| v.trim().is_empty()) {
                out.push(Problem::new(
                    ID,
                    &rel,
                    format!("missing `{field}` row in metadata table"),
                ));
            }
        }
        if let Some(date) = parsed.fields.get("Date") {
            if !is_ymd(date) {
                out.push(Problem::new(ID, &rel, format!("Date \"{date}\" is not YYYY-MM-DD")));
            } else if !name.starts_with(&format!("{date}-")) {
                out.push(Problem::new(
                    ID,
                    &rel,
                    format!("file name does not start with \"{date}-\""),
                ));
            }
        }
        let sec_refs: Vec<&str> = parsed.sections.iter().map(String::as_str).collect();
        if sec_refs != SECTIONS {
            out.push(Problem::new(
                ID,
                &rel,
                format!("expected sections {:?}, found {:?}", SECTIONS, sec_refs),
            ));
        }
        if let Some(issue) = parsed.fields.get("Issue") {
            if !is_issue_list(issue) {
                out.push(Problem::new(
                    ID,
                    &rel,
                    format!("Issue \"{issue}\" must be \"#12\" or \"#12, #14\""),
                ));
            }
        }
    }
    out
}

fn guards_exist(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "incidents/guards-exist";
    let files = match incident_files(repo, ID) {
        Ok(f) => f,
        Err(p) => return vec![p],
    };
    let mut out = Vec::new();
    for name in files {
        let rel = format!("{DIR}/{name}");
        let text = match repo.read_lf(&rel) {
            Ok(s) => s,
            Err(e) => {
                out.push(Problem::new(ID, rel, e));
                continue;
            }
        };
        let parsed = parse_writeup(&text);
        if parsed.guards.is_empty() {
            out.push(Problem::new(ID, &rel, "names nothing under \"What catches it now\""));
            continue;
        }
        for g in parsed.guards {
            let Some(file) = g.file else {
                let snippet: String = g.bullet.chars().take(80).collect();
                out.push(Problem::new(
                    ID,
                    &rel,
                    format!("bullet does not start with a path in backticks: {snippet}"),
                ));
                continue;
            };
            if !repo.exists(&file) {
                out.push(Problem::new(
                    ID,
                    &rel,
                    format!("guard `{file}` is not in the repository"),
                ));
                continue;
            }
            let Some(title) = g.title else {
                continue;
            };
            let target = match repo.read_lf(&file) {
                Ok(s) => s,
                Err(e) => {
                    out.push(Problem::new(ID, &rel, e));
                    continue;
                }
            };
            if file.ends_with(".test.js") || file.ends_with(".test.ts") {
                if !test_titles(&target).iter().any(|t| t == &title) {
                    out.push(Problem::new(ID, &rel, format!("{file} has no test called \"{title}\"")));
                }
            } else if !flat(&target).contains(&title) {
                out.push(Problem::new(ID, &rel, format!("{file} no longer contains \"{title}\"")));
            }
        }
    }
    out
}

fn guards_executable(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "incidents/guards-executable";
    let files = match incident_files(repo, ID) {
        Ok(f) => f,
        Err(p) => return vec![p],
    };
    let mut out = Vec::new();
    for name in files {
        let rel = format!("{DIR}/{name}");
        let text = match repo.read_lf(&rel) {
            Ok(s) => s,
            Err(e) => {
                out.push(Problem::new(ID, rel, e));
                continue;
            }
        };
        let has_exec = parse_writeup(&text).guards.iter().any(|g| {
            g.file.as_deref().is_some_and(|f| {
                f.starts_with("test/")
                    || f.starts_with(".github/workflows/")
                    || f.starts_with("site/tools/")
                    || f.starts_with("gpui/crates/mm-ci/src/repo_check/")
            })
        });
        if !has_exec {
            out.push(Problem::new(ID, &rel, "names no test or workflow among its guards"));
        }
    }
    out
}

fn index_current(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "incidents/index-current";
    const README: &str = "docs/incidents/README.md";
    let actual = match repo.read_lf(README) {
        Ok(s) => s,
        Err(e) => return vec![Problem::new(ID, README, e)],
    };
    let names = match incident_files(repo, ID) {
        Ok(f) => f,
        Err(p) => return vec![p],
    };
    let mut files = Vec::with_capacity(names.len());
    for name in names {
        let rel = format!("{DIR}/{name}");
        match repo.read_lf(&rel) {
            Ok(text) => files.push((name, text)),
            Err(e) => return vec![Problem::new(ID, rel, e)],
        }
    }
    match build_from(&actual, &files) {
        Ok(expected) if expected == actual => Vec::new(),
        Ok(_) => vec![Problem::new(
            ID,
            README,
            "incident table is out of date; run `npm run docs`",
        )],
        Err(e) => vec![Problem::new(ID, README, e)],
    }
}

fn index_blank_line(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "incidents/index-blank-line";
    const README: &str = "docs/incidents/README.md";
    let actual = match repo.read_lf(README) {
        Ok(s) => s,
        Err(e) => return vec![Problem::new(ID, README, e)],
    };
    if !actual.contains("|\n\n## Writing one") {
        return vec![Problem::new(
            ID,
            README,
            "missing blank line between incident table and `## Writing one`",
        )];
    }
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::repo_check::MemRepo;

    fn sample_writeup(date: &str, title: &str) -> String {
        format!(
            "# {title}\n\n| Field | Value |\n| --- | --- |\n| Date | {date} |\n| Versions | 1.0 |\n| Fixed in | 1.1 |\n| Impact | low |\n\n## What happened\nx\n\n## Why\ny\n\n## Why nothing caught it\nz\n\n## What catches it now\n- `test/workflows.test.js` \"guard title\"\n"
        )
    }

    fn base_repo() -> MemRepo {
        let mut r = MemRepo::new().with_file(
            "test/workflows.test.js",
            "test('guard title', () => { assert.ok(1); });\n",
        );
        let mut rows = String::new();
        for i in 1..=7 {
            let date = format!("2026-09-0{i}");
            let file = format!("{date}-inc-{i}.md");
            let title = format!("Incident {i}");
            r.set_file(&format!("{DIR}/{file}"), sample_writeup(&date, &title));
            rows.push_str(&format!("| {date} | [{title}]({file}) | 1.0 | 1.1 |\n"));
        }
        r.set_file(
            "docs/incidents/README.md",
            format!(
                "# Incidents\n\n| Found | Incident | Versions | Fixed in |\n| --- | --- | --- | --- |\n{rows}\n## Writing one\n"
            ),
        );
        r
    }

    #[test]
    fn test_title_reader_matches_node_test() {
        let src = [
            "test('plain', () => {});",
            "test(\"Valve's own line\", () => {});",
            "test('it\\'s escaped', async (t) => {});",
            "test(`a template`, () => {});",
            "notATest('skipped', () => {});",
        ]
        .join("\n");
        assert_eq!(
            test_titles(&src),
            vec!["plain", "Valve's own line", "it's escaped", "a template"]
        );
    }

    #[test]
    fn all_incident_rules_pass_and_catch_breaks() {
        let repo = base_repo();
        assert!(count_floor(&repo).is_empty());
        assert!(shape(&repo).is_empty());
        assert!(guards_exist(&repo).is_empty());
        assert!(guards_executable(&repo).is_empty());
        assert!(index_current(&repo).is_empty());
        assert!(index_blank_line(&repo).is_empty());

        let small = MemRepo::new().with_file("docs/incidents/2026-09-01-a.md", "# A\n");
        assert_eq!(count_floor(&small).len(), 1);
        assert!(!shape(&small).is_empty());

        let mut bad_guard = base_repo();
        bad_guard.set_file("test/workflows.test.js", "test('renamed', () => {});\n");
        assert_eq!(guards_exist(&bad_guard).len(), 7);

        let mut no_exec = base_repo();
        no_exec.set_file(
            "docs/incidents/2026-09-01-inc-1.md",
            sample_writeup("2026-09-01", "Incident 1").replace("test/workflows.test.js", "README.md"),
        );
        no_exec.set_file("README.md", "guard title\n");
        assert_eq!(guards_executable(&no_exec).len(), 1);

        let mut bad_readme = base_repo();
        bad_readme.set_file(
            "docs/incidents/README.md",
            "# Incidents\n\n| Found | Incident | Versions | Fixed in |\n| --- | --- | --- | --- |\n| stale | x | y | z |\n## Writing one\n",
        );
        assert_eq!(index_current(&bad_readme).len(), 1);
        assert_eq!(index_blank_line(&bad_readme).len(), 1);
    }
}
