//! The modkit commands that read the game or write a mod: find, extract, recolor, pack, compile.
//! Each prints what it did in a form an assistant can read back, and writes only where it is told.

use std::path::{Path, PathBuf};
use std::process::Command;

use mm_core::kv3::{self, Node, Value};
use mm_core::recolor::{lift_for_mod2x, recolor_resource, Options};
use mm_core::{data, js, resource, vpk, vpk_pack};

use super::parts::{
    find_paths, game_path, hero_id, hero_particle_paths, heroes_with_particles, is_addon_name, is_shared_texture,
    is_source, parse_color, two_pass, walk_files, Opts,
};
use crate::game::{game_folder, pak01, read_file, read_game, resolve, write_file, RUN};
use crate::Out;

fn need<'a>(v: Option<&'a str>, what: &str) -> Result<&'a str, String> {
    v.filter(|s| !s.is_empty()).ok_or_else(|| format!("missing {what}"))
}
fn need_words<'a>(opts: &'a Opts, what: &str) -> Result<&'a [String], String> {
    if opts.words.is_empty() {
        Err(format!("missing {what}"))
    } else {
        Ok(&opts.words)
    }
}

/// modkit find <words...> [--ext vpcf_c] [--limit 200]
pub fn find(opts: &Opts, out: Out) -> Result<u8, String> {
    let (_, index) = pak01(opts.text("game"))?;
    let words = need_words(opts, "words to look for")?;
    let limit = opts.text("limit").and_then(|l| l.parse().ok()).filter(|l| *l > 0).unwrap_or(200);
    let hits = find_paths(index.paths(), words, opts.text("ext"), limit);
    for p in &hits {
        tell!(out, "{p}");
    }
    let more = if hits.len() >= limit { " (limit reached: add words or --limit)" } else { "" };
    tell!(out, "\n{} path(s){more}", hits.len());
    Ok(0)
}

/// modkit extract <path or folder prefix>... --out <dir>: the game's compiled files, as they are.
pub fn extract(opts: &Opts, out: Out) -> Result<u8, String> {
    let (_, index) = pak01(opts.text("game"))?;
    let of_mod = opts.text("mod").map(crate::paks::ModFiles::open).transpose()?;
    let dir = need(opts.text("out"), "--out <folder>")?;
    let wants: Vec<String> = match &of_mod {
        Some(_) => opts.words.iter().map(|w| game_path(w)).collect(),
        None => need_words(opts, "a path or folder")?.iter().map(|w| game_path(w)).collect(),
    };
    let wanted = |p: &str| {
        wants.is_empty()
            || wants.iter().any(|w| {
                p.strip_prefix(w.as_str()).is_some_and(|r| r.is_empty() || w.ends_with('/') || r.starts_with('/'))
            })
    };
    let mut n = 0;
    if let Some(m) = &of_mod {
        for (p, data) in m.files.iter().filter(|(p, _)| wanted(p)) {
            write_file(&Path::new(dir).join(p), data)?;
            n += 1;
        }
    } else {
        for p in index.paths().filter(|p| wanted(p)) {
            if let Some(data) = read_game(&index, p)? {
                write_file(&Path::new(dir).join(p), &data)?;
                n += 1;
            }
        }
    }
    tell!(out, "{n} file(s) into {dir}{}", if n == 0 { " - nothing matched: try modkit find" } else { "" });
    Ok(0)
}

