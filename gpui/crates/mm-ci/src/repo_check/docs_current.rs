//! Rules ported from `test/docs-current.test.js`: holds the hand-written project documents,
//! CODEOWNERS and GOVERNANCE.md to the repository as it stands.

use std::collections::BTreeSet;

use serde_json::Value;

use super::{basename, codeowners_match, dirname, is_ymd, normalize_rel, wildcard_match, Problem, Repo, Rule};

const DOCS: [&str; 12] = [
    "README.md",
    "README.ru.md",
    "ARCHITECTURE.md",
    "DECISIONS.md",
    "CONTRIBUTING.md",
    "AGENTS.md",
    "SECURITY.md",
    "PRIVACY.md",
    "MENTIONS.md",
    "SUPPORT.md",
    "CODE_OF_CONDUCT.md",
    "RELEASING.md",
];

const OWN_PREFIXES: [&str; 11] = [
    "src/",
    "renderer/",
    "gpui/",
    "tools/",
    "test/",
    "config/",
    "assets/",
    "site/",
    "docs/",
    ".github/",
    ".claude/",
];

pub fn rules() -> Vec<Rule> {
    vec![
        Rule {
            id: "docs/linter-agreement",
            run: linter_agreement,
        },
        Rule {
            id: "docs/npm-scripts",
            run: npm_scripts,
        },
        Rule {
            id: "docs/workflows-exist",
            run: workflows_exist,
        },
        Rule {
            id: "docs/backtick-paths",
            run: backtick_paths,
        },
        Rule {
            id: "docs/architecture-test-floor",
            run: architecture_test_floor,
        },
        Rule {
            id: "docs/relative-links",
            run: relative_links,
        },
        Rule {
            id: "docs/decisions-review-version",
            run: decisions_review_version,
        },
        Rule {
            id: "docs/codeowners-governance",
            run: codeowners_governance,
        },
        Rule {
            id: "docs/codeowners-paths",
            run: codeowners_paths,
        },
    ]
}

fn read_json(repo: &dyn Repo, rule: &'static str, file: &str) -> Result<Value, Problem> {
    let raw = repo.read_text(file).map_err(|e| Problem::new(rule, file, e))?;
    serde_json::from_str(&raw).map_err(|e| Problem::new(rule, file, format!("invalid JSON: {e}")))
}

fn has_no_linter_claim(line: &str) -> bool {
    let low = line.to_lowercase();
    low.contains("there is no linter") || low.contains("no linter on purpose") || low.contains("линтера нет")
}

fn is_historical_line(line: &str) -> bool {
    let low = line.to_lowercase();
    low.contains("until ")
        || low.contains("before ")
        || low.contains("used to ")
        || low.contains("было")
        || low.contains("раньше")
}

fn linter_agreement(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "docs/linter-agreement";
    let pkg = match read_json(repo, ID, "package.json") {
        Ok(v) => v,
        Err(p) => return vec![p],
    };
    let has_linter = pkg
        .get("devDependencies")
        .and_then(|d| d.get("eslint"))
        .is_some_and(mm_core::js::truthy);

    let mut out = Vec::new();
    for doc in DOCS {
        let text = match repo.read_lf(doc) {
            Ok(s) => s,
            Err(e) => {
                out.push(Problem::new(ID, doc, e));
                continue;
            }
        };
        if has_linter {
            if let Some(line) = text.lines().find(|l| has_no_linter_claim(l)) {
                if !is_historical_line(line) {
                    let snippet: String = line.trim().chars().take(90).collect();
                    out.push(Problem::new(
                        ID,
                        doc,
                        format!("claims there is no linter while eslint is in package.json: {snippet}"),
                    ));
                }
            }
        }
    }
    if has_linter {
        if !repo.exists("eslint.config.js") {
            out.push(Problem::new(
                ID,
                "eslint.config.js",
                "eslint is a devDependency with no eslint.config.js",
            ));
        }
        let has_script = pkg
            .get("scripts")
            .and_then(|s| s.get("lint"))
            .is_some_and(mm_core::js::truthy);
        if !has_script {
            out.push(Problem::new(
                ID,
                "package.json",
                "eslint is a devDependency with no `lint` script",
            ));
        }
    }
    out
}

