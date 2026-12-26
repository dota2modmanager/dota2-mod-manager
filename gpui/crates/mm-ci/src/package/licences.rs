//! `THIRD-PARTY-LICENSES.txt`: the licences of every Rust crate linked into `mm-gpui`, each with
//! its text, falling back to `gpui/tools/licences/` when a crate names its licence without
//! shipping a file.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use indexmap::IndexMap;

use super::release::clean_lexical;
use super::sbom::{cargo_metadata, linked, MetadataPackage};

pub const FILE: &str = "THIRD-PARTY-LICENSES.txt";

fn normalize_text(raw: &str) -> String {
    let no_bom = raw.strip_prefix('\u{feff}').unwrap_or(raw);
    let mut out = String::with_capacity(no_bom.len());
    let mut chars = no_bom.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\r' {
            if chars.peek() == Some(&'\n') {
                chars.next();
            }
            out.push('\n');
        } else {
            out.push(c);
        }
    }
    out.trim().to_string()
}

fn read_text(path: &Path) -> Result<String, String> {
    let bytes = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(normalize_text(&String::from_utf8_lossy(&bytes)))
}

/// Match `/^(licen[cs]es?|copying|copyright|unlicense|notice)([-_.].*)?$/i`.
pub fn is_licence_filename(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    const PREFIXES: &[&str] = &[
        "licenses",
        "licences",
        "license",
        "licence",
        "copying",
        "copyright",
        "unlicense",
        "notice",
    ];
    for prefix in PREFIXES {
        if let Some(rest) = lower.strip_prefix(prefix) {
            if rest.is_empty() || matches!(rest.as_bytes()[0], b'-' | b'_' | b'.') {
                return true;
            }
        }
    }
    false
}

/// Split an SPDX expression on `/\s+OR\s+|\s*\/\s*/`.
pub fn split_license_choices(expr: &str) -> Vec<&str> {
    let bytes = expr.as_bytes();
    let mut out = Vec::new();
    let mut start = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        // Match `\s*/\s*`
        let mut j = i;
        while j < bytes.len() && bytes[j].is_ascii_whitespace() {
            j += 1;
        }
        if j < bytes.len() && bytes[j] == b'/' {
            let mut k = j + 1;
            while k < bytes.len() && bytes[k].is_ascii_whitespace() {
                k += 1;
            }
            out.push(&expr[start..i]);
            start = k;
            i = k;
            continue;
        }
        // Match `\s+OR\s+`
        if j > i && bytes.get(j..j + 2) == Some(b"OR") {
            let mut k = j + 2;
            while k < bytes.len() && bytes[k].is_ascii_whitespace() {
                k += 1;
            }
            if k > j + 2 {
                out.push(&expr[start..i]);
                start = k;
                i = k;
                continue;
            }
        }
        i += 1;
    }
    out.push(&expr[start..]);
    out
}

fn carried(pkg: &MetadataPackage) -> Result<Vec<String>, String> {
    let dir = Path::new(&pkg.manifest_path)
        .parent()
        .ok_or_else(|| format!("manifest has no parent directory: {}", pkg.manifest_path))?;
    let mut files = BTreeSet::new();
    let entries = fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("{}: {e}", dir.display()))?;
        let ft = entry
            .file_type()
            .map_err(|e| format!("{}: {e}", entry.path().display()))?;
        if ft.is_file() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if is_licence_filename(&name) {
                files.insert(clean_lexical(&dir.join(name)).to_string_lossy().into_owned());
            }
        }
    }
    if let Some(ref lf) = pkg.license_file {
        files.insert(clean_lexical(&dir.join(lf)).to_string_lossy().into_owned());
    }
    let mut texts = Vec::new();
    for file in files {
        let text = read_text(Path::new(&file))?;
        if !text.is_empty() {
            texts.push(text);
        }
    }
    Ok(texts)
}

fn by_name(pkg: &MetadataPackage, standard_dir: &Path) -> Result<String, String> {
    let choices = split_license_choices(pkg.license.as_deref().unwrap_or(""));
    if choices.contains(&"Apache-2.0") {
        return read_text(&standard_dir.join("Apache-2.0.txt"));
    }
    if choices.contains(&"MIT") {
        let holders = if pkg.authors.is_empty() {
            format!("the {} authors", pkg.name)
        } else {
            pkg.authors
                .iter()
                .map(|a| a.split('<').next().unwrap_or("").trim())
                .collect::<Vec<_>>()
                .join(", ")
        };
        let body = read_text(&standard_dir.join("MIT.txt"))?;
        return Ok(format!("MIT License\n\nCopyright (c) {holders}\n\n{body}"));
    }
    Err(format!(
        "{} {} ({}) carries no licence text: add how to answer it to gpui/crates/mm-ci/src/package/licences.rs",
        pkg.name,
        pkg.version,
        pkg.license.as_deref().unwrap_or("no licence named")
    ))
}

/// Build `THIRD-PARTY-LICENSES.txt` over `packages` from `cargo metadata`. A text shared by many
/// crates is printed once, under all of them.
pub fn licences_text(packages: &[MetadataPackage], standard_dir: &Path) -> Result<String, String> {
    let mut crates: BTreeMap<String, &MetadataPackage> = BTreeMap::new();
    for p in packages {
        if p.source.is_some() {
            crates.insert(format!("{} {}", p.name, p.version), p);
        }
    }

    let mut under: IndexMap<String, Vec<&MetadataPackage>> = IndexMap::new();
    for pkg in crates.values() {
        let own = carried(pkg)?;
        let texts = if own.is_empty() {
            vec![by_name(pkg, standard_dir)?]
        } else {
            own
        };
        for text in texts {
            under.entry(text).or_default().push(*pkg);
        }
    }

    let rule = "=".repeat(80);
    let mut parts = vec![
        "Dota 2 Mod Manager is built from the Rust crates below, each under its own licence."
            .to_string(),
        "The source of each is at its address. The program itself is under the GPL-3.0-or-later (LICENSE)."
            .to_string(),
    ];
    for (text, of) in under {
        let header: Vec<String> = of
            .iter()
            .map(|p| {
                format!(
                    "  {} {} ({})  https://crates.io/crates/{}/{}",
                    p.name,
                    p.version,
                    p.license.as_deref().unwrap_or("see below"),
                    p.name,
                    p.version
                )
            })
            .collect();
        parts.push(format!("\n{rule}\n{}\n{rule}\n\n{text}", header.join("\n")));
    }
    parts.push(String::new());
    Ok(parts.join("\n"))
}

/// Collect `THIRD-PARTY-LICENSES.txt` for the Rust targets named.
pub fn licences_of(root: &Path, targets: &[&str]) -> Result<String, String> {
    let gpui_dir = root.join("gpui");
    let standard_dir = root.join("gpui").join("tools").join("licences");
    let mut packages = Vec::new();
    for target in targets {
        let meta = cargo_metadata(&gpui_dir, target)?;
        let found = linked(&meta)?;
        for node in found.into_values() {
            packages.push(node.pkg);
        }
    }
    licences_text(&packages, &standard_dir)
}
