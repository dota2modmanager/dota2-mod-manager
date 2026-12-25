//! Driving the real Dota window for dota-bench: `Session` primitives (clicks, shots, bursts,
//! console commands), plus the `--menu` and `--fps` modes.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use indexmap::IndexMap;
use serde_json::{json, Value};

use super::env::{card_busy, format_opt_f64, log_since, now_ms, ps, tail_chars, write_json};
use super::fps::{self, SpotMetrics, SPOTS};
use super::guard::{check_interrupted, sleep_checked, until, BenchGuard};
use super::scene::{self, Bar, Skill};
use super::verdict::read_diffs;
use crate::game::{latin1, read_file};
use crate::Out;

pub const W: i32 = 1920;
pub const H: i32 = 1080;

// The hero frame in 1920x1080 (scaled from 1600x900).
pub const HERO: [i32; 4] = [600, 48, 720, 720];

// The play menu and the lobby's button, in the 1920x1080 window; a note about the last match sits
// at `LOBBY_DISMISS`.
const LOBBY_DISMISS: [i32; 2] = [960, 597];
const LOBBY_PLAY: [i32; 2] = [1696, 1034];
const LOBBY_CREATE: [i32; 2] = [1617, 709];

pub struct BenchConfig {
    pub hero: String,
    pub camera: String,
    pub cam: f64,
    pub vpk: Option<String>,
    pub skills: Vec<Skill>,
    pub inspect_key: String,
    pub console_key: Option<u16>,
    pub out_dir: PathBuf,
    pub ps_dir: PathBuf,
    pub steam: String,
    pub log: PathBuf,
    pub menu: bool,
    pub menu_wait: f64,
    pub clicks: Option<String>,
    pub fps: bool,
    pub against: Option<String>,
    pub map: Option<String>,
    pub towers: bool,
    pub units: Option<String>,
    pub look: Option<String>,
    pub idle_seconds: f64,
    pub death: bool,
    pub spawn: bool,
    pub short: bool,
    pub sound: Option<String>,
}

pub struct Session<'a> {
    pub cfg: &'a BenchConfig,
    pub guard: &'a BenchGuard,
    pub out: Out<'a>,
    pub shots: Vec<String>,
    pub notes: Vec<String>,
    console_works: Option<bool>,
}

impl<'a> Session<'a> {
    pub fn say(&mut self, msg: &str) -> Result<(), String> {
        tell!(self.out, "{msg}");
        self.out.flush().map_err(|e| e.to_string())
    }

    pub fn note(&mut self, msg: impl Into<String>) -> Result<(), String> {
        let msg = msg.into();
        self.say(&format!("bench: {msg}"))?;
        self.notes.push(msg);
        Ok(())
    }

    pub fn ps(&self, script: &str, args: &[String]) -> Result<String, String> {
        ps(&self.cfg.ps_dir, script, args)
    }

    fn input(&self, args: &[String]) -> Result<String, String> {
        self.ps("input.ps1", args)
    }

    pub fn click(&self, at: [i32; 2]) -> Result<(), String> {
        self.input(&["click".into(), at[0].to_string(), at[1].to_string()])?;
        Ok(())
    }

    pub fn rclick(&self, at: [i32; 2]) -> Result<(), String> {
        self.input(&["rclick".into(), at[0].to_string(), at[1].to_string()])?;
        Ok(())
    }

    pub fn hover(&self, at: [i32; 2]) -> Result<(), String> {
        self.input(&["hover".into(), at[0].to_string(), at[1].to_string()])?;
        Ok(())
    }

    pub fn key(&self, k: &str) -> Result<(), String> {
        self.input(&["key".into(), k.into()])?;
        Ok(())
    }

    pub fn drag(&self, coords: &str, button: &str) -> Result<(), String> {
        self.input(&["drag".into(), coords.into(), button.into()])?;
        Ok(())
    }

