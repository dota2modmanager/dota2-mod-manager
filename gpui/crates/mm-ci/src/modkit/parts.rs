//! The parts of modkit that decide things, apart from the parts that touch the disk or the game,
//! so a test can hold them to what they promise (tests.rs).

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use mm_core::js;
use serde_json::Value;

/// A command line: the words that stand alone, and the flags with the values each was given (none
/// for a flag that stands alone).
#[derive(Debug, Default)]
pub struct Opts {
    pub words: Vec<String>,
    flags: Vec<(String, Vec<String>)>,
}

impl Opts {
    /// Every value a flag was given: one given twice collects them (`--include a --include b`).
    pub fn list(&self, key: &str) -> &[String] {
        self.flags.iter().find(|(k, _)| k == key).map_or(&[], |(_, v)| v)
    }
    pub fn text(&self, key: &str) -> Option<&str> {
        self.list(key).last().map(String::as_str)
    }
    pub fn has(&self, key: &str) -> bool {
        self.flags.iter().any(|(k, _)| k == key)
    }
    pub fn word(&self, at: usize) -> Option<&str> {
        self.words.get(at).map(String::as_str).filter(|w| !w.is_empty())
    }
}

/// A flag takes the next word as its value unless that word is another flag; `bare` ones stand
/// alone.
pub fn parse_args(argv: &[String], bare: &[&str]) -> Opts {
    let mut out = Opts::default();
    let mut words = argv.iter().peekable();
    while let Some(a) = words.next() {
        let Some(key) = a.strip_prefix("--") else {
            out.words.push(a.clone());
            continue;
        };
        let value = if bare.contains(&key) { None } else { words.next_if(|n| !n.starts_with("--")) };
        let at = out.flags.iter().position(|(k, _)| k == key).unwrap_or_else(|| {
            out.flags.push((key.to_string(), vec![]));
            out.flags.len() - 1
        });
        out.flags[at].1.extend(value.cloned());
    }
    out
}

/// "255,0,0", "#ff0000" or "ff0000" as [r, g, b].
pub fn parse_color(text: &str) -> Option<[f64; 3]> {
    let s = js::trim(text);
    let hex = s.strip_prefix('#').unwrap_or(s);
    if hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        let at = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).map(f64::from).ok();
        return Some([at(0)?, at(2)?, at(4)?]);
    }
    let mut parts = Vec::new();
    let mut gap = false;
    let mut word = String::new();
    for c in s.chars() {
        if c == ',' || c == ';' || js::is_space(c) {
            if !gap {
                parts.push(std::mem::take(&mut word));
            }
            gap = true;
        } else {
            gap = false;
            word.push(c);
        }
    }
    parts.push(word);
    let all: Vec<f64> = parts.into_iter().map(|p| js::to_number(&Value::String(p))).collect();
    let rgb: [f64; 3] = all.try_into().ok()?;
    rgb.iter().all(|n| n.fract() == 0.0 && (0.0..=255.0).contains(n)).then_some(rgb)
}

/// The two colours of a two-pass recolour toward `target` (mm-core's recolor::shade): pass 1 to the
/// target's hue at full saturation and brightness, which gives every colour that hue and keeps its
/// own saturation and brightness; pass 2 from that hue at half saturation to the target, which
/// leaves the hue and scales saturation by 2 x the target's and brightness by the target's. One pass
/// with a `from` turns every hue by the same angle, and a hero whose effects run from yellow-green
/// to teal (Necrophos) came out purple and orange.
pub fn two_pass(target: [f64; 3]) -> ([f64; 3], [f64; 3]) {
    let [r, g, b] = target.map(|n| n / 255.0);
    let max = r.max(g).max(b);
    let d = max - r.min(g).min(b);
    let mut h = 0.0;
    if d != 0.0 {
        h = if max == r {
            ((g - b) / d) % 6.0
        } else if max == g {
            (b - r) / d + 2.0
        } else {
            (r - g) / d + 4.0
        };
    }
    h = (h * 60.0 + 360.0) % 360.0;
    let at = |c: f64| {
        let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
        let m = 1.0 - c;
        let rgb = match (h / 60.0) as u8 {
            0 => [c, x, 0.0],
            1 => [x, c, 0.0],
            2 => [0.0, c, x],
            3 => [0.0, x, c],
            4 => [x, 0.0, c],
            _ => [c, 0.0, x],
        };
        rgb.map(|n| js::round((n + m) * 255.0))
    };
    (at(1.0), at(0.5))
}

