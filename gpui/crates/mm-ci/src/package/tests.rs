//! Unit tests for `package-mac`, `package-win`, `portable.yml`, `sbom`, `licences` and `aur`,
//! ported from the JavaScript ones.

use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;

use serde_json::{json, Value};
use sha1::{Digest as _, Sha1};

use super::aur::{default_depends, depends, pkgbuild, read_manifest, srcinfo, write_aur, AurRelease};
use super::licences::licences_text;
use super::linux::{desktop_entry, DEBIAN};
use super::mac::{check_mac, dmg_name, fill_plist, minimum_system, moltenvk_licence};
use super::programs::imported_dlls;
use super::release::{
    build_portable_manifest, format_iso_millis, make_temp_dir, read_package, release_version,
    sha512_base64, update_yml, PackageJson, TempDirGuard, PORTABLE_FILE,
};
use super::sbom::{lock_checksums, sbom_doc, MetadataPackage, TARGETS};
use super::win::{four_numbers, latest_yml, missing_in_windows, nsis_defines, nsis_text, SETUP};
use crate::dota_watch::http::{Http, Response};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

// ---------- macOS tests (test/package-mac.test.js) ----------

const ARM: u32 = 0x0100_000c;
const INTEL: u32 = 0x0100_0007;

fn fake_macho(cpu: u32, minimum: (u32, u32), libraries: &[&str]) -> Vec<u8> {
    let mut version = vec![0u8; 24];
    version[0..4].copy_from_slice(&0x32u32.to_le_bytes());
    version[4..8].copy_from_slice(&24u32.to_le_bytes());
    version[8..12].copy_from_slice(&1u32.to_le_bytes());
    version[12..16].copy_from_slice(&((minimum.0 << 16) | (minimum.1 << 8)).to_le_bytes());

    let mut loads = Vec::new();
    for &name in libraries {
        let size = 24 + (name.len() + 1).div_ceil(8) * 8;
        let mut b = vec![0u8; size];
        b[0..4].copy_from_slice(&0xcu32.to_le_bytes());
        b[4..8].copy_from_slice(&(size as u32).to_le_bytes());
        b[8..12].copy_from_slice(&24u32.to_le_bytes());
        b[24..24 + name.len()].copy_from_slice(name.as_bytes());
        loads.push(b);
    }

    let mut head = vec![0u8; 32];
    head[0..4].copy_from_slice(&0xfeed_facfu32.to_le_bytes());
    head[4..8].copy_from_slice(&cpu.to_le_bytes());
    head[16..20].copy_from_slice(&((1 + loads.len()) as u32).to_le_bytes());

    let mut out = Vec::new();
    out.extend_from_slice(&head);
    out.extend_from_slice(&version);
    for l in loads {
        out.extend_from_slice(&l);
    }
    out
}

fn fake_universal(slices: &[Vec<u8>]) -> Vec<u8> {
    let mut head = vec![0u8; 8 + slices.len() * 20];
    head[0..4].copy_from_slice(&0xcafe_babeu32.to_be_bytes());
    head[4..8].copy_from_slice(&(slices.len() as u32).to_be_bytes());
    let mut at = head.len() as u32;
    for (i, s) in slices.iter().enumerate() {
        let base = 8 + i * 20;
        head[base + 8..base + 12].copy_from_slice(&at.to_be_bytes());
        head[base + 12..base + 16].copy_from_slice(&(s.len() as u32).to_be_bytes());
        at += s.len() as u32;
    }
    let mut out = head;
    for s in slices {
        out.extend_from_slice(s);
    }
    out
}

