//! Makes the repository's labels match `.github/labels.json`.
//!
//! Missing labels are created, a changed colour or description is updated, and labels that exist
//! only on GitHub are reported and left in place, because an old issue may still carry one.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

use serde_json::{json, Value};

use crate::dota_watch::http::{Http, UreqHttp};
use crate::dota_watch::{env_non_empty, github_token};
use crate::sandbox::tree::{encode_uri_component, repo_root};
use crate::Out;

pub const DEFAULT_REPO: &str = "dota2modmanager/dota2-mod-manager";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Label {
    pub name: String,
    pub color: String,
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateLabel {
    pub from: String,
    pub name: String,
    pub color: String,
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub create: Vec<Label>,
    pub update: Vec<UpdateLabel>,
    pub extra: Vec<String>,
}

pub struct LabelsEnv {
    pub repo: String,
    pub token: String,
}

impl LabelsEnv {
    pub fn from_env() -> Self {
        Self {
            repo: env_non_empty("GITHUB_REPOSITORY").unwrap_or_else(|| DEFAULT_REPO.into()),
            token: github_token(),
        }
    }
}

fn parse_label(val: &Value) -> Result<Label, String> {
    let name = val
        .get("name")
        .and_then(Value::as_str)
        .ok_or_else(|| "label entry missing string name".to_string())?;
    let color = val
        .get("color")
        .and_then(Value::as_str)
        .ok_or_else(|| format!("label {name}: missing string color"))?;
    let description = val
        .get("description")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    Ok(Label {
        name: name.to_string(),
        color: color.to_string(),
        description,
    })
}

pub fn desired_labels(root: &Path) -> Result<Vec<Label>, String> {
    let path = root.join(".github").join("labels.json");
    let raw = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let parsed: Value =
        serde_json::from_str(&raw).map_err(|e| format!("{}: {e}", path.display()))?;
    let arr = parsed
        .get("labels")
        .and_then(Value::as_array)
        .ok_or_else(|| format!("{}: missing labels array", path.display()))?;
    arr.iter().map(parse_label).collect()
}

/// What has to change for `current` to match `desired`. Names compare without regard to case, as
/// on GitHub. Extra labels are reported and never deleted.
pub fn plan(current: &[Label], desired: &[Label]) -> Plan {
    let have: HashMap<String, &Label> =
        current.iter().map(|l| (l.name.to_lowercase(), l)).collect();
    let want: HashSet<String> = desired.iter().map(|l| l.name.to_lowercase()).collect();

    let mut create = Vec::new();
    let mut update = Vec::new();
    for d in desired {
        match have.get(&d.name.to_lowercase()) {
            None => create.push(d.clone()),
            Some(c) => {
                if c.name != d.name
                    || c.color.to_lowercase() != d.color.to_lowercase()
                    || c.description != d.description
                {
                    update.push(UpdateLabel {
                        from: c.name.clone(),
                        name: d.name.clone(),
                        color: d.color.clone(),
                        description: d.description.clone(),
                    });
                }
            }
        }
    }
    let extra = current
        .iter()
        .filter(|l| !want.contains(&l.name.to_lowercase()))
        .map(|l| l.name.clone())
        .collect();

    Plan {
        create,
        update,
        extra,
    }
}

/// First `max_units` UTF-16 code units of `s`, matching JS `String.prototype.slice(0, max_units)`.
fn slice_utf16(s: &str, max_units: usize) -> String {
    let mut out = String::new();
    let mut units = 0;
    for ch in s.chars() {
        let len = ch.len_utf16();
        if units + len > max_units {
            break;
        }
        out.push(ch);
        units += len;
    }
    out
}

fn api(
    http: &dyn Http,
    pathname: &str,
    method: &str,
    body: Option<&Value>,
    token: &str,
) -> Result<Value, String> {
    let url = format!("https://api.github.com/{pathname}");
    let what = format!("{method} {pathname}");
    let auth = format!("Bearer {token}");
    let mut headers = vec![
        ("Accept", "application/vnd.github+json"),
        ("User-Agent", "dota2-mod-manager-labels"),
        ("Authorization", auth.as_str()),
    ];
    let payload = body
        .map(|b| serde_json::to_vec(b).map_err(|e| format!("{what}: {e}")))
        .transpose()?;
    if payload.is_some() {
        headers.push(("Content-Type", "application/json"));
    }

    let res = http.request(&what, method, &url, &headers, payload.as_deref())?;
    if !res.ok() {
        let text = String::from_utf8_lossy(&res.body);
        return Err(format!(
            "{method} {pathname}: HTTP {} {}",
            res.status,
            slice_utf16(&text, 160)
        ));
    }
    res.json()
}

pub fn run_with(
    http: &dyn Http,
    root: &Path,
    env: &LabelsEnv,
    args: &[String],
    out: Out,
) -> Result<u8, String> {
    let dry = args.iter().any(|a| a == "--dry");
    let mut current: Vec<Label> = Vec::new();
    for page in 1..=5 {
        let pathname = format!("repos/{}/labels?per_page=100&page={page}", env.repo);
        let reply = api(http, &pathname, "GET", None, &env.token)?;
        let batch = reply
            .as_array()
            .ok_or_else(|| format!("GET {pathname}: expected JSON array"))?;
        for item in batch {
            current.push(parse_label(item)?);
        }
        if batch.len() < 100 {
            break;
        }
    }

    let desired = desired_labels(root)?;
    let p = plan(&current, &desired);

    for l in &p.create {
        tell!(out, "create  {}", l.name);
        if !dry {
            let body = json!({
                "name": l.name,
                "color": l.color,
                "description": l.description,
            });
            api(
                http,
                &format!("repos/{}/labels", env.repo),
                "POST",
                Some(&body),
                &env.token,
            )?;
        }
    }

    for l in &p.update {
        let arrow = if l.from != l.name {
            format!(" -> {}", l.name)
        } else {
            String::new()
        };
        tell!(out, "update  {}{arrow}", l.from);
        if !dry {
            let body = json!({
                "new_name": l.name,
                "color": l.color,
                "description": l.description,
            });
            api(
                http,
                &format!(
                    "repos/{}/labels/{}",
                    env.repo,
                    encode_uri_component(&l.from)
                ),
                "PATCH",
                Some(&body),
                &env.token,
            )?;
        }
    }

    for name in &p.extra {
        tell!(out, "only on GitHub, left alone: {name}");
    }
    tell!(
        out,
        "{} created, {} updated, {} not in the file{}",
        p.create.len(),
        p.update.len(),
        p.extra.len(),
        if dry { " (dry run)" } else { "" }
    );
    Ok(0)
}

pub fn run(args: &[String], out: Out) -> Result<u8, String> {
    let root = repo_root()?;
    let http = UreqHttp::new();
    let env = LabelsEnv::from_env();
    run_with(&http, &root, &env, args, out)
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    use serde_json::{json, Value};

    use super::*;
    use crate::dota_watch::http::Response;

    static SEQ: AtomicU64 = AtomicU64::new(0);

    struct TempGuard(PathBuf);
    impl Drop for TempGuard {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn temp_repo(labels: &Value) -> TempGuard {
        let id = SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("mm-ci-labels-{}-{id}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join(".github")).unwrap();
        fs::write(
            dir.join(".github").join("labels.json"),
            serde_json::to_string(labels).unwrap(),
        )
        .unwrap();
        TempGuard(dir)
    }

    #[derive(Debug, Clone)]
    struct Call {
        method: String,
        url: String,
        headers: Vec<(String, String)>,
        body: Option<Value>,
    }

    struct MockHttp {
        routes: HashMap<(String, String), Response>,
        calls: RefCell<Vec<Call>>,
    }

    impl MockHttp {
        fn new() -> Self {
            Self {
                routes: HashMap::new(),
                calls: RefCell::new(Vec::new()),
            }
        }

        fn on_json(&mut self, method: &str, url: &str, status: u16, body: &Value) {
            self.routes.insert(
                (method.into(), url.into()),
                Response {
                    status,
                    body: serde_json::to_vec(body).unwrap(),
                },
            );
        }

        fn on_text(&mut self, method: &str, url: &str, status: u16, body: &str) {
            self.routes.insert(
                (method.into(), url.into()),
                Response {
                    status,
                    body: body.as_bytes().to_vec(),
                },
            );
        }
    }

    impl Http for MockHttp {
        fn request(
            &self,
            what: &str,
            method: &str,
            url: &str,
            headers: &[(&str, &str)],
            body: Option<&[u8]>,
        ) -> Result<Response, String> {
            self.calls.borrow_mut().push(Call {
                method: method.into(),
                url: url.into(),
                headers: headers
                    .iter()
                    .map(|(k, v)| ((*k).into(), (*v).into()))
                    .collect(),
                body: body.and_then(|b| serde_json::from_slice(b).ok()),
            });
            self.routes
                .get(&(method.into(), url.into()))
                .cloned()
                .ok_or_else(|| format!("unexpected call: {what}"))
        }
    }

    fn lbl(name: &str, color: &str, description: &str) -> Label {
        Label {
            name: name.into(),
            color: color.into(),
            description: description.into(),
        }
    }

    #[test]
    fn syncing_creates_missing_updates_differing_and_deletes_nothing() {
        let current = vec![
            lbl("bug", "d73a4a", "Something does not work as it should"),
            lbl("Enhancement", "a2eeef", "old words"),
            lbl("something old", "000000", ""),
        ];
        let desired = vec![
            lbl("bug", "d73a4a", "Something does not work as it should"),
            lbl("enhancement", "a2eeef", "A new feature or an improvement"),
            lbl(
                "regression",
                "b60205",
                "Worked in an earlier release and stopped",
            ),
        ];
        let r = plan(&current, &desired);
        assert_eq!(
            r.create.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(),
            vec!["regression"]
        );
        assert_eq!(
            r.update
                .iter()
                .map(|l| (l.from.as_str(), l.name.as_str()))
                .collect::<Vec<_>>(),
            vec![("Enhancement", "enhancement")]
        );
        assert_eq!(r.extra, vec!["something old"]);
    }

    #[test]
    fn color_comparison_is_case_insensitive() {
        let current = vec![lbl("bug", "D73A4A", "desc")];
        let desired = vec![lbl("bug", "d73a4a", "desc")];
        let r = plan(&current, &desired);
        assert!(r.create.is_empty());
        assert!(r.update.is_empty());
        assert!(r.extra.is_empty());
    }

    #[test]
    fn run_sends_exact_requests_in_order_and_never_deletes() {
        let repo = temp_repo(&json!({
            "labels": [
                { "name": "bug", "color": "d73a4a", "description": "Broken" },
                { "name": "area: ci", "color": "c5def5", "description": "Workflows" },
                { "name": "regression", "color": "b60205", "description": "Stopped working" }
            ]
        }));
        let mut http = MockHttp::new();
        http.on_json(
            "GET",
            "https://api.github.com/repos/o/r/labels?per_page=100&page=1",
            200,
            &json!([
                { "name": "bug", "color": "d73a4a", "description": "Broken" },
                { "name": "Area: CI", "color": "c5def5", "description": null },
                { "name": "legacy", "color": "000000", "description": null }
            ]),
        );
        http.on_json(
            "POST",
            "https://api.github.com/repos/o/r/labels",
            201,
            &json!({}),
        );
        http.on_json(
            "PATCH",
            "https://api.github.com/repos/o/r/labels/Area%3A%20CI",
            200,
            &json!({}),
        );

        let env = LabelsEnv {
            repo: "o/r".into(),
            token: "secret-tok".into(),
        };

        // Dry run makes only GETs.
        let mut dry_out = Vec::new();
        assert_eq!(
            run_with(&http, &repo.0, &env, &["--dry".into()], &mut dry_out).unwrap(),
            0
        );
        assert_eq!(http.calls.borrow().len(), 1);
        assert_eq!(
            String::from_utf8(dry_out).unwrap(),
            concat!(
                "create  regression\n",
                "update  Area: CI -> area: ci\n",
                "only on GitHub, left alone: legacy\n",
                "1 created, 1 updated, 1 not in the file (dry run)\n"
            )
        );

        // Apply sends GET, then POST, then PATCH, and no DELETE.
        http.calls.borrow_mut().clear();
        let mut out = Vec::new();
        assert_eq!(run_with(&http, &repo.0, &env, &[], &mut out).unwrap(), 0);
        let calls = http.calls.borrow();
        let summary: Vec<(&str, &str)> = calls
            .iter()
            .map(|c| (c.method.as_str(), c.url.as_str()))
            .collect();
        assert_eq!(
            summary,
            vec![
                (
                    "GET",
                    "https://api.github.com/repos/o/r/labels?per_page=100&page=1"
                ),
                ("POST", "https://api.github.com/repos/o/r/labels"),
                (
                    "PATCH",
                    "https://api.github.com/repos/o/r/labels/Area%3A%20CI"
                ),
            ]
        );
        assert_eq!(
            calls[1].body,
            Some(json!({
                "name": "regression",
                "color": "b60205",
                "description": "Stopped working"
            }))
        );
        assert_eq!(
            calls[2].body,
            Some(json!({
                "new_name": "area: ci",
                "color": "c5def5",
                "description": "Workflows"
            }))
        );
        assert!(calls[0]
            .headers
            .iter()
            .any(|(k, v)| k == "Authorization" && v == "Bearer secret-tok"));
        assert!(calls[1]
            .headers
            .iter()
            .any(|(k, v)| k == "Content-Type" && v == "application/json"));
        assert_eq!(
            String::from_utf8(out).unwrap(),
            concat!(
                "create  regression\n",
                "update  Area: CI -> area: ci\n",
                "only on GitHub, left alone: legacy\n",
                "1 created, 1 updated, 1 not in the file\n"
            )
        );
    }

    #[test]
    fn pagination_fetches_next_page_when_full_and_errors_never_leak_token() {
        let repo = temp_repo(&json!({ "labels": [] }));
        let mut http = MockHttp::new();
        let full_page: Vec<Value> = (0..100)
            .map(|i| json!({ "name": format!("l{i}"), "color": "000000", "description": "" }))
            .collect();
        http.on_json(
            "GET",
            "https://api.github.com/repos/o/r/labels?per_page=100&page=1",
            200,
            &Value::Array(full_page),
        );
        http.on_text(
            "GET",
            "https://api.github.com/repos/o/r/labels?per_page=100&page=2",
            403,
            "rate limit exceeded",
        );

        let env = LabelsEnv {
            repo: "o/r".into(),
            token: "super-secret-token-value".into(),
        };
        let mut out = Vec::new();
        let err = run_with(&http, &repo.0, &env, &["--dry".into()], &mut out).unwrap_err();
        assert_eq!(
            err,
            "GET repos/o/r/labels?per_page=100&page=2: HTTP 403 rate limit exceeded"
        );
        assert!(!err.contains("super-secret-token-value"));
    }
}