fn find_prefixed_scripts(text: &str, prefix: &str) -> Vec<String> {
    let mut out = Vec::new();
    let bytes = text.as_bytes();
    let mut pos = 0;
    while let Some(rel) = text[pos..].find(prefix) {
        let start = pos + rel + prefix.len();
        if start < bytes.len() && bytes[start].is_ascii_lowercase() {
            let mut end = start + 1;
            while end < bytes.len() && (bytes[end].is_ascii_alphanumeric() || matches!(bytes[end], b'_' | b':' | b'-'))
            {
                end += 1;
            }
            out.push(text[start..end].to_string());
            pos = end;
        } else {
            pos = start;
        }
    }
    out
}

fn npm_scripts(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "docs/npm-scripts";
    let pkg = match read_json(repo, ID, "package.json") {
        Ok(v) => v,
        Err(p) => return vec![p],
    };
    let site_pkg = match read_json(repo, ID, "site/package.json") {
        Ok(v) => v,
        Err(p) => return vec![p],
    };
    let scripts: BTreeSet<&str> = pkg
        .get("scripts")
        .and_then(Value::as_object)
        .map(|m| m.keys().map(String::as_str).collect())
        .unwrap_or_default();
    let site_scripts: BTreeSet<&str> = site_pkg
        .get("scripts")
        .and_then(Value::as_object)
        .map(|m| m.keys().map(String::as_str).collect())
        .unwrap_or_default();

    let mut out = Vec::new();
    let mut seen: BTreeSet<(String, String)> = BTreeSet::new();
    let targets = DOCS
        .iter()
        .copied()
        .chain([".github/workflows/test.yml", ".github/workflows/release.yml"]);
    for doc in targets {
        let text = match repo.read_lf(doc) {
            Ok(s) => s,
            Err(e) => {
                out.push(Problem::new(ID, doc, e));
                continue;
            }
        };
        for name in find_prefixed_scripts(&text, "npm run ") {
            if !scripts.contains(name.as_str()) && seen.insert((doc.into(), format!("root:{name}"))) {
                out.push(Problem::new(
                    ID,
                    doc,
                    format!("names \"npm run {name}\", which package.json does not have"),
                ));
            }
        }
        for name in find_prefixed_scripts(&text, "npm --prefix site run ") {
            if !site_scripts.contains(name.as_str()) && seen.insert((doc.into(), format!("site:{name}"))) {
                out.push(Problem::new(
                    ID,
                    doc,
                    format!("names \"npm --prefix site run {name}\", which site/package.json does not have"),
                ));
            }
        }
    }
    out
}

fn preceded_by_url(text: &str, idx: usize) -> bool {
    let mut start = idx.saturating_sub(120);
    while start < idx && !text.is_char_boundary(start) {
        start += 1;
    }
    let slice = &text[start..idx];
    for scheme in ["https://", "http://"] {
        if let Some(pos) = slice.rfind(scheme) {
            let tail = &slice[pos + scheme.len()..];
            if !tail.chars().any(|c| c.is_whitespace() || c == ')') {
                return true;
            }
        }
    }
    false
}

