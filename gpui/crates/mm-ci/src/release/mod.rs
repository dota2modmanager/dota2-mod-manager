//! The release tools: the gate and the preflight in front of a release, what a release must carry,
//! the update mirror, the Rust copies' feeds, the watch after publishing, the VirusTotal report and
//! the two build tokens. Every command keeps the flags, environment, text and exit codes of the
//! script it replaced.

pub mod blake2b;
pub mod changelog;
pub mod gate;
pub mod mirror;
pub mod plan;
pub mod preflight;
pub mod state;
pub mod tauri;
pub mod tokens;
pub mod virustotal;
pub mod watch;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_net;

use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::dota_watch::http::{Http, UreqHttp};
use crate::Out;

pub const REPO: &str = "dota2modmanager/dota2-mod-manager";

/// What a command asks of the world, so that tests need no network, clock or environment.
pub struct World<'a> {
    pub http: &'a dyn Http,
    pub env: &'a dyn Fn(&str) -> String,
    pub sleep: &'a dyn Fn(u64),
    pub now_ms: &'a dyn Fn() -> i64,
    /// Where `package.json` and the changelogs are read from.
    pub dir: PathBuf,
}

impl World<'_> {
    pub fn env(&self, name: &str) -> String {
        (self.env)(name)
    }

    pub fn repository(&self) -> String {
        Some(self.env("GITHUB_REPOSITORY")).filter(|s| !s.is_empty()).unwrap_or_else(|| REPO.into())
    }

    /// The JSON headers GitHub is asked with, with the token when there is one.
    pub fn github_headers(&self, token: &str) -> Vec<(&'static str, String)> {
        let mut h = vec![("Accept", "application/vnd.github+json".to_string())];
        if !token.is_empty() {
            h.push(("Authorization", format!("Bearer {token}")));
        }
        h
    }
}

pub fn borrowed<'a>(headers: &'a [(&'static str, String)]) -> Vec<(&'a str, &'a str)> {
    headers.iter().map(|(k, v)| (*k, v.as_str())).collect()
}

fn real<T>(f: impl FnOnce(&World) -> T) -> T {
    let http = UreqHttp::for_release();
    let env = |name: &str| std::env::var_os(name).map(|v| v.to_string_lossy().into_owned()).unwrap_or_default();
    let sleep = |ms: u64| std::thread::sleep(Duration::from_millis(ms));
    let now = || SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64);
    f(&World { http: &http, env: &env, sleep: &sleep, now_ms: &now, dir: PathBuf::new() })
}

pub fn run_gate(args: &[String], out: Out) -> Result<u8, String> {
    let root = crate::repo::repo_root()?;
    real(|w| gate::run(args, &root, w, out, &mut std::io::stderr()))
}

pub fn run_preflight(_args: &[String], out: Out) -> Result<u8, String> {
    real(|w| preflight::run(w, out))
}

pub fn run_mirror(args: &[String], out: Out) -> Result<u8, String> {
    real(|w| mirror::run(args, w, out, &mut std::io::stderr()))
}

pub fn run_watch(args: &[String], out: Out) -> Result<u8, String> {
    real(|w| watch::run(args, w, out, &mut std::io::stderr()))
}

pub fn run_virustotal(args: &[String], out: Out) -> Result<u8, String> {
    real(|w| virustotal::run(args, w, &virustotal::gh, out))
}
