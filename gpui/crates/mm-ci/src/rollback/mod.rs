//! Edit and sign `config/app.json`, the signed file every installed copy reads after it has shipped.
//!
//!   npm run rollback -- list
//!   npm run rollback -- block install --versions 2.7.0 --until 2026-09-27 --en "…" --ru "…"
//!   npm run rollback -- block install --versions 2.7.0-2.7.2 --until … --en … --ru … --url https://…
//!   npm run rollback -- lift 2026-09-16-install-2.7.0
//!   npm run rollback -- everywhere install --en "…" --ru "…"
//!   npm run rollback -- restore install
//!   npm run rollback -- require 6.12.0 --en "…" --ru "…" [--until 2026-12-01] [--force]
//!   npm run rollback -- require off
//!   npm run rollback -- prune
//!   npm run rollback -- invite 123456789012345678
//!   npm run rollback -- uninvite 123456789012345678
//!   npm run rollback -- mirror https://host/path/
//!   npm run rollback -- unmirror gitlab.com
//!   npm run rollback -- issue heroes "Pudge Arcana" --en "…" --ru "…" [--until 2026-12-01] [--revoked]
//!   npm run rollback -- resolve heroes "Pudge Arcana"
//!   npm run rollback -- sign

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use mm_core::remote_config;
use serde_json::Value;

use crate::Out;

pub mod logic;
pub mod sign;
#[cfg(test)]
mod tests;

const HELP: &str = "usage: npm run rollback -- <command> [args] [--file <path>]

  list
  block <feature> --versions <v|v1-v2> --until <YYYY-MM-DD> --en \"…\" --ru \"…\" [--url https://…]
  lift <id>
  everywhere <feature> --en \"…\" --ru \"…\"
  restore <feature>
  require <version> --en \"…\" --ru \"…\" [--until <YYYY-MM-DD>] [--force]
  require off
  prune
  invite <discord id>
  uninvite <discord id>
  mirror <https://host/path/> [--id <name>]
  unmirror <id or host>
  issue <cat> <mod> --en \"…\" --ru \"…\" [--until <YYYY-MM-DD>] [--revoked]
  resolve <cat> <mod>
  sign";

#[derive(Default)]
struct Parsed {
    words: Vec<String>,
    file: Option<String>,
    flags: Vec<(String, Option<String>)>,
}

impl Parsed {
    fn text(&self, key: &str) -> Option<&str> {
        self.flags.iter().rev().find(|(k, _)| k == key).and_then(|(_, v)| v.as_deref())
    }
    fn has(&self, key: &str) -> bool {
        self.flags.iter().any(|(k, _)| k == key)
    }
    fn word(&self, at: usize) -> &str {
        self.words.get(at).map(String::as_str).unwrap_or("")
    }
}

fn parse_args(args: &[String]) -> Result<Parsed, String> {
    let mut out = Parsed::default();
    let mut iter = args.iter().peekable();
    while let Some(arg) = iter.next() {
        if arg == "--file" {
            let val = iter.next_if(|n| !n.starts_with("--")).ok_or("--file needs a path")?;
            out.file = Some(val.clone());
            continue;
        }
        if let Some(key) = arg.strip_prefix("--") {
            let value = if matches!(key, "revoked" | "help" | "force") {
                None
            } else {
                iter.next_if(|n| !n.starts_with("--")).cloned()
            };
            out.flags.push((key.to_string(), value));
            continue;
        }
        out.words.push(arg.clone());
    }
    Ok(out)
}

fn default_config_path() -> PathBuf {
    if let Ok(mut dir) = std::env::current_dir() {
        loop {
            let candidate = dir.join("config").join("app.json");
            if candidate.is_file() {
                return candidate;
            }
            if !dir.pop() {
                break;
            }
        }
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../config/app.json")
}

fn sig_path_of(config_path: &Path) -> PathBuf {
    let mut os = OsString::from(config_path.as_os_str());
    os.push(".sig");
    PathBuf::from(os)
}

fn today_utc() -> String {
    let ms = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64() * 1000.0);
    remote_config::day_of(ms)
}

fn random_salt() -> Result<String, String> {
    let mut buf = [0u8; 16];
    getrandom::fill(&mut buf).map_err(|e| format!("could not read random bytes for salt: {e}"))?;
    Ok(crate::hex(&buf))
}

fn read_key_file(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| format!("could not read CATALOG_KEY: {e}"))
}