#[test]
fn mac_plist_matches_product_and_version_fields() {
    let root = repo_root();
    let pkg = read_package(&root).unwrap();
    let template = fs::read_to_string(root.join("gpui/tools/macos/Info.plist")).unwrap();
    let plist = fill_plist(&template, "6.0.0-beta.1");
    let value = |key: &str| -> Option<String> {
        let needle = format!("<key>{key}</key>");
        let rest = plist.split_once(&needle)?.1.trim_start();
        let rest = rest.strip_prefix("<string>")?;
        Some(rest.split_once("</string>")?.0.to_string())
    };
    assert_eq!(value("CFBundleIdentifier").as_deref(), Some("com.thefleece.dota2modmanager"));
    assert_eq!(value("CFBundleName").as_deref(), Some(pkg.product_name.as_str()));
    assert_eq!(value("CFBundleExecutable").as_deref(), Some(pkg.product_name.as_str()));
    assert_eq!(value("CFBundleShortVersionString").as_deref(), Some("6.0.0-beta.1"));
    assert_eq!(value("CFBundleVersion").as_deref(), Some("6.0.0"));
    assert_eq!(value("LSApplicationCategoryType").as_deref(), Some("public.app-category.utilities"));
    assert_eq!(minimum_system(&plist).unwrap(), "12.0");
    assert!(plist.contains("<key>CFBundleURLSchemes</key>"));
    assert!(plist.contains("<array><string>d2mm</string></array>"));
    assert!(plist.contains("<key>CFBundleTypeExtensions</key>"));
    assert!(!plist.contains('@'), "nothing left to fill in");
}

#[test]
fn mac_check_refuses_wrong_arch_newer_macos_and_homebrew_libs() {
    let ok_bin = fake_macho(
        ARM,
        (11, 0),
        &["/usr/lib/libSystem.B.dylib", "/System/Library/Frameworks/Metal.framework/Metal"],
    );
    assert_eq!(check_mac("app", &ok_bin, "arm64", "11.0").unwrap(), 1);
    assert!(check_mac("app", &fake_macho(INTEL, (11, 0), &[]), "arm64", "11.0")
        .unwrap_err()
        .contains("app is for x64, not arm64"));
    assert!(check_mac("app", &fake_macho(ARM, (12, 3), &[]), "arm64", "11.0")
        .unwrap_err()
        .contains("macOS 12.3 and newer"));
    assert!(check_mac("app", &[0u8; 64], "arm64", "11.0")
        .unwrap_err()
        .contains("not a 64-bit Mac program"));
    assert!(check_mac(
        "app",
        &fake_macho(ARM, (11, 0), &["/opt/homebrew/lib/libssl.3.dylib"]),
        "arm64",
        "11.0"
    )
    .unwrap_err()
    .contains("needs /opt/homebrew/lib/libssl.3.dylib"));
}

#[test]
fn mac_check_handles_universal_moltenvk() {
    let both = fake_universal(&[
        fake_macho(INTEL, (10, 15), &[]),
        fake_macho(ARM, (12, 0), &[]),
    ]);
    assert_eq!(check_mac("libMoltenVK.dylib", &both, "x64", "11.0").unwrap(), 2);
    assert!(check_mac("libMoltenVK.dylib", &both, "arm64", "11.0")
        .unwrap_err()
        .contains("macOS 12.0"));
}

#[test]
fn mac_moltenvk_licence_finds_apache_license_above_dylib() {
    let dir = TempDirGuard(make_temp_dir("d2mm-mvk-").unwrap());
    let lib = dir.0.join("MoltenVK/dylib/macOS/libMoltenVK.dylib");
    fs::create_dir_all(lib.parent().unwrap()).unwrap();
    fs::write(dir.0.join("MoltenVK/LICENSE"), "GNU GENERAL PUBLIC LICENSE").unwrap();
    assert!(moltenvk_licence(&lib).unwrap_err().contains("no LICENSE of MoltenVK"));
    fs::write(dir.0.join("LICENSE"), "Apache License\nVersion 2.0").unwrap();
    assert_eq!(moltenvk_licence(&lib).unwrap(), dir.0.join("LICENSE"));
}

#[test]
fn mac_dmg_names_match_expected() {
    for arch in ["arm64", "x64"] {
        assert_eq!(dmg_name(arch), format!("Dota-2-Mod-Manager-macOS-{arch}.dmg"));
    }
}

// ---------- Windows tests (test/package-win.test.js & test/portable-update.test.ts) ----------

