//! mm-ci: mm-core on the command line, in two parts. What a person making a mod runs (modkit, the
//! doctor, the tools beside them) prints text. What the scripts under tools/ ask, so that CI reads a
//! mod, a hero name or the signed config with the code the app runs, answers in JSON on stdout;
//! tools/lib/mm-ci.mjs is their one caller. What stops a command goes to stderr with a non-zero exit.

use std::io::{BufRead, Write};
use std::path::Path;
use std::process::ExitCode;

/// Where a command prints.
type Out<'a> = &'a mut dyn Write;

/// A line of a command's answer; a closed pipe stops the command.
macro_rules! tell {
    ($out:expr, $($arg:tt)*) => {
        writeln!($out, $($arg)*).map_err(|e| e.to_string())?
    };
}

mod bases;
mod commands;
mod dota_bench;
mod dota_watch;
mod e2e;
mod fuzz;
mod game;
mod game_check;
mod google_auth;
mod modkit;
mod pick_audit;
mod radar;
mod rollback;
mod sandbox;
mod scripts;
mod seo;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tools_tests;
mod tools;

const USAGE: &str = "usage: mm-ci <command>

for a person, answers in text:
  modkit <command>             making a mod of your own: modkit help lists the steps
  doctor <mod.vpk>             what is wrong with a mod, before the game is started
  item-plan <name or id>       what an item takes to build from the game's files
  recolor <colour>             an item's effects in a colour, as a VPK
  tower-looks [<item id>]      towers in an item's look, as a VPK
  trees [--radiant s --dire s] trees from another of the game's sets, as a VPK
  base-parts                   arcana bases that carry a stock model for a part of theirs
  pick-audit                   every pick the item builder offers, built and checked
  game-check <game folder>     what the game would load from a folder, and what is wrong with it
  dota-bench [flags]           a mod tried in the real game, with pictures and verdict.json
  fuzz                         broken files thrown at the archive readers
  rollback <command>           edit and sign config/app.json
  arcana-bases-manifest <checkout> <key.pem>
  pack-arcana-vpks [name...]
  dota-diff [<from>] [<to>] [--mods ...] [--json]
  dota-watch [--dry] [--catalog <file>] [<from> [<to>]]
  patch-impact [--catalog <file>] [--state <file>] [--out <file>] [--dry]
  radar [--dry]
  seo-report [--dry] [--raw <endpoint>]
  sandbox <seed|reset|status|pin|start|item> ...
  e2e --app <program> [--upgrade <setup.exe>] [--keep]

for tools/, answers in JSON:
  fingerprint        stdin: one VPK path (or {\"files\":[{\"name\",\"path\"}]}) a line; a JSON line each
  vpk-paths <file>   the paths inside a *_dir.vpk
  vpk-build <out>    stdin: {\"files\":[{\"path\",\"text\" or \"from\"}]}
  hero-names         stdin: one hero folder id a line; {id: {canon, name, key}}
  toolchain-pins     the pinned tools and their names in the bucket
  config check       stdin: {cmp, normalize, idHash, verify}; answers each, and the constants
  strip-patch <file>, catalog <user data>,
  sandbox-pak <game> <out>, sandbox-item <pak01> <game> <name>...";

/// The commands a person runs: the exit code, or None when the command is not one of them.
fn by_hand(args: &[String], out: Out) -> Option<Result<u8, String>> {
    let rest = args.get(1..).unwrap_or_default();
    Some(match args.first()?.as_str() {
        "modkit" => modkit::run(rest, out),
        "doctor" => tools::doctor(rest, out),
        "item-plan" => tools::item_plan(rest, out),
        "recolor" => tools::recolor(rest, out),
        "tower-looks" => tools::tower_looks(rest, out),
        "trees" => tools::trees(rest, out),
        "base-parts" => bases::base_parts(rest, out),
        "arcana-bases-manifest" => bases::manifest(rest, out),
        "pack-arcana-vpks" => bases::pack_vpks(rest, out),
        "pick-audit" => pick_audit::run(rest, out),
        "game-check" => game_check::run(rest, out),
        "dota-bench" => dota_bench::run(rest, out),
        "fuzz" => fuzz::run(rest, out),
        "rollback" => rollback::run(rest, out),
        "dota-diff" => dota_watch::diff_io::run(rest, out),
        "dota-watch" => dota_watch::watch::run(rest, out),
        "patch-impact" => dota_watch::patch_impact::run(rest, out),
        "radar" => radar::run(rest, out),
        "seo-report" => seo::run(rest, out),
        "sandbox" => sandbox::run(rest, out),
        "e2e" => e2e::run(rest, out),
        _ => return None,
    })
}

/// The commands the scripts under tools/ ask.
fn run(args: &[String], input: &mut dyn BufRead, out: Out) -> Result<(), String> {
    let text = |input: &mut dyn BufRead| {
        let mut s = String::new();
        input.read_to_string(&mut s).map_err(|e| e.to_string()).map(|_| s)
    };
    let request = |input: &mut dyn BufRead| -> Result<serde_json::Value, String> {
        serde_json::from_str(&text(input)?).map_err(|e| format!("not a JSON request: {e}"))
    };
    let answer = match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["fingerprint"] => return commands::fingerprint(input, out),
        ["vpk-paths", file] => commands::vpk_paths(Path::new(file))?,
        ["vpk-build", file] => scripts::vpk_build(Path::new(file), &request(input)?)?,
        ["hero-names"] => commands::hero_names(&text(input)?),
        ["toolchain-pins"] => commands::toolchain_pins(),
        ["config", "check"] => commands::config_check(&request(input)?)?,
        ["strip-patch", file] => scripts::strip_patch(Path::new(file))?,
        ["catalog", user_data] => scripts::catalog(Path::new(user_data))?,
        ["sandbox-pak", game, file] => scripts::sandbox_pak(Path::new(game), Path::new(file))?,
        ["sandbox-item", pak, game, names @ ..] if !names.is_empty() => {
            scripts::sandbox_item(Path::new(pak), Path::new(game), names)?
        }
        _ => return Err(USAGE.into()),
    };
    writeln!(out, "{answer}").map_err(|e| e.to_string())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    let done = by_hand(&args, &mut out)
        .unwrap_or_else(|| run(&args, &mut std::io::stdin().lock(), &mut out).map(|()| 0))
        .and_then(|code| out.flush().map_err(|e| e.to_string()).map(|()| code));
    match done {
        Ok(code) => ExitCode::from(code),
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
