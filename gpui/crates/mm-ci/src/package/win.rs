//! Windows release artifacts (`mm-ci package-win`): NSIS installer (`Dota-2-Mod-Manager-Setup.exe`),
//! portable exe (`Dota-2-Mod-Manager-Portable.exe`), `portable.yml` and `latest.yml`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use super::licences::{licences_of, FILE as LICENCES};
use super::programs::imported_dlls;
use super::release::{
    build_portable_manifest, format_iso_millis, is_release_version, now_utc_millis, read_package,
    release_version, resolve_path, update_yml, PackageJson, PORTABLE_FILE,
};
use crate::sandbox::tree::repo_root;
use crate::Out;

pub const SETUP: &str = "Dota-2-Mod-Manager-Setup.exe";

/// What Windows 10 has in System32 since build 15063, the oldest one `installer.nsi` lets in (ICU
/// came with it).
const IN_WINDOWS: &[&str] = &[
    "advapi32",
    "avrt",
    "bcrypt",
    "bcryptprimitives",
    "cfgmgr32",
    "combase",
    "comctl32",
    "comdlg32",
    "crypt32",
    "cryptbase",
    "d2d1",
    "d3d11",
    "d3d12",
    "d3dcompiler_47",
    "dbghelp",
    "dcomp",
    "dnsapi",
    "dwmapi",
    "dwrite",
    "dxgi",
    "gdi32",
    "gdiplus",
    "hid",
    "icuin",
    "icuuc",
    "imm32",
    "iphlpapi",
    "kernel32",
    "kernelbase",
    "mf",
    "mfplat",
    "mfreadwrite",
    "mmdevapi",
    "msimg32",
    "msvcrt",
    "ncrypt",
    "netapi32",
    "normaliz",
    "ntdll",
    "ole32",
    "oleacc",
    "oleaut32",
    "opengl32",
    "pdh",
    "powrprof",
    "propsys",
    "psapi",
    "rpcrt4",
    "rstrtmgr",
    "secur32",
    "setupapi",
    "shcore",
    "shell32",
    "shlwapi",
    "sspicli",
    "ucrtbase",
    "uiautomationcore",
    "urlmon",
    "user32",
    "userenv",
    "usp10",
    "uxtheme",
    "version",
    "windowscodecs",
    "winhttp",
    "wininet",
    "winmm",
    "winspool.drv",
    "wintrust",
    "ws2_32",
    "wtsapi32",
    "xinput1_4",
];

/// The DLL names that a clean Windows 10 does not have.
pub fn missing_in_windows(names: &[String]) -> Vec<String> {
    names
        .iter()
        .filter(|name| {
            let low = name.to_ascii_lowercase();
            if low.starts_with("api-ms-win-") || low.starts_with("ext-ms-win-") {
                return false;
            }
            let stem = low.strip_suffix(".dll").unwrap_or(&low);
            !IN_WINDOWS.contains(&stem)
        })
        .cloned()
        .collect()
}

/// `VIProductVersion` takes four numbers and nothing else: `6.0.0-beta.1` is `6.0.0.0`.
pub fn four_numbers(version: &str) -> Result<String, String> {
    if !is_release_version(version) {
        return Err(format!("bad version \"{version}\": x.y.z or x.y.z-beta.n"));
    }
    let core = version.split('-').next().unwrap_or(version);
    Ok(format!("{core}.0"))
}

/// A value inside a double-quoted NSIS string.
pub fn nsis_text(text: &str) -> String {
    let mut collapsed = String::with_capacity(text.len());
    let mut in_nl = false;
    for ch in text.chars() {
        if ch == '\r' || ch == '\n' {
            if !in_nl {
                collapsed.push(' ');
                in_nl = true;
            }
        } else {
            in_nl = false;
            collapsed.push(ch);
        }
    }
    collapsed.replace('$', "$$").replace('"', "$\\\"")
}

/// `latest.yml`: the installer is the only file in it.
pub fn latest_yml(version: &str, file: &str, bytes: &[u8], date_iso: &str) -> Result<String, String> {
    update_yml(version, &[(file, bytes)], date_iso)
}

/// The `-D` switches `installer.nsi` reads.
#[allow(clippy::too_many_arguments)]
pub fn nsis_defines(
    version: &str,
    exe: &str,
    exe_bytes: usize,
    out: &str,
    root: &str,
    pkg: &PackageJson,
    licences: &str,
) -> Result<Vec<String>, String> {
    let version4 = four_numbers(version)?;
    let estimated_kb = exe_bytes.div_ceil(1024);
    let pairs = [
        ("VERSION", version.to_string()),
        ("VERSION4", version4),
        ("ESTIMATED_KB", estimated_kb.to_string()),
        // paths makensis opens itself, taken as they are
        ("APP_SOURCE", exe.to_string()),
        ("OUT_FILE", out.to_string()),
        ("ROOT", root.to_string()),
        ("LICENCES", licences.to_string()),
        // text that ends up inside the script's strings
        ("PUBLISHER", nsis_text(&pkg.author)),
        ("HOMEPAGE", nsis_text(&pkg.homepage)),
        ("DESCRIPTION", nsis_text(&pkg.description)),
    ];
    Ok(pairs
        .into_iter()
        .map(|(k, v)| format!("-D{k}={v}"))
        .collect())
}