fn write_config(
    config_path: &Path,
    next: &Value,
    today: &str,
    key_file: Option<&Path>,
    pinned: Option<&str>,
    out: Out,
) -> Result<(), String> {
    let bytes = sign::serialize(&sign::with_readme(next)).into_bytes();
    // sign first, so a wrong or unreadable key writes nothing
    let sig = match key_file.filter(|p| p.exists()) {
        Some(path) => Some(sign::sign_for(&bytes, &read_key_file(path)?, pinned)?),
        None => None,
    };
    let was = std::fs::read(config_path).map_err(|e| format!("{}: {e}", config_path.display()))?;
    std::fs::write(config_path, &bytes).map_err(|e| format!("{}: {e}", config_path.display()))?;
    if let Some(sig) = sig {
        let sig_path = sig_path_of(config_path);
        if let Err(e) = std::fs::write(&sig_path, sig.as_bytes()) {
            // a new config beside the old signature is one every copy ignores: the old pair goes back
            let config = config_path.display();
            let back = match std::fs::write(config_path, &was) {
                Ok(()) => format!("{config} is as it was"),
                Err(e) => format!("{config} is changed and NOT signed, put it back by hand: {e}"),
            };
            return Err(format!("{}: {e}; {back}", sig_path.display()));
        }
        tell!(out, "written and signed with the key the app pins");
    } else {
        tell!(out, "WRITTEN BUT NOT SIGNED. Every copy of the app ignores the file until it is:");
        tell!(out, "  CATALOG_KEY=/path/to/config-key.pem npm run rollback -- sign");
    }
    for line in sign::describe(next, today) {
        tell!(out, "  {line}");
    }
    tell!(out, "\nThen config/app.json and config/app.json.sig go in one pull request, merged through the checks.");
    Ok(())
}

fn published_release(version: &str) -> Result<bool, String> {
    let url = format!(
        "https://api.github.com/repos/dota2modmanager/dota2-mod-manager/releases/tags/v{version}"
    );
    let net = mm_core::net_fetch::Net::new(|| 0.0);
    let (status, body) = net
        .direct("GET", &url, &[("accept", "application/vnd.github+json")], None, 10_000)
        .map_err(|e| e.message)?;
    match status {
        200 => {
            let v: Value = serde_json::from_slice(&body).map_err(|e| e.to_string())?;
            Ok(v["draft"] != Value::Bool(true) && v["prerelease"] != Value::Bool(true))
        }
        404 => Ok(false),
        other => Err(format!("GitHub API returned HTTP {other}")),
    }
}

pub fn run(args: &[String], out: Out) -> Result<u8, String> {
    let key_file = std::env::var_os("CATALOG_KEY").filter(|v| !v.is_empty()).map(PathBuf::from);
    let today = today_utc();
    run_with_release_check(args, &today, key_file.as_deref(), None, &published_release, out)
}

#[cfg(test)]
pub(crate) fn run_with(
    args: &[String],
    today: &str,
    key_file: Option<&Path>,
    pinned: Option<&str>,
    out: Out,
) -> Result<u8, String> {
    run_with_release_check(args, today, key_file, pinned, &|_| Ok(true), out)
}