    pub fn launch_dota(&self, args: &[String]) -> Result<SystemTime, String> {
        let started = SystemTime::now();
        Command::new(&self.cfg.steam)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("bench: could not start Steam: {e}"))?;
        self.guard
            .set_dota(self.cfg.log.clone(), self.cfg.out_dir.join("console.log"));
        Ok(started)
    }

    pub fn shot(&mut self, name: &str, around: Option<[i32; 2]>) -> Result<Vec<Bar>, String> {
        let full = self.cfg.out_dir.join(format!("{name}.png"));
        let full_s = full.to_string_lossy().into_owned();
        self.ps("shot.ps1", &["-Out".into(), full_s.clone()])?;
        if let Some(pt) = around {
            let [x, y, w, h] = scene::frame(&[pt], 0, [HERO[2], HERO[3]], [W, H]);
            let cropped = self.cfg.out_dir.join(format!("{name}_hero.png"));
            let args: Vec<String> = [
                "-In",
                &full_s,
                "-Out",
                &cropped.to_string_lossy(),
                "-X",
                &x.to_string(),
                "-Y",
                &y.to_string(),
                "-W",
                &w.to_string(),
                "-H",
                &h.to_string(),
                "-Scale",
                "1.5",
            ]
            .into_iter()
            .map(String::from)
            .collect();
            self.ps("crop.ps1", &args)?;
        }
        self.shots.push(name.to_string());
        self.say(&format!("bench: {name}"))?;
        let raw = self.ps("bars.ps1", &["-In".into(), full_s])?;
        Ok(scene::read_bars(&raw))
    }

    pub fn burst(
        &mut self,
        name: &str,
        rect: [i32; 4],
        count: usize,
        every: u64,
        scale: f64,
    ) -> Result<Vec<f64>, String> {
        let [x, y, w, h] = rect;
        let out_s = self.cfg.out_dir.to_string_lossy().into_owned();
        let burst_args: Vec<String> = [
            "-Out",
            &out_s,
            "-Prefix",
            name,
            "-X",
            &x.to_string(),
            "-Y",
            &y.to_string(),
            "-W",
            &w.to_string(),
            "-H",
            &h.to_string(),
            "-Count",
            &count.to_string(),
            "-EveryMs",
            &every.to_string(),
        ]
        .into_iter()
        .map(String::from)
        .collect();
        let diffs = read_diffs(&self.ps("burst.ps1", &burst_args)?);
        let parts: Vec<PathBuf> = (0..count)
            .map(|i| self.cfg.out_dir.join(format!("{name}-{i:02}.png")))
            .collect();
        let cols = if count > 8 { 8 } else { 4 };
        let mut sheet_args = vec![
            "-Out".into(),
            self.cfg
                .out_dir
                .join(format!("{name}.png"))
                .to_string_lossy()
                .into_owned(),
            "-Columns".into(),
            cols.to_string(),
            "-Scale".into(),
            scale.to_string(),
        ];
        sheet_args.extend(parts.iter().map(|p| p.to_string_lossy().into_owned()));
        self.ps("sheet.ps1", &sheet_args)?;
        for f in &parts {
            let _ = fs::remove_file(f);
        }
        self.shots.push(name.to_string());
        self.say(&format!("bench: {name}, {count} pictures {every} ms apart"))?;
        Ok(diffs)
    }

    /// Commands through the console, each batch after a mark of its own, a made-up command: the
    /// game logs "Unknown command: <mark>" (echo's output stays out of console.log), so the console
    /// took them.
    pub fn command(&mut self, cmds: &[&str]) -> Result<bool, String> {
        if self.console_works == Some(false) {
            return Ok(false);
        }
        let Some(console_key) = self.cfg.console_key else {
            self.console_works = Some(false);
            return Ok(false);
        };
        let mark = format!("d2mm_bench_{}", now_ms());
        let since = SystemTime::now()
            .checked_sub(Duration::from_secs(1))
            .unwrap_or(UNIX_EPOCH);
        let mut args = vec!["-Key".into(), format!("0x{console_key:x}"), mark.clone()];
        args.extend(cmds.iter().map(|c| (*c).to_string()));
        self.ps("console.ps1", &args)?;
        let expected = format!("Unknown command: {mark}");
        let log = self.cfg.log.clone();
        let took = until(
            || log_since(&log, since).contains(&expected),
            4000,
            "the console",
        )
        .is_ok();
        check_interrupted()?;
        if !took {
            self.key("esc")?;
            self.console_works = Some(false);
            self.note("the console did not take commands; the steps that need it are left out")?;
            return Ok(false);
        }
        self.console_works = Some(true);
        sleep_checked(1000)?;
        let unknown = scene::unknown_commands(&log_since(&log, since), cmds);
        if !unknown.is_empty() {
            self.note(format!("the game does not know {}", unknown.join(", ")))?;
        }
        Ok(unknown.is_empty())
    }

    fn run_menu(&mut self) -> Result<(), String> {
        let launch = [
            "-applaunch",
            "570",
            "-windowed",
            "-noborder",
            "-w",
            &W.to_string(),
            "-h",
            &H.to_string(),
        ]
        .map(String::from);
        let started = self.launch_dota(&launch)?;
        let log = self.cfg.log.clone();
        if until(
            || log_since(&log, started).contains("CResponseSystem"),
            240_000,
            "the game to load",
        )
        .is_err()
        {
            check_interrupted()?;
            self.note("no word of the menu in console.log; taking the pictures anyway")?;
        }
        sleep_checked((self.cfg.menu_wait * 1000.0).max(0.0) as u64)?;
        self.shot("01-menu", None)?;
        if let Some(clicks) = self.cfg.clicks.clone() {
            for (k, at) in clicks.split(';').filter(|s| !s.is_empty()).enumerate() {
                if let Some(secs) = at.strip_prefix("wait:") {
                    let wait_s: f64 = secs.parse().unwrap_or(0.0);
                    sleep_checked((wait_s * 1000.0).max(0.0) as u64)?;
                    self.shot(&format!("02-click-{}", k + 1), None)?;
                    continue;
                }
                let coords: Vec<i32> = at
                    .split(',')
                    .filter_map(|n| n.trim().parse().ok())
                    .collect();
                if coords.len() < 2 {
                    return Err(format!("bench: invalid click coordinate \"{at}\""));
                }
                let p = [coords[0], coords[1]];
                // Panorama takes a click only on a panel the pointer is already over
                self.hover([p[0] - 6, p[1]])?;
                sleep_checked(400)?;
                self.hover(p)?;
                sleep_checked(400)?;
                self.click(p)?;
                sleep_checked(3000)?;
                self.shot(&format!("02-click-{}", k + 1), None)?;
            }
        }
        let verdict = json!({ "vpk": self.cfg.vpk, "menu": true, "notes": self.notes });
        write_json(&self.cfg.out_dir.join("verdict.json"), &verdict)
    }

    fn run_fps(&mut self) -> Result<(), String> {
        let launch = [
            "-applaunch",
            "570",
            "-windowed",
            "-noborder",
            "-w",
            &W.to_string(),
            "-h",
            &H.to_string(),
            "-condebug",
        ]
        .map(String::from);
        let started = self.launch_dota(&launch)?;
        let log = self.cfg.log.clone();
        until(
            || log_since(&log, started).contains("CResponseSystem"),
            240_000,
            "the game to load",
        )?;
        sleep_checked(30_000)?;
        for (at, wait) in [
            (LOBBY_DISMISS, 2500),
            (LOBBY_PLAY, 2500),
            (LOBBY_CREATE, 4000),
        ] {
            self.hover([at[0] - 6, at[1]])?;
            sleep_checked(300)?;
            self.hover(at)?;
            sleep_checked(300)?;
            self.click(at)?;
            sleep_checked(wait)?;
        }
        self.shot("01-lobby", None)?;
        let in_lobby = SystemTime::now();
        self.hover([LOBBY_PLAY[0] - 6, LOBBY_PLAY[1]])?;
        sleep_checked(300)?;
        self.hover(LOBBY_PLAY)?;
        sleep_checked(300)?;
        self.click(LOBBY_PLAY)?;
        sleep_checked(3000)?;
        until(
            || tail_chars(&log_since(&log, in_lobby), 200_000).contains("HERO_SELECTION"),
            120_000,
            "the picks",
        )?;
        sleep_checked(4000)?;
        let select_cmd = format!("dota_select_hero npc_dota_hero_{}", self.cfg.hero);
        self.command(&[&select_cmd])?;
        sleep_checked(3000)?;
        self.command(&["dota_dev forcegamestart", "fps_max 999", "cl_showfps 2"])?;
        until(
            || tail_chars(&log_since(&log, in_lobby), 200_000).contains("STATE_PRE_GAME"),
            120_000,
            "the match, which takes a lobby with cheats on",
        )?;
        sleep_checked(6000)?;
        self.command(&["dota_pause", "dota_all_vision 1"])?;
        sleep_checked(3000)?;

        let free = self.measure_fps(999)?;
        let held = self.measure_fps(60)?;
        let mut result = json!({
            "vpk": self.cfg.vpk,
            "free": fps::metrics_to_json(&free),
            "held": fps::metrics_to_json(&held),
            "notes": self.notes,
        });
        if let Some(against) = &self.cfg.against {
            let was: Value = serde_json::from_slice(&read_file(Path::new(against))?)
                .map_err(|e| format!("{against}: {e}"))?;
            let free_change = fps::fps_change(&free, &fps::metrics_from_json(&was["free"]));
            let held_change = fps::fps_change(&held, &fps::metrics_from_json(&was["held"]));
            result["against"] = json!({
                "free": fps::metrics_to_json(&free_change),
                "held": fps::metrics_to_json(&held_change),
            });
            let table = fps::format_table(&free_change);
            write!(self.out, "{table}").map_err(|e| e.to_string())?;
            self.out.flush().map_err(|e| e.to_string())?;
        }
        write_json(&self.cfg.out_dir.join("verdict.json"), &result)
    }

    fn measure_fps(&mut self, cap: u32) -> Result<IndexMap<String, SpotMetrics>, String> {
        let cap_cmd = format!("fps_max {cap}");
        self.command(&[&cap_cmd])?;
        let mut run = IndexMap::new();
        for &(spot, [x, y]) in SPOTS {
            let look_cmd = format!("dota_camera_set_lookatpos {x} {y}");
            self.command(&[&look_cmd])?;
            sleep_checked(3000)?;
            let from = read_file(&self.cfg.log)?.len();
            self.command(&["cl_resetfps"])?;
            sleep_checked(3000)?;
            let mut busy = Vec::with_capacity(8);
            for _ in 0..8 {
                busy.push(card_busy());
                sleep_checked(450)?;
            }
            sleep_checked(3000)?;
            self.shot(&format!("{cap}-{spot}"), None)?;
            self.command(&["cl_printfps"])?;
            let raw = read_file(&self.cfg.log)?;
            let slice = raw.get(from..).unwrap_or(&[]);
            let metrics = SpotMetrics {
                fps: fps::read_fps(&latin1(slice)),
                busy: fps::mean(&busy),
            };
            self.say(&format!(
                "bench: {cap} {spot}: {} FPS, card busy {}",
                format_opt_f64(metrics.fps),
                format_opt_f64(metrics.busy)
            ))?;
            run.insert(spot.to_string(), metrics);
        }
        Ok(run)
    }
}

pub fn run_session(
    cfg: &BenchConfig,
    guard: &BenchGuard,
    out: Out,
) -> Result<Option<usize>, String> {
    let mut session = Session {
        cfg,
        guard,
        out,
        shots: Vec::new(),
        notes: Vec::new(),
        console_works: if cfg.console_key.is_some() {
            None
        } else {
            Some(false)
        },
    };
    if cfg.menu {
        session.run_menu()?;
        return Ok(None);
    }
    if cfg.fps {
        session.run_fps()?;
        return Ok(None);
    }
    session.run_demo()
}
