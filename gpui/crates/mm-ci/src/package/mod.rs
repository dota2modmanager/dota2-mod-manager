//! Release packaging commands: `package-linux`, `package-mac`, `package-win`, `sbom`, `licences`
//! and `aur`.

pub mod archive;
pub mod aur;
pub mod licences;
pub mod linux;
pub mod mac;
pub mod programs;
pub mod release;
pub mod sbom;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_linux;
pub mod win;

use std::fs;

use crate::sandbox::tree::repo_root;
use crate::Out;

struct ParsedFlags {
    single: Vec<(String, String)>,
    multi: Vec<(String, String)>,
}

/// Parse `--name value` or `--name=value` flags, returning single and repeated flag values or an
/// error on unknown options / missing values.
fn parse_flags(args: &[String], single: &[&str], multi: &[&str]) -> Result<ParsedFlags, String> {
    let mut singles = Vec::new();
    let mut multis = Vec::new();
    let mut i = 0usize;
    while i < args.len() {
        let arg = &args[i];
        let Some(rest) = arg.strip_prefix("--") else {
            return Err(format!("unexpected argument: {arg}"));
        };
        let (key, val) = match rest.split_once('=') {
            Some((k, v)) => (k, v.to_string()),
            None => {
                i += 1;
                let Some(v) = args.get(i) else {
                    return Err(format!("missing value for --{rest}"));
                };
                (rest, v.clone())
            }
        };
        if single.contains(&key) {
            if let Some(slot) = singles.iter_mut().find(|(k, _)| k == key) {
                slot.1 = val;
            } else {
                singles.push((key.to_string(), val));
            }
        } else if multi.contains(&key) {
            multis.push((key.to_string(), val));
        } else {
            return Err(format!("unknown option: --{key}"));
        }
        i += 1;
    }
    Ok(ParsedFlags {
        single: singles,
        multi: multis,
    })
}

fn get_flag(flags: &ParsedFlags, key: &str) -> Option<String> {
    flags.single.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone())
}

pub fn run_package_linux(args: &[String], out: Out) -> Result<u8, String> {
    let flags = parse_flags(
        args,
        &["exe", "version", "out", "appimagetool", "runtime"],
        &[],
    )?;
    let Some(exe) = get_flag(&flags, "exe") else {
        return Err("usage: mm-ci package-linux --exe <mm-gpui> [--version x.y.z] [--out dist] --appimagetool <path> --runtime <path>".into());
    };
    let opts = linux::LinuxArgs {
        exe,
        version: get_flag(&flags, "version"),
        out: get_flag(&flags, "out").unwrap_or_else(|| "dist".into()),
        appimagetool: get_flag(&flags, "appimagetool").or_else(|| std::env::var("APPIMAGETOOL").ok()),
        runtime: get_flag(&flags, "runtime").or_else(|| std::env::var("APPIMAGE_RUNTIME").ok()),
    };
    linux::run(opts, out)
}

pub fn run_package_mac(args: &[String], out: Out) -> Result<u8, String> {
    let flags = parse_flags(args, &["exe", "moltenvk", "arch", "version", "out"], &[])?;
    let exe = get_flag(&flags, "exe");
    let moltenvk = get_flag(&flags, "moltenvk");
    let arch = get_flag(&flags, "arch");
    let (Some(exe), Some(moltenvk), Some(arch)) = (exe, moltenvk, arch) else {
        return Err("usage: mm-ci package-mac --exe <mm-gpui> --moltenvk <libMoltenVK.dylib> --arch arm64|x64 [--version x.y.z] [--out dist]".into());
    };
    if arch != "arm64" && arch != "x64" {
        return Err("usage: mm-ci package-mac --exe <mm-gpui> --moltenvk <libMoltenVK.dylib> --arch arm64|x64 [--version x.y.z] [--out dist]".into());
    }
    let opts = mac::MacArgs {
        exe,
        moltenvk,
        arch,
        version: get_flag(&flags, "version"),
        out: get_flag(&flags, "out").unwrap_or_else(|| "dist".into()),
    };
    mac::run(opts, out)
}

pub fn run_package_win(args: &[String], out: Out) -> Result<u8, String> {
    let flags = parse_flags(args, &["exe", "version", "out", "makensis"], &[])?;
    let Some(exe) = get_flag(&flags, "exe") else {
        return Err("usage: mm-ci package-win --exe <mm-gpui.exe> [--version x.y.z] [--out dist] [--makensis <path>]".into());
    };
    let opts = win::WinArgs {
        exe,
        version: get_flag(&flags, "version"),
        out: get_flag(&flags, "out").unwrap_or_else(|| "dist".into()),
        makensis: get_flag(&flags, "makensis"),
    };
    win::run(opts, out)
}

pub fn run_sbom(args: &[String], out: Out) -> Result<u8, String> {
    let flags = parse_flags(args, &["out"], &["target"])?;
    let targets: Vec<String> = if flags.multi.is_empty() {
        sbom::TARGETS.iter().map(|s| (*s).to_string()).collect()
    } else {
        flags.multi.iter().map(|(_, v)| v.clone()).collect()
    };
    let root = repo_root()?;
    let gpui = root.join("gpui");
    let mut metas = Vec::with_capacity(targets.len());
    for t in &targets {
        metas.push((t.as_str(), sbom::cargo_metadata(&gpui, t)?));
    }
    let lock_path = gpui.join("Cargo.lock");
    let lock_text = fs::read_to_string(&lock_path)
        .map_err(|e| format!("{}: {e}", lock_path.display()))?;
    let sums = sbom::lock_checksums(&lock_text);
    let pkg = release::read_package(&root)?;
    let date_iso = release::format_iso_millis(release::now_utc_millis());
    let serial = release::random_uuid_v4()?;
    let pairs: Vec<(&str, &serde_json::Value)> = metas.iter().map(|(t, v)| (*t, v)).collect();
    let doc = sbom::sbom_doc(&pairs, &sums, &pkg, &date_iso, &serial)?;
    let pretty = serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())?;
    let text = format!("{pretty}\n");
    if let Some(path) = get_flag(&flags, "out") {
        fs::write(&path, &text).map_err(|e| format!("{path}: {e}"))?;
    } else {
        out.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
    }
    let count = doc
        .get("components")
        .and_then(serde_json::Value::as_array)
        .map_or(0, Vec::len);
    eprintln!("{count} crates in {} for {}", sbom::PROGRAM, targets.join(", "));
    Ok(0)
}

pub fn run_licences(args: &[String], out: Out) -> Result<u8, String> {
    let flags = parse_flags(args, &["out"], &["target"])?;
    let targets: Vec<String> = if flags.multi.is_empty() {
        sbom::TARGETS.iter().map(|s| (*s).to_string()).collect()
    } else {
        flags.multi.iter().map(|(_, v)| v.clone()).collect()
    };
    let root = repo_root()?;
    let target_refs: Vec<&str> = targets.iter().map(String::as_str).collect();
    let text = licences::licences_of(&root, &target_refs)?;
    if let Some(path) = get_flag(&flags, "out") {
        fs::write(&path, &text).map_err(|e| format!("{path}: {e}"))?;
    } else {
        out.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
    }
    Ok(0)
}

pub fn run_aur(args: &[String], out: Out) -> Result<u8, String> {
    aur::run(args, out)
}
