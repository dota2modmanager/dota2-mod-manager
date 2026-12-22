//! mm-ci: the parts of mm-core that the tools under tools/ need, so that CI reads a mod, a hero
//! name or the signed config with the code the app runs. tools/lib/mm-ci.mjs is the one caller.
//! Answers are JSON on stdout; what stops a command goes to stderr with a non-zero exit.

use std::io::{BufRead, Write};
use std::path::Path;
use std::process::ExitCode;

mod commands;
#[cfg(test)]
mod tests;

const USAGE: &str = "usage: mm-ci <command>
  fingerprint        stdin: one VPK path (or {\"files\":[{\"name\",\"path\"}]}) a line; a JSON line each
  vpk-paths <file>   the paths inside a *_dir.vpk
  hero-names         stdin: one hero folder id a line; {id: {canon, name, key}}
  toolchain-pins     the pinned tools and their names in the bucket
  config check       stdin: {cmp, normalize, idHash, verify}; answers each, and the constants";

fn run(args: &[String], input: &mut dyn BufRead, out: &mut dyn Write) -> Result<(), String> {
    let text = |input: &mut dyn BufRead| {
        let mut s = String::new();
        input.read_to_string(&mut s).map_err(|e| e.to_string()).map(|_| s)
    };
    let answer = match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["fingerprint"] => return commands::fingerprint(input, out),
        ["vpk-paths", file] => commands::vpk_paths(Path::new(file))?,
        ["hero-names"] => commands::hero_names(&text(input)?),
        ["toolchain-pins"] => commands::toolchain_pins(),
        ["config", "check"] => {
            let request = serde_json::from_str(&text(input)?).map_err(|e| format!("not a JSON request: {e}"))?;
            commands::config_check(&request)?
        }
        _ => return Err(USAGE.into()),
    };
    writeln!(out, "{answer}").map_err(|e| e.to_string())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    match run(&args, &mut std::io::stdin().lock(), &mut out).and_then(|()| out.flush().map_err(|e| e.to_string())) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
