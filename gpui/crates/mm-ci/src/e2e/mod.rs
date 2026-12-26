//! Installs a mod, switches it off and on, and removes it, by clicking through the real window.
//!
//! 2.6.5 and 2.6.6 shipped with Install dead: every test passed, and the window came up perfectly.
//! Nothing ever pressed the button, so four releases went out in an evening while nobody could
//! install a mod. Issue #19. This presses it.
//!
//!   mm-ci e2e --app <program> [--upgrade <setup.exe>] [--keep]

pub mod checks;
pub mod launch;
pub mod sandbox;
pub mod steps;
#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

use crate::sandbox::tree::{package_version, remove_tree_no_follow, remove_tree_retry, repo_root};
use crate::Out;
pub use checks::*;
use launch::{
    is_electron, launch, launch_electron, read_if_there, ChildGuard, LaunchOptions, LaunchOutcome,
};
use sandbox::{seed, MOD_CATEGORY_ID};
use steps::{
    electron_seeding, install_steps, ordinary_window_steps, removal_window_steps, remove_steps,
    seeding_steps,
};

/// Run an installer with `/S`, the way an update arrives; None when it finished cleanly.
fn run_installer(setup: &Path) -> Option<String> {
    let mut cmd = Command::new(setup);
    cmd.arg("/S")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    let child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => return Some(format!("could not run {}: {e}", setup.display())),
    };
    let mut guard = ChildGuard::new(child);
    let deadline = Instant::now() + Duration::from_secs(600);
    while Instant::now() < deadline {
        match guard.try_wait() {
            Ok(Some(status)) => {
                return if status.success() {
                    None
                } else {
                    Some(format!(
                        "{} exited with {}",
                        setup.display(),
                        status
                            .code()
                            .map_or_else(|| "null".into(), |c| c.to_string())
                    ))
                };
            }
            Ok(None) => thread::sleep(Duration::from_millis(100)),
            Err(e) => return Some(format!("could not run {}: {e}", setup.display())),
        }
    }
    guard.stop();
    Some(format!("{} timed out", setup.display()))
}

struct LiveRun<'a> {
    app: PathBuf,
    places: sandbox::Places,
    out_dir: PathBuf,
    before: BTreeMap<String, String>,
    game_before: BTreeMap<String, String>,
    launches: serde_json::Map<String, Value>,
    steps: Vec<Value>,
    out: Out<'a>,
}

impl LiveRun<'_> {
    fn check(&mut self, name: &str, ok: bool, detail: &str, ms: Option<u64>) -> bool {
        let mut step = json!({
            "name": name,
            "ok": ok,
            "detail": if ok { "" } else { detail },
        });
        if let Some(ms) = ms {
            step["ms"] = json!(ms);
        }
        self.steps.push(step);
        let suffix = if !ok && !detail.is_empty() {
            format!(": {detail}")
        } else {
            String::new()
        };
        let _ = writeln!(
            self.out,
            "{} {name}{suffix}",
            if ok { "ok  " } else { "FAIL" }
        );
        let _ = self.out.flush();
        ok
    }

    fn window_steps(&mut self, launched: &LaunchOutcome, label: &str) -> bool {
        let steps = launched
            .result
            .as_ref()
            .and_then(|r| r.get("steps"))
            .and_then(Value::as_array);
        let Some(steps) = steps.filter(|s| !s.is_empty()) else {
            let detail = launched.error.clone().unwrap_or_else(|| {
                if launched.timed_out {
                    "the window never finished".into()
                } else {
                    format!("it reported none, {}", format_exit(launched.exit_code))
                }
            });
            return self.check(
                &format!("{label}: the window went through its steps"),
                false,
                &detail,
                None,
            );
        };
        let mut ok = true;
        for s in steps {
            let name = s.get("name").and_then(Value::as_str).unwrap_or("");
            let s_ok = s.get("ok").and_then(Value::as_bool).unwrap_or(false);
            let detail = s.get("detail").and_then(Value::as_str).unwrap_or("");
            let ms = s.get("ms").and_then(Value::as_u64);
            ok = self.check(name, s_ok, detail, ms) && ok;
        }
        if launched
            .result
            .as_ref()
            .and_then(|r| r.get("done"))
            .and_then(Value::as_bool)
            == Some(false)
        {
            let last_name = steps
                .last()
                .and_then(|s| s.get("name"))
                .and_then(Value::as_str)
                .unwrap_or("");
            let detail = launched.error.clone().unwrap_or_else(|| {
                format!(
                    "it stopped after \"{last_name}\", {}",
                    format_exit(launched.exit_code)
                )
            });
            ok = self.check(
                &format!("{label}: the window got to its last step"),
                false,
                &detail,
                None,
            ) && ok;
        }
        ok
    }

    fn start(&mut self, label: &str, opts: LaunchOptions) -> Result<LaunchOutcome, String> {
        let launched = launch(&self.app, &self.places, &self.out_dir, label, &opts)?;
        self.launches
            .insert(label.to_string(), json!(launched.seconds));
        Ok(launched)
    }

    fn lang_changes(&self) -> Diff {
        difference(&self.before, &snapshot(&self.places.lang))
    }

    fn game_changes(&self) -> Diff {
        difference(&self.game_before, &snapshot(&self.places.dota))
    }

    fn settings(&self) -> Value {
        read_if_there(&self.places.user_data.join("settings.json"))
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_else(|| json!({}))
    }

    fn claims(&self) -> Vec<String> {
        let parsed: Option<Value> = read_if_there(&self.places.lang.join(OWNERSHIP))
            .and_then(|s| serde_json::from_str(&s).ok());
        match parsed {
            Some(v) => v
                .get("files")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(|f| f.as_str().map(String::from))
                        .collect()
                })
                .unwrap_or_default(),
            None => vec!["(no ownership note)".into()],
        }
    }
}