fn workflows_exist(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "docs/workflows-exist";
    const NEEDLE: &str = ".github/workflows/";
    let mut out = Vec::new();
    let mut seen: BTreeSet<(String, String)> = BTreeSet::new();
    for doc in DOCS {
        let text = match repo.read_lf(doc) {
            Ok(s) => s,
            Err(e) => {
                out.push(Problem::new(ID, doc, e));
                continue;
            }
        };
        let bytes = text.as_bytes();
        let mut pos = 0;
        while let Some(rel) = text[pos..].find(NEEDLE) {
            let at = pos + rel;
            let name_start = at + NEEDLE.len();
            let mut name_end = name_start;
            while name_end < bytes.len()
                && (bytes[name_end].is_ascii_alphanumeric() || matches!(bytes[name_end], b'_' | b'.' | b'-'))
            {
                name_end += 1;
            }
            let raw_name = &text[name_start..name_end];
            if let Some(yml_pos) = raw_name.rfind(".yml") {
                let name = &raw_name[..yml_pos + 4];
                if !preceded_by_url(&text, at) {
                    let target = format!("{NEEDLE}{name}");
                    if !repo.exists(&target) && seen.insert((doc.into(), target.clone())) {
                        out.push(Problem::new(
                            ID,
                            doc,
                            format!("points at {target}, which does not exist"),
                        ));
                    }
                }
            }
            pos = name_end.max(at + 1);
        }
    }
    out
}

fn backtick_paths(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "docs/backtick-paths";
    let mut out = Vec::new();
    let mut seen: BTreeSet<(String, String)> = BTreeSet::new();
    for doc in DOCS {
        let text = match repo.read_lf(doc) {
            Ok(s) => s,
            Err(e) => {
                out.push(Problem::new(ID, doc, e));
                continue;
            }
        };
        let mut pos = 0;
        while let Some(open) = text[pos..].find('`') {
            let start = pos + open + 1;
            let rest = &text[start..];
            let Some(close) = rest.find(['`', '\n']) else {
                break;
            };
            if rest.as_bytes()[close] == b'\n' {
                pos = start + close + 1;
                continue;
            }
            let claim = rest[..close].trim();
            pos = start + close + 1;

            if claim.chars().any(char::is_whitespace) {
                continue;
            }
            if !OWN_PREFIXES.iter().any(|p| claim.starts_with(p)) {
                continue;
            }
            if claim.contains('*') {
                let dir = dirname(claim);
                let pat = basename(claim);
                let hit = repo
                    .list_dir(dir)
                    .is_ok_and(|entries| entries.iter().any(|e| wildcard_match(pat, &e.name, true)));
                if !hit && seen.insert((doc.into(), claim.into())) {
                    out.push(Problem::new(ID, doc, format!("names `{claim}`, which matches nothing")));
                }
            } else if !repo.exists(claim) && seen.insert((doc.into(), claim.into())) {
                out.push(Problem::new(ID, doc, format!("names `{claim}`, which does not exist")));
            }
        }
    }
    out
}

fn architecture_test_floor(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "docs/architecture-test-floor";
    let text = match repo.read_lf("ARCHITECTURE.md") {
        Ok(s) => s,
        Err(e) => return vec![Problem::new(ID, "ARCHITECTURE.md", e)],
    };
    const NEEDLE: &str = "no framework, more than ";
    let claimed = text.find(NEEDLE).and_then(|pos| {
        let rest = &text[pos + NEEDLE.len()..];
        let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
        if !digits.is_empty() && rest[digits.len()..].starts_with(" files") {
            digits.parse::<usize>().ok()
        } else {
            None
        }
    });
    let Some(floor) = claimed else {
        return vec![Problem::new(
            ID,
            "ARCHITECTURE.md",
            "no longer states \"no framework, more than <N> files\"",
        )];
    };
    let entries = match repo.list_dir("test") {
        Ok(e) => e,
        Err(e) => return vec![Problem::new(ID, "test", e)],
    };
    let real = entries
        .iter()
        .filter(|e| !e.is_dir && (e.name.ends_with(".test.js") || e.name.ends_with(".test.ts")))
        .count();
    if real <= floor {
        return vec![Problem::new(
            ID,
            "ARCHITECTURE.md",
            format!("says more than {floor} test files, but test/ has {real}"),
        )];
    }
    Vec::new()
}