fn fake_pe(imports: &[&str], delayed: &[&str], machine: u16) -> Vec<u8> {
    let mut buf = vec![0u8; 0x1000];
    buf[0..2].copy_from_slice(b"MZ");
    buf[0x3c..0x40].copy_from_slice(&0x80u32.to_le_bytes());
    buf[0x80..0x84].copy_from_slice(b"PE\0\0");
    buf[0x84..0x86].copy_from_slice(&machine.to_le_bytes());
    buf[0x86..0x88].copy_from_slice(&1u16.to_le_bytes());
    buf[0x94..0x96].copy_from_slice(&0xf0u16.to_le_bytes());
    let opt = 0x98usize;
    buf[opt..opt + 2].copy_from_slice(&0x20bu16.to_le_bytes());
    buf[opt + 108..opt + 112].copy_from_slice(&16u32.to_le_bytes());
    let section = opt + 0xf0;
    buf[section + 8..section + 12].copy_from_slice(&0xe00u32.to_le_bytes());
    buf[section + 12..section + 16].copy_from_slice(&0x5000u32.to_le_bytes());
    buf[section + 16..section + 20].copy_from_slice(&0xe00u32.to_le_bytes());
    buf[section + 20..section + 24].copy_from_slice(&0x200u32.to_le_bytes());

    let mut text = 0x800usize;
    let mut write_table = |index: usize, names: &[&str], at: usize, entry: usize, name_at: usize| {
        if names.is_empty() {
            return;
        }
        let rva = (at - 0x200 + 0x5000) as u32;
        buf[opt + 112 + index * 8..opt + 116 + index * 8].copy_from_slice(&rva.to_le_bytes());
        for (i, &name) in names.iter().enumerate() {
            let nrva = (text - 0x200 + 0x5000) as u32;
            let pos = at + i * entry + name_at;
            buf[pos..pos + 4].copy_from_slice(&nrva.to_le_bytes());
            buf[text..text + name.len()].copy_from_slice(name.as_bytes());
            buf[text + name.len()] = 0;
            text += name.len() + 1;
        }
    };
    write_table(1, imports, 0x200, 20, 12);
    write_table(13, delayed, 0x400, 32, 4);
    buf
}

#[test]
fn pe_imported_dlls_reads_regular_and_delayed_and_rejects_bad() {
    assert_eq!(
        imported_dlls(&fake_pe(&["KERNEL32.dll", "VCRUNTIME140.dll"], &["d3d11.dll"], 0x8664)).unwrap(),
        vec!["KERNEL32.dll", "VCRUNTIME140.dll", "d3d11.dll"]
    );
    assert!(imported_dlls(&fake_pe(&[], &[], 0x8664)).unwrap().is_empty());
    assert!(imported_dlls(b"#!/bin/sh").unwrap_err().contains("not a 64-bit Windows program"));
    assert!(imported_dlls(&fake_pe(&[], &[], 0xaa64)).unwrap_err().contains("another processor"));
}

#[test]
fn win_missing_dlls_four_numbers_latest_yml_and_nsis_text() {
    let names: Vec<String> = [
        "KERNEL32.dll",
        "VCRUNTIME140.dll",
        "api-ms-win-crt-heap-l1-1-0.dll",
        "MSVCP140.dll",
        "libunwind.dll",
        "icuuc.dll",
        "libc++.dll",
    ]
    .into_iter()
    .map(String::from)
    .collect();
    assert_eq!(
        missing_in_windows(&names),
        vec!["VCRUNTIME140.dll", "MSVCP140.dll", "libunwind.dll", "libc++.dll"]
    );
    assert_eq!(four_numbers("6.0.0").unwrap(), "6.0.0.0");
    assert_eq!(four_numbers("6.1.2-beta.3").unwrap(), "6.1.2.0");
    assert!(four_numbers("6.0").unwrap_err().contains("bad version"));

    let bytes = b"pretend this is an installer";
    let sha = sha512_base64(bytes);
    let yml = latest_yml("6.0.0", SETUP, bytes, "2026-12-22T10:00:00.000Z").unwrap();
    assert_eq!(
        yml,
        format!(
            "version: 6.0.0\nfiles:\n  - url: Dota-2-Mod-Manager-Setup.exe\n    sha512: {sha}\n    size: {}\npath: Dota-2-Mod-Manager-Setup.exe\nsha512: {sha}\nreleaseDate: '2026-12-22T10:00:00.000Z'\n",
            bytes.len()
        )
    );
    assert_eq!(nsis_text("a \"b\" for $5\nand more"), "a $\\\"b$\\\" for $$5 and more");
}

