//! `mm-ci tauri-release`: the way over from the Rust build (4.0 to 4.15), which updates through
//! tauri-plugin-updater.
//!
//! Those copies read latest.json (beta.json for the testers) beside the release: one entry per
//! platform, each with the file's address and its minisign signature, made with the project's Tauri
//! key. A copy installs a file only when the signature checks out against [`PUBKEY`], built into it.
//! So this build's own files, signed the same way, are what those copies install next.

use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::path::Path;

use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use mm_core::js::{base64_decode, stringify, trim};
use serde_json::{json, Map, Value};

use super::{blake2b, REPO};
use crate::js::format_iso_utc;
use crate::Out;

pub const SETUP: &str = "Dota-2-Mod-Manager-Setup.exe";
pub const APPIMAGE: &str = "Dota-2-Mod-Manager.AppImage";
pub const DEB: &str = "Dota-2-Mod-Manager-amd64.deb";
pub const RPM: &str = "Dota-2-Mod-Manager-x86_64.rpm";

/// The public half of the Tauri key, as src-tauri/tauri.conf.json plugins.updater.pubkey had it.
pub const PUBKEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IEVGMEE2MUM0M0JBRjI1NEUKUldST0phODd4R0VLN3lRVWZGdWs2QlE5WUlGNVl3N015dnZDYzVXTlc4UVdTL2pkbnlPcCsrckUK";

/// tauri-plugin-updater's names for what a release carries: it looks for `{os}-{arch}-{bundle}`
/// first, so an installed .deb has to find its own entry.
const PLATFORMS: [(&str, &str); 4] = [
    (SETUP, "windows-x86_64"),
    (APPIMAGE, "linux-x86_64"),
    (DEB, "linux-x86_64-deb"),
    (RPM, "linux-x86_64-rpm"),
];

/// The download address of a file attached to release `version` (no leading v).
pub fn release_url(version: &str, file: &str) -> String {
    format!("https://github.com/{REPO}/releases/download/v{version}/{file}")
}

/// tauri-plugin-updater's feed: every platform whose signature is here, pointing at its file.
pub fn tauri_feed(
    version: &str,
    notes: &str,
    date: &str,
    signatures: &HashMap<&str, String>,
    url: &dyn Fn(&str) -> String,
) -> Result<String, String> {
    let mut platforms = Map::new();
    for (file, platform) in PLATFORMS {
        if let Some(signature) = signatures.get(file).filter(|s| !s.is_empty()) {
            platforms.insert(platform.into(), json!({ "signature": trim(signature), "url": url(file) }));
        }
    }
    if platforms.is_empty() {
        return Err("no signature for any platform: was TAURI_SIGNING_PRIVATE_KEY set for the build?".into());
    }
    let feed = json!({ "version": version, "notes": notes, "pub_date": date, "platforms": Value::Object(platforms) });
    Ok(format!("{}\n", stringify(&feed, "  ")))
}

/// Line `n` of a minisign file as Tauri stores it: base64 of the text, whose lines are base64 again.
fn lines_of(encoded: &str) -> Vec<String> {
    String::from_utf8_lossy(&base64_decode(trim(encoded))).split('\n').map(String::from).collect()
}

fn line(lines: &[String], n: usize) -> Vec<u8> {
    base64_decode(lines.get(n).map_or("", String::as_str))
}

fn signed(key: &VerifyingKey, message: &[u8], signature: &[u8]) -> bool {
    Signature::from_slice(signature).is_ok_and(|s| key.verify(message, &s).is_ok())
}

