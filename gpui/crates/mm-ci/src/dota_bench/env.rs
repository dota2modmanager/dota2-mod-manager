//! Host environment helpers for dota-bench: finding the PowerShell helpers, Steam, player
//! keybinds, app settings, console.log reads, nvidia-smi, and running PowerShell helpers.

use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

use super::fps;
use super::guard::check_interrupted;
use crate::game::write_file;

/// Find `tools/dota-bench` (the PowerShell helpers) starting from cwd, then from the executable.
pub fn find_ps_dir() -> Result<PathBuf, String> {
    let has_ps = |base: &Path| {
        let dir = base.join("tools").join("dota-bench");
        dir.join("idle.ps1").is_file().then_some(dir)
    };
    if let Ok(cwd) = std::env::current_dir() {
        for dir in cwd.ancestors() {
            if let Some(found) = has_ps(dir) {
                return Ok(found);
            }
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        for dir in exe.ancestors() {
            if let Some(found) = has_ps(dir) {
                return Ok(found);
            }
        }
    }
    Err("bench: tools/dota-bench/*.ps1 not found (run from the repository root)".into())
}

/// Steam is wherever its installer put it, and it says where in the registry: a fixed C: path
/// failed on a machine with Steam on E:, after the mod was already in the game folder.
pub fn find_steam() -> String {
    if let Ok(s) = std::env::var("STEAM") {
        if !s.is_empty() && Path::new(&s).exists() {
            return s;
        }
    }
    if let Ok(out) = Command::new("reg")
        .args(["query", r"HKCU\Software\Valve\Steam", "/v", "SteamExe"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
    {
        if out.status.success() {
            let text = String::from_utf8_lossy(&out.stdout);
            if let Some(exe) = parse_steam_exe(&text) {
                if Path::new(&exe).exists() {
                    return exe;
                }
            }
        }
    }
    "C:/Program Files (x86)/Steam/steam.exe".into()
}

pub fn parse_steam_exe(reg_out: &str) -> Option<String> {
    for line in reg_out.lines() {
        let lower = line.to_ascii_lowercase();
        let Some(pos) = lower.find("steamexe") else {
            continue;
        };
        let after = &line[pos + 8..];
        let after_lower = after.to_ascii_lowercase();
        let Some(reg_pos) = after_lower.find("reg_sz") else {
            continue;
        };
        let val = after[reg_pos + 6..].trim();
        if !val.is_empty() {
            return Some(val.to_string());
        }
    }
    None
}

/// The key file of the Steam account that played last (its localconfig.vdf was written last), or "".
pub fn player_keys(steam_exe: &str) -> String {
    let root = Path::new(steam_exe)
        .parent()
        .unwrap_or_else(|| Path::new(""))
        .join("userdata");
    let Ok(entries) = fs::read_dir(&root) else {
        return String::new();
    };
    let mut best: Option<(PathBuf, SystemTime)> = None;
    for entry in entries.flatten() {
        let id_dir = entry.path();
        let Ok(meta) = fs::metadata(id_dir.join("config").join("localconfig.vdf")) else {
            continue;
        };
        let Ok(mtime) = meta.modified() else {
            continue;
        };
        if best.as_ref().is_none_or(|(_, t)| mtime > *t) {
            best = Some((id_dir, mtime));
        }
    }
    let Some((dir, _)) = best else {
        return String::new();
    };
    fs::read_to_string(
        dir.join("570")
            .join("remote")
            .join("cfg")
            .join("dotakeys_personal.lst"),
    )
    .unwrap_or_default()
}

pub fn app_settings() -> Value {
    let appdata = std::env::var("APPDATA").unwrap_or_default();
    let path = PathBuf::from(appdata)
        .join("Dota 2 Mod Manager")
        .join("settings.json");
    fs::read(&path)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_else(|| json!({}))
}

/// The game's console log, if it was written after `since`, else "". One open file is asked both
/// when it changed and what it says, so the two cannot be of different files.
pub fn log_since(log: &Path, since: SystemTime) -> String {
    let Ok(mut f) = File::open(log) else {
        return String::new();
    };
    let Ok(meta) = f.metadata() else {
        return String::new();
    };
    let Ok(mtime) = meta.modified() else {
        return String::new();
    };
    if mtime <= since {
        return String::new();
    }
    let mut buf = Vec::new();
    if f.read_to_end(&mut buf).is_err() {
        return String::new();
    }
    String::from_utf8_lossy(&buf).into_owned()
}

pub fn tail_chars(s: &str, max_bytes: usize) -> &str {
    if s.len() <= max_bytes {
        return s;
    }
    let mut start = s.len() - max_bytes;
    while !s.is_char_boundary(start) {
        start += 1;
    }
    &s[start..]
}

/// The graphics card's busy figure now (dota-bench/fps.rs), or None without an NVIDIA card.
pub fn card_busy() -> Option<f64> {
    let out = Command::new("nvidia-smi")
        .args([
            "--query-gpu=utilization.gpu,clocks.gr",
            "--format=csv,noheader,nounits",
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    fps::read_busy(&String::from_utf8_lossy(&out.stdout))
}

pub fn ps(ps_dir: &Path, script: &str, args: &[String]) -> Result<String, String> {
    check_interrupted()?;
    let mut cmd = Command::new("powershell");
    cmd.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
        .arg(ps_dir.join(script))
        .args(args)
        .stdin(Stdio::null());
    let output = cmd
        .output()
        .map_err(|e| format!("bench: {script} stopped: {e}"))?;
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if !output.status.success() {
        // the scripts say why they stopped on stdout ("dota is not in front"), which the error leaves out
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let why = if !stdout.is_empty() {
            stdout
        } else if !stderr.is_empty() {
            stderr
        } else {
            format!("exit {}", output.status)
        };
        return Err(format!("bench: {script} stopped: {why}"));
    }
    Ok(stdout)
}

pub fn format_opt_f64(v: Option<f64>) -> String {
    v.map_or_else(|| "null".to_string(), |n| n.to_string())
}

pub fn write_json(path: &Path, value: &Value) -> Result<(), String> {
    let text = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    write_file(path, text.as_bytes())
}

pub fn now_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis())
}
