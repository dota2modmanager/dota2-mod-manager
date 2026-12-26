//! What a copy of the program carries inside itself: the build's own files (place.rs BUILT, read
//! by mm-core's app_files), and on Windows its icon, name and version.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// The files built in when they are there, by the name mm-core asks for. The tokens are written by CI
/// just before the build (mm-ci stats-token and uploader-token); a checkout has neither, and
/// the build then goes without them.
const FILES: [&str; 4] =
    ["CHANGELOG.md", "CHANGELOG.ru.md", "build/stats/download-stats.token", "build/stats/uploader-token.bin"];

const NAME: &str = "Dota 2 Mod Manager";

fn main() {
    function_map();
    let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("..").join("..");
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    println!("cargo:rerun-if-changed=build.rs");
    for file in ["package.json", "CHANGELOG.md", "CHANGELOG.ru.md"] {
        println!("cargo:rerun-if-changed={}", root.join(file).display());
    }
    // The folder rather than the tokens: a named file that is not there would have the window built
    // again on every run, and one that appears in the watched folder is noticed all the same.
    println!("cargo:rerun-if-changed={}", root.join("build").display());

    let mut built = String::from("&[\n");
    for name in FILES {
        let found = Some(root.join(name)).filter(|p| p.is_file());
        if let Some(file) = found.and_then(|p| std::path::absolute(p).ok()) {
            writeln!(built, "    ({name:?}, include_bytes!({:?})),", file.display().to_string()).unwrap();
        }
    }
    built.push_str("]\n");
    std::fs::write(out.join("built_files.rs"), built).unwrap();

    if std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "windows") {
        windows_resources(&root, &out);
    }
}

/// The icon and the version. The manifest is not here: GPUI links its own into every program made
/// with it (per-monitor DPI, version 6 of the common controls), and a second one is a link error.
fn windows_resources(root: &Path, out: &Path) {
    let package = std::fs::read_to_string(root.join("package.json")).expect("package.json");
    let package: serde_json::Value = serde_json::from_str(&package).expect("package.json is JSON");
    let version = package["version"].as_str().expect("package.json has a version");
    let numbers = numbers_of(version);
    let icon = std::path::absolute(root.join("build").join("icon.ico")).unwrap();
    // 1 is the number GPUI looks its windows' icon up by
    let rc = format!(
        r#"#pragma code_page(65001)
1 ICON "{icon}"
1 VERSIONINFO
FILEVERSION {numbers}
PRODUCTVERSION {numbers}
FILEOS 0x40004
FILETYPE 0x1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904b0"
    BEGIN
      VALUE "CompanyName", "TheFleece"
      VALUE "FileDescription", "{NAME}"
      VALUE "FileVersion", "{version}"
      VALUE "InternalName", "dota2-mod-manager"
      VALUE "LegalCopyright", "Copyright (C) 2026 TheFleece, GPL-3.0-or-later"
      VALUE "ProductName", "{NAME}"
      VALUE "ProductVersion", "{version}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#,
        icon = icon.display().to_string().replace('\\', "/"),
    );
    let file = out.join("program.rc");
    std::fs::write(&file, rc).unwrap();
    embed_resource::compile(&file, embed_resource::NONE).manifest_required().unwrap();
}

/// "5.1.0-beta.2" as the four numbers Windows keeps: 5,1,0,0.
fn numbers_of(version: &str) -> String {
    let plain = version.split(['-', '+']).next().unwrap_or("");
    let mut parts: Vec<u16> = plain.split('.').map(|p| p.parse().unwrap_or(0)).collect();
    parts.resize(4, 0);
    parts.iter().map(u16::to_string).collect::<Vec<_>>().join(",")
}

/// A release for Windows leaves `mm-gpui.map` beside the program: the linker's list of every function
/// and its address. The program is stripped, so a crash report has nothing but addresses, and
/// release.yml keeps the map to look them up in.
fn function_map() {
    let is = |name: &str, want: &str| std::env::var(name).is_ok_and(|v| v == want);
    if !is("CARGO_CFG_TARGET_ENV", "msvc") || !is("PROFILE", "release") {
        return;
    }
    // somewhere under <target>/release/build/
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").expect("cargo gives OUT_DIR"));
    if let Some(release) = out.ancestors().find(|p| p.ends_with("release")) {
        println!("cargo:rustc-link-arg-bins=/MAP:{}", release.join("mm-gpui.map").display());
    }
}
