//! Rules ported from `test/release-contract.test.js`: version format, English/Russian changelog
//! parity, heading shape, non-empty release notes, beta heading lookup and build wiring.

use std::collections::BTreeSet;

use serde_json::Value;

use super::{Problem, Repo, Rule};
use crate::release::changelog;
use crate::release::state::changelog_section;

pub fn rules() -> Vec<Rule> {
    vec![
        Rule {
            id: "release/version-in-changelogs",
            run: version_in_changelogs,
        },
        Rule {
            id: "release/changelog-shape",
            run: changelog_shape,
        },
        Rule {
            id: "release/changelogs-match",
            run: changelogs_match,
        },
        Rule {
            id: "release/newest-is-current",
            run: newest_is_current,
        },
        Rule {
            id: "release/no-duplicate-versions",
            run: no_duplicate_versions,
        },
        Rule {
            id: "release/section-not-empty",
            run: section_not_empty,
        },
        Rule {
            id: "release/version-tag-format",
            run: version_tag_format,
        },
        Rule {
            id: "release/beta-section-lookup",
            run: beta_section_lookup,
        },
        Rule {
            id: "release/changelogs-wired",
            run: changelogs_wired,
        },
    ]
}

fn is_release_version(s: &str) -> bool {
    let (core, beta) = match s.split_once('-') {
        Some((c, rest)) => match rest.strip_prefix("beta.") {
            Some(num) => (c, Some(num)),
            None => return false,
        },
        None => (s, None),
    };
    let parts: Vec<&str> = core.split('.').collect();
    if parts.len() != 3
        || !parts
            .iter()
            .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
    {
        return false;
    }
    match beta {
        Some(n) => !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()),
        None => true,
    }
}

fn read_version(repo: &dyn Repo, rule: &'static str) -> Result<String, Problem> {
    let raw = repo
        .read_text("package.json")
        .map_err(|e| Problem::new(rule, "package.json", e))?;
    let val: Value =
        serde_json::from_str(&raw).map_err(|e| Problem::new(rule, "package.json", format!("invalid JSON: {e}")))?;
    val.get("version")
        .and_then(Value::as_str)
        .map(String::from)
        .ok_or_else(|| Problem::new(rule, "package.json", "missing string `version`"))
}

fn sections(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("## ") {
            let trimmed = rest.trim_end();
            if is_release_version(trimmed) {
                out.push(trimmed.to_string());
            }
        }
    }
    out
}

fn version_in_changelogs(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "release/version-in-changelogs";
    let ver = match read_version(repo, ID) {
        Ok(v) => v,
        Err(p) => return vec![p],
    };
    let mut out = Vec::new();
    for file in ["CHANGELOG.md", "CHANGELOG.ru.md"] {
        match repo.read_lf(file) {
            Ok(text) => {
                if !sections(&text).iter().any(|s| s == &ver) {
                    out.push(Problem::new(ID, file, format!("missing \"## {ver}\" section")));
                }
            }
            Err(e) => out.push(Problem::new(ID, file, e)),
        }
    }
    out
}

fn changelog_shape(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "release/changelog-shape";
    let en = match repo.read_lf("CHANGELOG.md") {
        Ok(s) => s,
        Err(e) => return vec![Problem::new(ID, "CHANGELOG.md", e)],
    };
    let versions = sections(&en);
    let read = |name: &str| repo.read_lf(name);
    let mut out = Vec::new();
    for v in &versions {
        match changelog::problems(&read, v) {
            Ok(probs) => {
                for p in probs {
                    let file = if p.starts_with("CHANGELOG.ru.md") {
                        "CHANGELOG.ru.md"
                    } else {
                        "CHANGELOG.md"
                    };
                    out.push(Problem::new(
                        ID,
                        file,
                        format!("{p} (see RELEASING.md, \"Writing the changelog\")"),
                    ));
                }
            }
            Err(e) => {
                out.push(Problem::new(ID, "CHANGELOG.md", e));
                break;
            }
        }
    }
    out
}

fn changelogs_match(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "release/changelogs-match";
    let en = match repo.read_lf("CHANGELOG.md") {
        Ok(s) => s,
        Err(e) => return vec![Problem::new(ID, "CHANGELOG.md", e)],
    };
    let ru = match repo.read_lf("CHANGELOG.ru.md") {
        Ok(s) => s,
        Err(e) => return vec![Problem::new(ID, "CHANGELOG.ru.md", e)],
    };
    let s_en = sections(&en);
    let s_ru = sections(&ru);
    if s_en != s_ru {
        return vec![Problem::new(
            ID,
            "CHANGELOG.ru.md",
            format!(
                "versions differ in set or order from CHANGELOG.md (en: {:?}, ru: {:?})",
                s_en.iter().take(5).collect::<Vec<_>>(),
                s_ru.iter().take(5).collect::<Vec<_>>()
            ),
        )];
    }
    Vec::new()
}

