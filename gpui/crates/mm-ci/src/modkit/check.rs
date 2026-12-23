//! `modkit check`: what is on this computer for making mods, and how to get what is missing. The
//! first thing an assistant runs, so it knows which recipes it can follow before it promises any.

use std::ffi::OsStr;
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use mm_core::js;
use serde_json::{json, Value};

use super::parts::{blender, locate, python, vrf, Opts};
use crate::game::game_folder;
use crate::Out;

/// What a program prints, or None when it does not start, fails, or takes over 20 seconds.
fn printed<S: AsRef<OsStr>>(exe: &Path, args: &[S]) -> Option<String> {
    let mut child =
        Command::new(exe).args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    let mut pipe = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut text = Vec::new();
        let _ = pipe.read_to_end(&mut text);
        text
    });
    let started = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().ok()? {
            break status;
        }
        if started.elapsed() > Duration::from_secs(20) {
            let _ = (child.kill(), child.wait());
            return None;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let text = reader.join().ok()?;
    status.success().then(|| js::trim(&String::from_utf8_lossy(&text)).to_string())
}

struct Row {
    name: &'static str,
    ok: bool,
    found: Option<String>,
    fix: &'static str,
    need: &'static str,
}

pub fn check(opts: &Opts, out: Out) -> Result<u8, String> {
    let mut rows = Vec::new();
    let game = game_folder(opts.text("game")).ok();
    rows.push(Row {
        name: "dota 2",
        ok: game.is_some(),
        found: game.clone(),
        fix: "Install Dota 2 in Steam, or pass --game \"<...>/dota 2 beta/game\"",
        need: "everything",
    });

    let compiler = game.as_ref().map(|g| js::path_join(&[g, "bin", "win64", "resourcecompiler.exe"]));
    rows.push(Row {
        name: "workshop tools",
        ok: compiler.as_ref().is_some_and(|c| Path::new(c).exists()),
        found: compiler,
        fix: "Steam > Dota 2 > Properties > DLC > tick \"Dota 2 Workshop Tools\" (Windows only)",
        need: "new models, materials, textures, sounds, clips: anything compiled",
    });

    let viewer = locate(&vrf()).map(|p| p.display().to_string());
    rows.push(Row {
        name: "vrf",
        ok: viewer.is_some(),
        found: viewer,
        fix: "Download Source2Viewer-CLI from https://github.com/ValveResourceFormat/ValveResourceFormat/releases, put it on PATH or set VRF_CLI",
        need: "decompiling the game's models, materials, particles and clips into editable sources",
    });

    let blender = locate(&blender());
    rows.push(Row {
        name: "blender",
        ok: blender.is_some(),
        found: blender.map(|b| match printed(&b, &["--version"]) {
            Some(v) if !v.is_empty() => format!("{} ({})", b.display(), js::trim(v.lines().next().unwrap_or(""))),
            _ => b.display().to_string(),
        }),
        fix: "Install Blender 4.2 or newer from https://www.blender.org (or set BLENDER); add the SourceIO add-on for importing game models",
        need: "new or changed meshes, rigging, animation clips, renders of the result",
    });

    let py = locate(&python());
    let libs = py
        .as_ref()
        .and_then(|p| printed(p, &["-c", "import PIL, numpy; print(PIL.__version__, numpy.__version__)"]))
        .filter(|l| !l.is_empty());
    rows.push(Row {
        name: "python",
        ok: py.is_some() && libs.is_some(),
        found: py.map(|p| match libs.as_deref().and_then(|l| l.split_once(' ')) {
            Some((pillow, numpy)) => format!("{} (Pillow {pillow}, numpy {numpy})", p.display()),
            None => format!("{} (no Pillow/numpy)", p.display()),
        }),
        fix: "Install Python 3.11+ and run: python -m pip install pillow numpy",
        need: "textures, the scripts in skills/dota2-modding/scripts",
    });

    if opts.has("json") {
        let all: Vec<Value> = rows
            .iter()
            .map(|r| json!({ "name": r.name, "ok": r.ok, "found": r.found, "fix": r.fix, "need": r.need }))
            .collect();
        tell!(out, "{}", js::stringify(&Value::Array(all), "  "));
        return Ok(0);
    }
    for r in &rows {
        let mark = if r.ok { "ok     " } else { "MISSING" };
        tell!(out, "{mark}  {:<15} {}", r.name, r.found.as_deref().unwrap_or(""));
        if !r.ok {
            tell!(out, "         for: {}\n         fix: {}", r.need, r.fix);
        }
    }
    let missing: Vec<&str> = rows.iter().filter(|r| !r.ok).map(|r| r.name).collect();
    if missing.is_empty() {
        tell!(out, "\neverything is here.");
    } else {
        tell!(
            out,
            "\nmissing: {}. Recolours and items from the game's own files need only dota 2.",
            missing.join(", ")
        );
    }
    Ok(0)
}