fn relative_links(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "docs/relative-links";
    let mut out = Vec::new();
    let mut seen: BTreeSet<(String, String)> = BTreeSet::new();
    for doc in DOCS {
        let text = match repo.read_lf(doc) {
            Ok(s) => s,
            Err(e) => {
                out.push(Problem::new(ID, doc, e));
                continue;
            }
        };
        let mut pos = 0;
        while let Some(open) = text[pos..].find("](") {
            let start = pos + open + 2;
            let Some(close) = text[start..].find(')') else {
                break;
            };
            let raw = &text[start..start + close];
            pos = start + close + 1;
            let target = raw.split('#').next().unwrap_or("").trim();
            if target.is_empty()
                || target.starts_with("http:")
                || target.starts_with("https:")
                || target.starts_with("mailto:")
                || target.starts_with('#')
            {
                continue;
            }
            let ok = normalize_rel(target).is_some_and(|norm| repo.exists(&norm));
            if !ok && seen.insert((doc.into(), target.into())) {
                out.push(Problem::new(
                    ID,
                    doc,
                    format!("links to {target}, which does not exist"),
                ));
            }
        }
    }
    out
}

fn parse_semver_triple(v: &str) -> Option<(u64, u64, u64)> {
    let core = v.split('-').next().unwrap_or(v);
    let mut it = core.split('.');
    let a = it.next()?.parse().ok()?;
    let b = it.next()?.parse().ok()?;
    let c = it.next()?.parse().ok()?;
    Some((a, b, c))
}

fn decisions_review_version(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "docs/decisions-review-version";
    let doc = match repo.read_lf("DECISIONS.md") {
        Ok(s) => s,
        Err(e) => return vec![Problem::new(ID, "DECISIONS.md", e)],
    };
    let pkg = match read_json(repo, ID, "package.json") {
        Ok(v) => v,
        Err(p) => return vec![p],
    };
    let pkg_ver = pkg.get("version").and_then(Value::as_str).unwrap_or("");
    const PREFIX: &str = "Last gone over on ";
    let parsed = doc.find(PREFIX).and_then(|pos| {
        let rest = &doc[pos + PREFIX.len()..];
        let (date, after) = rest.split_once(", at version ")?;
        if !is_ymd(date) {
            return None;
        }
        let ver_end = after.find(|c: char| !(c.is_ascii_digit() || c == '.'))?;
        let ver = after[..ver_end].trim_end_matches('.');
        if ver.is_empty() || !after[ver.len()..].starts_with('.') {
            return None;
        }
        Some((date.to_string(), ver.to_string()))
    });
    let Some((when, version)) = parsed else {
        return vec![Problem::new(
            ID,
            "DECISIONS.md",
            "no longer says \"Last gone over on YYYY-MM-DD, at version X.Y.Z.\"",
        )];
    };

    let mut out = Vec::new();
    let today = repo.today_ymd();
    if when > today {
        out.push(Problem::new(
            ID,
            "DECISIONS.md",
            format!("says it was read on {when}, which is after {today}"),
        ));
    }
    match (parse_semver_triple(&version), parse_semver_triple(pkg_ver)) {
        (Some(doc_v), Some(cur_v)) if doc_v > cur_v => {
            out.push(Problem::new(
                ID,
                "DECISIONS.md",
                format!("says it was read at {version}; package.json is {pkg_ver}"),
            ));
        }
        (None, _) | (_, None) => {
            out.push(Problem::new(
                ID,
                "DECISIONS.md",
                format!("cannot compare review version \"{version}\" with package.json \"{pkg_ver}\""),
            ));
        }
        _ => {}
    }
    out
}

fn extract_handles(text: &str, bracketed: bool) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let bytes = text.as_bytes();
    let needle = if bracketed { "[@" } else { "@" };
    let mut pos = 0;
    while let Some(rel) = text[pos..].find(needle) {
        let start = pos + rel + needle.len();
        let mut end = start;
        while end < bytes.len() && (bytes[end].is_ascii_alphanumeric() || bytes[end] == b'-') {
            end += 1;
        }
        if end > start && (!bracketed || bytes.get(end) == Some(&b']')) {
            out.insert(text[start..end].to_string());
        }
        pos = end.max(start);
    }
    out
}

