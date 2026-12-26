//! `mm-ci pr-test-rule`: enforces that a pull request describing a fix either modifies a test
//! or carries `No-Test-Because: <reason>`.

pub mod rule;
#[cfg(test)]
mod tests;

use std::process::{Command, Stdio};

use crate::Out;
use rule::{changed_lines, inside_rust_tests, judge, JudgeInput};

pub struct PrRuleEnv {
    pub base: String,
    pub head: String,
    pub title: String,
    pub body: String,
    pub labels: String,
    pub author: String,
}

impl PrRuleEnv {
    pub fn from_env() -> Self {
        let get = |k: &str| std::env::var(k).unwrap_or_default();
        Self {
            base: get("BASE"),
            head: get("HEAD"),
            title: get("TITLE"),
            body: get("BODY"),
            labels: get("LABELS"),
            author: get("AUTHOR"),
        }
    }
}

pub trait Git {
    fn run(&self, args: &[&str]) -> Result<String, String>;
}

pub struct RealGit;

impl Git for RealGit {
    fn run(&self, args: &[&str]) -> Result<String, String> {
        let output = Command::new("git")
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .output()
            .map_err(|e| format!("git {}: {e}", args.first().copied().unwrap_or("")))?;
        if !output.status.success() {
            return Err(format!(
                "git {} exited with {}",
                args.join(" "),
                output.status
            ));
        }
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    }
}

pub fn run_with(git: &dyn Git, env: &PrRuleEnv, out: Out, err: Out) -> Result<u8, String> {
    if env.base.is_empty() || env.head.is_empty() {
        let _ = writeln!(
            err,
            "BASE and HEAD must be the pull request base and head commits"
        );
        return Ok(64);
    }

    let log_range = format!("{}..{}", env.base, env.head);
    let diff_range = format!("{}...{}", env.base, env.head);

    let log_raw = git.run(&["log", "--format=%B%x00", &log_range])?;
    let commits: Vec<String> = log_raw
        .split('\0')
        .map(|m| m.trim().to_string())
        .filter(|m| !m.is_empty())
        .collect();

    let files_raw = git.run(&["diff", "--name-only", &diff_range])?;
    let files: Vec<String> = files_raw
        .split('\n')
        .map(|f| f.trim().to_string())
        .filter(|f| !f.is_empty())
        .collect();

    let mut rust_tests = Vec::new();
    for f in &files {
        if !(f.starts_with("gpui/") && f.ends_with(".rs")) {
            continue;
        }
        let spec = format!("{}:{f}", env.head);
        // `git show` fails when the pull request deleted the file; that is not a test change.
        let Ok(source) = git.run(&["show", &spec]) else {
            continue;
        };
        let diff = git.run(&["diff", "-U0", &diff_range, "--", f])?;
        if inside_rust_tests(&source, &changed_lines(&diff)) {
            rust_tests.push(f.clone());
        }
    }

    let labels: Vec<String> = env
        .labels
        .split(',')
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect();

    let verdict = judge(&JudgeInput {
        title: env.title.clone(),
        body: env.body.clone(),
        labels,
        author: env.author.clone(),
        commits,
        files,
        rust_tests,
    });
    if verdict.ok {
        tell!(out, "ok: {}", verdict.reason);
        Ok(0)
    } else {
        let _ = writeln!(err, "::error::{}", verdict.reason);
        Ok(1)
    }
}

pub fn run(_args: &[String], out: Out) -> Result<u8, String> {
    let env = PrRuleEnv::from_env();
    run_with(&RealGit, &env, out, &mut std::io::stderr())
}