/// Whether `sig` (a .sig file as `tauri signer sign` writes it) is a signature of what `file` reads
/// by the key whose public half is `pubkey`: None, or what is wrong. Every installed Rust copy makes
/// this same check.
pub fn check_signature(pubkey: &str, sig: &str, file: &mut dyn Read) -> std::io::Result<Option<&'static str>> {
    let pk = line(&lines_of(pubkey), 1);
    let not_a_key = Ok(Some("the public key is not a minisign Ed25519 key"));
    if pk.len() != 42 || &pk[..2] != b"Ed" {
        return not_a_key;
    }
    let text = lines_of(sig);
    let s = line(&text, 1);
    if s.len() != 74 {
        return Ok(Some("the signature is not a minisign signature"));
    }
    if s[2..10] != pk[2..10] {
        return Ok(Some("the signature was made with another key than the one the Rust copies hold"));
    }
    let Some(key) = <[u8; 32]>::try_from(&pk[10..]).ok().and_then(|k| VerifyingKey::from_bytes(&k).ok()) else {
        return not_a_key;
    };
    // "ED" signs the BLAKE2b-512 of the file, "Ed" the file itself
    let message = if &s[..2] == b"ED" {
        blake2b::digest(file)?.to_vec()
    } else {
        let mut all = Vec::new();
        file.read_to_end(&mut all)?;
        all
    };
    if !signed(&key, &message, &s[10..]) {
        return Ok(Some("the signature does not match the file"));
    }
    let comment = text.get(2).map_or("", String::as_str);
    let comment = comment.strip_prefix("trusted comment: ").unwrap_or(comment);
    let mut both = s[10..].to_vec();
    both.extend_from_slice(comment.as_bytes());
    if !signed(&key, &both, &line(&text, 3)) {
        return Ok(Some("the signature's trusted comment does not match it"));
    }
    Ok(None)
}

fn read_text(path: &Path) -> Result<String, String> {
    let raw = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(String::from_utf8_lossy(&raw).into_owned())
}

/// Each `<file>.sig` checked against `pubkey`; the first that is wrong stops the release.
pub fn verify(pubkey: &str, files: &[String], out: Out) -> Result<u8, String> {
    for file in files {
        let path = Path::new(file);
        let name = path.file_name().map_or_else(|| file.clone(), |n| n.to_string_lossy().into_owned());
        let sig = read_text(Path::new(&format!("{file}.sig")))?;
        let mut bytes = File::open(path).map_err(|e| format!("{file}: {e}"))?;
        if let Some(wrong) = check_signature(pubkey, &sig, &mut bytes).map_err(|e| format!("{file}: {e}"))? {
            return Err(format!("{name}: {wrong}"));
        }
        tell!(out, "{name}: signed with the key the Rust copies hold");
    }
    Ok(0)
}

/// latest.json and beta.json from the .sig files in `dir`.
pub fn feeds(dir: &Path, version: &str, notes: Option<&str>, date: &str, out: Out) -> Result<u8, String> {
    let mut signatures = HashMap::new();
    for (file, _) in PLATFORMS {
        let sig = dir.join(format!("{file}.sig"));
        if sig.exists() {
            signatures.insert(file, read_text(&sig)?);
        }
    }
    let notes = match notes.map(Path::new).filter(|p| p.exists()) {
        Some(path) => trim(&read_text(path)?).to_string(),
        None => String::new(),
    };
    let feed = tauri_feed(version, &notes, date, &signatures, &|file| release_url(version, file))?;
    // a tester reads beta.json: for a beta it is the beta, for a release it moves them onto it
    for name in ["latest.json", "beta.json"] {
        let path = dir.join(name);
        std::fs::write(&path, &feed).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    tell!(out, "{feed}");
    Ok(0)
}

pub fn run(args: &[String], out: Out) -> Result<u8, String> {
    let rest = args.get(1..).unwrap_or_default();
    match args.first().map(String::as_str) {
        Some("verify") if !rest.is_empty() => verify(PUBKEY, rest, out),
        Some("feeds")
            if rest.first().is_some_and(|d| !d.is_empty())
                && rest.get(1).is_some_and(|v| {
                    crate::package::release::is_release_version(v.strip_prefix('v').unwrap_or(v))
                }) =>
        {
            let version = rest[1].strip_prefix('v').unwrap_or(&rest[1]);
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_millis() as i64);
            feeds(Path::new(&rest[0]), version, rest.get(2).map(String::as_str), &format_iso_utc(now), out)
        }
        _ => {
            eprintln!("usage: mm-ci tauri-release verify <file>... | feeds <dir> <version> [notes.md]");
            Ok(1)
        }
    }
}
