//! Rule ported from `tools/deps-check.mjs` and `test/deps-check.test.ts`: direct dependencies
//! installed in `node_modules/` must match `package-lock.json`.

use std::collections::BTreeSet;

use serde_json::Value;

use super::{Problem, Repo, Rule};

pub fn rules() -> Vec<Rule> {
    vec![Rule {
        id: "deps/lockfile-match",
        run: lockfile_match,
    }]
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StaleDep {
    pub name: String,
    pub want: String,
    pub have: Option<String>,
}

/// Direct dependencies missing from `node_modules` or at a different version than `package-lock.json`.
pub fn stale_deps(repo: &dyn Repo) -> Result<Vec<StaleDep>, String> {
    let raw = repo.read_text("package-lock.json")?;
    let lock: Value = serde_json::from_str(&raw).map_err(|e| format!("package-lock.json: invalid JSON ({e})"))?;
    let pkgs = lock.get("packages").and_then(Value::as_object);
    let Some(pkgs) = pkgs else {
        return Ok(Vec::new());
    };
    let top = pkgs.get("").and_then(Value::as_object);

    // Preserve insertion order across dependencies -> devDependencies -> optionalDependencies,
    // matching JS `Object.keys({ ...top.dependencies, ...top.devDependencies, ...top.optionalDependencies })`.
    let mut names: Vec<String> = Vec::new();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    if let Some(top) = top {
        for section in ["dependencies", "devDependencies", "optionalDependencies"] {
            if let Some(map) = top.get(section).and_then(Value::as_object) {
                for key in map.keys() {
                    if seen.insert(key.clone()) {
                        names.push(key.clone());
                    }
                }
            }
        }
    }

    let mut out = Vec::new();
    for name in names {
        let entry = pkgs.get(&format!("node_modules/{name}"));
        let want = match entry {
            Some(e) if e.get("link").and_then(Value::as_bool) == Some(true) => {
                e.get("resolved").and_then(Value::as_str).and_then(|r| pkgs.get(r))
            }
            other => other,
        };
        let Some(want) = want else {
            continue;
        };
        if want.get("optional").and_then(Value::as_bool) == Some(true) {
            continue;
        }
        let want_ver = want.get("version").and_then(Value::as_str).unwrap_or("").to_string();

        let pkg_path = format!("node_modules/{name}/package.json");
        let have = repo
            .read_text(&pkg_path)
            .ok()
            .and_then(|s| serde_json::from_str::<Value>(&s).ok())
            .and_then(|v| v.get("version").and_then(Value::as_str).map(String::from));

        if have.as_deref() != Some(want_ver.as_str()) {
            out.push(StaleDep {
                name,
                want: want_ver,
                have,
            });
        }
    }
    Ok(out)
}

fn lockfile_match(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "deps/lockfile-match";
    match stale_deps(repo) {
        Ok(stale) => stale
            .into_iter()
            .map(|d| {
                let got = match d.have {
                    Some(v) => format!("{v} installed"),
                    None => "not installed".to_string(),
                };
                Problem::new(
                    ID,
                    "package-lock.json",
                    format!("{}: {got}, lock wants {}; run `npm install`", d.name, d.want),
                )
            })
            .collect(),
        Err(e) => vec![Problem::new(ID, "package-lock.json", e)],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::repo_check::MemRepo;

    fn tree(installed: &[(&str, &str)], lock: &str) -> MemRepo {
        let mut repo = MemRepo::new().with_file("package-lock.json", lock);
        for (name, ver) in installed {
            repo = repo.with_untracked(
                &format!("node_modules/{name}/package.json"),
                format!(r#"{{"name":"{name}","version":"{ver}"}}"#),
            );
        }
        repo
    }

    const BASE_LOCK: &str = r#"{
      "packages": {
        "": {
          "dependencies": { "a": "^1.0.0" },
          "devDependencies": { "b": "^2.0.0", "c": "^3.0.0" },
          "optionalDependencies": { "d": "^1.0.0" }
        },
        "node_modules/a": { "version": "1.2.0" },
        "node_modules/b": { "version": "2.0.4", "dev": true },
        "node_modules/c": { "version": "3.1.0", "dev": true },
        "node_modules/d": { "version": "1.0.0", "optional": true }
      }
    }"#;

    #[test]
    fn checkout_matching_lock_is_fine() {
        let repo = tree(&[("a", "1.2.0"), ("b", "2.0.4"), ("c", "3.1.0")], BASE_LOCK);
        assert_eq!(stale_deps(&repo).unwrap(), vec![]);
        assert!(lockfile_match(&repo).is_empty());
    }

    #[test]
    fn missing_and_older_dependency_are_both_named() {
        let repo = tree(&[("a", "1.2.0"), ("c", "3.0.0")], BASE_LOCK);
        assert_eq!(
            stale_deps(&repo).unwrap(),
            vec![
                StaleDep {
                    name: "b".into(),
                    want: "2.0.4".into(),
                    have: None,
                },
                StaleDep {
                    name: "c".into(),
                    want: "3.1.0".into(),
                    have: Some("3.0.0".into()),
                },
            ]
        );
        assert_eq!(lockfile_match(&repo).len(), 2);
    }

    #[test]
    fn local_npm_dependency_checked_against_linked_lockfile_record() {
        let linked_ok = r#"{
          "packages": {
            "": { "dependencies": { "a": "^1.0.0" }, "devDependencies": { "b": "^2.0.0", "c": "^3.0.0" } },
            "node_modules/a": { "link": true, "resolved": "vendor/a" },
            "vendor/a": { "version": "1.2.0" },
            "node_modules/b": { "version": "2.0.4", "dev": true },
            "node_modules/c": { "version": "3.1.0", "dev": true }
          }
        }"#;
        let repo = tree(&[("a", "1.2.0"), ("b", "2.0.4"), ("c", "3.1.0")], linked_ok);
        assert_eq!(stale_deps(&repo).unwrap(), vec![]);

        let linked_stale = linked_ok.replace(
            r#""vendor/a": { "version": "1.2.0" }"#,
            r#""vendor/a": { "version": "1.3.0" }"#,
        );
        let repo2 = tree(&[("a", "1.2.0"), ("b", "2.0.4"), ("c", "3.1.0")], &linked_stale);
        assert_eq!(
            stale_deps(&repo2).unwrap(),
            vec![StaleDep {
                name: "a".into(),
                want: "1.3.0".into(),
                have: Some("1.2.0".into()),
            }]
        );
    }
}