#[test]
fn win_nsis_defines_and_installer_contract() {
    let root = repo_root();
    let pkg = read_package(&root).unwrap();
    let script = fs::read_to_string(root.join("gpui/installer/windows/installer.nsi")).unwrap();
    let define_val = |name: &str| -> Option<String> {
        let prefix = format!("!define {name} \"");
        script.lines().find_map(|l| {
            let l = l.strip_suffix('\r').unwrap_or(l);
            l.strip_prefix(&prefix)?.strip_suffix('"').map(String::from)
        })
    };

    let given: Vec<String> = nsis_defines("6.0.0", "a.exe", 2049, "b.exe", ".", &pkg, "c.txt")
        .unwrap()
        .into_iter()
        .map(|d| d[2..d.find('=').unwrap()].to_string())
        .collect();
    for name in &given {
        assert!(script.contains(&format!("${{{name}}}")), "installer.nsi does not use {name}");
    }
    let mut own: HashSet<String> = HashSet::new();
    for line in script.lines() {
        if let Some(rest) = line.strip_prefix("!define ") {
            if let Some(w) = rest.split_whitespace().next() {
                own.insert(w.to_string());
            }
        }
    }
    let mut provided: HashSet<String> = own;
    provided.extend(given);
    for builtin in ["LANG_ENGLISH", "LANG_RUSSIAN", "NSIS_MAX_STRLEN", "UN", "FLAG", "VAR", "DO", "NAME"] {
        provided.insert(builtin.to_string());
    }
    let mut missing = Vec::new();
    let mut rest = script.as_str();
    while let Some(i) = rest.find("${") {
        rest = &rest[i + 2..];
        if let Some(end) = rest.find('}') {
            let tok = &rest[..end];
            let is_upper_macro = tok.len() >= 2
                && tok.as_bytes()[0].is_ascii_uppercase()
                && tok.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_');
            if is_upper_macro && !provided.contains(tok) && !missing.contains(&tok.to_string()) {
                missing.push(tok.to_string());
            }
        }
    }
    assert!(missing.is_empty(), "unprovided defines: {missing:?}");

    // APP_GUID is uuid v5 of com.thefleece.dota2modmanager in electron-builder's namespace
    let ns: [u8; 16] = [
        0x50, 0xe0, 0x65, 0xbc, 0x31, 0x34, 0x11, 0xe6, 0x9b, 0xab, 0x38, 0xc9, 0x86, 0x2b, 0xda, 0xf3,
    ];
    let mut h = Sha1::new();
    h.update(ns);
    h.update(b"com.thefleece.dota2modmanager");
    let mut digest = h.finalize();
    digest[6] = (digest[6] & 0x0f) | 0x50;
    digest[8] = (digest[8] & 0x3f) | 0x80;
    let hex = crate::hex(&digest[..16]);
    let guid = format!("{}-{}-{}-{}-{}", &hex[0..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..32]);
    assert_eq!(define_val("APP_GUID").as_deref(), Some(guid.as_str()));
    assert_eq!(define_val("APP_ID").as_deref(), Some("com.thefleece.dota2modmanager"));
    assert_eq!(define_val("PRODUCT").as_deref(), Some("Dota 2 Mod Manager"));
    assert_eq!(define_val("APP_EXE").as_deref(), Some(format!("{}.exe", pkg.product_name).as_str()));
    assert_eq!(define_val("PROG_ID").as_deref(), Some("Dota 2 Mod Manager preset"));

    // installer.nsi and mm-core agree on uninstaller and login-item constants
    let core_const = |file: &str, name: &str| -> String {
        let src = fs::read_to_string(root.join("gpui/crates/mm-core/src/app").join(file)).unwrap();
        let needle = format!("pub const {name}: &str = \"");
        src.lines()
            .find_map(|l| l.split_once(&needle)?.1.split_once('"').map(|(v, _)| v.to_string()))
            .unwrap()
    };
    assert_eq!(define_val("UNINSTALLER"), Some(core_const("portable_update.rs", "UNINSTALLER")));
    assert_eq!(define_val("LOGIN_ITEM_NAME"), Some(core_const("tray.rs", "LOGIN_ITEM_NAME")));
    assert_eq!(define_val("BACKGROUND_ARG"), Some(core_const("tray.rs", "BACKGROUND_ARG")));
    assert_eq!(SETUP, "Dota-2-Mod-Manager-Setup.exe");
    assert_eq!(PORTABLE_FILE, "Dota-2-Mod-Manager-Portable.exe");
}

