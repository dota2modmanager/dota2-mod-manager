//! modkit: making a Dota 2 mod of your own, one command per step. Written for people and for AI
//! assistants following skills/dota2-modding, which says when each step comes.
//!
//! Every command reads the game's own pak01 and writes only where it is told. Nothing here writes
//! into the folders the game mounts: a mod is installed by importing its VPK in the app.

use crate::Out;

mod check;
mod clips;
mod commands;
pub mod parts;
mod pictures;
mod sounds;
#[cfg(test)]
mod tests;

use parts::parse_args;

const HELP: &str = r#"
modkit: making a Dota 2 mod of your own, one command per step. Written for people and for AI
assistants following skills/dota2-modding, which says when each step comes.

  cargo run --release --manifest-path gpui/Cargo.toml -p mm-ci -- modkit <command>

  check                                what is installed, what is missing
  find necrolyte death_pulse           paths in the game's pak01
  extract particles/units/heroes/hero_necrolyte --out work/raw
  recolor necrolyte 190,6,6 --out work/mod     a hero's effects in a colour
  warp particles/status_fx/<effect>.vpcf_c materials/<...>/colorwarp_rupture.vtex --out work/mod
                                       a status effect on another colour warp
  compile my_mod                       Valve's compiler on an addon's sources
  pack work/mod --out my_mod.vpk       a folder of compiled files as a VPK
  model necrolyte --out work/model.json        bones, sequences, activities
  clips <compiled.vmdl_c> --hero necrolyte --out work/mod   new clips in Valve's model
  sounds necrolyte [--layer Hero_Necrolyte.DeathPulse=scream.wav --addon a --out work/mod]
  pictures necrolyte --out work/pics   icons and portraits as PNG, and back with --from

Every command takes --game "<...>/dota 2 beta/game"; without it the app's settings and then
Steam's libraries are searched. Nothing here writes into the folders the game mounts: a mod is
installed by importing its VPK in the app."#;

/// Flags that take no value.
const BARE: [&str; 5] = ["json", "one-pass", "keep-unchanged", "dry-run", "vo"];

/// The exit code, or what stopped the command.
pub fn run(args: &[String], out: Out) -> Result<u8, String> {
    let name = args.first().map(String::as_str);
    let opts = parse_args(args.get(1..).unwrap_or_default(), &BARE);
    let answer = match name {
        Some("check") => check::check(&opts, out),
        Some("find") => commands::find(&opts, out),
        Some("extract") => commands::extract(&opts, out),
        Some("recolor") => commands::recolor(&opts, out),
        Some("warp") => commands::warp(&opts, out),
        Some("pack") => commands::pack(&opts, out),
        Some("compile") => commands::compile(&opts, out),
        Some("model") => clips::model(&opts, out),
        Some("clips") => clips::clips(&opts, out),
        Some("sounds") => sounds::sounds(&opts, out),
        Some("pictures") => pictures::pictures(&opts, out),
        other => {
            tell!(out, "{}", HELP.trim_start());
            return Ok(u8::from(other.is_some_and(|n| n != "help")));
        }
    };
    answer.map_err(|e| format!("modkit: {e}"))
}