impl RemovalEnv for LiveRun<'_> {
    fn start(&mut self, label: &str, opts: LaunchOptions) -> Result<LaunchOutcome, String> {
        LiveRun::start(self, label, opts)
    }
    fn check(&mut self, name: &str, ok: bool, detail: &str) -> bool {
        LiveRun::check(self, name, ok, detail, None)
    }
    fn window_steps(&mut self, launched: &LaunchOutcome, label: &str) -> bool {
        LiveRun::window_steps(self, launched, label)
    }
    fn paks(&mut self) -> Vec<String> {
        self.lang_changes()
            .added
            .into_iter()
            .filter(|n| is_active_pak(n))
            .collect()
    }
    fn lang_changes(&mut self) -> Diff {
        LiveRun::lang_changes(self)
    }
    fn game_changes(&mut self) -> Diff {
        LiveRun::game_changes(self)
    }
}

pub fn run(args: &[String], out: Out) -> Result<u8, String> {
    let app = path_after(args, "--app")?;
    let upgrade = path_after(args, "--upgrade")?;
    let Some(app) = app else {
        return Err("usage: mm-ci e2e --app <program> [--upgrade <setup.exe>] [--keep]".into());
    };
    let keep = args.iter().any(|a| a == "--keep");

    let root = repo_root()?;
    let sandbox_dir = root.join("sandbox").join("gpui-e2e");
    let out_dir = root.join("e2e-output");
    let fixtures = root.join("test").join("fixtures").join("e2e");
    let version = package_version(&root)?;

    let began = Instant::now();
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64);

    remove_tree_no_follow(&out_dir)?;
    fs::create_dir_all(&out_dir).map_err(|e| format!("{}: {e}", out_dir.display()))?;
    tell!(out, "the app under test: {}", app.display());
    let seeded = seed(&sandbox_dir, &fixtures, &version, now_ms)?;
    tell!(
        out,
        "fixture archive {} bytes, sha256 {}",
        seeded.bytes,
        &seeded.sha256[..12.min(seeded.sha256.len())]
    );
    out.flush().map_err(|e| e.to_string())?;

    let before = snapshot(&seeded.places.lang);
    let game_before = snapshot(&seeded.places.dota);
    let initial_app = app.to_string_lossy().into_owned();

    let mut run = LiveRun {
        app: app.clone(),
        places: seeded.places,
        out_dir: out_dir.clone(),
        before,
        game_before,
        launches: serde_json::Map::new(),
        steps: Vec::new(),
        out,
    };

    let catalog_env = vec![("MM_GPUI_PAGE".into(), format!("cat:{MOD_CATEGORY_ID}"))];
    let first = if upgrade.is_none() {
        // the smallest window the app allows: what does not fit is to be reachable by the wheel
        run.start(
            "1-install",
            LaunchOptions {
                steps: Some(install_steps()),
                size: Some(SMALLEST_WINDOW),
                env: catalog_env,
                ..Default::default()
            },
        )?
    } else if is_electron(&run.app, |p| p.exists()) {
        launch_electron(
            &run.app,
            &run.places,
            &run.out_dir,
            "1-seed-old-version",
            &electron_seeding(),
            180_000,
        )?
    } else {
        run.start(
            "1-seed-old-version",
            LaunchOptions {
                steps: Some(seeding_steps(true, true)),
                env: catalog_env,
                ..Default::default()
            },
        )?
    };
    let from_version: Option<String> = if upgrade.is_some() {
        first
            .result
            .as_ref()
            .and_then(|r| r.get("version"))
            .and_then(Value::as_str)
            .map(String::from)
    } else {
        None
    };

    let mut passed = run.window_steps(&first, "first launch") && {
        let s = run.settings();
        let suffix = s.get("langSuffix").and_then(Value::as_str);
        run.check(
            "the app installed into the sandbox language folder, dota_russian",
            suffix == Some("russian"),
            &format!("it chose dota_{}", suffix.unwrap_or("undefined")),
            None,
        )
    };
    if passed {
        let d = run.lang_changes();
        let pak = (d.added.len() == 1 && is_disabled_pak(&d.added[0])).then(|| d.added[0].clone());
        passed = run.check(
            "on disk: one new pak, renamed .off, and none of the files already there touched",
            pak.is_some() && d.removed.is_empty() && d.changed.is_empty(),
            &d.to_json().to_string(),
            None,
        ) && (upgrade.is_some() || {
            let expected = pak
                .as_deref()
                .map(|p| {
                    if p.len() >= 4 && p[p.len() - 4..].eq_ignore_ascii_case(".off") {
                        p[..p.len() - 4].to_string()
                    } else {
                        p.to_string()
                    }
                })
                .unwrap_or_default();
            let claimed = run.claims();
            run.check(
                "the ownership note claims that pak and nothing else",
                claimed == vec![expected],
                &json!(claimed).to_string(),
                None,
            )
        });
    }

    let mut updated_app: Option<String> = None;
    if passed {
        if let Some(ref setup) = upgrade {
            let why = run_installer(setup);
            let from_label = from_version.as_deref().unwrap_or("the last release");
            passed = run.check(
                &format!("the installer updates {from_label} in place, asking nothing"),
                why.is_none(),
                why.as_deref().unwrap_or(""),
                None,
            );
            let local = std::env::var("LOCALAPPDATA").unwrap_or_default();
            run.app = installed_at(&run.app, &local, |p| p.exists());
            updated_app = Some(run.app.to_string_lossy().into_owned());
        }
    }

    if passed {
        let second = run.start(
            "2-remove",
            LaunchOptions {
                steps: Some(remove_steps()),
                env: vec![("MM_GPUI_PAGE".into(), "mymods".into())],
                ..Default::default()
            },
        )?;
        let updated = if upgrade.is_some() {
            let favs: Vec<String> = run
                .settings()
                .get("favorites")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|v| v.as_str().map(String::from))
                        .collect()
                })
                .unwrap_or_default();
            let reported = second
                .result
                .as_ref()
                .and_then(|r| r.get("version"))
                .and_then(Value::as_str);
            check_updated(
                |n, ok, d| run.check(n, ok, d, None),
                reported,
                from_version.as_deref(),
                &version,
                &favs,
            )
        } else {
            true
        };
        let ws = run.window_steps(&second, "second launch");
        passed =
            ws && {
                let d = run.lang_changes();
                run.check(
                    "on disk: the language folder is exactly as it was before",
                    untouched(&d),
                    &d.to_json().to_string(),
                    None,
                )
            } && {
                let c = run.claims();
                run.check(
                    "the ownership note claims nothing any more",
                    c.is_empty(),
                    &json!(c).to_string(),
                    None,
                )
            } && updated;
    }

    /* The removal window, which nothing else here reaches. Last, because it must not disturb the
    run above it, and because by now the language folder is back to what it was: if merely
    opening this window touches the game, that shows. */
    if passed {
        // the command line electron-builder's installer runs the old copy with, flags and all
        let old = run.start(
            "3-replaced",
            LaunchOptions {
                args: vec![
                    "--uninstall".into(),
                    "/S".into(),
                    "/KEEP_APP_DATA".into(),
                    "--updated".into(),
                ],
                timeout_ms: 30_000,
                ..Default::default()
            },
        )?;
        let old_detail = old
            .error
            .clone()
            .unwrap_or_else(|| format_exit(old.exit_code));
        passed = run.check(
            "the old copy, run by an update, ends at once and asks nothing",
            old.exit_code == Some(0) && !old.timed_out,
            &old_detail,
            None,
        ) && passed;

        let upd = run.start(
            "3-update",
            LaunchOptions {
                steps: Some(ordinary_window_steps()),
                args: vec!["--updated".into()],
                ..Default::default()
            },
        )?;
        passed = run.window_steps(&upd, "an update") && passed;

        let rem = run.start(
            "4-uninstall",
            LaunchOptions {
                steps: Some(removal_window_steps()),
                args: vec!["--uninstall".into()],
                ..Default::default()
            },
        )?;
        passed = run.window_steps(&rem, "the removal window") && passed;

        let d = run.lang_changes();
        passed = run.check(
            "opening the removal window changed nothing in the game folder",
            untouched(&d),
            &d.to_json().to_string(),
            None,
        ) && passed;

        passed = answer_removal(&mut run)? && passed;
    }

    // the core's own log, and what each launch said on its way
    let mut log_files = vec![run.places.user_data.join("logs").join("tauri.log")];
    let mut out_logs: Vec<String> = fs::read_dir(&out_dir)
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".log"))
        .collect();
    out_logs.sort();
    for f in out_logs {
        log_files.push(out_dir.join(f));
    }
    let text = log_files
        .iter()
        .map(|f| {
            let base = f
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let body = read_if_there(f).unwrap_or_else(|| "(none)".into());
            format!("==== {base}\n{body}")
        })
        .collect::<Vec<_>>()
        .join("\n");

    let problems = log_problems(Some(&text));
    let crashes = read_if_there(&run.places.user_data.join("crashes.json"));
    let join3 = |v: &[String]| v.iter().take(3).cloned().collect::<Vec<_>>().join(" / ");
    passed = run.check(
        "the app tried to write nowhere outside the sandbox",
        problems.escaped.is_empty(),
        &join3(&problems.escaped),
        None,
    ) && passed;
    let mut panic_parts: Vec<String> = problems.panicked.iter().take(3).cloned().collect();
    panic_parts.push(crashes.clone().unwrap_or_default());
    let panic_detail: String = panic_parts.join(" / ").chars().take(1000).collect();
    passed = run.check(
        "nothing in it panicked",
        problems.panicked.is_empty() && crashes.is_none(),
        &panic_detail,
        None,
    ) && passed;
    passed = run.check(
        "the logs have no error of the app's in them",
        problems.errors.is_empty(),
        &join3(&problems.errors),
        None,
    ) && passed;
    fs::write(out_dir.join("app.log"), &text).map_err(|e| format!("app.log: {e}"))?;

    let seconds = began.elapsed().as_secs_f64().round() as u64;
    let mut report = serde_json::Map::new();
    report.insert("app".into(), json!(initial_app));
    report.insert("launches".into(), Value::Object(run.launches));
    report.insert("steps".into(), Value::Array(run.steps));
    if upgrade.is_some() {
        report.insert("from".into(), json!(from_version));
    }
    if let Some(u) = updated_app {
        report.insert("updated".into(), json!(u));
    }
    report.insert("passed".into(), json!(passed));
    report.insert("seconds".into(), json!(seconds));
    let pretty = serde_json::to_string_pretty(&Value::Object(report)).map_err(|e| e.to_string())?;
    fs::write(out_dir.join("report.json"), format!("{pretty}\n"))
        .map_err(|e| format!("report.json: {e}"))?;

    if !keep {
        remove_tree_retry(&sandbox_dir, 5, Duration::from_millis(500))?;
    }

    if passed {
        let across = if upgrade.is_some() {
            format!(
                ", across an update from {}",
                from_version.as_deref().unwrap_or("null")
            )
        } else {
            String::new()
        };
        tell!(
            run.out,
            "end-to-end: a mod was installed, switched off and on, and removed through the window{across}, and the removal window opens only for a removal and does what it is told ({seconds} s)"
        );
        Ok(0)
    } else {
        tell!(run.out, "end-to-end: FAILED, see e2e-output/");
        Ok(1)
    }
}
