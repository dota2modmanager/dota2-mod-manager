//! What a person asks of the game's own files from the command line: what is wrong with a mod
//! (doctor), what an item takes to build (item-plan), and an item's effects in a colour, towers and
//! trees of another look as a VPK to import (recolor, tower-looks, trees).

use std::path::Path;

use mm_core::vpk::Index;
use mm_core::{data, gem_colors, item_visuals, js, mod_doctor, recolor, schema, tower_looks, tree_sets};

use crate::game::{items_game, pak01, pak01_of, resolve, write_file, RUN};
use crate::paks::{as_vpk, Temp};
use crate::parts::{parse_args, parse_color};
use crate::Out;

/// doctor <mod_dir.vpk> [--game <dir>]: what is wrong with a mod's VPK, found in its files and the
/// game's before anybody starts the game to see it. Exits with 1 when it finds an error, so a
/// script can stop on it.
pub fn doctor(args: &[String], out: Out) -> Result<u8, String> {
    let opts = parse_args(args, &[]);
    let Some(file) = opts.word(0) else {
        mm_core::say!("usage: {RUN} doctor <mod_dir.vpk> [--game \"<...>/dota 2 beta/game\"]");
        return Ok(2);
    };
    let (game, _) = pak01(opts.text("game"))?;
    let found = mod_doctor::examine(&as_vpk(file, &Temp::new("doctor"))?, &pak01_of(&game))?;
    for f in &found {
        tell!(out, "{:<7} {}\n        {}", f.level, f.file, f.what);
    }
    let errors = found.iter().filter(|f| f.level == "error").count();
    if found.is_empty() {
        tell!(out, "nothing found");
    } else {
        tell!(out, "{} found, {errors} of them errors", found.len());
    }
    Ok(u8::from(errors > 0))
}

/// item-plan <item name or id> [--game <dir>]: what it takes to build an item as a mod from the
/// game's own files: its changes read from items_game, each with how a build gives it and whether
/// this code does. The first thing to run before a new arcana or set: Terrorblade's arcana took a
/// day of reading items_game by hand to get here.
pub fn item_plan(args: &[String], out: Out) -> Result<u8, String> {
    let opts = parse_args(args, &[]);
    let Some(query) = opts.word(0) else {
        mm_core::say!("usage: {RUN} item-plan <item name or id> [--game \"<...>/dota 2 beta/game\"]");
        return Ok(2);
    };
    let (game, _) = pak01(opts.text("game"))?;
    let (text, _) = schema::read_game_schema(Path::new(&game))?;
    plan_of(&text, query, out)
}

pub fn plan_of(text: &[u8], query: &str, out: Out) -> Result<u8, String> {
    let hits = item_visuals::find_items(text, query).map_err(|e| e.to_string())?;
    let [(id, _)] = hits.as_slice() else {
        if hits.is_empty() {
            tell!(out, "no item matches");
            return Ok(1);
        }
        tell!(out, "{} items match, give one id:", hits.len());
        for (id, name) in hits.iter().take(40) {
            tell!(out, "  {id:>6}  {name}");
        }
        return Ok(0);
    };
    let v = item_visuals::item_visuals(text, id).map_err(|e| e.to_string())?.ok_or("no item matches")?;
    let or_dash = |s: &str| if s.is_empty() { "-".to_string() } else { s.to_string() };
    tell!(
        out,
        "{} {}: slot {}, for {}, model {}",
        v.id,
        v.name,
        or_dash(&v.slot),
        or_dash(&v.heroes.join(", ")),
        or_dash(&v.model)
    );
    if !v.styles.is_empty() {
        let styles: Vec<String> = v.styles.iter().enumerate().map(|(i, s)| format!("{i} {s}")).collect();
        tell!(out, "styles: {}", styles.join(", "));
    }
    // the same change made more than once (nine voice lines) is one line, with how many
    let mut steps: Vec<(item_visuals::PlanStep, usize)> = Vec::new();
    for s in item_visuals::build_plan(text, &v).map_err(|e| e.to_string())? {
        match steps.iter_mut().find(|(known, _)| *known == s) {
            Some((_, times)) => *times += 1,
            None => steps.push((s, 1)),
        }
    }
    for done in ["built", "by hand", "cannot"] {
        for (s, times) in steps.iter().filter(|(s, _)| s.done == done) {
            let times = if *times > 1 { format!(" x{times}") } else { String::new() };
            tell!(out, "  {done:<7}  {}{times}\n             {}", s.what, s.how);
        }
    }
    Ok(0)
}

fn hex_of(rgb: [f64; 3]) -> String {
    rgb.iter().map(|n| format!("{:02x}", *n as u8)).collect()
}

/// A prismatic gem's colour by its name, out of the game's items_game.
fn gem_target(index: &Index, name: &str, out: Out) -> Result<[f64; 3], String> {
    let gems = gem_colors::gem_colors(&items_game(index)?).map_err(|e| e.to_string())?;
    let gem = gem_colors::find_gem(&gems, name).ok_or_else(|| {
        let names: Vec<&str> = gems.iter().map(|g| g.name.as_str()).collect();
        format!("no gem \"{name}\"; the game has: {}", names.join(", "))
    })?;
    let rgb = gem.rgb.map(f64::from);
    tell!(out, "{}: #{}", gem.name, hex_of(rgb));
    Ok(rgb)
}

