//! What `r2-release` decides about each release asset, apart from the network it runs against.

use std::collections::HashSet;

use mm_core::js::stringify;
use serde_json::Value;

pub const UPDATES: &str = "updates/";
/// Where the bucket's updates/ is served from: the Rust copies' feeds name their files by full address.
pub const MIRROR: &str = "https://cdn.dota2modmanager.com/updates/";
/// A beta's binaries, so they can sit beside a release's without replacing them.
pub const BETA_MARK: &str = "-beta";

/// What an updater reads, and the binaries those files point at.
const BINARIES: [(&str, &str); 3] = [
    ("Dota-2-Mod-Manager-Setup.exe", "application/octet-stream"),
    ("Dota-2-Mod-Manager-Portable.exe", "application/octet-stream"),
    ("Dota-2-Mod-Manager.AppImage", "application/octet-stream"),
];
/// The Linux system packages. A release made before them has none, so they are optional.
const PACKAGES: [(&str, &str); 2] = [
    ("Dota-2-Mod-Manager-amd64.deb", "application/vnd.debian.binary-package"),
    ("Dota-2-Mod-Manager-x86_64.rpm", "application/x-rpm"),
];

/// `name.ext` as `name-beta.ext`.
pub fn beta_name(name: &str) -> String {
    match name.rfind('.') {
        Some(at) if at + 1 < name.len() => format!("{}{BETA_MARK}{}", &name[..at], &name[at..]),
        _ => name.to_string(),
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Upload {
    pub version: String,
    pub asset: &'static str,
    pub name: String,
    pub kind: &'static str,
    /// An electron-updater feed rewritten to ask for the -beta binaries.
    pub retarget: bool,
    /// A Rust copy's feed rewritten to ask the mirror, for "release" or "beta".
    pub json: Option<&'static str>,
    pub optional: bool,
}

#[derive(Debug, Clone)]
pub struct Plan {
    pub beta: bool,
    pub uploads: Vec<Upload>,
    /// What the whole folder has to hold, when the plan is the whole folder.
    pub keep: Option<HashSet<String>>,
}

fn upload(asset: &'static str, name: &str, kind: &'static str) -> Upload {
    Upload { asset, name: name.into(), kind, ..Upload::default() }
}

/// Where a release goes on the mirror and which files go with it.
///
/// Everything lives in one folder. The manifests have names of their own but the binaries they
/// point at do not, so a beta's binaries carry -beta and its manifests are rewritten to ask for
/// them: the bucket also holds the mod mirror, and a second copy of every release was not worth it.
/// A release also writes beta.yml and beta-linux.yml, pointing at its own files.
pub fn release_plan(version: &str) -> Plan {
    let beta = version.contains('-');
    let mut uploads = Vec::new();
    if beta {
        for feed in ["beta.yml", "beta-linux.yml"] {
            uploads.push(Upload { retarget: true, ..upload(feed, feed, "text/yaml") });
        }
        uploads.extend(BINARIES.iter().map(|(a, t)| upload(a, &beta_name(a), t)));
        uploads.extend(PACKAGES.iter().map(|(a, t)| Upload { optional: true, ..upload(a, &beta_name(a), t) }));
        uploads.push(Upload { json: Some("beta"), optional: true, ..upload("beta.json", "beta.json", "application/json") });
    } else {
        uploads.extend(["latest.yml", "latest-linux.yml", "portable.yml"].map(|f| upload(f, f, "text/yaml")));
        uploads.extend(BINARIES.iter().map(|(a, t)| upload(a, a, t)));
        uploads.extend(PACKAGES.iter().map(|(a, t)| Upload { optional: true, ..upload(a, a, t) }));
        uploads.push(upload("latest.yml", "beta.yml", "text/yaml"));
        uploads.push(upload("latest-linux.yml", "beta-linux.yml", "text/yaml"));
        for name in ["latest.json", "beta.json"] {
            let feed = upload("latest.json", name, "application/json");
            uploads.push(Upload { json: Some("release"), optional: true, ..feed });
        }
    }
    for u in &mut uploads {
        u.version = version.to_string();
    }
    Plan { beta, uploads, keep: None }
}

/// A feed that asks for the -beta copies of the files it names. The checksums describe the bytes,
/// which do not change with the name, so only the names are rewritten.
pub fn retarget_feed(feed: &str) -> String {
    const STEM: &str = "Dota-2-Mod-Manager";
    let mut out = String::with_capacity(feed.len());
    let mut rest = feed;
    while let Some(at) = rest.find(STEM) {
        let tail = &rest[at + STEM.len()..];
        let more = tail.find(|c: char| !(c.is_ascii_alphabetic() || c == '-')).unwrap_or(tail.len());
        let end = at + STEM.len() + more;
        let ext = [".exe", ".AppImage"].into_iter().find(|e| rest[end..].starts_with(e));
        let Some(ext) = ext else {
            out.push_str(&rest[..=at]);
            rest = &rest[at + 1..];
            continue;
        };
        out.push_str(&rest[..end]);
        if !rest[at..end].ends_with(BETA_MARK) {
            out.push_str(BETA_MARK);
        }
        out.push_str(ext);
        rest = &rest[end + ext.len()..];
    }
    out.push_str(rest);
    out
}

/// A Rust copy's feed that asks the mirror for its files: tauri-plugin-updater fetches each
/// platform's `url` as written. The signatures describe the bytes, not the address.
pub fn retarget_json(feed: &str, kind: &str) -> Result<String, String> {
    let mut feed: Value = serde_json::from_str(feed).map_err(|e| format!("invalid feed: {e}"))?;
    if let Some(platforms) = feed.get_mut("platforms").and_then(Value::as_object_mut) {
        for p in platforms.values_mut() {
            let url = p.get("url").and_then(Value::as_str).ok_or("a platform of the feed has no url")?;
            let file = url.rsplit('/').next().unwrap_or("");
            let file = if kind == "beta" { beta_name(file) } else { file.to_string() };
            p["url"] = Value::String(format!("{MIRROR}{file}"));
        }
    }
    Ok(format!("{}\n", stringify(&feed, "  ")))
}

/// Which of the objects already there this run should clear out. A beta only ever clears the beta
/// copies; a release clears both.
pub fn stale_release_files(keys: &[&str], kept: &HashSet<String>, beta: bool) -> Vec<String> {
    keys.iter()
        .filter(|key| !kept.contains(**key) && (!beta || key.contains(BETA_MARK)))
        .map(|key| (*key).to_string())
        .collect()
}

/// The whole folder as it has to stand now: the release everybody is on, and the beta a tester is
/// on when one newer than it is out.
pub fn current_plan(stable: &str, beta: Option<&str>) -> Plan {
    let mut uploads = release_plan(stable).uploads;
    let theirs = beta.map(|b| release_plan(b).uploads).unwrap_or_default();
    let keep = uploads.iter().chain(&theirs).map(|u| format!("{UPDATES}{}", u.name)).collect();
    uploads.retain(|u| !theirs.iter().any(|t| t.name == u.name));
    uploads.extend(theirs);
    Plan { beta: false, uploads, keep: Some(keep) }
}
