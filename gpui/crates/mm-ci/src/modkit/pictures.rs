//! `modkit pictures`: a hero's pictures in the game's interface, out as PNG and back in.
//!
//!   modkit pictures necrolyte --out work/pics
//!     ability icons, the top-bar portrait, the minimap and pick-screen icons, the pick card, as PNG
//!     under their game paths (work/pics/panorama/images/...), and the minimap sheet with the hero's
//!     32x32 cell (needs Source2Viewer: the sheet is block-compressed)
//!   modkit pictures necrolyte --from work/pics --addon my_mod --out work/mod
//!     every PNG under --from compiled back under its own path; a 32x32 work/pics/minimap.png goes
//!     into the hero's cell of the minimap sheet; a hover video at
//!     panorama/videos/heroes/npc_dota_hero_<hero>.webm is copied as it is
//!
//! Panorama compiles a picture only through a stylesheet that names it, so a stylesheet naming all
//! of them is compiled with -r and left out of the mod; only the pictures go in.

use std::path::{Path, PathBuf};
use std::process::Command;

use mm_core::vpk::Index;
use mm_core::{data, js, resource, vtex};
use serde_json::{Map, Value};
use sha1::{Digest, Sha1};

use super::commands::{addon_folders, run_compiler};
use super::parts::{hero_id, is_addon_name, locate, python, vrf, walk_files, Opts};
use crate::game::{copy_file, pak01, read_file, read_game, write_file, RUN};
use crate::Out;

const IMAGES: &str = "panorama/images/";
const COMPILED: &str = "_png.vtex_c";

/// The panorama pictures of a hero in pak01: compiled path, PNG path.
pub fn hero_pictures<'a>(paths: impl IntoIterator<Item = &'a str>, hero: &str) -> Vec<(&'a str, String)> {
    let mine = |name: &str| {
        if let Some(icon) = name.strip_prefix("spellicons/") {
            let own = icon.strip_prefix(hero).and_then(|r| r.strip_prefix('_'));
            return own.is_some_and(|r| !r.is_empty() && !r.contains('/'));
        }
        name.strip_prefix("heroes/").is_some_and(|n| {
            let n = n.strip_prefix("icons/").or_else(|| n.strip_prefix("selection/")).unwrap_or(n);
            n.strip_prefix("npc_dota_hero_") == Some(hero)
        })
    };
    paths
        .into_iter()
        .filter_map(|p| {
            let name = p.strip_prefix(IMAGES)?.strip_suffix(COMPILED)?;
            mine(name).then(|| (p, format!("{IMAGES}{name}.png")))
        })
        .collect()
}

