//! What a published release has to carry and what the update mirror has to hold, in one place.
//!
//! release.yml reads the list before it publishes and again after; `release-watch` reads it every
//! few hours; `r2-release` builds the mirror from it. With immutable releases a published release
//! cannot gain a file, so "every file" is decided once, here.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::io::Read;

use mm_core::js::{locale_compare, slice_utf16, trim};
use serde_json::{json, Value};

use super::plan::beta_name;
use crate::Out;

/// What electron-updater in the installed 5.x copies reads on each channel, and what portable_update.rs reads.
pub const FEEDS: [&str; 5] = ["latest.yml", "latest-linux.yml", "portable.yml", "beta.yml", "beta-linux.yml"];
/// What those feeds point at.
pub const BINARIES: [&str; 3] =
    ["Dota-2-Mod-Manager-Setup.exe", "Dota-2-Mod-Manager-Portable.exe", "Dota-2-Mod-Manager.AppImage"];
/// The Linux system packages, under the names the Rust build's had, so a package manager replaces it.
pub const PACKAGES: [&str; 2] = ["Dota-2-Mod-Manager-amd64.deb", "Dota-2-Mod-Manager-x86_64.rpm"];
/// The Apple Silicon and the Intel image. They go out as a release of their own, `mac-v6.4.0`.
pub const MAC: [&str; 2] = ["Dota-2-Mod-Manager-macOS-arm64.dmg", "Dota-2-Mod-Manager-macOS-x64.dmg"];
/// What the Rust copies (4.0 to 4.15) read to come over to this build.
pub const RUST_FEEDS: [&str; 6] = [
    "latest.json",
    "beta.json",
    "Dota-2-Mod-Manager-Setup.exe.sig",
    "Dota-2-Mod-Manager.AppImage.sig",
    "Dota-2-Mod-Manager-amd64.deb.sig",
    "Dota-2-Mod-Manager-x86_64.rpm.sig",
];
/// The line of the release page that says where the Mac images are.
pub const MAC_BUILDS: &str = "[Builds for macOS](https://github.com/dota2modmanager/dota2-mod-manager/releases?q=mac-v&expanded=true) come out on a page of their own, a little later.";
/// What somebody checking a download reads: checksums, their signed bundle, the SBOM.
pub const PROOF: [&str; 3] = ["SHA256SUMS", "SHA256SUMS.intoto.jsonl", "dota2-mod-manager.cdx.json"];
/// Discord caps an embed description at 4096 characters; the notes get the room left after the link.
pub const NOTES_LIMIT: usize = 3200;
/// Written into the release notes once the post went out, where nothing renders it.
pub const ANNOUNCED: &str = "<!-- announced in Discord -->";
/// The last line of every release page. The Discord post goes without it.
pub const SIGNING_POLICY: &str = "[Code signing policy](https://dota2modmanager.com/code-signing/)";
/// Releases published before this are held to the mirror and nothing else.
pub const WATCH_FROM: &str = "2026-09-26T00:00:00Z";
/// `virustotal` opens its report with this line.
pub const VIRUSTOTAL_MARK: &str = "<!-- virustotal -->";

/// Every file a published release carries, a beta included.
pub fn required_assets() -> Vec<&'static str> {
    [&FEEDS[..], &BINARIES[..], &PACKAGES[..], &RUST_FEEDS[..], &PROOF[..]].concat()
}

/// Which required files are not among `names`.
pub fn missing_assets<S: AsRef<str>>(names: &[S]) -> Vec<&'static str> {
    required_assets().into_iter().filter(|n| !names.iter().any(|h| h.as_ref() == *n)).collect()
}

pub fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or("")
}

fn truthy(v: &Value, key: &str) -> bool {
    v.get(key).is_some_and(mm_core::js::truthy)
}