#[test]
fn portable_manifest_matches_pinned_mm_core_fixture() {
    let dir = TempDirGuard(make_temp_dir("d2mm-portable-").unwrap());
    fs::write(dir.0.join(PORTABLE_FILE), "pretend this is a 100 MB portable exe").unwrap();
    let (out, text) = build_portable_manifest(&dir.0, "v2.3.0", PORTABLE_FILE).unwrap();
    let pinned = fs::read_to_string(
        repo_root().join("gpui/crates/mm-core/tests/fixtures/portable.yml"),
    )
    .unwrap()
    .replace("\r\n", "\n");
    assert_eq!(text, pinned);
    assert_eq!(fs::read_to_string(&out).unwrap(), text);
    assert!(text.lines().any(|l| l == "version: 2.3.0"));
}

// ---------- SBOM tests (test/sbom.test.js) ----------

const CRATES_IO: &str = "registry+https://github.com/rust-lang/crates.io-index";

type GraphEntry<'a> = (&'a str, &'a [(&'a str, &'a [Option<&'a str>])]);

fn fake_metadata(graph: &[GraphEntry<'_>], macros: &[&str], own: &[&str]) -> Value {
    let packages: Vec<Value> = graph
        .iter()
        .map(|&(id, _)| {
            let (name, version) = id.split_once(' ').unwrap();
            json!({
                "id": id,
                "name": name,
                "version": version,
                "license": "MIT/Apache-2.0",
                "repository": Value::Null,
                "source": if own.contains(&id) { Value::Null } else { json!(CRATES_IO) },
                "targets": [
                    { "kind": [if macros.contains(&id) { "proc-macro" } else { "lib" }] },
                    { "kind": ["custom-build"] }
                ]
            })
        })
        .collect();
    let nodes: Vec<Value> = graph
        .iter()
        .map(|&(id, deps)| {
            let dep_vals: Vec<Value> = deps
                .iter()
                .map(|&(pkg, kinds)| {
                    let ks: Vec<Value> = kinds
                        .iter()
                        .map(|k| json!({ "kind": k, "target": Value::Null }))
                        .collect();
                    json!({ "pkg": pkg, "dep_kinds": ks })
                })
                .collect();
            json!({ "id": id, "deps": dep_vals })
        })
        .collect();
    json!({
        "packages": packages,
        "workspace_members": own,
        "resolve": { "nodes": nodes }
    })
}

fn build_sample_sbom() -> Value {
    let linux = fake_metadata(
        &[
            (
                "mm-gpui 0.1.0",
                &[
                    ("mm-core 0.1.0", &[None]),
                    ("embed 3.0.0", &[Some("build")]),
                    ("both 1.0.0", &[Some("build"), None]),
                    ("derive 1.0.0", &[None]),
                ],
            ),
            ("mm-core 0.1.0", &[("url 2.0.0", &[None]), ("checks 1.0.0", &[Some("dev")])]),
            ("embed 3.0.0", &[("toml 1.0.0", &[None])]),
            ("both 1.0.0", &[]),
            ("derive 1.0.0", &[("syn 2.0.0", &[None])]),
            ("url 2.0.0", &[]),
            ("checks 1.0.0", &[]),
            ("toml 1.0.0", &[]),
            ("syn 2.0.0", &[]),
        ],
        &["derive 1.0.0"],
        &["mm-gpui 0.1.0", "mm-core 0.1.0"],
    );
    let windows = fake_metadata(
        &[
            ("mm-gpui 0.1.0", &[("windows 0.62.0", &[None]), ("url 1.0.0", &[None])]),
            ("windows 0.62.0", &[]),
            ("url 1.0.0", &[]),
        ],
        &[],
        &["mm-gpui 0.1.0", "mm-core 0.1.0"],
    );
    let lock = [
        "version = 4",
        "",
        "[[package]]",
        "name = \"url\"",
        "version = \"2.0.0\"",
        &format!("source = \"{CRATES_IO}\""),
        "checksum = \"aa22\"",
        "dependencies = [",
        " \"both\",",
        "]",
        "",
        "[[package]]",
        "name = \"url\"",
        "version = \"1.0.0\"",
        &format!("source = \"{CRATES_IO}\""),
        "checksum = \"aa11\"",
        "",
        "[[package]]",
        "name = \"mm-core\"",
        "version = \"0.1.0\"",
        "",
    ]
    .join("\r\n");
    let pkg = PackageJson {
        name: "dota2-mod-manager".into(),
        product_name: "Dota 2 Mod Manager".into(),
        version: "6.0.0".into(),
        description: "mods".into(),
        author: "TheFleece".into(),
        license: "GPL-3.0-or-later".into(),
        homepage: "https://example.com".into(),
    };
    sbom_doc(
        &[("linux", &linux), ("windows", &windows)],
        &lock_checksums(&lock),
        &pkg,
        "2026-12-22T10:00:00.000Z",
        "12345678-1234-4234-8234-123456789abc",
    )
    .unwrap()
}

#[test]
fn sbom_lists_only_linked_crates_with_targets_hashes_and_deps() {
    let doc = build_sample_sbom();
    let comps = doc["components"].as_array().unwrap();
    let names: Vec<&str> = comps.iter().map(|c| c["bom-ref"].as_str().unwrap()).collect();
    assert_eq!(names, vec!["both@1.0.0", "mm-core@0.1.0", "url@1.0.0", "url@2.0.0", "windows@0.62.0"]);

    let by = |r: &str| comps.iter().find(|c| c["bom-ref"] == r).unwrap();
    assert_eq!(by("windows@0.62.0")["properties"], json!([{ "name": "d2mm:target", "value": "windows" }]));
    assert_eq!(by("url@2.0.0")["hashes"], json!([{ "alg": "SHA-256", "content": "aa22" }]));
    assert_eq!(by("url@1.0.0")["hashes"], json!([{ "alg": "SHA-256", "content": "aa11" }]));
    assert_eq!(by("url@2.0.0")["purl"], "pkg:cargo/url@2.0.0");
    assert!(by("mm-core@0.1.0").get("purl").is_none());
    assert_eq!(by("url@2.0.0")["licenses"], json!([{ "expression": "MIT OR Apache-2.0" }]));

    assert_eq!(doc["bomFormat"], "CycloneDX");
    assert_eq!(doc["specVersion"], "1.5");
    assert_eq!(doc["serialNumber"], "urn:uuid:12345678-1234-4234-8234-123456789abc");
    assert_eq!(doc["metadata"]["component"]["bom-ref"], "dota2-mod-manager@6.0.0");

    let mut refs: Vec<&str> = vec![doc["metadata"]["component"]["bom-ref"].as_str().unwrap()];
    refs.extend(names.iter().copied());
    refs.sort();
    let deps = doc["dependencies"].as_array().unwrap();
    let mut dep_refs: Vec<&str> = deps.iter().map(|d| d["ref"].as_str().unwrap()).collect();
    dep_refs.sort();
    assert_eq!(dep_refs, refs);
    for d in deps {
        for on in d["dependsOn"].as_array().unwrap() {
            assert!(refs.contains(&on.as_str().unwrap()));
        }
    }
    let app = deps.iter().find(|d| d["ref"] == "dota2-mod-manager@6.0.0").unwrap();
    assert_eq!(app["dependsOn"], json!(["both@1.0.0", "mm-core@0.1.0", "url@1.0.0", "windows@0.62.0"]));

    assert_eq!(
        TARGETS,
        [
            "x86_64-pc-windows-msvc",
            "x86_64-unknown-linux-gnu",
            "aarch64-apple-darwin",
            "x86_64-apple-darwin",
        ]
    );
    let release = fs::read_to_string(repo_root().join(".github/workflows/release.yml")).unwrap();
    assert!(release.contains("gpui/target/release/mm-ci sbom --out release/dota2-mod-manager.cdx.json"));
}

// ---------- Licences tests (test/licences.test.js) ----------

fn fake_crate(
    dir: &std::path::Path,
    name: &str,
    license: Option<&str>,
    files: &[(&str, &str)],
    license_file: Option<&str>,
    authors: &[&str],
    source: Option<&str>,
) -> MetadataPackage {
    let sub = dir.join(name);
    fs::create_dir_all(&sub).unwrap();
    for &(file, text) in files {
        fs::write(sub.join(file), text).unwrap();
    }
    MetadataPackage {
        id: format!("{name} 1.0.0"),
        name: name.into(),
        version: "1.0.0".into(),
        license: license.map(String::from),
        license_file: license_file.map(String::from),
        repository: None,
        source: source.map(String::from),
        authors: authors.iter().map(|s| (*s).to_string()).collect(),
        manifest_path: sub.join("Cargo.toml").to_string_lossy().into_owned(),
        is_proc_macro: false,
    }
}

#[test]
fn licences_deduplicates_shared_text_falls_back_to_standard_and_refuses_unknown() {
    let std_dir = repo_root().join("gpui/tools/licences");
    let dir = TempDirGuard(make_temp_dir("d2mm-licence-").unwrap());
    let text = licences_text(
        &[
            fake_crate(
                &dir.0,
                "one",
                Some("MIT"),
                &[("LICENSE-MIT", "shared terms\r\n"), ("NOTICE", "made by one"), ("license.rs", "fn main() {}")],
                None,
                &[],
                Some("registry"),
            ),
            fake_crate(&dir.0, "two", Some("MIT"), &[("COPYING.md", "shared terms")], None, &[], Some("registry")),
            fake_crate(&dir.0, "three", Some("Custom"), &[("terms.txt", "odd terms")], Some("terms.txt"), &[], Some("registry")),
        ],
        &std_dir,
    )
    .unwrap();
    assert_eq!(text.split("shared terms").count(), 2);
    assert!(text.contains("  one 1.0.0 (MIT)  https://crates.io/crates/one/1.0.0\n  two 1.0.0 (MIT)  https://crates.io/crates/two/1.0.0\n"));
    assert!(text.contains("made by one"));
    assert!(text.contains("odd terms"));

    let either = licences_text(
        &[fake_crate(&dir.0, "either", Some("MIT/Apache-2.0"), &[], None, &[], Some("registry"))],
        &std_dir,
    )
    .unwrap();
    assert!(either.contains("Apache License") && either.contains("Version 2.0"));

    let mit = licences_text(
        &[fake_crate(&dir.0, "mine", Some("MIT"), &[], None, &["Ann <ann@example.com>", "Bo"], Some("registry"))],
        &std_dir,
    )
    .unwrap();
    assert!(mit.contains("Copyright (c) Ann, Bo\n\nPermission is hereby granted"));

    let err = licences_text(
        &[fake_crate(&dir.0, "odd", Some("MIT AND Zlib"), &[], None, &[], Some("registry"))],
        &std_dir,
    )
    .unwrap_err();
    assert!(err.contains("odd 1.0.0 (MIT AND Zlib) carries no licence text"));

    let own = licences_text(
        &[fake_crate(&dir.0, "mm-core", Some("GPL-3.0-or-later"), &[], None, &[], None)],
        &std_dir,
    )
    .unwrap();
    assert!(!own.contains("mm-core"));
}

// ---------- AUR tests ----------

struct FakeHttp {
    expected_url: String,
    status: u16,
    body: Vec<u8>,
}

impl Http for FakeHttp {
    fn request(
        &self,
        _what: &str,
        method: &str,
        url: &str,
        headers: &[(&str, &str)],
        _body: Option<&[u8]>,
    ) -> Result<Response, String> {
        assert_eq!(method, "GET");
        assert_eq!(url, self.expected_url);
        assert!(headers.contains(&("user-agent", "gen-aur")));
        Ok(Response {
            status: self.status,
            body: self.body.clone(),
        })
    }
}

#[test]
fn aur_maps_every_deb_library_and_keeps_pkgbuild_and_srcinfo_in_sync() {
    let deb_libs: Vec<&str> = DEBIAN.iter().map(|&(k, _)| k).collect();
    let deps = depends(&deb_libs).unwrap();
    assert!(depends(&["libnew.so.1"]).unwrap_err().contains("no Arch package is known for libnew.so.1"));
    for name in ["glibc", "openssl", "libxkbcommon-x11", "vulkan-icd-loader", "wayland"] {
        assert!(deps.iter().any(|d| d == name), "missing {name}");
    }

    let v = AurRelease {
        version: "6.0.0".into(),
        sha512: "ab".repeat(64),
    };
    let build = pkgbuild(&v).unwrap();
    let info = srcinfo(&v).unwrap();
    let combined = format!("{build}{info}");
    for electron in ["gtk3", "'nss'", "libsecret", "chrome-sandbox"] {
        assert!(!combined.contains(electron));
    }

    let info_deps: Vec<&str> = info.lines().filter_map(|l| l.strip_prefix("\tdepends = ")).collect();
    let want_deps = default_depends().unwrap();
    assert_eq!(info_deps, want_deps);
    let build_deps_line = build.lines().find(|l| l.starts_with("depends=(")).unwrap();
    let build_deps: Vec<&str> = build_deps_line
        .strip_prefix("depends=(")
        .unwrap()
        .strip_suffix(')')
        .unwrap()
        .split(' ')
        .map(|s| s.trim_matches('\''))
        .collect();
    assert_eq!(build_deps, want_deps);

    let info_opts: Vec<&str> = info.lines().filter_map(|l| l.strip_prefix("\toptdepends = ")).collect();
    assert_eq!(info_opts.len(), 4);
    for opt in &info_opts {
        assert!(build.contains(&format!("'{opt}'")));
    }

    // read_manifest parses our own update_yml and refuses Electron blockMapSize
    let bytes = b"an AppImage";
    let yml = update_yml(
        "6.0.0",
        &[("Dota-2-Mod-Manager.AppImage", bytes), ("x.deb", b"another")],
        &format_iso_millis(1_797_933_600_000),
    )
    .unwrap();
    let parsed = read_manifest(&yml, "latest-linux.yml").unwrap();
    assert_eq!(parsed.version, "6.0.0");
    assert_eq!(parsed.sha512.len(), 128);
    assert!(read_manifest("nothing", "latest-linux.yml").unwrap_err().contains("not the shape"));
    let electron_yml = "version: 5.1.0\nfiles:\n  - url: Dota-2-Mod-Manager.AppImage\n    sha512: YWI=\n    size: 5\n    blockMapSize: 3\npath: Dota-2-Mod-Manager.AppImage\nsha512: YWI=\n";
    assert!(read_manifest(electron_yml, "latest-linux.yml").unwrap_err().contains("Electron build"));

    // it is a script bash can read
    #[cfg(unix)]
    {
        let dir = TempDirGuard(make_temp_dir("d2mm-pkgbuild-").unwrap());
        let file = dir.0.join("PKGBUILD");
        fs::write(&file, &build).unwrap();
        assert!(std::process::Command::new("bash").arg("-n").arg(&file).status().unwrap().success());
    }

    // PKGBUILD sed rules rewrite the AppImage desktop entry
    let desktop = desktop_entry("AppRun", &[]);
    assert!(desktop.lines().any(|l| l == "Exec=AppRun %u"));
    assert!(build.contains("sed -i -E 's|^Exec=.*|Exec=/usr/bin/'\"${_appname}\"' %u|' squashfs-root/*.desktop"));
    assert!(build.contains("sed -i -E 's|^Icon=.*|Icon='\"${_appname}\"'|' squashfs-root/*.desktop"));

    // End-to-end write_aur with canned HTTP
    let dir = TempDirGuard(make_temp_dir("d2mm-aur-").unwrap());
    let http = FakeHttp {
        expected_url: "https://github.com/dota2modmanager/dota2-mod-manager/releases/download/v6.0.0/latest-linux.yml".into(),
        status: 200,
        body: yml.into_bytes(),
    };
    let mut out = Vec::new();
    assert_eq!(write_aur(&dir.0, &http, Some("v6.0.0"), &mut out).unwrap(), 0);
    let printed = String::from_utf8(out).unwrap();
    assert!(printed.contains("packaging/aur written for 6.0.0"));
    assert!(printed.contains("(from latest-linux.yml, no download)"));
    assert_eq!(
        fs::read_to_string(dir.0.join("packaging/aur/PKGBUILD")).unwrap(),
        pkgbuild(&parsed).unwrap()
    );
    assert_eq!(
        fs::read_to_string(dir.0.join("packaging/aur/.SRCINFO")).unwrap(),
        srcinfo(&parsed).unwrap()
    );
}

#[test]
fn release_version_and_iso_millis_helpers() {
    let pkg = read_package(&repo_root()).unwrap();
    assert_eq!(release_version(Some("v6.7.0"), &pkg).unwrap(), "6.7.0");
    assert_eq!(release_version(Some("6.7.0-beta.1"), &pkg).unwrap(), "6.7.0-beta.1");
    assert_eq!(release_version(None, &pkg).unwrap(), pkg.version);
    assert!(release_version(Some("6.7"), &pkg).is_err());
    assert_eq!(format_iso_millis(0), "1970-01-01T00:00:00.000Z");
    assert_eq!(format_iso_millis(1_797_933_600_123), "2026-12-22T10:00:00.123Z");
}