#[derive(Debug, PartialEq)]
pub struct Cell {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// The hero's cell in the minimap sheet, from scripts/mod_textures.txt.
pub fn minimap_cell(text: &str, hero: &str) -> Option<Cell> {
    let body = &text[text.find(&format!("\"minimap_heroicon_npc_dota_hero_{hero}\""))?..];
    let body = &body[..body.find('}').unwrap_or(body.len())];
    let n = |key: &str| -> Option<u32> {
        let after = body.split_once(&format!("\"{key}\""))?.1.trim_start();
        after.strip_prefix('"')?.split_once('"')?.0.parse().ok()
    };
    Some(Cell { x: n("x")?, y: n("y")?, width: n("width")?, height: n("height")? })
}

/// A stylesheet naming each picture, which is what makes panorama's compiler build them.
pub fn naming_sheet(pngs: &[&str]) -> String {
    let rule = |(i, p): (usize, &&str)| {
        format!(".mm{i} {{ background-image: url(\"file://{{images}}/{}\"); }}\n", p.strip_prefix(IMAGES).unwrap_or(p))
    };
    pngs.iter().enumerate().map(rule).collect()
}

fn sha(file: &Path) -> Result<String, String> {
    Ok(crate::hex(&Sha1::digest(read_file(file)?)))
}

/// The extracted PNGs' fingerprints: what was not edited stays out.
const MANIFEST: &str = "pictures.json";
const MINIMAP_VMAT: &str = "materials/vgui/hud/minimap_hero_sheet.vmat_c";
const MINIMAP_PNG: &str = "panorama/images/mods/minimap_hero_sheet.png";

fn sheet_texture(index: &Index) -> Result<String, String> {
    let material = read_game(index, MINIMAP_VMAT)?.ok_or_else(|| format!("no {MINIMAP_VMAT} in pak01"))?;
    let named = resource::references(&material).map_err(|e| e.to_string())?;
    let texture = named.into_iter().find(|r| r.ends_with(".vtex"));
    texture.map(|t| format!("{t}_c")).ok_or_else(|| "the minimap sheet names no texture".into())
}

pub fn pictures(opts: &Opts, out: Out) -> Result<u8, String> {
    let (game, index) = pak01(opts.text("game"))?;
    let hero = opts.word(0).and_then(|h| hero_id(h, data::hero_display()));
    let (Some(hero), Some(dir)) = (hero, opts.text("out")) else {
        return Err("usage: modkit pictures <hero> --out <dir> [--from <pictures dir> --addon <name>]".into());
    };
    let cells = read_game(&index, "scripts/mod_textures.txt")?.unwrap_or_default();
    let cell = minimap_cell(&String::from_utf8_lossy(&cells), &hero);
    if let Some(from) = opts.text("from") {
        return build(opts, &game, &index, &hero, cell, Path::new(from), Path::new(dir), out);
    }

    let found = hero_pictures(index.paths(), &hero);
    if found.is_empty() {
        return Err(format!("no pictures of {hero} in pak01"));
    }
    let viewer = locate(&vrf());
    let tmp = std::env::temp_dir().join(format!("modkit-{}", std::process::id()));
    let mut tries = 0;
    // most are a PNG inside the resource; the rest are block-compressed and need Source2Viewer
    let mut to_png = |rel: &str, to: &Path| -> Result<bool, String> {
        let data = read_game(&index, rel)?.ok_or_else(|| format!("no {rel} in pak01"))?;
        if let Some(png) = vtex::png_from_vtex(&data) {
            return write_file(to, png).map(|()| true);
        }
        let Some(viewer) = &viewer else { return Ok(false) };
        // Source2Viewer names its output after the input: a folder of its own for each, then a move
        tries += 1;
        let at = tmp.join(tries.to_string());
        let file = at.join(Path::new(rel).file_name().unwrap_or_default());
        write_file(&file, &data)?;
        let run = Command::new(viewer).arg("-i").arg(&file).arg("-o").arg(at.join("out")).arg("-d").output();
        run.map_err(|e| format!("{}: {e}", viewer.display()))?;
        let made = walk_files(&at)?.into_iter().find(|(name, _)| name.ends_with(".png"));
        made.map(|(_, png)| copy_file(&png, to)).transpose().map(|m| m.is_some())
    };
    let mut missed = 0;
    let mut prints = Map::new();
    for (rel, png) in &found {
        let to = Path::new(dir).join(png);
        if to_png(rel, &to)? {
            tell!(out, "{png}");
            prints.insert(png.clone(), sha(&to)?.into());
        } else {
            tell!(out, "skipped {rel}: block-compressed, needs Source2Viewer");
            missed += 1;
        }
    }
    write_file(&Path::new(dir).join(MANIFEST), js::stringify(&Value::Object(prints), " ").as_bytes())?;
    match &cell {
        Some(cell) if to_png(&sheet_texture(&index)?, &Path::new(dir).join("minimap_hero_sheet.png"))? => tell!(
            out,
            "minimap_hero_sheet.png: {hero} is the {}x{} cell at {},{}. Draw a minimap.png of that size next to it to replace it.",
            cell.width,
            cell.height,
            cell.x,
            cell.y
        ),
        _ => missed += 1,
    }
    let _ = std::fs::remove_dir_all(&tmp);
    if missed > 0 {
        tell!(out, "{missed} picture(s) need Source2Viewer (modkit check)");
    }
    tell!(out, "\nEdit the PNGs in place (same size, keep the alpha), then:\n  {RUN} modkit pictures {hero} --from {dir} --addon <name> --out <mod dir>");
    Ok(0)
}

/// The hero's cell of the minimap sheet with a new picture in it.
const PASTE: &str = r#"import sys
from PIL import Image
s=Image.open(sys.argv[1]).convert("RGBA")
x,y,w,h=map(int,sys.argv[4:8])
s.paste(Image.new("RGBA",(w,h)),(x,y))
s.alpha_composite(Image.open(sys.argv[2]).convert("RGBA").resize((w,h),Image.LANCZOS),(x,y))
s.save(sys.argv[3])"#;

#[allow(clippy::too_many_arguments)]
fn build(
    opts: &Opts,
    game: &str,
    index: &Index,
    hero: &str,
    cell: Option<Cell>,
    from: &Path,
    dir: &Path,
    out: Out,
) -> Result<u8, String> {
    let addon = opts
        .text("addon")
        .filter(|a| is_addon_name(a))
        .ok_or("--addon <name> (lower case, digits, _) to compile in")?;
    let (content, compiled) = addon_folders(game, addon);
    let manifest = from.join(MANIFEST);
    let prints: Value = if manifest.exists() {
        serde_json::from_slice(&read_file(&manifest)?).map_err(|e| format!("{}: {e}", manifest.display()))?
    } else {
        Value::Null
    };
    let mut pngs = Vec::new();
    for (rel, abs) in walk_files(from)? {
        if rel.starts_with(IMAGES) && rel.ends_with(".png") && prints[&rel].as_str() != Some(&sha(&abs)?) {
            pngs.push(rel);
        }
    }
    let minimap = from.join("minimap.png");
    let mut sheet_out = None;
    if minimap.exists() {
        let cell = cell.ok_or_else(|| format!("no minimap cell for {hero} in scripts/mod_textures.txt"))?;
        let sheet = from.join("minimap_hero_sheet.png");
        if !sheet.exists() {
            return Err("minimap.png needs minimap_hero_sheet.png next to it: run modkit pictures <hero> --out first".into());
        }
        let py = locate(&python()).ok_or("the minimap needs Python with Pillow (modkit check)")?;
        let to = content.join(MINIMAP_PNG);
        std::fs::create_dir_all(to.parent().unwrap_or(&content)).map_err(|e| format!("{}: {e}", to.display()))?;
        let done = Command::new(&py)
            .args(["-c", PASTE])
            .args([&sheet, &minimap, &to])
            .args([cell.x, cell.y, cell.width, cell.height].map(|n| n.to_string()))
            .output()
            .map_err(|e| format!("{}: {e}", py.display()))?;
        if !done.status.success() {
            return Err(format!("the minimap sheet: {}", String::from_utf8_lossy(&done.stderr)));
        }
        sheet_out = Some(sheet_texture(index)?);
    }
    for rel in &pngs {
        copy_file(&from.join(rel), &content.join(rel))?;
    }
    let mut written: Vec<String> = Vec::new();
    let mut named: Vec<&str> = pngs.iter().map(String::as_str).collect();
    named.extend(sheet_out.as_ref().map(|_| MINIMAP_PNG));
    if !named.is_empty() {
        let css: PathBuf = js::path_join(&[&content.to_string_lossy(), "panorama/styles/mods_pictures.css"]).into();
        write_file(&css, naming_sheet(&named).as_bytes())?;
        std::fs::create_dir_all(&compiled).map_err(|e| format!("{}: {e}", compiled.display()))?;
        run_compiler(game, &[css.display().to_string()], &["-r"])?.or_fail()?;
        let built = |png: &str| format!("{}{COMPILED}", png.strip_suffix(".png").unwrap_or(png));
        let mut pairs: Vec<(String, String)> = pngs.iter().map(|p| (built(p), built(p))).collect();
        pairs.extend(sheet_out.map(|to| (built(MINIMAP_PNG), to)));
        for (made, to) in pairs {
            copy_file(&compiled.join(made), &dir.join(&to))?;
            written.push(to);
        }
    }
    let video = format!("panorama/videos/heroes/npc_dota_hero_{hero}.webm");
    if from.join(&video).exists() {
        copy_file(&from.join(&video), &dir.join(&video))?;
        written.push(video);
    }
    for w in &written {
        tell!(out, "{w}");
    }
    tell!(out, "\n{} file(s) in {}", written.len(), dir.display());
    Ok(0)
}
