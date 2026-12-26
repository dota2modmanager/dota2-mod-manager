//! Headless coding-agent worktree runner (`mm-ci worker run|clean <name> ...`).
//!
//! Replaces `gpui/ai/worker/run.mjs`. `worker clean` runs the exact git worktree removal sequence
//! (`worktree remove --force`, `worktree prune`, optional `branch -D`) and never recursively
//! deletes through a junction or symlink.

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use crate::js::{format_iso_utc, now_utc_ms};
use crate::repo::repo_root;
use crate::Out;

fn git(args: &[&str], cwd: &Path) -> Result<String, String> {
    let out = Command::new("git")
        .args(args)
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| format!("git {}: {e}", args.join(" ")))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    } else {
        let stderr = String::from_utf8_lossy(&out.stderr);
        if !stderr.trim().is_empty() {
            Err(stderr.into_owned())
        } else {
            Err(format!("git {} exited with {:?}", args.join(" "), out.status.code()))
        }
    }
}

#[derive(Debug, Default)]
struct ParsedArgs {
    cmd: Option<String>,
    name: Option<String>,
    base: String,
    timeout_min: f64,
    drop_branch: bool,
}

fn parse_args(args: &[String]) -> ParsedArgs {
    let mut argv = args.to_vec();
    let mut take_flag = |flag: &str| -> Option<String> {
        let pos = argv.iter().position(|a| a == flag)?;
        let val = argv.get(pos + 1).cloned();
        let end = (pos + 2).min(argv.len());
        argv.drain(pos..end);
        val
    };
    let base = take_flag("--base").unwrap_or_else(|| "main".into());
    let timeout_min = take_flag("--timeout")
        .and_then(|s| s.parse::<f64>().ok())
        .unwrap_or(90.0);
    let drop_branch = if let Some(pos) = argv.iter().position(|a| a == "--branch") {
        argv.remove(pos);
        true
    } else {
        false
    };
    ParsedArgs {
        cmd: argv.first().cloned(),
        name: argv.get(1).cloned(),
        base,
        timeout_min,
        drop_branch,
    }
}

/// Remove a worker's worktree without ever recursing through junctions or symlinks:
/// 1. `git worktree remove --force <dir>` (never `fs::remove_dir_all`)
/// 2. `git worktree prune`
/// 3. if `drop_branch`: `git branch -D <branch>`
pub fn clean_worktree_with<G>(
    root: &Path,
    dir: &Path,
    branch: &str,
    drop_branch: bool,
    mut run_git: G,
    out: Out,
) -> Result<u8, String>
where
    G: FnMut(&[&str], &Path) -> Result<String, String>,
{
    let dir_str = dir.to_string_lossy().into_owned();
    if let Err(err) = run_git(&["worktree", "remove", "--force", &dir_str], root) {
        eprintln!("{err}");
    }
    run_git(&["worktree", "prune"], root)?;
    if drop_branch {
        let _ = run_git(&["branch", "-D", branch], root);
    }
    tell!(out, "cleaned {}", dir.display());
    Ok(0)
}

pub fn clean_worktree(root: &Path, dir: &Path, branch: &str, drop_branch: bool, out: Out) -> Result<u8, String> {
    clean_worktree_with(root, dir, branch, drop_branch, git, out)
}

fn spawn_worker_shell(cmd: &str, cwd: &Path) -> std::io::Result<std::process::Child> {
    super::shell(cmd)
        .current_dir(cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
}

struct RunOpts<'a> {
    root: &'a Path,
    here: &'a Path,
    dir: &'a Path,
    name: &'a str,
    base: &'a str,
    timeout_min: f64,
    worker_cmd: &'a str,
}