/// recolor <colour> [--gem <name>] [--set <set>] [--arcana] [--out <vpk>] [--game <dir>]: an item's
/// effects in a chosen colour, as a VPK to import. `--arcana` makes the arcana itself, for a player
/// who has not got it. The files come out of the game's own pak01.
pub fn recolor(args: &[String], out: Out) -> Result<u8, String> {
    let opts = parse_args(args, &["arcana"]);
    let (_, index) = pak01(opts.text("game"))?;
    let target = match opts.text("gem") {
        Some(name) => gem_target(&index, name, out)?,
        None => {
            opts.word(0).and_then(parse_color).ok_or("give a colour: 255,193,220 or #ffc1dc, or --gem \"<name>\"")?
        }
    };
    let set = opts.text("set").unwrap_or("terrorblade-arcana");
    let named = recolor::recolor_set(set).ok_or_else(|| {
        let ids: Vec<&str> = data::recolor_sets().iter().map(|(id, _)| id.as_str()).collect();
        format!("no set \"{set}\"; there are: {}", ids.join(", "))
    })?;
    let as_mod = opts.has("arcana");
    let hex = hex_of(target);
    let mark = if as_mod { "-mod" } else { "" };
    let file = resolve(opts.text("out").unwrap_or(&format!("{set}{mark}-{hex}_dir.vpk")));
    let (vpk, files, changed, skipped, failed) = if as_mod {
        let r = mm_core::build_arcana(&index, set, target, &|_| false, &[])?;
        (r.vpk, r.files, r.changed, 0, r.failed)
    } else {
        let (vpk, r) = recolor::build_recolor(&index, set, target, false, |_| false)?;
        (vpk, r.files.len(), r.changed, r.skipped, r.failed)
    };
    write_file(Path::new(&file), &vpk)?;
    let mark = if as_mod { " as a mod" } else { "" };
    tell!(out, "{}{mark} in #{hex}: {changed} colours in {files} files -> {file}", named.name);
    if skipped > 0 {
        tell!(out, "{skipped} colours left as they were: a channel with no bytes of its own");
    }
    for f in failed {
        tell!(out, "not read, left as Valve ships it: {} ({})", f.path, f.error);
    }
    Ok(0)
}

/// tower-looks [<item id>] [--side radiant|dire|both] [--out <vpk>] [--game <dir>]: the towers an
/// item dresses, under the default tower's file names, so they show with safe mode on and for items
/// nobody can equip any more. Without an id, every look the game's table has.
pub fn tower_looks(args: &[String], out: Out) -> Result<u8, String> {
    let opts = parse_args(args, &[]);
    let (game, index) = pak01(opts.text("game"))?;
    let text = items_game(&index)?;
    let Some(id) = opts.words.iter().find(|w| !w.is_empty() && w.bytes().all(|b| b.is_ascii_digit())) else {
        for l in tower_looks::tower_looks(&text)? {
            let sides: Vec<&str> = l["sides"].as_array().into_iter().flatten().filter_map(|s| s.as_str()).collect();
            tell!(out, "{}  {}  ({})", js::string(&l["id"]), js::string(&l["name"]), sides.join(", "));
        }
        return Ok(0);
    };
    // an item is mostly for one side, which is then the one meant
    let own = tower_looks::tower_looks(&text)?.iter().find(|l| js::string(&l["id"]) == *id).map(|l| l["sides"].clone());
    let own = own.as_ref().and_then(|s| s.get(0)).and_then(|s| s.as_str()).unwrap_or("radiant").to_string();
    let side = opts.text("side").unwrap_or(&own);
    let on = |s: &str| (side == s || side == "both").then_some(id.as_str());
    if !["radiant", "dire", "both"].contains(&side) {
        return Err("--side is radiant, dire or both".into());
    }
    let r = tower_looks::build_towers(&pak01_of(&game), &text, on("radiant"), on("dire"))?;
    let file = resolve(opts.text("out").unwrap_or(&format!("towers-{id}-{side}_dir.vpk")));
    write_file(Path::new(&file), &r.vpk)?;
    tell!(out, "{} for {side}: {} files -> {file}", r.names.join(", "), r.files);
    for f in r.missing {
        tell!(out, "not in the game, left out: {f}");
    }
    for s in r.skipped {
        tell!(out, "a file cannot carry it, left out: {s}");
    }
    Ok(0)
}

/// trees [--radiant <set>] [--dire <set>] [--out <vpk>] [--game <dir>]: trees on the map from
/// another of the game's tree sets, per side, as a VPK to import. Without a side, the sets.
pub fn trees(args: &[String], out: Out) -> Result<u8, String> {
    let opts = parse_args(args, &[]);
    let (radiant, dire) = (opts.text("radiant"), opts.text("dire"));
    if radiant.is_none() && dire.is_none() {
        for s in tree_sets::tree_sets() {
            let bare = |m: &String| m.rsplit('/').next().unwrap_or(m).trim_end_matches(".vmdl").to_string();
            tell!(out, "{:<12} {}: {}", s.id, s.name, s.models.iter().map(bare).collect::<Vec<_>>().join(", "));
        }
        return Ok(0);
    }
    let game = crate::game::game_folder(opts.text("game"))?;
    let (vpk, files, missing) = tree_sets::build_trees(&pak01_of(&game), radiant, dire)?;
    let name = format!("trees-{}-{}_dir.vpk", radiant.unwrap_or("radiant"), dire.unwrap_or("dire"));
    let file = resolve(opts.text("out").unwrap_or(&name));
    write_file(Path::new(&file), &vpk)?;
    let or_own = |s: Option<&str>| s.unwrap_or("as they are").to_string();
    tell!(out, "trees, Radiant {}, Dire {}: {files} files -> {file}", or_own(radiant), or_own(dire));
    for f in missing {
        tell!(out, "not in the game, left out: {f}");
    }
    Ok(0)
}