/// modkit recolor <hero> <colour> --out <dir> [--include <folder>]... [--one-pass]
/// A hero's own particles (and its status effects) in one colour, compiled and ready to pack.
pub fn recolor(opts: &Opts, out: Out) -> Result<u8, String> {
    let (_, index) = pak01(opts.text("game"))?;
    let hero = hero_id(need(opts.word(0), "a hero (necrolyte, \"Necrophos\")")?, data::hero_display())
        .ok_or("missing a hero (necrolyte, \"Necrophos\")")?;
    let target = opts.word(1).and_then(parse_color).ok_or("give a colour: 190,6,6 or #be0606")?;
    let dir = need(opts.text("out"), "--out <folder>")?;
    let files = hero_particle_paths(index.paths(), &hero, opts.list("include"));
    if files.is_empty() {
        let start: String = hero.chars().take(4).collect();
        let near: Vec<&str> =
            heroes_with_particles(index.paths()).into_iter().filter(|h| h.contains(start.as_str())).collect();
        return Err(if near.is_empty() {
            format!("no particles for \"{hero}\" (use the game's name: necrolyte, nevermore, zuus...)")
        } else {
            format!("no particles for \"{hero}\"; did you mean {}?", near.join(", "))
        });
    }
    let (first, from) = two_pass(target);
    let own = Options { own: Some(true), ..Default::default() };
    let one = |p: &str| -> Result<(Vec<u8>, usize), String> {
        let raw = read_game(&index, p)?.ok_or("not in the game")?;
        if opts.has("one-pass") {
            let (file, count) = recolor_resource(&raw, target, &own)?;
            return Ok((file, count.changed));
        }
        let (file, count) = recolor_resource(&raw, first, &own)?;
        if count.changed == 0 {
            return Ok((file, 0));
        }
        let (file, count) = recolor_resource(&file, target, &Options { from: Some(from), ..own.clone() })?;
        Ok((file, count.changed))
    };
    let (mut n, mut colours, mut lifted) = (0, 0, 0);
    let mut failed = Vec::new();
    for p in &files {
        // a MOD2X layer keeps some of every channel, or the ground under it takes the colour whole
        let made = one(p).and_then(|(file, changed)| {
            if changed == 0 {
                Ok(None)
            } else {
                lift_for_mod2x(&file, 0.3).map(|(file, up)| Some((file, changed, up)))
            }
        });
        match made {
            Ok(None) => {}
            Ok(Some((file, changed, up))) => {
                write_file(&Path::new(dir).join(p), &file)?;
                lifted += usize::from(up > 0);
                n += 1;
                colours += changed;
            }
            Err(e) => failed.push(format!("{p}: {e}")),
        }
    }
    tell!(out, "{hero}: {n} of {} particle(s) recoloured ({colours} colours) into {dir}", files.len());
    if lifted > 0 {
        tell!(
            out,
            "{lifted} MOD2X particle(s) keep 30% of every channel, so the ground under them is not tinted whole"
        );
    }
    if !failed.is_empty() {
        tell!(out, "left as Valve's (could not read):\n  {}", failed.join("\n  "));
    }
    tell!(out, "Colours drawn in textures (projected rings, colour warps) do not move: see references/recolor.md.");
    Ok(0)
}

/// Every colour warp a node names pointed at another; the ones it named go to `from`, each once.
fn point_warps(n: &mut Node, to: &str, from: &mut Vec<String>) {
    match &mut n.value {
        Value::Str(s) => {
            let low = s.to_lowercase();
            let file = low.rsplit('/').next().unwrap_or("");
            if file.strip_suffix(".vtex").is_some_and(|f| f.contains("colorwarp")) {
                if !from.contains(s) {
                    from.push(s.clone());
                }
                *s = to.to_string();
            }
        }
        Value::Object(m) => m.values_mut().for_each(|v| point_warps(v, to, from)),
        Value::Array { items, .. } => items.iter_mut().for_each(|v| point_warps(v, to, from)),
        _ => {}
    }
}

/// modkit warp <status effect .vpcf_c> <colour warp .vtex> --out <dir>
/// A status effect pointed at another of the game's colour warps, in the compiled file, so the
/// recipe in references/recolor.md needs neither the Workshop Tools nor a compile into the game.
pub fn warp(opts: &Opts, out: Out) -> Result<u8, String> {
    let (_, index) = pak01(opts.text("game"))?;
    // with or without its extension, compiled or source
    let bare = |p: &str, ext: &str| {
        let p = game_path(p);
        let p = p.strip_suffix("_c").unwrap_or(&p);
        p.strip_suffix(ext).unwrap_or(p).to_string()
    };
    let effect =
        format!("{}.vpcf_c", bare(need(opts.word(0), "a status effect (particles/status_fx/<name>.vpcf_c)")?, ".vpcf"));
    let to =
        format!("{}.vtex", bare(need(opts.word(1), "a colour warp (materials/.../colorwarp_rupture.vtex)")?, ".vtex"));
    let dir = need(opts.text("out"), "--out <folder>")?;
    let raw = read_game(&index, &effect)?
        .ok_or_else(|| format!("no {effect} in the game: try modkit find status_effect <hero>"))?;
    if !index.has(&format!("{to}_c")) {
        return Err(format!("no {to}_c in the game: try modkit find colorwarp"));
    }
    let say = |e: resource::ResourceError| e.to_string();
    let mut kv = kv3::read(resource::data_block(&raw).map_err(say)?).map_err(|e| e.to_string())?;
    let mut from = Vec::new();
    point_warps(&mut kv.root, &to, &mut from);
    if from.is_empty() {
        return Err(format!("{effect} names no colour warp"));
    }
    let block = kv3::write(&kv).map_err(|e| e.to_string())?;
    let file =
        resource::replace(&raw, "DATA", 0, &block).and_then(|f| resource::with_references(&f, &[&to])).map_err(say)?;
    write_file(&Path::new(dir).join(&effect), &file)?;
    tell!(out, "{effect}: {} -> {to}, into {dir}", from.join(", "));
    Ok(0)
}

