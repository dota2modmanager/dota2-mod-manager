//! One command per step of making a mod. Written for people and for AI assistants following the
//! dota2-modding skill, which says when each step comes.
//!
//! Every command reads the game's own pak01 and writes only where it is told. Nothing here writes
//! into the folders the game mounts: a mod is installed by importing its VPK in the app.

use crate::parts::parse_args;
use crate::{
    animate, catalog, check, clips, commands, compare, craft, dress, explain, hear, loose, mesh, paint, pictures,
    sounds, tools, Out,
};

const HELP: &str = r#"
modkit: making a Dota 2 mod, one command per step.

what is there
  check                                what is installed, what is missing and what it is for
  find necrolyte death_pulse           paths in the game's files
  sheet roshan --out sheet.png         the models, effects (--kind effect) or pictures those words
                                       find, drawn in one picture with a number on each
  open <path>... --out work/src        game files as sources you can edit: png, wav, mp3, css, xml,
                                       vpcf, vsndevts, glb (--mod <mod> reads a mod's files first)
  extract <folder> --out work/raw      game files as they are, compiled (--mod <mod>: a mod's)
  item-plan <name or id>               what an item is made of: models, effects, icons, sounds

making
  make work/src --out work/mod         the sources back into files the game reads
  paint work/src --tint 255,190,0 --out work/src   opened pictures in other colours
                                       (--hue, --saturation, --contrast, --light)
  copy <from> <to>... --out work/mod   a file of the game under other names (--list <file> for many)
  empty <path>... --out work/mod       files with nothing in them: an effect or a prop gone
  repoint <file> old=new --out work/mod   other files named inside a model, material or effect
  material <vmat> --texture name=path --set name=1,0,0,1 --out work/mod
  recolor necrolyte 190,6,6 --out work/mod        a hero's effects in a colour
  recolor-item <item id> <colour> --out <vpk>     one item's effects in a colour
  warp <effect.vpcf_c> <colorwarp.vtex> --out work/mod
  sounds necrolyte [--layer Hero_Necrolyte.DeathPulse=scream.wav --out work/mod]
  pictures necrolyte --out work/pics   a hero's icons and portraits as PNG, and back with --from
  dress <out.vpk> "<item, set or id>[@style][+effect]"...   items of the game as a mod
  mesh <slot.vmdl> <my.glb> --out work/mod   your own model from Blender in place of a slot's
                                       (--bone <name>, --keep beside the game's, --material n=vmat)
  background <movie.webm> --out <vpk>  a menu background
  cursor --out work/cursors            the game's cursors as pictures, and back: cursor work/cursors
                                       --out my.zip (all.png draws every cursor)
  font <text.ttf> [--bold <ttf>] [--title <ttf>] --out my.zip   the interface in another font
  tower-looks, trees                   towers in an item's look, trees of another set

  animate <model> moves.json --out work/mod   new motion: keys over a clip, or a .glb from Blender

for clips made in Valve's Workshop Tools
  model necrolyte --out model.json     bones, sequences, activities
  compile my_mod                       Valve's compiler on an addon's sources
  clips <compiled.vmdl_c> --hero necrolyte --out work/mod   new clips in Valve's model

finishing
  pack work/mod --out my_mod.vpk       a folder of compiled files as a VPK
  doctor my_mod.vpk                    what is wrong with it, before the game is started
  look my_mod.vpk --out look.png       a picture of it, without the game (--stock for before)
  hear <sound.wav> <recording.wav>     whether a sound is in what the game played

learning from others
  catalog [words] [--category huds]    the mods of the app's catalog, the most liked first
  catalog get "huds/<name>" --out work/theirs
  catalog picture "huds/<name>" --out work/theirs   only what it looks like
  explain <mod> [--full]               how a mod is made, file by file
  compare <yours> <theirs>             how near a mod built again is to the one it follows

Every command takes --game "<...>/dota 2 beta/game"; without it the app's settings and then
Steam's libraries are searched. Nothing here writes into the folders the game mounts: a mod is
installed by importing its VPK in the app."#;

/// Flags that take no value.
const BARE: [&str; 9] = ["json", "one-pass", "keep-unchanged", "dry-run", "vo", "full", "clips", "stock", "keep"];

/// The exit code, or what stopped the command.
pub fn run(args: &[String], out: Out) -> Result<u8, String> {
    let name = args.first().map(String::as_str);
    let rest = args.get(1..).unwrap_or_default();
    // `pack --keep <path>` names a file, `mesh --keep` stands alone
    let bare: Vec<&str> = BARE.into_iter().filter(|b| *b != "keep" || name != Some("pack")).collect();
    let opts = parse_args(rest, &bare);
    let answer = match name {
        Some("check") => check::check(&opts, out),
        Some("find") => commands::find(&opts, out),
        Some("extract") => commands::extract(&opts, out),
        Some("open") => craft::open(&opts, out),
        Some("make") => craft::make(&opts, out),
        Some("copy") => craft::copy(&opts, out),
        Some("empty") => craft::empty(&opts, out),
        Some("repoint") => craft::repoint(&opts, out),
        Some("paint") => paint::paint(&opts, out),
        Some("material") => craft::material(&opts, out),
        Some("animate") => animate::animate(&opts, out),
        Some("mesh") => mesh::mesh(&opts, out),
        Some("cursor") => loose::cursor(&opts, out),
        Some("font") => loose::font(&opts, out),
        Some("background") => craft::background(&opts, out),
        Some("recolor") => commands::recolor(&opts, out),
        Some("recolor-item") => tools::recolor(rest, out),
        Some("warp") => commands::warp(&opts, out),
        Some("pack") => commands::pack(&opts, out),
        Some("compile") => commands::compile(&opts, out),
        Some("model") => clips::model(&opts, out),
        Some("clips") => clips::clips(&opts, out),
        Some("sounds") => sounds::sounds(&opts, out),
        Some("pictures") => pictures::pictures(&opts, out),
        Some("item-plan") => tools::item_plan(rest, out),
        Some("dress") => dress::run(rest, out),
        Some("tower-looks") => tools::tower_looks(rest, out),
        Some("trees") => tools::trees(rest, out),
        Some("doctor") => tools::doctor(rest, out),
        #[cfg(feature = "look")]
        Some("look") => crate::look::look(&opts, out),
        #[cfg(feature = "look")]
        Some("sheet") => crate::sheet::sheet(&opts, out),
        Some("hear") => hear::run(rest, out),
        Some("catalog") => catalog::catalog(&opts, out),
        Some("compare") => compare::compare(&opts, out),
        Some("explain") => explain::explain(&opts, out),
        Some("version" | "--version") => {
            tell!(out, "modkit {}", env!("CARGO_PKG_VERSION"));
            return Ok(0);
        }
        other => {
            tell!(out, "{}", HELP.trim_start());
            return Ok(u8::from(other.is_some_and(|n| n != "help" && n != "--help")));
        }
    };
    answer.map_err(|e| format!("modkit: {e}"))
}
