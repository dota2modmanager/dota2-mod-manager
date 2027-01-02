//! mm-ci: mm-core on the command line, covering modkit, the doctor, the tools beside them and
//! the repository's CI automation. What stops a command goes to stderr with a non-zero exit.

use std::io::Write;
use std::process::ExitCode;

use modkit::{dress, hear, tools};

/// How these commands are started from the repository.
pub const RUN: &str = "cargo run --release --manifest-path gpui/Cargo.toml -p mm-ci --";

/// Where a command prints.
type Out<'a> = &'a mut dyn Write;

/// A line of a command's answer; a closed pipe stops the command.
macro_rules! tell {
    ($out:expr, $($arg:tt)*) => {
        writeln!($out, $($arg)*).map_err(|e| e.to_string())?
    };
}

mod ai;
mod bases;
mod cla;
mod clean_bases;
mod credentials;
mod dota_watch;
mod e2e;
mod edge_refresh;
mod fingerprints;
mod fuzz;
mod game_check;
mod google_auth;
mod jc;
mod js;
mod labels;
mod ops_stats;
mod package;
mod pick_audit;
mod preset_bot;
mod pr_test_rule;
mod r2;
mod radar;
mod release;
mod repo_check;
mod repo_docs;
mod repo;
mod reports;
mod rollback;
mod sandbox;
mod scripts;
mod seo;
mod sign_catalog;
mod site_previews;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tools_tests;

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
  hear <sound.wav> <recording.wav>  whether a sound is in what the game played
  dress <out.vpk> <item>...    items of the game as the VPK the app makes of them
  fuzz                         broken files thrown at the archive readers
  rollback <command>           edit and sign config/app.json
  arcana-bases-manifest <checkout> <key.pem>
  pack-arcana-vpks [name...]
  clean-arcana-bases [--root <dir>] [--apply] [name...]
  doc-facts [--check]
  incidents [--check]
  repo-check
  sync-labels [--dry]
  dota-diff [<from>] [<to>] [--mods ...] [--json]
  dota-watch [--dry] [--catalog <file>] [<from> [<to>]]
  patch-impact [--catalog <file>] [--state <file>] [--out <file>] [--dry]
  radar [--dry]
  seo-report [--dry] [--raw <endpoint>]
  sandbox <seed|reset|status|pin|start|item> ...
  e2e --app <program> [--upgrade <setup.exe>] [--keep]
  gen-fingerprints [--conc N] [--limit N] [--fresh] [--out f] [--heroes f] [--paths f] [--progress f]
  index-delta <before.json> <after.json>
  r2-sync [--dry] [--limit N] [--budget N] [--drop-archives]
  r2-toolchain [--dry]
  release-gate <sha> [--once]
  release-preflight
  release-state <missing|discord|changelog|section|mac-builds|signing-policy|required-assets|mac-assets>
  r2-release --current [--dry] | --check | <version> [--dry]
  release-watch [--repair]
  tauri-release verify <file>... | feeds <dir> <version> [notes.md]
  virustotal <tag>
  stats-token
  uploader-token [--out <file>]
  check-credentials
  package-linux --exe <mm-gpui> [--version x.y.z] [--out dist] --appimagetool <p> --runtime <p>
  package-mac --exe <mm-gpui> --moltenvk <dylib> --arch arm64|x64 [--version x.y.z] [--out dist]
  package-win --exe <mm-gpui.exe> [--version x.y.z] [--out dist] [--makensis <path>]
  sbom [--out <file>] [--target <triple>]...
  licences [--out <file>] [--target <triple>]...
  aur [<version>]
  sign-catalog --keygen | <file>...
  ops-stats [--offline] [--force] [--only=<part>]
  reports list [status] | get <id> | mark <id> <status> [fixed_in]
  preset-bot-register
  jc <command>
  worker <run|clean> <name> ...
  quiet [--lines N] <command...>
  delegate-nudge
  cla <check|sign|remind|backfill>
  pr-test-rule
  site-previews pull [--best-effort] | push
  edge-refresh [--check]";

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
        "clean-arcana-bases" => clean_bases::run(rest, out),
        "doc-facts" => repo_docs::run_doc_facts(rest, out),
        "incidents" => repo_docs::run_incidents(rest, out),
        "repo-check" => repo_check::run(rest, out),
        "sync-labels" => labels::run(rest, out),
        "pick-audit" => pick_audit::run(rest, out),
        "game-check" => game_check::run(rest, out),
        "hear" => hear::run(rest, out),
        "dress" => dress::run(rest, out),
        "fuzz" => fuzz::run(rest, out),
        "rollback" => rollback::run(rest, out),
        "dota-diff" => dota_watch::diff_io::run(rest, out),
        "dota-watch" => dota_watch::watch::run(rest, out),
        "patch-impact" => dota_watch::patch_impact::run(rest, out),
        "radar" => radar::run(rest, out),
        "seo-report" => seo::run(rest, out),
        "sandbox" => sandbox::run(rest, out),
        "e2e" => e2e::run(rest, out),
        "gen-fingerprints" => fingerprints::run_gen_fingerprints(rest, out),
        "index-delta" => fingerprints::run_index_delta(rest, out),
        "r2-sync" => r2::run_sync(rest, out),
        "r2-toolchain" => r2::run_toolchain(rest, out),
        "release-gate" => release::run_gate(rest, out),
        "release-preflight" => release::run_preflight(rest, out),
        "release-state" => release::state::run(rest, out),
        "r2-release" => release::run_mirror(rest, out),
        "release-watch" => release::run_watch(rest, out),
        "tauri-release" => release::tauri::run(rest, out),
        "virustotal" => release::run_virustotal(rest, out),
        "stats-token" => release::tokens::run_stats(rest, out),
        "uploader-token" => release::tokens::run_uploader(rest, out),
        "check-credentials" => credentials::run(rest, out),
        "package-linux" => package::run_package_linux(rest, out),
        "package-mac" => package::run_package_mac(rest, out),
        "package-win" => package::run_package_win(rest, out),
        "sbom" => package::run_sbom(rest, out),
        "licences" => package::run_licences(rest, out),
        "aur" => package::run_aur(rest, out),
        "sign-catalog" => sign_catalog::run(rest, out),
        "ops-stats" => ops_stats::run(rest, out),
        "reports" => reports::run(rest, out),
        "preset-bot-register" => preset_bot::run(rest, out),
        "jc" => jc::run(rest, out),
        "worker" => ai::worker::run(rest, out),
        "quiet" => ai::quiet::run(rest, out),
        "delegate-nudge" => ai::delegate_nudge::run(rest, out),
        "cla" => cla::run(rest, out),
        "pr-test-rule" => pr_test_rule::run(rest, out),
        "site-previews" => site_previews::run(rest, out),
        "edge-refresh" => edge_refresh::run(rest, out),
        _ => return None,
    })
}

fn dispatch(args: &[String], out: Out) -> Result<u8, String> {
    by_hand(args, out).unwrap_or_else(|| Err(USAGE.into()))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    let done = dispatch(&args, &mut out)
        .and_then(|code| out.flush().map_err(|e| e.to_string()).map(|()| code));
    match done {
        Ok(code) => ExitCode::from(code),
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