/// modkit pack <folder> --out <mod.vpk> [--keep <path>]... [--keep-unchanged]
/// A folder of compiled game files as one VPK. Left out: files byte for byte the game's, and
/// textures at a path the game already has. The compiler writes every texture a material names
/// out again (materials/default/..., a hero's masks), with other bytes, and a mod carrying those
/// replaces a picture every hero shares. A texture meant to replace the game's goes in by --keep.
pub fn pack(opts: &Opts, out: Out) -> Result<u8, String> {
    let dir = need(opts.word(0), "a folder")?;
    let file = need(opts.text("out"), "--out <file.vpk>")?;
    let root = vpk_pack::find_content_root(Path::new(&resolve(dir)), 0)
        .ok_or_else(|| format!("no game folders (models/, materials/, particles/...) under {dir}"))?;
    let index = if opts.has("keep-unchanged") { None } else { Some(pak01(opts.text("game"))?.1) };
    let keep = opts.list("keep").iter().map(|k| game_path(k)).collect();
    let (mut entries, mut shared, mut raw) = (Vec::new(), Vec::new(), Vec::new());
    let mut dropped = 0;
    for (rel, abs) in walk_files(&root)? {
        let data = read_file(&abs)?;
        let key = rel.to_lowercase();
        if let Some(index) = &index {
            // a file that is byte for byte the game's own adds nothing and only takes the game's
            // place when Valve changes it
            if read_game(index, &key)?.is_some_and(|theirs| theirs == data) {
                dropped += 1;
                continue;
            }
            if is_shared_texture(&key, index.has(&key), &keep) {
                shared.push(key);
                continue;
            }
        }
        if is_source(&key) {
            raw.push(key);
        }
        entries.push(vpk::entry_at(&rel, data.into()));
    }
    if entries.is_empty() {
        return Err("nothing to pack: every file is the game's own".into());
    }
    let built = vpk::build(&entries);
    write_file(Path::new(file), &built)?;
    tell!(
        out,
        "{} file(s) from {} into {file} ({} MB); {} left out as the game's own",
        entries.len(),
        root.display(),
        js::to_fixed(built.len() as f64 / 1e6, 1),
        dropped + shared.len()
    );
    if !shared.is_empty() {
        tell!(
            out,
            "left out, textures the game already has (--keep <path> to replace one on purpose):\n  {}",
            shared.join("\n  ")
        );
    }
    if !raw.is_empty() {
        let more = if raw.len() > 8 { " ..." } else { "" };
        raw.truncate(8);
        tell!(out, "warning: source files the game does not read (compile them first): {}{more}", raw.join(", "));
    }
    tell!(out, "Next: {RUN} doctor <vpk>, {RUN} look <vpk> --out look.png, then import it in the app (My mods).");
    Ok(0)
}

/// Valve's compiler in the game's folder.
fn compiler(game: &str) -> Result<String, String> {
    let exe = js::path_join(&[game, "bin", "win64", "resourcecompiler.exe"]);
    if Path::new(&exe).exists() {
        return Ok(exe);
    }
    Err("resourcecompiler.exe not found: install the Dota 2 Workshop Tools (Steam > Dota 2 > Properties > DLC)".into())
}

fn compiler_args(game: &str, sources: &[String], flags: &[&str]) -> Vec<String> {
    let dota = js::path_join(&[game, "dota"]);
    let mut args: Vec<String> = ["-nop4", "-f", "-game", &dota].iter().chain(flags).map(|a| a.to_string()).collect();
    args.extend(sources.iter().flat_map(|s| ["-i".to_string(), s.clone()]));
    args
}

/// Where an addon's sources are, and where Valve's compiler leaves them compiled, which the game
/// does not mount.
pub fn addon_folders(game: &str, addon: &str) -> (PathBuf, PathBuf) {
    let install = Path::new(game).parent().unwrap_or(Path::new("."));
    let at = |parts: &[&str]| PathBuf::from(js::path_join(parts));
    (at(&[&install.to_string_lossy(), "content", "dota_addons", addon]), at(&[game, "dota_addons", addon]))
}

