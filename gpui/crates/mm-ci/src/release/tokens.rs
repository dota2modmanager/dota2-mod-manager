//! `mm-ci stats-token` and `mm-ci uploader-token`: give a release build its two tokens.
//!
//! Neither is a secret in the strong sense, since anybody can unpack it from an installed app, but
//! neither may sit in a public repository where every scraper reads it. release.yml runs these just
//! before cargo: they write files under build/stats, which .gitignore keeps out of git and
//! gpui/app/build.rs builds into the program. Without the secret the build carries no token, which
//! is a warning and not a failure. A token is never printed.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use mm_core::js::trim;
use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM};
use sha2::{Digest, Sha256};

use crate::Out;

// must match gpui/crates/mm-core/src/tools/creator_upload.rs
const MAGIC: &[u8] = b"D2MMUP01";

pub fn upload_file_key() -> [u8; 32] {
    Sha256::digest(["d2pfx-uploader-token", "v1", "dota2-mod-manager"].join("\0").as_bytes()).into()
}

/// Printable, 16 to 512 characters.
fn looks_right(given: &str) -> bool {
    (16..=512).contains(&given.len()) && given.bytes().all(|b| (0x21..=0x7e).contains(&b))
}

fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let fail = |e: std::io::Error| format!("{}: {e}", path.display());
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(fail)?;
    }
    fs::write(path, bytes).map_err(fail)
}

/// The catalog download counter's token (mm-core's download_stats.rs), as it is.
pub fn stats(given: &str, path: &Path, out: Out) -> Result<u8, String> {
    let given = trim(given);
    if given.is_empty() {
        tell!(out, "::warning::STATS_APP_TOKEN is not set: this build will not count downloads");
    } else if !looks_right(given) {
        tell!(out, "::error::STATS_APP_TOKEN does not look like a token (printable, 16 to 512 characters)");
        return Ok(1);
    } else {
        write(path, given.as_bytes())?;
        let count = given.len();
        tell!(out, "download counter token written ({count} characters)");
    }
    Ok(0)
}

/// The catalog uploader's token (creator_upload.rs), AES-256-GCM encrypted so that `strings` does
/// not read it. The file is magic, IV, tag, ciphertext.
pub fn uploader(given: &str, path: &Path, out: Out) -> Result<u8, String> {
    let given = trim(given);
    if given.is_empty() {
        if let Err(e) = fs::remove_file(path) {
            if e.kind() != ErrorKind::NotFound {
                return Err(format!("{}: {e}", path.display()));
            }
        }
        tell!(out, "::warning::UPLOADER_APP_TOKEN is not set: this build will not carry an upload token");
    } else if !looks_right(given) {
        tell!(out, "::error::UPLOADER_APP_TOKEN does not look like a token (printable, 16 to 512 characters)");
        return Ok(1);
    } else {
        let mut iv = [0u8; 12];
        getrandom::fill(&mut iv).map_err(|e| format!("random bytes: {e}"))?;
        let cipher = UnboundKey::new(&AES_256_GCM, &upload_file_key()).map_err(|_| "no cipher")?;
        let mut data = given.as_bytes().to_vec();
        let tag = LessSafeKey::new(cipher)
            .seal_in_place_separate_tag(Nonce::assume_unique_for_key(iv), Aad::empty(), &mut data)
            .map_err(|_| "could not encrypt")?;
        write(path, &[MAGIC, &iv, tag.as_ref(), &data].concat())?;
        let count = given.len();
        tell!(out, "uploader token written ({count} characters, encrypted)");
    }
    Ok(0)
}

fn built_in(name: &str) -> Result<PathBuf, String> {
    Ok(crate::repo::repo_root()?.join("build").join("stats").join(name))
}

fn env(name: &str) -> String {
    std::env::var_os(name).map(|v| v.to_string_lossy().into_owned()).unwrap_or_default()
}

pub fn run_stats(_args: &[String], out: Out) -> Result<u8, String> {
    stats(&env("STATS_APP_TOKEN"), &built_in("download-stats.token")?, out)
}

pub fn run_uploader(args: &[String], out: Out) -> Result<u8, String> {
    let asked = args.iter().position(|a| a == "--out").and_then(|i| args.get(i + 1)).filter(|p| !p.is_empty());
    let path = match asked {
        Some(p) => PathBuf::from(p),
        None => built_in("uploader-token.bin")?,
    };
    uploader(&env("UPLOADER_APP_TOKEN"), &path, out)
}
