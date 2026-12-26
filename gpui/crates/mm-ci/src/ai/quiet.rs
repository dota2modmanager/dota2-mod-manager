//! Quiet runner (`mm-ci quiet [--lines N] <command...>`): prints one line on success and only
//! error context + tail on failure, saving the full log to a temp file.
//!
//! Replaces `gpui/ai/q.mjs`.

use std::collections::{BTreeSet, HashSet};
use std::fs;
use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::Instant;

use regex::{Regex, RegexBuilder};

use crate::Out;

fn quote_arg(a: &str) -> String {
    let needs_quote = a
        .chars()
        .any(|c| mm_core::js::is_space(c) || matches!(c, '"' | '\'' | '&' | '|' | '<' | '>' | '^' | '(' | ')'));
    if needs_quote {
        let escaped = a.replace('\\', "\\\\").replace('"', "\\\"");
        format!("\"{escaped}\"")
    } else {
        a.to_string()
    }
}

pub fn format_command(argv: &[String]) -> String {
    if argv.len() == 1 {
        argv[0].clone()
    } else {
        argv.iter().map(|a| quote_arg(a)).collect::<Vec<_>>().join(" ")
    }
}

/// Filter failure output the same way `gpui/ai/q.mjs` does: strip ANSI colour codes, pick lines
/// matching error patterns with `[-2, +4]` context up to `max_lines`, append `--- tail ---` and
/// the last 15 lines, deduplicating while preserving first occurrence order.
pub fn filter_failure_body(raw_output: &str, max_lines: usize) -> String {
    static ANSI_RE: OnceLock<Regex> = OnceLock::new();
    static BAD_RE: OnceLock<Regex> = OnceLock::new();
    let ansi = ANSI_RE.get_or_init(|| Regex::new(r"\x1b\[[0-9;]*m").unwrap());
    let bad = BAD_RE.get_or_init(|| {
        RegexBuilder::new(
            r"(^not ok|✖|✗|\bFAIL|\bfail(ed|ure)?\b|\berror\b|error\[|panicked|assert|Expected|Received|warning: unused|TS\d{4}|^\s+at .*test)",
        )
        .case_insensitive(true)
        .build()
        .unwrap()
    });

    let clean = ansi.replace_all(raw_output, "");
    let lines = mm_core::js::lines(&clean);
    let mut keep: BTreeSet<usize> = BTreeSet::new();
    for (i, line) in lines.iter().enumerate() {
        if bad.is_match(line) {
            let start = i.saturating_sub(2);
            let end = (i + 4).min(lines.len().saturating_sub(1));
            for k in start..=end {
                keep.insert(k);
            }
        }
    }

    let picked = keep.into_iter().take(max_lines).map(|i| lines[i]);
    let tail_start = lines.len().saturating_sub(15);
    let tail = lines[tail_start..].iter().copied();

    let mut seen: HashSet<&str> = HashSet::new();
    let mut out: Vec<&str> = Vec::new();
    for line in picked.chain(std::iter::once("--- tail ---")).chain(tail) {
        if seen.insert(line) {
            out.push(line);
        }
    }
    out.join("\n")
}

fn spawn_shell(cmd: &str) -> std::io::Result<std::process::Child> {
    #[cfg(windows)]
    let mut command = {
        let mut c = Command::new(std::env::var("ComSpec").unwrap_or_else(|_| "cmd.exe".into()));
        c.args(["/d", "/s", "/c", cmd]);
        c
    };
    #[cfg(not(windows))]
    let mut command = {
        let mut c = Command::new("sh");
        c.args(["-c", cmd]);
        c
    };
    command
        .env("FORCE_COLOR", "0")
        .env("NO_COLOR", "1")
        .stdin(Stdio::inherit())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
}

fn make_log_path() -> Result<std::path::PathBuf, String> {
    let mut seed = [0u8; 6];
    let _ = getrandom::fill(&mut seed);
    let dir = std::env::temp_dir().join(format!("q-{}", crate::hex(&seed)));
    fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    Ok(dir.join("out.log"))
}