fn run_worker(opts: &RunOpts<'_>, out: Out) -> Result<u8, String> {
    let RunOpts {
        root,
        here,
        dir,
        name,
        base,
        timeout_min,
        worker_cmd,
    } = *opts;
    let tasks = here.join("tasks");
    let task = tasks.join(format!("{name}.md"));
    if !task.exists() {
        return Err(format!("No {}", task.display()));
    }
    if worker_cmd.trim().is_empty() {
        return Err("Set MM_WORKER_CMD to the agent command (see gpui/ai/README.md).".into());
    }

    let branch = format!("worker/{name}");
    let dir_str = dir.to_string_lossy().into_owned();
    if !dir.join(".git").exists() {
        git(&["worktree", "prune"], root)?;
        git(&["fetch", "-q", "origin", base], root)?;
        let exists = git(&["rev-parse", "--verify", "-q", &branch], root).is_ok();
        // --no-track: parallel runs otherwise fight over the lock on .git/config
        let origin_base = format!("origin/{base}");
        if exists {
            git(&["worktree", "add", "-q", &dir_str, &branch], root)?;
        } else {
            git(
                &[
                    "worktree",
                    "add",
                    "-q",
                    "--no-track",
                    "-b",
                    &branch,
                    &dir_str,
                    &origin_base,
                ],
                root,
            )?;
        }
    }

    let report_path = tasks.join(format!("{name}.out.md"));
    let rules =
        fs::read_to_string(here.join("RULES.md")).map_err(|e| format!("{}: {e}", here.join("RULES.md").display()))?;
    let task_text = fs::read_to_string(&task).map_err(|e| format!("{}: {e}", task.display()))?;
    let dir_slash = dir_str.replace('\\', "/");
    let out_slash = report_path.to_string_lossy().replace('\\', "/");
    let prompt = [
        rules,
        "---".into(),
        task_text,
        "---".into(),
        format!("You work in {dir_slash} on branch {branch}."),
        "Nobody answers questions: decide, and note doubts in the report.".into(),
        format!("When done: commit on {branch} (never push), then write the report to {out_slash}."),
        "If you cannot finish, still write the report: what is done and what blocks.".into(),
    ]
    .join("\n\n");

    fs::create_dir_all(&tasks).map_err(|e| format!("{}: {e}", tasks.display()))?;
    let log_path = tasks.join(format!("{name}.log"));
    let log_file = File::create(&log_path).map_err(|e| format!("{}: {e}", log_path.display()))?;
    let shared_log = Arc::new(Mutex::new(log_file));

    let t0 = Instant::now();
    eprintln!("[worker] {name} in {} ({branch})", dir.display());
    let mut child = spawn_worker_shell(worker_cmd, dir).map_err(|e| format!("spawn worker failed: {e}"))?;

    // on a thread of its own: an agent that talks before it has read everything would block both
    if let Some(mut stdin) = child.stdin.take() {
        thread::spawn(move || {
            let _ = stdin.write_all(prompt.as_bytes());
        });
    }

    let mut handles = Vec::new();
    if let Some(mut stdout) = child.stdout.take() {
        let lf = Arc::clone(&shared_log);
        handles.push(thread::spawn(move || {
            let mut tmp = [0u8; 4096];
            while let Ok(n) = stdout.read(&mut tmp) {
                if n == 0 {
                    break;
                }
                if let Ok(mut f) = lf.lock() {
                    let _ = f.write_all(&tmp[..n]);
                }
            }
        }));
    }
    if let Some(mut stderr) = child.stderr.take() {
        let lf = Arc::clone(&shared_log);
        handles.push(thread::spawn(move || {
            let mut tmp = [0u8; 4096];
            while let Ok(n) = stderr.read(&mut tmp) {
                if n == 0 {
                    break;
                }
                if let Ok(mut f) = lf.lock() {
                    let _ = f.write_all(&tmp[..n]);
                }
            }
        }));
    }

    let limit = Duration::from_secs_f64((timeout_min * 60.0).max(0.0));
    let exit_code: Option<i32> = loop {
        match child.try_wait() {
            Ok(Some(st)) => break st.code(),
            Ok(None) => {
                if t0.elapsed() >= limit {
                    eprintln!("[worker] timeout, stopping");
                    let _ = child.kill();
                    let st = child.wait().ok();
                    break st.and_then(|s| s.code());
                }
                thread::sleep(Duration::from_millis(100));
            }
            Err(e) => return Err(format!("worker wait failed: {e}")),
        }
    };

    // The log takes the rest of the output. A program the agent left behind holds the pipes open
    // for as long as it lives, so this waits a moment and not for the end of them.
    let until = Instant::now() + Duration::from_secs(2);
    while handles.iter().any(|h| !h.is_finished()) && Instant::now() < until {
        thread::sleep(Duration::from_millis(20));
    }

    let mins = mm_core::js::to_fixed(t0.elapsed().as_secs_f64() / 60.0, 1);
    let commits = git(&["log", "--oneline", &format!("origin/{base}..HEAD")], dir).unwrap_or_default();
    let stat = git(&["diff", "--stat", &format!("origin/{base}...HEAD")], dir)
        .ok()
        .and_then(|s| s.lines().last().map(str::to_string))
        .unwrap_or_default();

    let code_str = exit_code.map_or_else(|| "null".into(), |c| c.to_string());
    let usage_line = format!("{}\t{name}\t{code_str}\t{mins}\n", format_iso_utc(now_utc_ms()));
    let usage_path = tasks.join("usage.tsv");
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&usage_path) {
        let _ = f.write_all(usage_line.as_bytes());
    }

    tell!(out, "[worker] {name}: exit {code_str}, {mins} min");
    tell!(
        out,
        "commits:\n{}\ndiff: {}",
        if commits.is_empty() { "(none)" } else { &commits },
        if stat.is_empty() { "(none)" } else { &stat }
    );
    if report_path.exists() {
        let rep = fs::read_to_string(&report_path).map_err(|e| format!("{}: {e}", report_path.display()))?;
        tell!(out, "report:\n{rep}");
    } else {
        tell!(out, "NO REPORT: read tasks/<name>.log");
    }
    Ok(exit_code.unwrap_or(0).clamp(0, 255) as u8)
}

