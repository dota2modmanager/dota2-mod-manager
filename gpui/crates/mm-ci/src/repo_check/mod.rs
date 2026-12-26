//! Repository-wide checks (`mm-ci repo-check`): holds documents, changelogs, build cache keys,
//! hardening, test-suite integrity, incident write-ups, labels, signed configs, uninstaller flags,
//! error-help anchors and node_modules lockfile state to the repository as it stands.

#[cfg(test)]
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::js::format_iso_utc;
use crate::repo::repo_root;
use crate::Out;

mod config_files;
mod deps_check;
mod doc_facts;
mod docs_current;
mod error_help;
mod incidents;
mod labels;
mod program_hardening;
mod program_inputs;
mod release_contract;
mod suite_integrity;
mod uninstall_flags;
mod workflows;

/// One broken invariant reported by a rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub rule: &'static str,
    pub file: String,
    pub message: String,
}

impl Problem {
    pub fn new(rule: &'static str, file: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            rule,
            file: file.into(),
            message: message.into(),
        }
    }

    pub fn line(&self) -> String {
        let flat = self.message.replace('\r', "").replace('\n', " ");
        format!("[{}] {}: {}", self.rule, self.file, flat.trim())
    }
}

/// Immediate entry of a directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirEntry {
    pub name: String,
    pub is_dir: bool,
}

/// One repository check rule.
#[derive(Clone, Copy)]
pub struct Rule {
    pub id: &'static str,
    pub run: fn(&dyn Repo) -> Vec<Problem>,
}

/// Read-only view of the repository, backed by the working tree or an in-memory map in tests.
pub trait Repo {
    fn read_bytes(&self, rel: &str) -> Result<Vec<u8>, String>;

    fn read_text(&self, rel: &str) -> Result<String, String> {
        let bytes = self.read_bytes(rel)?;
        String::from_utf8(bytes).map_err(|e| format!("{rel}: invalid UTF-8 ({e})"))
    }

    fn read_lf(&self, rel: &str) -> Result<String, String> {
        Ok(self.read_text(rel)?.replace("\r\n", "\n"))
    }

    fn exists(&self, rel: &str) -> bool;

    fn list_dir(&self, rel: &str) -> Result<Vec<DirEntry>, String>;

    /// Tracked + untracked non-ignored repository files, forward-slash relative paths, sorted.
    fn tracked_files(&self) -> Result<Vec<String>, String>;

    /// Walk all files and directories under `rel` (skipping `skip_dirs`), returning forward-slash
    /// relative paths (`dir/` with trailing slash for directories, `file` for files).
    fn walk(&self, rel: &str, skip_dirs: &[&str]) -> Result<Vec<String>, String> {
        let mut out = Vec::new();
        walk_inner(self, rel, skip_dirs, &mut out)?;
        Ok(out)
    }

    /// Current UTC date as `YYYY-MM-DD`.
    fn today_ymd(&self) -> String;
}

fn walk_inner<R: Repo + ?Sized>(repo: &R, dir: &str, skip_dirs: &[&str], out: &mut Vec<String>) -> Result<(), String> {
    let entries = repo.list_dir(dir)?;
    for entry in entries {
        if entry.is_dir && skip_dirs.contains(&entry.name.as_str()) {
            continue;
        }
        let rel = if dir.is_empty() {
            entry.name.clone()
        } else {
            format!("{dir}/{}", entry.name)
        };
        if entry.is_dir {
            out.push(format!("{rel}/"));
            walk_inner(repo, &rel, skip_dirs, out)?;
        } else {
            out.push(rel);
        }
    }
    Ok(())
}

/// Normalize a POSIX-style relative path, resolving `.` and `..`. Returns `None` if it escapes root.
pub fn normalize_rel(path: &str) -> Option<String> {
    let norm = path.replace('\\', "/");
    let mut parts: Vec<&str> = Vec::new();
    for seg in norm.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            s => parts.push(s),
        }
    }
    Some(parts.join("/"))
}

/// Join a POSIX-style directory and relative segment and normalize.
pub fn join_rel(dir: &str, rel: &str) -> Option<String> {
    if dir.is_empty() {
        normalize_rel(rel)
    } else {
        normalize_rel(&format!("{dir}/{rel}"))
    }
}

/// POSIX parent directory (`""` for top-level files).
pub fn dirname(rel: &str) -> &str {
    match rel.rfind('/') {
        Some(i) => &rel[..i],
        None => "",
    }
}

/// POSIX file name.
pub fn basename(rel: &str) -> &str {
    match rel.rfind('/') {
        Some(i) => &rel[i + 1..],
        None => rel,
    }
}