pub fn run(args: &[String], out: Out) -> Result<u8, String> {
    let mut max_lines: usize = 60;
    let rest = if args.first().is_some_and(|a| a == "--lines") {
        let n = args
            .get(1)
            .and_then(|s| s.parse::<usize>().ok())
            .filter(|&v| v > 0)
            .unwrap_or(60);
        max_lines = n;
        args.get(2..).unwrap_or_default()
    } else {
        args
    };

    if rest.is_empty() {
        eprintln!("usage: mm-ci quiet [--lines N] <command...>");
        return Ok(64);
    }

    let cmd = format_command(rest);
    let t0 = Instant::now();
    let mut child = spawn_shell(&cmd).map_err(|e| format!("failed to run command: {e}"))?;

    let buf = Arc::new(Mutex::new(Vec::<u8>::new()));
    let mut handles = Vec::new();
    if let Some(mut stdout) = child.stdout.take() {
        let b = Arc::clone(&buf);
        handles.push(thread::spawn(move || {
            let mut tmp = [0u8; 4096];
            while let Ok(n) = stdout.read(&mut tmp) {
                if n == 0 {
                    break;
                }
                if let Ok(mut guard) = b.lock() {
                    guard.extend_from_slice(&tmp[..n]);
                }
            }
        }));
    }
    if let Some(mut stderr) = child.stderr.take() {
        let b = Arc::clone(&buf);
        handles.push(thread::spawn(move || {
            let mut tmp = [0u8; 4096];
            while let Ok(n) = stderr.read(&mut tmp) {
                if n == 0 {
                    break;
                }
                if let Ok(mut guard) = b.lock() {
                    guard.extend_from_slice(&tmp[..n]);
                }
            }
        }));
    }

    let status = child.wait().map_err(|e| format!("wait failed: {e}"))?;
    for h in handles {
        let _ = h.join();
    }

    let secs = mm_core::js::to_fixed(t0.elapsed().as_secs_f64(), 1);
    let code = status.code().unwrap_or(1);
    if code == 0 {
        tell!(out, "OK {cmd} ({secs}s)");
        return Ok(0);
    }

    let raw_bytes = buf.lock().map(|g| g.clone()).unwrap_or_default();
    let raw_text = String::from_utf8_lossy(&raw_bytes);
    let body = filter_failure_body(&raw_text, max_lines);
    let log = make_log_path()?;
    fs::write(&log, &raw_bytes).map_err(|e| format!("{}: {e}", log.display()))?;
    tell!(out, "FAIL({code}) {cmd} ({secs}s), full log: {}\n{body}", log.display());
    Ok(code.clamp(1, 255) as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_errors_with_context_and_strips_ansi() {
        let sample = "\
line 0\n\
line 1\n\
\x1b[31merror[E0308]: mismatched types\x1b[0m\n\
ctx 1\n\
ctx 2\n\
ctx 3\n\
ctx 4\n\
tail 1\n";
        let body = filter_failure_body(sample, 60);
        assert!(body.contains("error[E0308]: mismatched types"));
        assert!(!body.contains("\x1b[31m"));
        assert!(body.contains("line 0"));
        assert!(body.contains("--- tail ---"));
        assert!(body.contains("tail 1"));
    }

    #[test]
    fn quotes_multiple_args_like_q_mjs() {
        assert_eq!(format_command(&["echo hello world".into()]), "echo hello world");
        assert_eq!(
            format_command(&["cargo".into(), "test".into(), "a b".into()]),
            "cargo test \"a b\""
        );
    }

    #[test]
    fn runs_succeeding_and_failing_commands() {
        let mut ok_out = Vec::new();
        let code = run(&["echo ok".into()], &mut ok_out).unwrap();
        assert_eq!(code, 0);
        let text = String::from_utf8(ok_out).unwrap();
        assert!(text.starts_with("OK echo ok ("));

        let mut bad_out = Vec::new();
        let fail_cmd = if cfg!(windows) {
            "echo error: boom && exit 2"
        } else {
            "echo error: boom; exit 2"
        };
        let code2 = run(&[fail_cmd.into()], &mut bad_out).unwrap();
        assert_eq!(code2, 2);
        let text2 = String::from_utf8(bad_out).unwrap();
        assert!(text2.starts_with("FAIL(2) "));
        assert!(text2.contains("error: boom"));

        // Empty args returns exit code 64
        let mut empty_out = Vec::new();
        assert_eq!(run(&[], &mut empty_out).unwrap(), 64);
    }
}
