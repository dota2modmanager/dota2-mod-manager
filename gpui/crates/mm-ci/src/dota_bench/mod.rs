//! The bench: a mod tried in the real game, by the machine, with pictures to read afterwards.
//!
//!   npm run dota:bench -- --vpk <mod_dir.vpk> [--hero terrorblade] [--out <folder>] [--camera 900]
//!                          [--skills "q,w,r@enemy"] [--console-key "\\"] [--short] [--now]
//!                          [--idle-seconds 12] [--spawn] [--death] [--map small|full]
//!   npm run dota:bench -- --vpk towers_dir.vpk --towers     the demo's two towers, for tower looks
//!   npm run dota:bench -- --hero terrorblade                the game as it is, for comparison
//!   npm run dota:bench -- --vpk pick.vpk --schema items_game.txt --hero juggernaut
//!   npm run dota:bench -- --vpk sounds.vpk --sound mine.wav --hero juggernaut --skills q
//!   npm run dota:bench -- --fps [--vpk pak.vpk] [--against <verdict.json>]

pub mod demo;
pub mod env;
pub mod fps;
pub mod guard;
pub mod hear;
pub mod runner;
pub mod scene;
pub mod schema;
#[cfg(test)]
mod tests;
pub mod verdict;

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::game::resolve;
use crate::modkit::parts::parse_args;
use crate::Out;
use env::{app_settings, find_ps_dir, find_steam, player_keys, ps};
use guard::{dota_running, BenchGuard};
use runner::{run_session, BenchConfig};

const BARE_FLAGS: &[&str] = &["short", "now", "towers", "death", "spawn", "menu", "fps"];

fn make_out_dir(given: Option<&str>) -> Result<PathBuf, String> {
    if let Some(dir) = given {
        let out = PathBuf::from(resolve(dir));
        fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;
        return Ok(out);
    }
    let tmp = std::env::temp_dir();
    let pid = std::process::id();
    let base = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    for attempt in 0..64u128 {
        let candidate = tmp.join(format!("d2mm-bench-{pid}-{:x}", base.wrapping_add(attempt)));
        match fs::create_dir(&candidate) {
            Ok(()) => return Ok(candidate),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("{}: {e}", candidate.display())),
        }
    }
    Err("bench: could not create a temporary output folder".into())
}

pub fn run(args: &[String], out: Out) -> Result<u8, String> {
    let opts = parse_args(args, BARE_FLAGS);
    let hero = opts.text("hero").unwrap_or("terrorblade").to_string();
    let camera = opts.text("camera").unwrap_or("900").to_string();
    let cam: f64 = camera
        .parse()
        .map_err(|_| format!("bench: invalid --camera \"{camera}\""))?;
    if !cam.is_finite() || cam <= 0.0 {
        return Err(format!("bench: invalid --camera \"{camera}\""));
    }
    let vpk = opts.text("vpk").map(String::from);
    let skills_spec = opts
        .text("skills")
        .unwrap_or_else(|| scene::default_skills_for(&hero));
    let skills = scene::read_skills(skills_spec)?;

    let steam = find_steam();
    let keys = player_keys(&steam);
    let inspect_key = opts
        .text("inspect-key")
        .map(String::from)
        .or_else(|| scene::bind_of(&keys, "InspectHeroInWorld"))
        .unwrap_or_else(|| "i".into())
        .to_ascii_lowercase();
    let console_name = opts
        .text("console-key")
        .map(String::from)
        .or_else(|| scene::bind_of(&keys, "Console"))
        .unwrap_or_else(|| "`".into());
    let console_key = scene::scan_code(&console_name);

    let ps_dir = find_ps_dir()?;

    if dota_running() {
        return Err(
            "bench: Dota is running; close it first, the bench does not take over a game".into(),
        );
    }
    // it fills the screen and clicks: once it clicked into a video somebody was watching
    let idle: i64 = ps(&ps_dir, "idle.ps1", &[])?.trim().parse().unwrap_or(0);
    if idle < 120 && !opts.has("now") {
        return Err(format!(
            "bench: somebody used this computer {idle} s ago; the bench takes the screen and clicks, so run it when the computer is free, or with --now when its owner says so"
        ));
    }

    let settings = app_settings();
    let game = settings["dotaGamePath"]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or("bench: no game folder in the app settings")?
        .to_string();
    let game_path = PathBuf::from(&game);
    let log = game_path.join("dota").join("console.log");

    // a failed spawn would leave the mod installed, so check Steam before touching the game folder
    if !Path::new(&steam).exists() {
        return Err(format!(
            "bench: no Steam at {steam}; set STEAM to steam.exe"
        ));
    }

    let out_dir = make_out_dir(opts.text("out"))?;
    let guard = BenchGuard::new();

    if let Some(ref vpk_arg) = vpk {
        let lang = settings["langSuffix"]
            .as_str()
            .filter(|s| !s.is_empty())
            .unwrap_or("russian");
        let placed = schema::install_mod(Path::new(&resolve(vpk_arg)), &game_path, lang)?;
        // the guard first: a line that cannot be written must not leave the mod in the game
        let at = placed.file.display().to_string();
        guard.set_placed(placed);
        tell!(out, "bench: mod in {at}");
        out.flush().map_err(|e| e.to_string())?;
    }

    if let Some(table) = opts.text("schema") {
        // safe mode off in the app: a patch an update unsigned is applied again, as the app's next start would
        let heal = (settings["schemaPatch"].as_bool() == Some(true)).then(|| {
            PathBuf::from(std::env::var("APPDATA").unwrap_or_default())
                .join("Dota 2 Mod Manager")
                .join("backups")
                .join("patch")
        });
        let placed_schema =
            schema::place_schema(Path::new(&resolve(table)), &game_path, heal.as_deref())?;
        guard.set_schema(placed_schema);
        tell!(out, "bench: item table in dota_mods");
        out.flush().map_err(|e| e.to_string())?;
    }

    let menu_wait: f64 = opts
        .text("menu-wait")
        .unwrap_or("25")
        .parse()
        .unwrap_or(25.0);
    let idle_seconds: f64 = opts
        .text("idle-seconds")
        .unwrap_or("0")
        .parse()
        .unwrap_or(0.0);

    let cfg = BenchConfig {
        hero,
        camera,
        cam,
        vpk,
        skills,
        inspect_key,
        console_key,
        out_dir: out_dir.clone(),
        ps_dir,
        steam,
        log,
        menu: opts.has("menu"),
        menu_wait,
        clicks: opts.text("clicks").map(String::from),
        fps: opts.has("fps"),
        against: opts.text("against").map(String::from),
        map: opts.text("map").map(String::from),
        towers: opts.has("towers"),
        units: opts.text("units").map(String::from),
        look: opts.text("look").map(String::from),
        idle_seconds,
        death: opts.has("death"),
        spawn: opts.has("spawn"),
        short: opts.has("short"),
        sound: opts.text("sound").map(String::from),
    };

    let result = run_session(&cfg, &guard, out);
    let cleaned = guard.finish(out);
    match result {
        Err(e) => match cleaned {
            Ok(()) => Err(e),
            Err(left) => Err(format!("{e}\n{left}")),
        },
        Ok(_) if cleaned.is_err() => cleaned.map(|()| 1),
        Ok(Some(shots)) => {
            tell!(out, "bench: {shots} pictures in {}", out_dir.display());
            Ok(0)
        }
        Ok(None) => Ok(0),
    }
}