fn newest_is_current(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "release/newest-is-current";
    let ver = match read_version(repo, ID) {
        Ok(v) => v,
        Err(p) => return vec![p],
    };
    let en = match repo.read_lf("CHANGELOG.md") {
        Ok(s) => s,
        Err(e) => return vec![Problem::new(ID, "CHANGELOG.md", e)],
    };
    let secs = sections(&en);
    if secs.first().map(String::as_str) != Some(ver.as_str()) {
        return vec![Problem::new(
            ID,
            "CHANGELOG.md",
            format!(
                "newest section is {:?}, expected package.json version \"{ver}\"",
                secs.first()
            ),
        )];
    }
    Vec::new()
}

fn no_duplicate_versions(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "release/no-duplicate-versions";
    let mut out = Vec::new();
    for file in ["CHANGELOG.md", "CHANGELOG.ru.md"] {
        let text = match repo.read_lf(file) {
            Ok(s) => s,
            Err(e) => {
                out.push(Problem::new(ID, file, e));
                continue;
            }
        };
        let mut seen = BTreeSet::new();
        let mut dupes = BTreeSet::new();
        for v in sections(&text) {
            if !seen.insert(v.clone()) {
                dupes.insert(v);
            }
        }
        if !dupes.is_empty() {
            let list: Vec<&str> = dupes.iter().map(String::as_str).collect();
            out.push(Problem::new(
                ID,
                file,
                format!("repeats version heading(s): {}", list.join(", ")),
            ));
        }
    }
    out
}

fn section_not_empty(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "release/section-not-empty";
    let ver = match read_version(repo, ID) {
        Ok(v) => v,
        Err(p) => return vec![p],
    };
    let mut out = Vec::new();
    for file in ["CHANGELOG.md", "CHANGELOG.ru.md"] {
        let text = match repo.read_lf(file) {
            Ok(s) => s,
            Err(e) => {
                out.push(Problem::new(ID, file, e));
                continue;
            }
        };
        let body = changelog_section(&text, &ver);
        let len = body.trim().encode_utf16().count();
        if len <= 80 {
            out.push(Problem::new(
                ID,
                file,
                format!("the {ver} section is only {len} characters (must be > 80)"),
            ));
        }
    }
    out
}

fn version_tag_format(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "release/version-tag-format";
    let ver = match read_version(repo, ID) {
        Ok(v) => v,
        Err(p) => return vec![p],
    };
    if !is_release_version(&ver) {
        return vec![Problem::new(
            ID,
            "package.json",
            format!("version \"{ver}\" is not X.Y.Z or X.Y.Z-beta.N (the only suffix release.yml knows)"),
        )];
    }
    Vec::new()
}

fn beta_section_lookup(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "release/beta-section-lookup";
    const FILE: &str = ".github/workflows/release.yml";
    let yml = match repo.read_lf(FILE) {
        Ok(s) => s,
        Err(e) => return vec![Problem::new(ID, FILE, e)],
    };
    if !yml.contains(r#"$0 ~ "^## " v "([^-0-9A-Za-z.]|$)""#) {
        return vec![Problem::new(
            ID,
            FILE,
            "release.yml no longer guards the changelog awk heading lookup against beta suffixes",
        )];
    }
    Vec::new()
}