pub fn run(args: &[String], out: Out) -> Result<u8, String> {
    let parsed = parse_args(args);
    let root = repo_root()?;
    let here = root.join("gpui").join("ai").join("worker");
    match (parsed.cmd.as_deref(), parsed.name.as_deref()) {
        (Some("clean"), Some(name)) => {
            let dir = std::env::temp_dir().join("mm-worker").join(name);
            let branch = format!("worker/{name}");
            clean_worktree(&root, &dir, &branch, parsed.drop_branch, out)
        }
        (Some("run"), Some(name)) => {
            let dir = std::env::temp_dir().join("mm-worker").join(name);
            let worker_cmd = std::env::var("MM_WORKER_CMD").unwrap_or_default();
            run_worker(
                &RunOpts {
                    root: &root,
                    here: &here,
                    dir: &dir,
                    name,
                    base: &parsed.base,
                    timeout_min: parsed.timeout_min,
                    worker_cmd: &worker_cmd,
                },
                out,
            )
        }
        _ => Err(
            "usage: mm-ci worker run <name> [--base BRANCH] [--timeout MIN] | mm-ci worker clean <name> [--branch]"
                .into(),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn temp_dir(tag: &str) -> PathBuf {
        let mut seed = [0u8; 6];
        let _ = getrandom::fill(&mut seed);
        let dir = std::env::temp_dir().join(format!("mm-ci-worker-{tag}-{}", crate::hex(&seed)));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn clean_runs_exact_step_order_and_never_deletes_files_directly() {
        let base = temp_dir("order");
        let dir = base.join("wt");
        fs::create_dir_all(&dir).unwrap();
        let sentinel = dir.join("keep.txt");
        fs::write(&sentinel, "still here").unwrap();

        let mut calls: Vec<Vec<String>> = Vec::new();
        let mut out = Vec::new();
        let code = clean_worktree_with(
            &base,
            &dir,
            "worker/t1",
            true,
            |args, cwd| {
                assert_eq!(cwd, base);
                calls.push(args.iter().map(|s| s.to_string()).collect());
                if args.first() == Some(&"worktree") && args.get(1) == Some(&"remove") {
                    Err("simulated git worktree remove failure".into())
                } else {
                    Ok(String::new())
                }
            },
            &mut out,
        )
        .unwrap();
        assert_eq!(code, 0);
        let dir_str = dir.to_string_lossy().into_owned();
        assert_eq!(
            calls,
            vec![
                vec!["worktree", "remove", "--force", &dir_str],
                vec!["worktree", "prune"],
                vec!["branch", "-D", "worker/t1"],
            ]
        );
        // Even when git fails, clean never falls back to recursive fs deletion (which would follow a junction)
        assert!(sentinel.exists());

        // Without --branch, branch -D is not called
        calls.clear();
        let mut out2 = Vec::new();
        clean_worktree_with(
            &base,
            &dir,
            "worker/t1",
            false,
            |args, _| {
                calls.push(args.iter().map(|s| s.to_string()).collect());
                Ok(String::new())
            },
            &mut out2,
        )
        .unwrap();
        assert_eq!(calls.len(), 2);

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn clean_removes_worktree_and_never_deletes_through_junction_or_symlink() {
        let base = temp_dir("clean");
        let repo = base.join("repo");
        let wt = base.join("wt");
        let shared_nm = base.join("shared_node_modules");
        fs::create_dir_all(&repo).unwrap();
        fs::create_dir_all(&shared_nm).unwrap();
        let sentinel = shared_nm.join("important.txt");
        fs::write(&sentinel, "do not delete").unwrap();

        // Initialise a real temporary git repo with one commit and a worktree
        git(&["init", "-q"], &repo).unwrap();
        git(&["config", "user.email", "test@example.com"], &repo).unwrap();
        git(&["config", "user.name", "Test"], &repo).unwrap();
        fs::write(repo.join("README.md"), "hi\n").unwrap();
        git(&["add", "README.md"], &repo).unwrap();
        git(&["commit", "-q", "-m", "init"], &repo).unwrap();
        let wt_str = wt.to_string_lossy().into_owned();
        git(
            &[
                "worktree",
                "add",
                "-q",
                "--no-track",
                "-b",
                "worker/t1",
                &wt_str,
                "HEAD",
            ],
            &repo,
        )
        .unwrap();

        // Place a junction (Windows) or symlink (Unix) at wt/node_modules pointing to shared_nm.
        // Restricted Windows sandboxes deny creating reparse points; on Unix and normal Windows it runs live.
        let link = wt.join("node_modules");
        #[cfg(windows)]
        let linked = Command::new("cmd")
            .args(["/d", "/c", "mklink", "/J"])
            .arg(&link)
            .arg(&shared_nm)
            .stdin(Stdio::null())
            .output()
            .is_ok_and(|o| o.status.success());
        #[cfg(unix)]
        let linked = {
            std::os::unix::fs::symlink(&shared_nm, &link).unwrap();
            true
        };
        if linked {
            assert!(link.join("important.txt").exists());
        }

        let mut out = Vec::new();
        assert_eq!(clean_worktree(&repo, &wt, "worker/t1", true, &mut out).unwrap(), 0);
        let text = String::from_utf8(out).unwrap();
        assert!(text.contains("cleaned "));

        // Critical invariant: target directory and its contents MUST survive untouched
        assert!(sentinel.exists(), "worker clean deleted through the junction/symlink!");
        assert_eq!(fs::read_to_string(&sentinel).unwrap(), "do not delete");
        // Branch was deleted by --branch
        assert!(git(&["rev-parse", "--verify", "-q", "worker/t1"], &repo).is_err());

        #[cfg(windows)]
        if linked && link.exists() {
            let _ = fs::remove_dir(&link);
        }
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn parses_flags_in_any_order() {
        let args: Vec<String> = ["run", "foo", "--base", "main", "--timeout", "45"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let p = parse_args(&args);
        assert_eq!(p.cmd.as_deref(), Some("run"));
        assert_eq!(p.name.as_deref(), Some("foo"));
        assert_eq!(p.base, "main");
        assert_eq!(p.timeout_min, 45.0);
        assert!(!p.drop_branch);
    }
}