pub(crate) fn run_with_release_check(
    args: &[String],
    today: &str,
    key_file: Option<&Path>,
    pinned: Option<&str>,
    release_exists: &dyn Fn(&str) -> Result<bool, String>,
    out: Out,
) -> Result<u8, String> {
    let parsed = parse_args(args)?;
    let command = if parsed.words.is_empty() {
        if parsed.has("help") { "help" } else { "list" }
    } else {
        parsed.word(0)
    };
    if command == "help" {
        tell!(out, "{HELP}");
        return Ok(0);
    }

    let custom_file = parsed.file.is_some();
    let config_path = parsed.file.as_deref().map(PathBuf::from).unwrap_or_else(default_config_path);
    let raw_bytes = std::fs::read(&config_path).map_err(|e| format!("{}: {e}", config_path.display()))?;
    let config: Value =
        serde_json::from_slice(&raw_bytes).map_err(|e| format!("{}: {e}", config_path.display()))?;
    if !config.is_object() {
        return Err(format!("{}: expected a JSON object", config_path.display()));
    }

    let subject = parsed.word(1);
    match command {
        "list" => {
            for line in sign::describe(&config, today) {
                tell!(out, "{line}");
            }
        }
        "sign" => {
            let key_path = key_file
                .filter(|p| p.exists())
                .ok_or("CATALOG_KEY has to point at the private key")?;
            let sig = sign::sign_for(&raw_bytes, &read_key_file(key_path)?, pinned)?;
            let sig_path = sig_path_of(&config_path);
            std::fs::write(&sig_path, sig.as_bytes()).map_err(|e| format!("{}: {e}", sig_path.display()))?;
            if custom_file {
                tell!(out, "{} written with the key the app pins", sig_path.display());
            } else {
                tell!(out, "config/app.json.sig written with the key the app pins");
            }
        }
        "block" => {
            let url = if parsed.has("url") { Some(parsed.text("url").unwrap_or("")) } else { None };
            let (next, id) = logic::add_block(
                &config,
                &logic::BlockArgs {
                    feature: subject,
                    versions: parsed.text("versions").unwrap_or(""),
                    until: parsed.text("until").unwrap_or(""),
                    en: parsed.text("en").unwrap_or(""),
                    ru: parsed.text("ru").unwrap_or(""),
                    url,
                },
                today,
            )?;
            tell!(out, "block {id}");
            write_config(&config_path, &next, today, key_file, pinned, out)?;
        }
        "lift" => {
            let next = logic::lift_block(&config, subject)?;
            write_config(&config_path, &next, today, key_file, pinned, out)?;
        }
        "everywhere" => {
            let next = logic::switch_off(
                &config,
                subject,
                parsed.text("en").unwrap_or(""),
                parsed.text("ru").unwrap_or(""),
            )?;
            write_config(&config_path, &next, today, key_file, pinned, out)?;
        }
        "restore" => {
            let next = logic::switch_on(&config, subject)?;
            write_config(&config_path, &next, today, key_file, pinned, out)?;
        }
        "require" => {
            let next = if subject == "off" {
                logic::clear_require(&config)?
            } else {
                logic::require_version(
                    &config,
                    &logic::RequireArgs {
                        version: subject,
                        en: parsed.text("en").unwrap_or(""),
                        ru: parsed.text("ru").unwrap_or(""),
                        until: parsed.text("until"),
                        force: parsed.has("force"),
                    },
                    today,
                    release_exists,
                )?
            };
            write_config(&config_path, &next, today, key_file, pinned, out)?;
        }
        "invite" => {
            let (next, already) = logic::invite(&config, subject, random_salt)?;
            tell!(
                out,
                "{}",
                if already { "already on the list; the file is unchanged in what it says" } else { "on the list" }
            );
            write_config(&config_path, &next, today, key_file, pinned, out)?;
        }
        "uninvite" => {
            let (next, found) = logic::uninvite(&config, subject)?;
            if !found {
                tell!(out, "that account was not on the list; writing the file anyway, so it is signed as it stands");
            }
            write_config(&config_path, &next, today, key_file, pinned, out)?;
        }
        "mirror" => {
            let (next, id) = logic::add_mirror(&config, subject, parsed.text("id").unwrap_or(""))?;
            tell!(out, "mirror {id}");
            write_config(&config_path, &next, today, key_file, pinned, out)?;
        }
        "unmirror" => {
            let next = logic::drop_mirror(&config, subject)?;
            write_config(&config_path, &next, today, key_file, pinned, out)?;
        }
        "issue" => {
            let next = logic::mark_issue(
                &config,
                &logic::IssueArgs {
                    cat: subject,
                    mod_name: parsed.word(2),
                    en: parsed.text("en").unwrap_or(""),
                    ru: parsed.text("ru").unwrap_or(""),
                    until: parsed.text("until"),
                    revoked: parsed.has("revoked"),
                },
            )?;
            write_config(&config_path, &next, today, key_file, pinned, out)?;
        }
        "resolve" => {
            let next = logic::clear_issue(&config, subject, parsed.word(2))?;
            write_config(&config_path, &next, today, key_file, pinned, out)?;
        }
        "prune" => {
            let (next, gone) = logic::prune_expired(&config, today);
            if gone.is_empty() {
                tell!(out, "nothing is past its day");
            } else {
                tell!(out, "past their day, taken out: {}", gone.join(", "));
                write_config(&config_path, &next, today, key_file, pinned, out)?;
            }
        }
        _ => return Err(format!("no command \"{command}\"; see: npm run rollback -- help")),
    }
    Ok(0)
}