/// The game's own name for a hero ("necrolyte") from what a person writes: the id itself,
/// "Necrophos", "queen of pain". `display` is mm-core's table, id to name.
pub fn hero_id<'a>(text: &str, display: impl IntoIterator<Item = (&'a String, &'a String)>) -> Option<String> {
    let s = js::trim(text).to_lowercase();
    if s.is_empty() {
        return None;
    }
    if let Some((id, _)) = display.into_iter().find(|(_, name)| name.to_lowercase() == s) {
        return Some(id.clone());
    }
    // a run of spaces and hyphens is one underscore, and an apostrophe is nothing
    let mut out = String::new();
    let mut gap = false;
    for c in s.strip_prefix("npc_dota_hero_").unwrap_or(&s).chars() {
        let between = c == '-' || js::is_space(c);
        if between && !gap {
            out.push('_');
        } else if !between && c != '\'' {
            out.push(c);
        }
        gap = between;
    }
    Some(out)
}

/// A path as the game writes one: lower case, forward slashes.
pub fn game_path(p: &str) -> String {
    p.to_lowercase().replace('\\', "/")
}

/// Which of the game's particles are a hero's own: its folder under particles/units/heroes, and
/// the status effects named after it (Necrophos' Ghost Shroud tint lives in particles/status_fx).
/// `extra` adds folders of one's own choosing, such as an item's particles/econ/items/<hero>/.
pub fn hero_particle_paths<'a>(paths: impl IntoIterator<Item = &'a str>, hero: &str, extra: &[String]) -> Vec<&'a str> {
    let own = format!("particles/units/heroes/hero_{hero}/");
    let status = format!("particles/status_fx/status_effect_{hero}");
    let more: Vec<String> = extra.iter().map(|p| game_path(p)).collect();
    let mut out: Vec<&str> = paths
        .into_iter()
        .filter(|p| p.ends_with(".vpcf_c"))
        .filter(|p| {
            p.starts_with(&own)
                || p.strip_prefix(status.as_str()).is_some_and(|r| r.starts_with(['_', '.']))
                || more.iter().any(|m| p.starts_with(m.as_str()))
        })
        .collect();
    out.sort_unstable();
    out
}

/// The heroes that have a particle folder, for "did you mean" when a name matches none.
pub fn heroes_with_particles<'a>(paths: impl IntoIterator<Item = &'a str>) -> Vec<&'a str> {
    let mut all: Vec<&str> = paths
        .into_iter()
        .filter_map(|p| p.strip_prefix("particles/units/heroes/hero_")?.split_once('/'))
        .map(|(hero, _)| hero)
        .filter(|h| !h.is_empty())
        .collect();
    all.sort_unstable();
    all.dedup();
    all
}

/// The pak01 paths that hold every word (any case), at most `limit` of them.
pub fn find_paths<'a>(paths: impl IntoIterator<Item = &'a str>, words: &[String], ext: Option<&str>, limit: usize) -> Vec<&'a str> {
    let want: Vec<String> = words.iter().map(|w| w.to_lowercase()).collect();
    let ext = ext.map(|e| if e.starts_with('.') { e.to_string() } else { format!(".{e}") });
    paths
        .into_iter()
        .filter(|p| ext.as_ref().is_none_or(|e| p.ends_with(e.as_str())))
        .filter(|p| want.iter().all(|w| p.contains(w.as_str())))
        .take(limit)
        .collect()
}

/// A compiled texture at a path the game has, not named in `keep`: the compiler's copy of a shared
/// picture. Interface pictures (panorama's, and the minimap sheet) are never such a copy: no
/// material names them, so one is in a mod only because `modkit pictures` made it to replace the
/// game's. Left out as shared, a mod's new ability icons were dropped from the pack without a word
/// and the game showed Valve's.
pub fn is_shared_texture(rel: &str, in_game: bool, keep: &HashSet<String>) -> bool {
    !rel.starts_with("panorama/")
        && !rel.starts_with("materials/vgui/")
        && rel.ends_with(".vtex_c")
        && in_game
        && !keep.contains(rel)
}