pub fn assets(release: &Value) -> &[Value] {
    release.get("assets").and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

pub fn asset_names(release: &Value) -> Vec<&str> {
    assets(release).iter().map(|a| text(a, "name")).collect()
}

/// The tag without its leading `v`.
pub fn version_of(release: &Value) -> &str {
    let tag = text(release, "tag_name");
    tag.strip_prefix('v').unwrap_or(tag)
}

#[derive(Debug, PartialEq)]
pub enum Pre {
    Number(f64),
    Word(String),
}

#[derive(Debug, PartialEq)]
pub struct Version {
    pub core: [f64; 3],
    pub pre: Vec<Pre>,
}

/// 2.8.0-beta.1 as core [2, 8, 0] and pre [beta, 1], or None for anything else.
pub fn parse_version(v: &str) -> Option<Version> {
    let v = v.strip_prefix('v').unwrap_or(v);
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let (core, pre) = match v.split_once('-') {
        Some((c, p)) => (c, Some(p)),
        None => (v, None),
    };
    let parts: Vec<&str> = core.split('.').collect();
    if parts.len() != 3 || !parts.iter().all(|p| digits(p)) {
        return None;
    }
    let pre = match pre {
        None => Vec::new(),
        Some(p) => {
            if p.is_empty() || !p.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-') {
                return None;
            }
            p.split('.')
                .map(|s| match s.parse::<f64>() {
                    Ok(n) if digits(s) => Pre::Number(n),
                    _ => Pre::Word(s.to_string()),
                })
                .collect()
        }
    };
    let n = |i: usize| parts[i].parse::<f64>().unwrap_or(f64::NAN);
    Some(Version { core: [n(0), n(1), n(2)], pre })
}

/// Semantic-version order. A prerelease sorts before its release.
pub fn compare_versions(a: &str, b: &str) -> Ordering {
    let (Some(x), Some(y)) = (parse_version(a), parse_version(b)) else {
        return locale_compare(a, b);
    };
    for i in 0..3 {
        if x.core[i] != y.core[i] {
            return x.core[i].total_cmp(&y.core[i]);
        }
    }
    if x.pre.is_empty() || y.pre.is_empty() {
        return y.pre.len().cmp(&x.pre.len());
    }
    for i in 0..x.pre.len().max(y.pre.len()) {
        let order = match (x.pre.get(i), y.pre.get(i)) {
            (None, _) => Ordering::Less,
            (_, None) => Ordering::Greater,
            (Some(Pre::Number(p)), Some(Pre::Number(q))) => p.total_cmp(q),
            (Some(Pre::Number(_)), Some(Pre::Word(_))) => Ordering::Less,
            (Some(Pre::Word(_)), Some(Pre::Number(_))) => Ordering::Greater,
            (Some(Pre::Word(p)), Some(Pre::Word(q))) => p.cmp(q),
        };
        if order != Ordering::Equal {
            return order;
        }
    }
    Ordering::Equal
}

pub fn is_beta_version(v: &str) -> bool {
    v.contains('-')
}

#[derive(Debug, Clone, Copy)]
pub struct Heads<'a> {
    pub stable: Option<&'a Value>,
    pub beta: Option<&'a Value>,
}

/// The newest release everybody is on, and the newest a tester is on. A draft is nobody's. `beta`
/// is None unless a beta newer than the release is out.
pub fn channel_heads(releases: &Value) -> Heads<'_> {
    let mut out: Vec<&Value> = releases
        .as_array()
        .map_or(&[][..], Vec::as_slice)
        .iter()
        .filter(|r| !truthy(r, "draft") && parse_version(text(r, "tag_name")).is_some())
        .collect();
    out.sort_by(|a, b| compare_versions(version_of(b), version_of(a)));
    let stable = out.iter().copied().find(|r| !truthy(r, "prerelease") && !is_beta_version(version_of(r)));
    let beta = out.first().copied().filter(|newest| {
        stable.is_some_and(|s| {
            !std::ptr::eq(*newest, s)
                && is_beta_version(version_of(newest))
                && compare_versions(version_of(newest), version_of(s)) == Ordering::Greater
        })
    });
    Heads { stable, beta }
}

/// The version a feed file announces: the first `^version:\s*['"]?([^\s'"]+)` of any line.
pub fn feed_version(feed: &str) -> Option<String> {
    let line_end = |c: char| matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}');
    let starts = std::iter::once(0).chain(feed.char_indices().filter(|(_, c)| line_end(*c)).map(|(i, c)| i + c.len_utf8()));
    for at in starts {
        let Some(rest) = feed[at..].strip_prefix("version:") else { continue };
        let rest = rest.trim_start_matches(mm_core::js::is_space);
        let rest = rest.strip_prefix(['\'', '"']).unwrap_or(rest);
        let end = rest.find(|c| mm_core::js::is_space(c) || c == '\'' || c == '"').unwrap_or(rest.len());
        if end > 0 {
            return Some(rest[..end].to_string());
        }
    }
    None
}