fn codeowners_governance(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "docs/codeowners-governance";
    let codeowners = match repo.read_lf(".github/CODEOWNERS") {
        Ok(s) => s,
        Err(e) => return vec![Problem::new(ID, ".github/CODEOWNERS", e)],
    };
    let gov = match repo.read_lf("GOVERNANCE.md") {
        Ok(s) => s,
        Err(e) => return vec![Problem::new(ID, "GOVERNANCE.md", e)],
    };
    let owners = extract_handles(&codeowners, false);
    let table = gov
        .split("## Who can merge")
        .nth(1)
        .unwrap_or("")
        .split("## Continuity")
        .next()
        .unwrap_or("");
    let named = extract_handles(table, true);

    let mut out = Vec::new();
    if owners.is_empty() {
        out.push(Problem::new(
            ID,
            ".github/CODEOWNERS",
            "names nobody; list at least one @handle",
        ));
    }
    let only_owners: Vec<&str> = owners
        .iter()
        .filter(|h| !named.contains(*h))
        .map(String::as_str)
        .collect();
    if !only_owners.is_empty() {
        out.push(Problem::new(
            ID,
            "GOVERNANCE.md",
            format!(
                "in .github/CODEOWNERS but missing from GOVERNANCE.md table: {}",
                only_owners.join(", ")
            ),
        ));
    }
    let only_gov: Vec<&str> = named
        .iter()
        .filter(|h| !owners.contains(*h))
        .map(String::as_str)
        .collect();
    if !only_gov.is_empty() {
        out.push(Problem::new(
            ID,
            ".github/CODEOWNERS",
            format!(
                "in GOVERNANCE.md table but missing from .github/CODEOWNERS: {}",
                only_gov.join(", ")
            ),
        ));
    }
    out
}