/// Every file under `root` as (relative path with "/", the file), junk left out.
pub fn walk_files(root: &Path) -> Result<Vec<(String, PathBuf)>, String> {
    const JUNK: [&str; 6] = ["thumbs.db", "desktop.ini", ".ds_store", ".git", ".gitignore", "__macosx"];
    fn walk(dir: &Path, prefix: &str, out: &mut Vec<(String, PathBuf)>) -> Result<(), String> {
        for e in js::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))? {
            let name = e.file_name().to_string_lossy().into_owned();
            let kind = e.file_type().map_err(|e| e.to_string())?;
            if JUNK.contains(&name.to_lowercase().as_str()) || kind.is_symlink() {
                continue;
            }
            let rel = format!("{prefix}{name}");
            if kind.is_dir() {
                walk(&e.path(), &format!("{rel}/"), out)?;
            } else if kind.is_file() {
                out.push((rel, e.path()));
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    walk(root, "", &mut out)?;
    Ok(out)
}

/// Is this a source resourcecompiler takes, which the game itself does not read?
pub fn is_source(path: &str) -> bool {
    const SOURCES: [&str; 12] =
        ["vmdl", "vmat", "vpcf", "vtex", "vsndevts", "vsnd", "wav", "mp3", "vsnap", "vanmgrph", "vjs", "vxml"];
    path.rsplit_once('.').is_some_and(|(_, ext)| SOURCES.contains(&ext.to_lowercase().as_str()))
}

/// A name an addon's folder can have.
pub fn is_addon_name(s: &str) -> bool {
    (1..=64).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

/// Where a tool may be, in the order to look: an environment variable naming it, its names on PATH,
/// folders whose children are version folders (Blender 5.2/), then files.
#[derive(Debug, Default, Clone)]
pub struct Candidates {
    pub env: Option<String>,
    pub names: Vec<&'static str>,
    pub glob_dirs: Vec<PathBuf>,
    pub files: Vec<PathBuf>,
}

fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.is_empty())
}

/// The user's home folder.
pub fn home() -> PathBuf {
    PathBuf::from(env(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).unwrap_or_default())
}

pub fn blender() -> Candidates {
    let win = cfg!(windows);
    let programs = env("ProgramFiles").unwrap_or_else(|| "C:/Program Files".into());
    Candidates {
        env: env("BLENDER"),
        names: vec![if win { "blender.exe" } else { "blender" }],
        glob_dirs: if win { vec![Path::new(&programs).join("Blender Foundation")] } else { vec![] },
        files: if win {
            vec![]
        } else {
            ["/Applications/Blender.app/Contents/MacOS/Blender", "/usr/bin/blender", "/snap/bin/blender"].map(PathBuf::from).to_vec()
        },
    }
}

pub fn vrf() -> Candidates {
    let name = if cfg!(windows) { "Source2Viewer-CLI.exe" } else { "Source2Viewer-CLI" };
    Candidates { env: env("VRF_CLI"), names: vec![name], glob_dirs: vec![], files: vec![home().join("Tools").join("vrf").join(name)] }
}

pub fn python() -> Candidates {
    let win = cfg!(windows);
    let local = env("LOCALAPPDATA").map_or_else(|| home().join("AppData").join("Local"), PathBuf::from);
    Candidates {
        env: env("PYTHON"),
        names: if win { vec!["python.exe", "py.exe"] } else { vec!["python3", "python"] },
        glob_dirs: if win { vec![local.join("Programs").join("Python")] } else { vec![] },
        files: vec![],
    }
}

/// The first candidate that exists.
pub fn locate(c: &Candidates) -> Option<PathBuf> {
    let on_path: Vec<PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    locate_in(c, &on_path, &|p| p.exists(), &js::dir_names)
}

/// `locate` over a PATH and a disk given to it.
pub fn locate_in(
    c: &Candidates,
    on_path: &[PathBuf],
    exists: &dyn Fn(&Path) -> bool,
    list: &dyn Fn(&Path) -> Vec<String>,
) -> Option<PathBuf> {
    if let Some(e) = c.env.as_ref().map(PathBuf::from).filter(|e| exists(e)) {
        return Some(e);
    }
    let under = |dir: &Path| c.names.iter().map(|n| dir.join(n)).find(|p| exists(p));
    if let Some(found) = on_path.iter().filter(|d| !d.as_os_str().is_empty()).find_map(|d| under(d)) {
        return Some(found);
    }
    for base in &c.glob_dirs {
        let mut kids = list(base);
        kids.sort();
        // newest version first
        if let Some(found) = kids.iter().rev().find_map(|k| under(&base.join(k))) {
            return Some(found);
        }
    }
    c.files.iter().find(|f| exists(f)).cloned()
}
