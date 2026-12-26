//! `mm-ci r2-toolchain`: mirrors pinned Source 2 Viewer archives into `tools/` in R2,
//! verifying each archive's SHA-256 and byte length against `mm_core::toolchain` pins and
//! removing stale archives no pin points at.

use std::collections::HashSet;
use std::time::{SystemTime, UNIX_EPOCH};

use mm_core::js::to_fixed;
use mm_core::toolchain::{self, Pin};

use super::client::{sha256_hex, R2Client};
use crate::dota_watch::http::{Http, UreqHttp};
use crate::Out;

pub const PREFIX: &str = "tools/";
/// The tools the bucket holds. mm-core pins ffmpeg too, which has never had a copy here.
pub const MIRRORED: &[&str] = &["vrf"];
const MIB: f64 = 1_048_576.0;

#[derive(Debug, Clone)]
pub struct ToolPinEntry {
    pub name: String,
    pub build: String,
    pub pin: Pin,
    pub fallback: String,
}

pub fn mirrored_pins() -> Vec<ToolPinEntry> {
    let mut out = Vec::new();
    for (name, builds) in toolchain::built_in_pins() {
        if !MIRRORED.contains(&name.as_str()) {
            continue;
        }
        for (build, pin) in builds {
            let fallback = toolchain::fallback_name(&name, &pin.version, &build);
            out.push(ToolPinEntry {
                name: name.clone(),
                build,
                pin,
                fallback,
            });
        }
    }
    out
}

pub fn run_with(
    args: &[String],
    r2: &R2Client,
    pins: &[ToolPinEntry],
    http: &dyn Http,
    clock: &dyn Fn() -> i64,
    out: Out,
    err_out: Out,
) -> Result<u8, String> {
    let dry = args.iter().any(|a| a == "--dry");

    if !r2.configured() {
        let _ = writeln!(
            err_out,
            "R2 credentials are not set, so there is nowhere to publish to"
        );
        return Ok(1);
    }

    if pins.is_empty() {
        return Err(
            "no pinned toolchain entries to mirror; refusing to delete existing tools/".into(),
        );
    }

    let before = r2.list(http, PREFIX, clock).map_err(|e| e.into_message())?;
    tell!(out, "{PREFIX} holds {} object(s)", before.len());

    let mut keep: HashSet<String> = HashSet::new();
    let mut failed = 0usize;

    for entry in pins {
        let key = format!("{PREFIX}{}", entry.fallback);
        keep.insert(key.clone());

        if before.get(&key) == Some(&entry.pin.bytes) {
            tell!(
                out,
                "already there {} {} {} ({} MB)",
                entry.name,
                entry.pin.version,
                entry.build,
                to_fixed(entry.pin.bytes as f64 / MIB, 1)
            );
            continue;
        }

        let step: Result<(), String> = (|| {
            let res = http.request(&entry.pin.url, "GET", &entry.pin.url, &[], None)?;
            if !res.ok() {
                return Err(format!("HTTP {}", res.status));
            }
            let body = res.body;

            let digest = sha256_hex(&body);
            if digest != entry.pin.sha256 {
                return Err(format!(
                    "hashes to {digest}, pinned as {}",
                    entry.pin.sha256
                ));
            }
            if body.len() as u64 != entry.pin.bytes {
                return Err(format!(
                    "{} bytes, pinned as {}",
                    body.len(),
                    entry.pin.bytes
                ));
            }

            if !dry {
                r2.put(http, &key, &body, "application/zip", None, clock())?;
            }
            tell!(
                out,
                "{} {} {} {} ({} MB)",
                if dry { "would upload" } else { "uploaded" },
                entry.name,
                entry.pin.version,
                entry.build,
                to_fixed(body.len() as f64 / MIB, 1)
            );
            Ok(())
        })();

        if let Err(err) = step {
            failed += 1;
            tell!(
                out,
                "skipped {} {} {}: {err}",
                entry.name,
                entry.pin.version,
                entry.build
            );
        }
    }

    // A bumped pin leaves the old archive behind, and nothing asks for it again.
    for key in before.keys() {
        if keep.contains(key) {
            continue;
        }
        if !dry {
            r2.remove(http, key, clock())?;
        }
        let short = key.strip_prefix(PREFIX).unwrap_or(key);
        tell!(
            out,
            "{} {short} (no pin points at it)",
            if dry { "would remove" } else { "removed" }
        );
    }

    Ok(if failed > 0 { 1 } else { 0 })
}

pub fn run(args: &[String], out: Out) -> Result<u8, String> {
    let http = UreqHttp::new();
    let r2 = R2Client::from_env();
    let pins = mirrored_pins();
    let clock = || {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as i64)
    };
    let stderr = std::io::stderr();
    let mut err_out = stderr.lock();
    run_with(args, &r2, &pins, &http, &clock, out, &mut err_out)
}