/// Glob match where `*` matches any sequence of characters (or any non-`/` when `cross_slash` is false).
pub fn wildcard_match(pattern: &str, text: &str, cross_slash: bool) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let mut star_pi: Option<usize> = None;
    let mut star_ti: usize = 0;

    while ti < t.len() {
        if pi < p.len() && p[pi] == '*' {
            star_pi = Some(pi);
            pi += 1;
            star_ti = ti;
        } else if pi < p.len() && p[pi] == t[ti] {
            pi += 1;
            ti += 1;
        } else if let Some(sp) = star_pi {
            if !cross_slash && t[star_ti] == '/' {
                return false;
            }
            star_ti += 1;
            ti = star_ti;
            pi = sp + 1;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

/// Prefix wildcard match for CODEOWNERS patterns: `*` matches `[^/]*`, pattern is anchored at start.
pub fn codeowners_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.trim_start_matches('/').chars().collect();
    let t: Vec<char> = text.chars().collect();
    fn rec(p: &[char], t: &[char]) -> bool {
        if p.is_empty() {
            return true;
        }
        if p[0] == '*' {
            for k in 0..=t.len() {
                if k > 0 && t[k - 1] == '/' {
                    break;
                }
                if rec(&p[1..], &t[k..]) {
                    return true;
                }
            }
            return false;
        }
        !t.is_empty() && p[0] == t[0] && rec(&p[1..], &t[1..])
    }
    rec(&p, &t)
}

/// Whether `s` is `YYYY-MM-DD` (4 digits, `-`, 2 digits, `-`, 2 digits).
pub fn is_ymd(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 10
        && b[0..4].iter().all(u8::is_ascii_digit)
        && b[4] == b'-'
        && b[5..7].iter().all(u8::is_ascii_digit)
        && b[7] == b'-'
        && b[8..10].iter().all(u8::is_ascii_digit)
}

/// Repository backed by the real filesystem.
pub struct FsRepo {
    root: PathBuf,
    tracked: OnceLock<Result<Vec<String>, String>>,
}

impl FsRepo {
    pub fn new(root: PathBuf) -> Self {
        Self {
            root,
            tracked: OnceLock::new(),
        }
    }

    fn resolve(&self, rel: &str) -> PathBuf {
        let trimmed = rel.trim_start_matches('/');
        if trimmed.is_empty() {
            self.root.clone()
        } else {
            self.root.join(trimmed)
        }
    }
}

impl Repo for FsRepo {
    fn read_bytes(&self, rel: &str) -> Result<Vec<u8>, String> {
        let full = self.resolve(rel);
        fs::read(&full).map_err(|e| format!("{rel}: {e}"))
    }

    fn exists(&self, rel: &str) -> bool {
        let Some(norm) = normalize_rel(rel) else {
            return false;
        };
        self.resolve(&norm).exists()
    }

    fn list_dir(&self, rel: &str) -> Result<Vec<DirEntry>, String> {
        let full = self.resolve(rel);
        let rd = fs::read_dir(&full).map_err(|e| {
            let label = if rel.is_empty() { "." } else { rel };
            format!("{label}: {e}")
        })?;
        let mut entries = Vec::new();
        for item in rd {
            let item = item.map_err(|e| format!("{rel}: {e}"))?;
            let name = item.file_name().to_string_lossy().into_owned();
            let ft = item.file_type().map_err(|e| format!("{rel}/{name}: {e}"))?;
            entries.push(DirEntry {
                name,
                is_dir: ft.is_dir(),
            });
        }
        entries.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(entries)
    }

    fn tracked_files(&self) -> Result<Vec<String>, String> {
        self.tracked
            .get_or_init(|| {
                let output = Command::new("git")
                    .args(["ls-files", "-co", "--exclude-standard", "-z"])
                    .current_dir(&self.root)
                    .output()
                    .map_err(|e| format!("git ls-files: {e}"))?;
                if !output.status.success() {
                    let stderr = String::from_utf8_lossy(&output.stderr);
                    return Err(format!("git ls-files failed: {}", stderr.trim()));
                }
                let raw = String::from_utf8_lossy(&output.stdout);
                let mut files: Vec<String> = raw
                    .split('\0')
                    .filter(|s| !s.is_empty())
                    .map(|s| s.replace('\\', "/"))
                    .collect();
                files.sort();
                Ok(files)
            })
            .clone()
    }

    fn today_ymd(&self) -> String {
        let ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        format_iso_utc(ms)[..10].to_string()
    }
}

/// Every repository rule, in stable execution order.
pub fn all_rules() -> Vec<Rule> {
    let mut rules = Vec::new();
    rules.extend(docs_current::rules());
    rules.extend(release_contract::rules());
    rules.extend(program_inputs::rules());
    rules.extend(program_hardening::rules());
    rules.extend(suite_integrity::rules());
    rules.extend(incidents::rules());
    rules.extend(doc_facts::rules());
    rules.extend(labels::rules());
    rules.extend(config_files::rules());
    rules.extend(uninstall_flags::rules());
    rules.extend(error_help::rules());
    rules.extend(deps_check::rules());
    rules.extend(workflows::rules());
    rules
}

/// Run every rule against `repo`. Prints one line per broken rule and exits 1, or a one-line
/// count and exits 0 when everything passes.
pub fn run_with(repo: &dyn Repo, out: Out) -> Result<u8, String> {
    let rules = all_rules();
    let mut problems = Vec::new();
    for rule in &rules {
        problems.extend((rule.run)(repo));
    }
    if problems.is_empty() {
        tell!(out, "repo-check: {} rules ok", rules.len());
        Ok(0)
    } else {
        for p in &problems {
            tell!(out, "{}", p.line());
        }
        Ok(1)
    }
}

pub fn run(_args: &[String], out: Out) -> Result<u8, String> {
    let root = repo_root()?;
    let repo = FsRepo::new(root);
    run_with(&repo, out)
}

#[cfg(test)]
pub(crate) struct MemRepo {
    files: BTreeMap<String, Vec<u8>>,
    untracked: BTreeMap<String, Vec<u8>>,
    dirs: BTreeSet<String>,
    today: String,
}

#[cfg(test)]
impl MemRepo {
    pub fn new() -> Self {
        Self {
            files: BTreeMap::new(),
            untracked: BTreeMap::new(),
            dirs: BTreeSet::new(),
            today: "2026-12-26".to_string(),
        }
    }

    pub fn with_file(mut self, rel: &str, content: impl Into<Vec<u8>>) -> Self {
        self.set_file(rel, content);
        self
    }

    pub fn set_file(&mut self, rel: &str, content: impl Into<Vec<u8>>) {
        let key = rel.trim_start_matches('/').replace('\\', "/");
        self.files.insert(key, content.into());
    }

    pub fn with_untracked(mut self, rel: &str, content: impl Into<Vec<u8>>) -> Self {
        let key = rel.trim_start_matches('/').replace('\\', "/");
        self.untracked.insert(key, content.into());
        self
    }

    pub fn with_dir(mut self, rel: &str) -> Self {
        let key = rel.trim_matches('/').replace('\\', "/");
        if !key.is_empty() {
            self.dirs.insert(key);
        }
        self
    }

    pub fn with_today(mut self, ymd: &str) -> Self {
        self.today = ymd.to_string();
        self
    }

    fn all_paths(&self) -> impl Iterator<Item = &str> {
        self.files.keys().chain(self.untracked.keys()).map(String::as_str)
    }
}

#[cfg(test)]
impl Repo for MemRepo {
    fn read_bytes(&self, rel: &str) -> Result<Vec<u8>, String> {
        let key = rel.trim_start_matches('/').replace('\\', "/");
        self.files
            .get(&key)
            .or_else(|| self.untracked.get(&key))
            .cloned()
            .ok_or_else(|| format!("{key}: not found"))
    }

    fn exists(&self, rel: &str) -> bool {
        let Some(key) = normalize_rel(rel) else {
            return false;
        };
        if key.is_empty() {
            return true;
        }
        if self.files.contains_key(&key) || self.untracked.contains_key(&key) || self.dirs.contains(&key) {
            return true;
        }
        let prefix = format!("{key}/");
        self.all_paths().any(|p| p.starts_with(&prefix)) || self.dirs.iter().any(|d| d.starts_with(&prefix))
    }

    fn list_dir(&self, rel: &str) -> Result<Vec<DirEntry>, String> {
        let dir = rel.trim_matches('/').replace('\\', "/");
        let prefix = if dir.is_empty() {
            String::new()
        } else {
            format!("{dir}/")
        };
        let mut entries: BTreeMap<String, bool> = BTreeMap::new();
        let mut dir_exists = dir.is_empty() || self.dirs.contains(&dir);

        for path in self.all_paths() {
            let Some(rest) = path.strip_prefix(&prefix) else {
                continue;
            };
            dir_exists = true;
            if let Some((head, _)) = rest.split_once('/') {
                entries.insert(head.to_string(), true);
            } else if !rest.is_empty() {
                entries.entry(rest.to_string()).or_insert(false);
            }
        }
        for d in &self.dirs {
            let Some(rest) = d.strip_prefix(&prefix) else {
                continue;
            };
            dir_exists = true;
            let head = rest.split('/').next().unwrap_or(rest);
            if !head.is_empty() {
                entries.insert(head.to_string(), true);
            }
        }
        if !dir_exists {
            return Err(format!("{dir}: directory not found"));
        }
        Ok(entries
            .into_iter()
            .map(|(name, is_dir)| DirEntry { name, is_dir })
            .collect())
    }

    fn tracked_files(&self) -> Result<Vec<String>, String> {
        Ok(self.files.keys().cloned().collect())
    }

    fn today_ymd(&self) -> String {
        self.today.clone()
    }
}