pub fn find_makensis(named: Option<&str>) -> Result<PathBuf, String> {
    if let Some(named) = named.filter(|s| !s.is_empty()) {
        let p = PathBuf::from(named);
        if p.is_file() {
            return Ok(p);
        }
        return Err(format!("no makensis at {named}"));
    }
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).filter(|d| !d.as_os_str().is_empty()).collect())
        .unwrap_or_default();
    dirs.push(PathBuf::from(r"C:\Program Files (x86)\NSIS"));
    for dir in dirs {
        for bin in ["makensis.exe", "makensis"] {
            let candidate = dir.join(bin);
            if candidate.is_file() {
                return Ok(candidate);
            }
        }
    }
    Err("makensis is not in PATH nor in C:\\Program Files (x86)\\NSIS: install NSIS 3 or name it with --makensis".into())
}

pub struct WinArgs {
    pub exe: String,
    pub version: Option<String>,
    pub out: String,
    pub makensis: Option<String>,
}

pub fn run(opts: WinArgs, out_stream: Out) -> Result<u8, String> {
    let root = repo_root()?;
    let pkg = read_package(&root)?;
    let version = release_version(opts.version.as_deref(), &pkg)?;
    let exe = resolve_path(Path::new(&opts.exe))?;
    let out_dir = resolve_path(Path::new(&opts.out))?;
    let bytes = fs::read(&exe).map_err(|e| format!("{}: {e}", exe.display()))?;

    let missing = missing_in_windows(&imported_dlls(&bytes)?);
    if !missing.is_empty() {
        let base = exe
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| opts.exe.clone());
        return Err(format!(
            "{base} needs {}, which a clean Windows 10 does not have: the app would not start there.\nLink the C runtime in (RUSTFLAGS=-C target-feature=+crt-static). If the DLL does come with Windows 10, add it to IN_WINDOWS in gpui/crates/mm-ci/src/package/win.rs.",
            missing.join(", ")
        ));
    }

    let makensis = find_makensis(opts.makensis.as_deref())?;
    fs::create_dir_all(&out_dir).map_err(|e| format!("{}: {e}", out_dir.display()))?;
    let setup = out_dir.join(SETUP);
    // a failed compile must not leave an earlier run's installer to be published as this one
    let _ = fs::remove_file(&setup);

    let licences = out_dir.join(LICENCES);
    let licences_text = licences_of(&root, &["x86_64-pc-windows-msvc"])?;
    fs::write(&licences, licences_text).map_err(|e| format!("{}: {e}", licences.display()))?;

    let script = root
        .join("gpui")
        .join("installer")
        .join("windows")
        .join("installer.nsi");
    let defines = nsis_defines(
        &version,
        &exe.to_string_lossy(),
        bytes.len(),
        &setup.to_string_lossy(),
        &root.to_string_lossy(),
        &pkg,
        &licences.to_string_lossy(),
    )?;

    // -WX: a warning of makensis is a variable nobody sets or a function nobody calls, so a mistake
    let status = Command::new(&makensis)
        .args(["-V3", "-WX", "-INPUTCHARSET", "UTF8"])
        .args(&defines)
        .arg(&script)
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .status()
        .map_err(|e| format!("{}: {e}", makensis.display()))?;
    if !status.success() {
        return Err(format!("{} exited with {status}", makensis.display()));
    }

    let portable_dst = out_dir.join(PORTABLE_FILE);
    fs::copy(&exe, &portable_dst)
        .map_err(|e| format!("copy {} to {}: {e}", exe.display(), portable_dst.display()))?;
    build_portable_manifest(&out_dir, &version, PORTABLE_FILE)?;

    let setup_bytes = fs::read(&setup).map_err(|e| format!("{}: {e}", setup.display()))?;
    let date_iso = format_iso_millis(now_utc_millis());
    let yml = latest_yml(&version, SETUP, &setup_bytes, &date_iso)?;
    fs::write(out_dir.join("latest.yml"), yml)
        .map_err(|e| format!("{}: {e}", out_dir.join("latest.yml").display()))?;

    for name in [SETUP, PORTABLE_FILE, "portable.yml", "latest.yml"] {
        let p = out_dir.join(name);
        let size = fs::metadata(&p)
            .map_err(|e| format!("{}: {e}", p.display()))?
            .len();
        tell!(out_stream, "{} {size}", p.display());
    }
    Ok(0)
}