/// modkit compile <addon> [source...] [--dry-run]
/// Valve's resourcecompiler on an addon's sources (content/dota_addons/<addon>/); the compiled
/// files land in game/dota_addons/<addon>/, which the game does not mount, ready for modkit pack.
pub fn compile(opts: &Opts, out: Out) -> Result<u8, String> {
    let game = game_folder(opts.text("game"))?;
    let addon = need(opts.word(0), "an addon name")?;
    if !is_addon_name(addon) {
        return Err("an addon name is lower case letters, digits and _".into());
    }
    let (content, compiled) = addon_folders(&game, addon);
    let exe = compiler(&game)?;
    if !content.exists() {
        if opts.has("dry-run") {
            tell!(out, "no addon yet: modkit compile {addon} makes {}", content.display());
            return Ok(0);
        }
        for dir in [&content, &compiled] {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        tell!(out, "made the addon: put sources under {}", content.display());
        if opts.words.len() < 2 {
            return Ok(0);
        }
    }
    let sources: Vec<String> = if opts.words.len() > 1 {
        opts.words[1..].iter().map(|s| resolve(&content.join(s).to_string_lossy())).collect()
    } else {
        const COMPILED: [&str; 8] = ["vmdl", "vmat", "vpcf", "vtex", "vsndevts", "wav", "mp3", "vsnap"];
        walk_files(&content)?
            .into_iter()
            .filter(|(rel, _)| rel.rsplit_once('.').is_some_and(|(_, e)| COMPILED.contains(&e.to_lowercase().as_str())))
            .map(|(_, abs)| abs.display().to_string())
            .collect()
    };
    if sources.is_empty() {
        return Err(format!("no sources under {}", content.display()));
    }
    if opts.has("dry-run") {
        let args: Vec<String> = compiler_args(&game, &sources, &[])
            .into_iter()
            .map(|a| if a.contains(' ') { format!("\"{a}\"") } else { a })
            .collect();
        tell!(out, "\"{exe}\" {}", args.join(" "));
        return Ok(0);
    }
    let r = run_compiler(&game, &sources, &[])?;
    let worth = |l: &&String| {
        let missing = l.split_once("Warning: ").is_some_and(|(_, w)| w.contains("not found") || w.contains("missing"));
        missing || ["ERROR", "Error", "failed", "OK:"].iter().any(|w| l.contains(w))
    };
    let said: Vec<&String> = r.lines.iter().filter(worth).collect();
    for l in &said[said.len().saturating_sub(60)..] {
        tell!(out, "{}", js::trim(l));
    }
    tell!(out, "compiled files: {}", compiled.display());
    Ok(u8::from(!r.ok))
}

/// What Valve's compiler printed, and whether it succeeded.
pub struct Compiled {
    pub ok: bool,
    pub lines: Vec<String>,
}

impl Compiled {
    /// Itself, or the last lines that say what went wrong.
    pub fn or_fail(self) -> Result<(), String> {
        if self.ok {
            return Ok(());
        }
        let bad: Vec<String> = self.lines.into_iter().filter(|l| l.contains("rror") || l.contains("failed")).collect();
        Err(format!("the compiler failed:\n{}", bad[bad.len().saturating_sub(20)..].join("\n")))
    }
}

/// Does a line count files that failed ("2 failed")?
fn counts_failures(line: &str) -> bool {
    line.match_indices(" failed").any(|(at, _)| {
        let digits = line[..at].bytes().rev().take_while(u8::is_ascii_digit).count();
        line[at - digits..at].bytes().any(|b| b != b'0')
    })
}

/// Valve's resourcecompiler on source files of an addon; flags such as -r go before them.
pub fn run_compiler(game: &str, sources: &[String], flags: &[&str]) -> Result<Compiled, String> {
    let exe = compiler(game)?;
    let done = Command::new(&exe)
        .args(compiler_args(game, sources, flags))
        .current_dir(Path::new(&exe).parent().unwrap_or(Path::new(".")))
        .output()
        .map_err(|e| format!("{exe}: {e}"))?;
    let text = format!("{}{}", String::from_utf8_lossy(&done.stdout), String::from_utf8_lossy(&done.stderr));
    let lines: Vec<String> = js::lines(&text).into_iter().map(String::from).collect();
    let ok = done.status.success() && !lines.iter().any(|l| counts_failures(l));
    Ok(Compiled { ok, lines })
}