#[derive(Debug, Clone, PartialEq)]
pub struct Want {
    pub name: String,
    pub version: Option<String>,
    pub size: Option<u64>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Seen {
    pub status: u16,
    pub version: Option<String>,
    pub size: Option<u64>,
}

/// What the mirror has to hold for these two heads: each feed with the version it must announce,
/// each binary with the size it must have.
pub fn mirror_expectation(heads: Heads) -> Vec<Want> {
    let Some(stable) = heads.stable else { return Vec::new() };
    let feed = |name: &str, rel: &Value| Want { name: name.into(), version: Some(version_of(rel).into()), size: None };
    let binary = |name: String, asset: &str, rel: &Value| {
        let size = assets(rel).iter().find(|a| text(a, "name") == asset).and_then(|a| a.get("size")?.as_u64());
        Want { name, version: None, size }
    };
    let mut want: Vec<Want> = ["latest.yml", "latest-linux.yml", "portable.yml"].iter().map(|n| feed(n, stable)).collect();
    want.extend(BINARIES.iter().map(|n| binary((*n).into(), n, stable)));
    let tester = heads.beta.unwrap_or(stable);
    want.extend(["beta.yml", "beta-linux.yml"].iter().map(|n| feed(n, tester)));
    if let Some(beta) = heads.beta {
        want.extend(BINARIES.iter().map(|n| binary(beta_name(n), n, beta)));
    }
    want
}

/// What differs between the mirror and what it has to hold, one line per difference.
pub fn mirror_drift(want: &[Want], seen: &HashMap<String, Seen>) -> Vec<String> {
    let mut out = Vec::new();
    for w in want {
        let name = &w.name;
        match seen.get(name) {
            Some(s) if s.status == 200 => {
                if let Some(v) = w.version.as_deref().filter(|v| s.version.as_deref() != Some(*v)) {
                    let got = s.version.as_deref().unwrap_or("no version");
                    out.push(format!("{name} announces {got}, and {v} is out"));
                } else if let Some(size) = w.size.filter(|n| w.version.is_none() && *n > 0 && s.size != Some(*n)) {
                    let got = s.size.map_or_else(|| "null".into(), |n| n.to_string());
                    out.push(format!("{name} is {got} bytes, and the release's copy is {size}"));
                }
            }
            Some(s) => out.push(format!("{name} is not on the mirror (HTTP {})", s.status)),
            None => out.push(format!("{name} is not on the mirror")),
        }
    }
    out
}

/// The message for a release, cut by characters rather than bytes.
pub fn discord_payload(name: &str, url: &str, notes: &str) -> Value {
    let notes = notes
        .replace("\r\n", "\n")
        .replacen(ANNOUNCED, "", 1)
        .replacen(SIGNING_POLICY, "", 1)
        .replacen(MAC_BUILDS, "", 1);
    let mut body = trim(&notes).to_string();
    if body.chars().count() > NOTES_LIMIT {
        let cut: String = body.chars().take(NOTES_LIMIT).collect();
        // drop the word the cut went through, and the space before it: /\s+\S*$/
        let kept = match cut.rfind(mm_core::js::is_space) {
            Some(at) => {
                let c = cut[at..].chars().next().map_or(1, char::len_utf8);
                cut[..at + c].trim_end_matches(mm_core::js::is_space)
            }
            None => &cut,
        };
        body = format!("{kept}…");
    }
    if body.is_empty() {
        body = "A new release has been published!".into();
    }
    json!({
        "content": "**Mod Manager Updated!**",
        "embeds": [{
            "title": name.chars().take(256).collect::<String>(),
            "url": url,
            "description": format!("{body}\n\n[**Open Release Page**]({url})"),
            "color": 8_585_067,
        }],
        "username": "GitHub",
        "avatar_url": "https://i.postimg.cc/zGJTFHyj/github.webp",
    })
}

/// The section of a changelog for one version, without its heading, or "" when there is none.
pub fn changelog_section(log: &str, version: &str) -> String {
    mm_core::app_info::changelog_section(&log.replace("\r\n", "\n"), version).unwrap_or_default()
}

/// Whether the release went out after the watch began.
pub fn watched(release: &Value) -> bool {
    let at = text(release, "published_at");
    !at.is_empty() && at >= WATCH_FROM
}

/// Whether the notes say the Discord post went out.
pub fn announced(release: &Value) -> bool {
    text(release, "body").contains(ANNOUNCED)
}

/// Whether the notes carry the antivirus report.
pub fn scanned(release: &Value) -> bool {
    text(release, "body").contains(VIRUSTOTAL_MARK)
}

/// Whether the Mac images of this release have yet to come out.
pub fn mac_owed(release: &Value, releases: &Value) -> bool {
    let tag = text(release, "tag_name");
    let mac_tag = format!("mac-{tag}");
    !releases.as_array().map_or(&[][..], Vec::as_slice).iter().any(|r| {
        let theirs = text(r, "tag_name");
        !truthy(r, "draft")
            && (theirs == tag || theirs == mac_tag)
            && MAC.iter().all(|n| asset_names(r).contains(n))
    })
}

const USAGE: &str = "usage: mm-ci release-state missing < names | discord <notes.md> <name> <url> \
| changelog <version>... | section <file> <version> | mac-builds | signing-policy | required-assets | mac-assets";

pub fn run(args: &[String], out: Out) -> Result<u8, String> {
    run_with(args, &mut std::io::stdin(), out)
}

pub fn run_with(args: &[String], stdin: &mut dyn Read, out: Out) -> Result<u8, String> {
    let arg = |i: usize| args.get(i).map(String::as_str);
    let read = |file: &str| std::fs::read(file).map(|b| String::from_utf8_lossy(&b).into_owned());
    match arg(0) {
        Some("missing") => {
            let mut input = Vec::new();
            stdin.read_to_end(&mut input).map_err(|e| e.to_string())?;
            let input = String::from_utf8_lossy(&input);
            let names: Vec<&str> = input.split('\n').map(trim).filter(|s| !s.is_empty()).collect();
            let gone = missing_assets(&names);
            for n in &gone {
                tell!(out, "{n}");
            }
            Ok(u8::from(!gone.is_empty()))
        }
        Some("discord") => {
            // no notes: the fallback line
            let notes = arg(1).and_then(|f| read(f).ok()).unwrap_or_default();
            let post = discord_payload(arg(2).unwrap_or("undefined"), arg(3).unwrap_or("undefined"), &notes);
            write!(out, "{post}").map_err(|e| e.to_string())?;
            Ok(0)
        }
        Some("mac-builds") => {
            tell!(out, "{MAC_BUILDS}");
            Ok(0)
        }
        Some("signing-policy") => {
            tell!(out, "{SIGNING_POLICY}");
            Ok(0)
        }
        Some("required-assets") => {
            tell!(out, "{}", required_assets().join("\n"));
            Ok(0)
        }
        Some("mac-assets") => {
            tell!(out, "{}", MAC.join("\n"));
            Ok(0)
        }
        Some("section") if args.len() == 3 => {
            let file = &args[1];
            let log = read(file).map_err(|e| format!("{file}: {e}"))?;
            tell!(out, "{}", changelog_section(&log, &args[2]));
            Ok(0)
        }
        Some("changelog") if args.len() > 1 => {
            let file = |name: &str| read(name).map_err(|e| format!("{name}: {e}"));
            let mut wrong = 0;
            for version in &args[1..] {
                for problem in super::changelog::problems(&file, version)? {
                    tell!(out, "{problem}");
                    wrong += 1;
                }
            }
            Ok(u8::from(wrong > 0))
        }
        _ => {
            eprintln!("{USAGE}");
            Ok(2)
        }
    }
}

/// The first `n` UTF-16 units of what a server answered, for an error's text.
pub fn head_of(body: &[u8], n: usize) -> String {
    slice_utf16(&String::from_utf8_lossy(body), n)
}