fn changelogs_wired(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "release/changelogs-wired";
    let mut out = Vec::new();
    match repo.read_lf(".github/workflows/release.yml") {
        Ok(yml) => {
            if !yml.contains("CHANGELOG.md") {
                out.push(Problem::new(
                    ID,
                    ".github/workflows/release.yml",
                    "release.yml no longer reads CHANGELOG.md for the release page",
                ));
            }
        }
        Err(e) => out.push(Problem::new(ID, ".github/workflows/release.yml", e)),
    }

    match repo.read_lf("gpui/app/build.rs") {
        Ok(src) => {
            let built_in = src.find("const FILES:").and_then(|pos| {
                let rest = &src[pos..];
                let eq = rest.find('=')?;
                let lb = rest[eq..].find('[')?;
                let start = eq + lb + 1;
                let rb = rest[start..].find("];")?;
                Some(&rest[start..start + rb])
            });
            match built_in {
                Some(list) => {
                    for f in ["CHANGELOG.md", "CHANGELOG.ru.md"] {
                        if !list.contains(&format!("\"{f}\"")) {
                            out.push(Problem::new(
                                ID,
                                "gpui/app/build.rs",
                                format!("{f} is not listed in FILES, so the app cannot show its notes"),
                            ));
                        }
                    }
                }
                None => out.push(Problem::new(
                    ID,
                    "gpui/app/build.rs",
                    "could not find `const FILES: ... = [...];`",
                )),
            }
        }
        Err(e) => out.push(Problem::new(ID, "gpui/app/build.rs", e)),
    }

    match repo.read_lf("gpui/crates/mm-core/src/app/app_info.rs") {
        Ok(src) => {
            if !src.contains("CHANGELOG.ru.md") {
                out.push(Problem::new(
                    ID,
                    "gpui/crates/mm-core/src/app/app_info.rs",
                    "nothing in mm-core reads CHANGELOG.ru.md",
                ));
            }
        }
        Err(e) => out.push(Problem::new(ID, "gpui/crates/mm-core/src/app/app_info.rs", e)),
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::repo_check::MemRepo;

    fn base_repo() -> MemRepo {
        let en = "## 6.8.0\n\n### Highlights\n\n- **Big change.** A detailed description of what changed in this release so the body is well over eighty characters long.\n";
        let ru = "## 6.8.0\n\n### Главное\n\n- **Большое изменение.** Подробное описание того, что поменялось в этом релизе, чтобы текст был длиннее восьмидесяти символов.\n";
        MemRepo::new()
            .with_file("package.json", r#"{"version":"6.8.0"}"#)
            .with_file("CHANGELOG.md", en)
            .with_file("CHANGELOG.ru.md", ru)
            .with_file(
                ".github/workflows/release.yml",
                r#"awk -v v="$V" '$0 ~ "^## " v "([^-0-9A-Za-z.]|$)"' CHANGELOG.md"#,
            )
            .with_file(
                "gpui/app/build.rs",
                r#"const FILES: &[&str] = &["CHANGELOG.md", "CHANGELOG.ru.md"];"#,
            )
            .with_file(
                "gpui/crates/mm-core/src/app/app_info.rs",
                r#"const RU: &str = "CHANGELOG.ru.md";"#,
            )
    }

    #[test]
    fn version_in_changelogs_catches_missing_ru() {
        let mut repo = base_repo();
        assert!(version_in_changelogs(&repo).is_empty());
        repo.set_file("CHANGELOG.ru.md", "## 6.7.0\n\nold\n");
        assert_eq!(version_in_changelogs(&repo).len(), 1);
    }

    #[test]
    fn changelog_shape_catches_bad_heading() {
        let mut repo = base_repo();
        assert!(changelog_shape(&repo).is_empty());
        repo.set_file(
            "CHANGELOG.md",
            "## 6.8.0\n\n### Random\n\n- **Title.** Some description.\n",
        );
        assert!(!changelog_shape(&repo).is_empty());
    }

    #[test]
    fn changelogs_match_catches_order_mismatch() {
        let mut repo = base_repo();
        assert!(changelogs_match(&repo).is_empty());
        repo.set_file("CHANGELOG.ru.md", "## 6.7.0\n\n## 6.8.0\n");
        assert_eq!(changelogs_match(&repo).len(), 1);
    }

    #[test]
    fn newest_is_current_catches_unshipped_top_section() {
        let mut repo = base_repo();
        assert!(newest_is_current(&repo).is_empty());
        repo.set_file("CHANGELOG.md", "## 6.9.0\n\nsoon\n\n## 6.8.0\n\ncurrent\n");
        assert_eq!(newest_is_current(&repo).len(), 1);
    }

    #[test]
    fn no_duplicate_versions_catches_repeat() {
        let mut repo = base_repo();
        assert!(no_duplicate_versions(&repo).is_empty());
        repo.set_file("CHANGELOG.md", "## 6.8.0\n\na\n\n## 6.8.0\n\nb\n");
        assert_eq!(no_duplicate_versions(&repo).len(), 1);
    }

    #[test]
    fn section_not_empty_catches_stub() {
        let mut repo = base_repo();
        assert!(section_not_empty(&repo).is_empty());
        repo.set_file("CHANGELOG.md", "## 6.8.0\n\ntoo short\n");
        assert_eq!(section_not_empty(&repo).len(), 1);
    }

    #[test]
    fn version_tag_format_catches_unknown_prerelease() {
        let mut repo = base_repo();
        assert!(version_tag_format(&repo).is_empty());
        repo.set_file("package.json", r#"{"version":"6.8.0-rc.1"}"#);
        assert_eq!(version_tag_format(&repo).len(), 1);
    }

    #[test]
    fn beta_section_lookup_distinguishes_beta_and_release_in_both_orders() {
        let mut repo = base_repo();
        assert!(beta_section_lookup(&repo).is_empty());
        repo.set_file(".github/workflows/release.yml", "awk '/^## /' CHANGELOG.md");
        assert_eq!(beta_section_lookup(&repo).len(), 1);

        let texts = [
            "## 2.8.0\n\nthe release\n\n## 2.8.0-beta.1\n\nthe beta\n\n## 2.7.1\n\nthe one before\n",
            "## 2.8.0-beta.1\n\nthe beta\n\n## 2.8.0\n\nthe release\n\n## 2.7.1\n\nthe one before\n",
        ];
        for text in texts {
            assert_eq!(changelog_section(text, "2.8.0").trim(), "the release");
            assert_eq!(changelog_section(text, "2.8.0-beta.1").trim(), "the beta");
            assert_eq!(changelog_section(text, "2.7.1").trim(), "the one before");
        }
    }

    #[test]
    fn changelogs_wired_catches_removed_ru_from_build_rs() {
        let mut repo = base_repo();
        assert!(changelogs_wired(&repo).is_empty());
        repo.set_file("gpui/app/build.rs", r#"const FILES: &[&str] = &["CHANGELOG.md"];"#);
        assert_eq!(changelogs_wired(&repo).len(), 1);
    }
}
