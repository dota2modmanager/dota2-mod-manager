//! Pure verdicts and snapshots for `mm-ci e2e`, kept apart from process launching so tests can
//! hold every verdict without a real window.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use super::launch::{LaunchOptions, LaunchOutcome};
use super::sandbox::MOD_CATEGORY_ID;
use super::steps::{answering_steps, mod_key, seeding_steps};
use modkit::game::resolve;
use crate::sandbox::tree::sha256_hex;

/// The app's notes in the language folder: they say what is the app's, and change on every write.
pub const OWNERSHIP: &str = "dota2modmanager.json";
pub const README_FILE: &str = "dota2modmanager-readme.txt";

/// What the removal window answers with on exit (`mm-core`'s `uninstall.rs`, `installer.nsi`).
pub const EXIT_DONE: i32 = 0;
pub const EXIT_CANCELLED: i32 = 3;
pub const EXIT_WIPE_DATA: i32 = 4;

/// The smallest window the app allows (`gpui/app/src/zoom/mod.rs`): what does not fit must be
/// reachable by the wheel.
pub const SMALLEST_WINDOW: [u32; 2] = [900, 560];

/// Every file in a folder with its hash, so "unchanged" means unchanged. The app's notes are left out.
pub fn snapshot(dir: &Path) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let Ok(entries) = fs::read_dir(dir) else {
        return out;
    };
    for entry in entries.flatten() {
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if !ft.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if name == OWNERSHIP || name == README_FILE {
            continue;
        }
        if let Ok(data) = fs::read(entry.path()) {
            out.insert(name, sha256_hex(&data));
        }
    }
    out
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diff {
    pub added: Vec<String>,
    pub removed: Vec<String>,
    pub changed: Vec<String>,
}

impl Diff {
    pub fn to_json(&self) -> Value {
        json!({
            "added": self.added,
            "removed": self.removed,
            "changed": self.changed,
        })
    }
}

/// What changed between two snapshots.
pub fn difference(before: &BTreeMap<String, String>, after: &BTreeMap<String, String>) -> Diff {
    Diff {
        added: after
            .keys()
            .filter(|k| !before.contains_key(*k))
            .cloned()
            .collect(),
        removed: before
            .keys()
            .filter(|k| !after.contains_key(*k))
            .cloned()
            .collect(),
        changed: after
            .iter()
            .filter(|(k, v)| before.get(*k).is_some_and(|old| old != *v))
            .map(|(k, _)| k.clone())
            .collect(),
    }
}

pub fn untouched(d: &Diff) -> bool {
    d.added.is_empty() && d.removed.is_empty() && d.changed.is_empty()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogProblems {
    pub escaped: Vec<String>,
    pub panicked: Vec<String>,
    pub errors: Vec<String>,
}

fn is_word_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn has_our_error(line: &str) -> bool {
    if line.contains("No handler registered for") || line.contains("is not in the GPUI window yet")
    {
        return true;
    }
    let bytes = line.as_bytes();
    for needle in ["ERROR mm_gpui", "ERROR mm_core", "ERROR mm_render"] {
        let mut from = 0;
        while let Some(pos) = line[from..].find(needle) {
            let abs = from + pos;
            if abs == 0 || !is_word_byte(bytes[abs - 1]) {
                return true;
            }
            from = abs + 1;
        }
    }
    false
}

/// What in the logs means the run failed even though every click landed.
pub fn log_problems(text: Option<&str>) -> LogProblems {
    let mut escaped = Vec::new();
    let mut panicked = Vec::new();
    let mut errors = Vec::new();
    let Some(text) = text else {
        return LogProblems {
            escaped,
            panicked,
            errors,
        };
    };
    for line in text.split('\n') {
        if let Some(at) = line.find("write jail: ") {
            if line[at + "write jail: ".len()..].contains(" is outside ") {
                escaped.push(line.to_string());
            }
        }
        if line.contains("panicked at ") {
            panicked.push(line.to_string());
        }
        if has_our_error(line) {
            errors.push(line.to_string());
        }
    }
    LogProblems {
        escaped,
        panicked,
        errors,
    }
}

/// Matches `/^pak\d+_dir\.vpk$/i`.
pub fn is_active_pak(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    let Some(rest) = lower.strip_prefix("pak") else {
        return false;
    };
    let Some(digits) = rest.strip_suffix("_dir.vpk") else {
        return false;
    };
    !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())
}

/// Matches `/^pak\d+_dir\.vpk\.off$/i`.
pub fn is_disabled_pak(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.strip_suffix(".off").is_some_and(is_active_pak)
}

pub fn format_exit(exit_code: Option<i32>) -> String {
    match exit_code {
        Some(c) => format!("exit {c}"),
        None => "exit null".into(),
    }
}

/// Context passed into `answer_removal` so `e2e/tests.rs` can hold the order and every verdict
/// without a real window.
pub trait RemovalEnv {
    fn start(&mut self, label: &str, opts: LaunchOptions) -> Result<LaunchOutcome, String>;
    fn check(&mut self, name: &str, ok: bool, detail: &str) -> bool;
    fn window_steps(&mut self, launched: &LaunchOutcome, label: &str) -> bool;
    fn paks(&mut self) -> Vec<String>;
    fn lang_changes(&mut self) -> Diff;
    fn game_changes(&mut self) -> Diff;
}