fn codeowners_paths(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "docs/codeowners-paths";
    let codeowners = match repo.read_lf(".github/CODEOWNERS") {
        Ok(s) => s,
        Err(e) => return vec![Problem::new(ID, ".github/CODEOWNERS", e)],
    };
    let patterns: Vec<&str> = codeowners
        .lines()
        .filter_map(|line| {
            let first = line.split_whitespace().next()?;
            if first.starts_with('#') || first == "*" {
                None
            } else {
                Some(first)
            }
        })
        .collect();
    let files = match repo.walk("", &["node_modules", ".git", "dist", "sandbox", "target"]) {
        Ok(f) => f,
        Err(e) => return vec![Problem::new(ID, ".", e)],
    };
    let mut out = Vec::new();
    for pat in patterns {
        if !files.iter().any(|f| codeowners_match(pat, f)) {
            out.push(Problem::new(
                ID,
                ".github/CODEOWNERS",
                format!("pattern \"{pat}\" matches no file or folder in the repository"),
            ));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::repo_check::MemRepo;

    fn base_repo() -> MemRepo {
        let mut r = MemRepo::new()
            .with_today("2026-12-26")
            .with_file(
                "package.json",
                r#"{"version":"6.8.0","scripts":{"lint":"eslint .","test":"node --test"},"devDependencies":{"eslint":"^10.0.0"}}"#,
            )
            .with_file("site/package.json", r#"{"scripts":{"build":"astro build"}}"#)
            .with_file("eslint.config.js", "module.exports = [];\n")
            .with_file(".github/workflows/test.yml", "run: npm run lint\n")
            .with_file(".github/workflows/release.yml", "name: Release\n")
            .with_file(
                ".github/CODEOWNERS",
                "* @TheFleece\ngpui/app/src/*.rs @TheFleece\n.github/workflows/ @TheFleece\n",
            )
            .with_file(
                "GOVERNANCE.md",
                "## Who can merge\n| [@TheFleece](https://github.com/TheFleece) |\n## Continuity\n",
            )
            .with_file("gpui/app/src/main.rs", "fn main() {}\n")
            .with_file("test/a.test.js", "")
            .with_file("test/b.test.ts", "");

        for doc in DOCS {
            r.set_file(doc, format!("# {doc}\n"));
        }
        r.set_file("ARCHITECTURE.md", "plain node:test, no framework, more than 1 files;\n");
        r.set_file("DECISIONS.md", "Last gone over on 2026-12-20, at version 6.8.0.\n");
        r
    }

    #[test]
    fn linter_agreement_catches_denial() {
        let mut repo = base_repo();
        assert!(linter_agreement(&repo).is_empty());
        repo.set_file("CONTRIBUTING.md", "There is no linter in this repo.\n");
        assert_eq!(linter_agreement(&repo).len(), 1);
    }

    #[test]
    fn npm_scripts_catches_unknown_script() {
        let mut repo = base_repo();
        assert!(npm_scripts(&repo).is_empty());
        repo.set_file("README.md", "Run `npm run bogus` and `npm --prefix site run nope`.\n");
        assert_eq!(npm_scripts(&repo).len(), 2);
    }

    #[test]
    fn workflows_exist_catches_missing_and_ignores_external_urls() {
        let mut repo = base_repo();
        repo.set_file(
            "README.md",
            "External https://github.com/other/repo/blob/main/.github/workflows/other.yml ok.\n",
        );
        assert!(workflows_exist(&repo).is_empty());
        repo.set_file("README.md", "See .github/workflows/missing.yml.\n");
        assert_eq!(workflows_exist(&repo).len(), 1);
    }

    #[test]
    fn backtick_paths_catches_missing_file_and_empty_glob() {
        let mut repo = base_repo();
        repo.set_file("README.md", "See `gpui/app/src/*.rs` and `gpui/app/src/main.rs`.\n");
        assert!(backtick_paths(&repo).is_empty());
        repo.set_file("README.md", "See `gpui/app/src/gone.rs` and `gpui/app/src/*.txt`.\n");
        assert_eq!(backtick_paths(&repo).len(), 2);
    }

    #[test]
    fn architecture_test_floor_catches_too_few_tests() {
        let mut repo = base_repo();
        assert!(architecture_test_floor(&repo).is_empty());
        repo.set_file("ARCHITECTURE.md", "no framework, more than 5 files\n");
        assert_eq!(architecture_test_floor(&repo).len(), 1);
    }

    #[test]
    fn relative_links_catches_dead_link() {
        let mut repo = base_repo();
        repo.set_file("README.md", "[arch](ARCHITECTURE.md#top) [web](https://example.com)\n");
        assert!(relative_links(&repo).is_empty());
        repo.set_file("README.md", "[gone](MISSING.md)\n");
        assert_eq!(relative_links(&repo).len(), 1);
    }

    #[test]
    fn decisions_review_version_catches_future_date_and_ahead_version() {
        let mut repo = base_repo();
        assert!(decisions_review_version(&repo).is_empty());
        repo.set_file("DECISIONS.md", "Last gone over on 2027-01-01, at version 7.0.0.\n");
        assert_eq!(decisions_review_version(&repo).len(), 2);
    }

    #[test]
    fn codeowners_governance_catches_drift() {
        let mut repo = base_repo();
        assert!(codeowners_governance(&repo).is_empty());
        repo.set_file(".github/CODEOWNERS", "* @TheFleece @Extra\n");
        assert_eq!(codeowners_governance(&repo).len(), 1);
    }

    #[test]
    fn codeowners_paths_catches_dead_pattern() {
        let mut repo = base_repo();
        assert!(codeowners_paths(&repo).is_empty());
        repo.set_file(".github/CODEOWNERS", "src/deleted*.js @TheFleece\n");
        assert_eq!(codeowners_paths(&repo).len(), 1);
    }
}