/// The removal window answered, the way somebody leaving would: the mod installed again, then
/// Cancel (exit 3, nothing touched), then nothing ticked (exit 0, the mod stays), then everything
/// ticked (exit 4, the game back to what it was).
pub fn answer_removal(env: &mut impl RemovalEnv) -> Result<bool, String> {
    let removal = |env: &mut dyn FnMut(&str, LaunchOptions) -> Result<LaunchOutcome, String>,
                   label: &str,
                   mods: bool,
                   data: bool,
                   revert: bool,
                   cancel: bool| {
        env(
            label,
            LaunchOptions {
                steps: Some(answering_steps(mods, data, revert, cancel)),
                stays: true,
                size: None,
                args: vec!["--uninstall".into()],
                env: Vec::new(),
                timeout_ms: 120_000,
            },
        )
    };

    let mut ok = true;
    let again = env.start(
        "5-install-again",
        LaunchOptions {
            steps: Some(seeding_steps(false, false)),
            env: vec![("MM_GPUI_PAGE".into(), format!("cat:{MOD_CATEGORY_ID}"))],
            ..Default::default()
        },
    )?;
    let step_ok = env.window_steps(&again, "installing it again");
    let paks = env.paks();
    let c = env.check(
        "on disk: the mod is back, switched on",
        step_ok && paks.len() == 1,
        &json!(paks).to_string(),
    );
    ok = c && ok;

    let cancelled = {
        let mut f = |l: &str, o: LaunchOptions| env.start(l, o);
        removal(&mut f, "6-uninstall-cancel", false, false, false, true)?
    };
    ok = env.window_steps(&cancelled, "the removal cancelled") && ok;
    ok = env.check(
        "Cancel tells the uninstaller to stop (exit 3)",
        cancelled.exit_code == Some(EXIT_CANCELLED),
        &format_exit(cancelled.exit_code),
    ) && ok;
    let paks = env.paks();
    ok = env.check(
        "and touches nothing",
        paks.len() == 1,
        &json!(paks).to_string(),
    ) && ok;

    let kept = {
        let mut f = |l: &str, o: LaunchOptions| env.start(l, o);
        removal(&mut f, "7-uninstall-keep", false, false, false, false)?
    };
    ok = env.window_steps(&kept, "the removal of the program alone") && ok;
    ok = env.check(
        "nothing ticked: the uninstaller goes on and keeps the app data (exit 0)",
        kept.exit_code == Some(EXIT_DONE),
        &format_exit(kept.exit_code),
    ) && ok;
    let paks = env.paks();
    ok = env.check(
        "and the mod stays in the game",
        paks.len() == 1,
        &json!(paks).to_string(),
    ) && ok;

    let all = {
        let mut f = |l: &str, o: LaunchOptions| env.start(l, o);
        removal(&mut f, "8-uninstall-everything", true, true, true, false)?
    };
    ok = env.window_steps(&all, "the removal of everything") && ok;
    ok = env.check(
        "everything ticked: the uninstaller is told to take the app data too (exit 4)",
        all.exit_code == Some(EXIT_WIPE_DATA),
        &format_exit(all.exit_code),
    ) && ok;
    let lang = env.lang_changes();
    ok = env.check(
        "on disk: the language folder is exactly as it was before the first launch",
        untouched(&lang),
        &lang.to_json().to_string(),
    ) && ok;
    let game = env.game_changes();
    ok = env.check(
        "and the game's own files are as the sandbox seeded them",
        untouched(&game),
        &game.to_json().to_string(),
    ) && ok;
    Ok(ok)
}

/// What the new version has to show after an update: its own version, and the favourite the old
/// one saved.
pub fn check_updated(
    mut check: impl FnMut(&str, bool, &str) -> bool,
    reported: Option<&str>,
    from: Option<&str>,
    want: &str,
    favorites: &[String],
) -> bool {
    let rep_s = reported.unwrap_or("undefined");
    let from_s = from.unwrap_or("null");
    let a = check(
        &format!("after the update the app is {want}"),
        reported == Some(want),
        &format!("it says {rep_s}, it was {from_s}"),
    );
    let b = check(
        "the favourite saved before the update is still there",
        favorites.iter().any(|f| f == &mod_key()),
        &json!(favorites).to_string(),
    );
    a && b
}

/// Where the app lies after an installer ran: its old place, or the one `installer.nsi` gives a
/// first install.
pub fn installed_at(app: &Path, local_app_data: &str, exists: impl Fn(&Path) -> bool) -> PathBuf {
    let usual = Path::new(local_app_data)
        .join("Programs")
        .join("dota2-mod-manager")
        .join("Dota 2 Mod Manager.exe");
    if exists(app) {
        app.to_path_buf()
    } else {
        usual
    }
}

/// The value after a flag of the command line, as a path.
pub fn path_after(argv: &[String], flag: &str) -> Result<Option<PathBuf>, String> {
    let Some(at) = argv.iter().position(|a| a == flag) else {
        return Ok(None);
    };
    let value = argv.get(at + 1);
    match value {
        Some(v) if !v.is_empty() && !v.starts_with("--") => Ok(Some(PathBuf::from(resolve(v)))),
        _ => Err(format!("{flag} names no file")),
    }
}
