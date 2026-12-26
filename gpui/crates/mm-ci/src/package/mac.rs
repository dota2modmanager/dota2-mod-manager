//! macOS release artifact (`mm-ci package-mac`): `.app` bundle + ad-hoc codesign + `.dmg` with
//! MoltenVK inside.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

use super::licences::{licences_of, FILE as LICENCES};
use super::programs::{compare_numbers, macho_slices};
use super::release::{make_temp_dir, read_package, release_version, resolve_path, TempDirGuard, PRODUCT};
use crate::sandbox::tree::{remove_tree_no_follow, repo_root};
use crate::Out;

pub fn dmg_name(arch: &str) -> String {
    format!("Dota-2-Mod-Manager-macOS-{arch}.dmg")
}

/// `Info.plist` with the version in it. `CFBundleVersion` is numbers only: `6.0.0-beta.1` is
/// `6.0.0`.
pub fn fill_plist(text: &str, version: &str) -> String {
    let build = version.split('-').next().unwrap_or(version);
    text.replacen("@VERSION@", version, 1)
        .replacen("@BUILD@", build, 1)
}

/// What `Info.plist` promises as the oldest macOS.
pub fn minimum_system(plist: &str) -> Result<String, String> {
    let marker = "<key>LSMinimumSystemVersion</key>";
    let rest = plist
        .split_once(marker)
        .map(|(_, r)| r)
        .ok_or_else(|| "Info.plist has no LSMinimumSystemVersion".to_string())?;
    let rest = rest.trim_start();
    let rest = rest
        .strip_prefix("<string>")
        .ok_or_else(|| "Info.plist LSMinimumSystemVersion has no <string>".to_string())?;
    let val = rest
        .split_once("</string>")
        .map(|(v, _)| v)
        .ok_or_else(|| "Info.plist LSMinimumSystemVersion is unclosed".to_string())?;
    if val.is_empty() || !val.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
        return Err(format!("bad LSMinimumSystemVersion \"{val}\""));
    }
    Ok(val.to_string())
}

/// Refuses a program or a library that somebody's Mac cannot load: for another processor, for a
/// newer macOS than `Info.plist` promises, or linked to a library of the machine it was built on.
pub fn check_mac(name: &str, bytes: &[u8], arch: &str, minimum: &str) -> Result<usize, String> {
    let slices = macho_slices(bytes)?;
    let Some(slice) = slices.iter().find(|s| s.arch == arch) else {
        let have: Vec<&str> = slices.iter().map(|s| s.arch.as_str()).collect();
        return Err(format!("{name} is for {}, not {arch}", have.join(" and ")));
    };
    if let Some(ref min) = slice.minimum {
        if compare_numbers(min, minimum).is_gt() {
            return Err(format!(
                "{name} starts on macOS {min} and newer, and Info.plist promises {minimum}: build with MACOSX_DEPLOYMENT_TARGET, or raise LSMinimumSystemVersion"
            ));
        }
    }
    let foreign: Vec<&str> = slice
        .libraries
        .iter()
        .map(String::as_str)
        .filter(|lib| {
            !lib.starts_with("/usr/lib/")
                && !lib.starts_with("/System/Library/")
                && *lib != "@rpath/libMoltenVK.dylib"
        })
        .collect();
    if !foreign.is_empty() {
        return Err(format!(
            "{name} needs {}, which only the machine it was built on has",
            foreign.join(", ")
        ));
    }
    Ok(slices.len())
}

/// MoltenVK's licence, which its archive keeps a few folders above the library.
pub fn moltenvk_licence(dylib: &Path) -> Result<PathBuf, String> {
    let resolved = resolve_path(dylib)?;
    let mut dir = resolved.parent();
    for _ in 0..6 {
        let Some(d) = dir else { break };
        let file = d.join("LICENSE");
        if file.is_file() {
            let text = fs::read(&file).map_err(|e| format!("{}: {e}", file.display()))?;
            if String::from_utf8_lossy(&text).contains("Apache License") {
                return Ok(file);
            }
        }
        dir = d.parent();
    }
    Err(format!(
        "no LICENSE of MoltenVK in the folders above {}: unpack its whole archive",
        dylib.display()
    ))
}

fn run_quiet(command: &str, args: &[&str]) -> Result<(), String> {
    let status = Command::new(command)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::inherit())
        .status()
        .map_err(|e| format!("{command}: {e}"))?;
    if !status.success() {
        return Err(format!("{command} exited with {status}"));
    }
    Ok(())
}

#[cfg(unix)]
fn chmod_exec(path: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o755))
        .map_err(|e| format!("chmod {}: {e}", path.display()))
}

#[cfg(not(unix))]
fn chmod_exec(_path: &Path) -> Result<(), String> {
    Ok(())
}

fn icns(root: &Path, work: &Path, file: &Path) -> Result<(), String> {
    let set = work.join("icon.iconset");
    fs::create_dir(&set).map_err(|e| format!("{}: {e}", set.display()))?;
    let png = root.join("build").join("icon.png");
    let png_s = png.to_string_lossy();
    for size in [16u32, 32, 128, 256, 512] {
        let s = size.to_string();
        let out = set.join(format!("icon_{size}x{size}.png"));
        let out_s = out.to_string_lossy();
        run_quiet("sips", &["-z", &s, &s, &png_s, "--out", &out_s])?;
        // the picture is 512 wide: a bigger one would only be blurred
        if size < 512 {
            let s2 = (size * 2).to_string();
            let out2 = set.join(format!("icon_{size}x{size}@2x.png"));
            let out2_s = out2.to_string_lossy();
            run_quiet("sips", &["-z", &s2, &s2, &png_s, "--out", &out2_s])?;
        }
    }
    let file_s = file.to_string_lossy();
    let set_s = set.to_string_lossy();
    run_quiet("iconutil", &["-c", "icns", "-o", &file_s, &set_s])
}

#[allow(clippy::too_many_arguments)]
fn bundle(
    root: &Path,
    app: &Path,
    exe: &Path,
    moltenvk: &Path,
    thin: bool,
    arch: &str,
    plist: &str,
    work: &Path,
) -> Result<(), String> {
    let contents = app.join("Contents");
    for dir in ["MacOS", "Frameworks", "Resources"] {
        let p = contents.join(dir);
        fs::create_dir_all(&p).map_err(|e| format!("{}: {e}", p.display()))?;
    }
    fs::write(contents.join("Info.plist"), plist)
        .map_err(|e| format!("{}: {e}", contents.join("Info.plist").display()))?;
    let program = contents.join("MacOS").join(PRODUCT);
    fs::copy(exe, &program)
        .map_err(|e| format!("copy {} to {}: {e}", exe.display(), program.display()))?;
    chmod_exec(&program)?;

    let library = contents.join("Frameworks").join("libMoltenVK.dylib");
    // MoltenVK comes for both processors in one file, and a Mac needs half of it
    if thin {
        let lipo_arch = if arch == "x64" { "x86_64" } else { arch };
        let mvk_s = moltenvk.to_string_lossy();
        let lib_s = library.to_string_lossy();
        run_quiet("lipo", &[&mvk_s, "-thin", lipo_arch, "-output", &lib_s])?;
    } else {
        fs::copy(moltenvk, &library)
            .map_err(|e| format!("copy {} to {}: {e}", moltenvk.display(), library.display()))?;
    }
    chmod_exec(&library)?;

    let resources = contents.join("Resources");
    for name in ["LICENSE", "NOTICE"] {
        let src = root.join(name);
        let dst = resources.join(name);
        fs::copy(&src, &dst).map_err(|e| format!("copy {} to {}: {e}", src.display(), dst.display()))?;
    }
    let target = if arch == "x64" {
        "x86_64-apple-darwin"
    } else {
        "aarch64-apple-darwin"
    };
    let licences = licences_of(root, &[target])?;
    fs::write(resources.join(LICENCES), licences)
        .map_err(|e| format!("{}: {e}", resources.join(LICENCES).display()))?;
    let mvk_lic = moltenvk_licence(moltenvk)?;
    fs::copy(&mvk_lic, resources.join("MoltenVK-LICENSE"))
        .map_err(|e| format!("copy {}: {e}", mvk_lic.display()))?;
    icns(root, work, &resources.join("icon.icns"))?;

    // the inside first: the bundle's signature covers it
    let lib_s = library.to_string_lossy();
    let app_s = app.to_string_lossy();
    for target_s in [lib_s.as_ref(), app_s.as_ref()] {
        run_quiet("codesign", &["--force", "--sign", "-", target_s])?;
    }
    run_quiet("codesign", &["--verify", "--deep", "--strict", &app_s])
}

fn image(app: &Path, work: &Path, dmg: &Path) -> Result<(), String> {
    let folder = work.join("image");
    fs::create_dir(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    let app_name = app
        .file_name()
        .ok_or_else(|| format!("bad app path: {}", app.display()))?;
    let dst_app = folder.join(app_name);
    let app_s = app.to_string_lossy();
    let dst_s = dst_app.to_string_lossy();
    run_quiet("ditto", &[&app_s, &dst_s])?;
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink("/Applications", folder.join("Applications"))
            .map_err(|e| format!("symlink Applications: {e}"))?;
    }
    let folder_s = folder.to_string_lossy();
    let dmg_s = dmg.to_string_lossy();
    for left in (1..=3).rev() {
        match run_quiet(
            "hdiutil",
            &[
                "create",
                "-volname",
                PRODUCT,
                "-srcfolder",
                &folder_s,
                "-fs",
                "HFS+",
                "-format",
                "UDZO",
                "-ov",
                &dmg_s,
            ],
        ) {
            Ok(()) => return Ok(()),
            Err(e) => {
                // "Resource busy": Spotlight looks into the image while it is being made
                if left == 1 {
                    return Err(e);
                }
                thread::sleep(Duration::from_secs(5));
            }
        }
    }
    Ok(())
}

pub struct MacArgs {
    pub exe: String,
    pub moltenvk: String,
    pub arch: String,
    pub version: Option<String>,
    pub out: String,
}

pub fn run(opts: MacArgs, out_stream: Out) -> Result<u8, String> {
    if !cfg!(target_os = "macos") {
        return Err("the .dmg is made on macOS only".into());
    }
    let root = repo_root()?;
    let pkg = read_package(&root)?;
    let plist_path = root.join("gpui").join("tools").join("macos").join("Info.plist");
    let plist_template =
        fs::read_to_string(&plist_path).map_err(|e| format!("{}: {e}", plist_path.display()))?;
    let version = release_version(opts.version.as_deref(), &pkg)?;
    let plist = fill_plist(&plist_template, &version);
    let minimum = minimum_system(&plist)?;

    let exe_path = Path::new(&opts.exe);
    let exe_bytes = fs::read(exe_path).map_err(|e| format!("{}: {e}", exe_path.display()))?;
    let exe_name = exe_path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| opts.exe.clone());
    check_mac(&exe_name, &exe_bytes, &opts.arch, &minimum)?;

    let mvk_path = Path::new(&opts.moltenvk);
    let mvk_bytes = fs::read(mvk_path).map_err(|e| format!("{}: {e}", mvk_path.display()))?;
    let mvk_name = mvk_path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| opts.moltenvk.clone());
    let thin = check_mac(&mvk_name, &mvk_bytes, &opts.arch, &minimum)? > 1;

    let out_dir = resolve_path(Path::new(&opts.out))?;
    let dmg = out_dir.join(dmg_name(&opts.arch));
    let mac_dir = out_dir.join(format!("mac-{}", opts.arch));
    let app = mac_dir.join(format!("{PRODUCT}.app"));
    // a failed build must not leave an earlier run's image to be published as this one
    remove_tree_no_follow(&dmg)?;
    remove_tree_no_follow(&mac_dir)?;
    fs::create_dir_all(&mac_dir).map_err(|e| format!("{}: {e}", mac_dir.display()))?;

    let work = TempDirGuard(make_temp_dir("d2mm-package-")?);
    bundle(&root, &app, exe_path, mvk_path, thin, &opts.arch, &plist, &work.0)?;
    image(&app, &work.0, &dmg)?;
    drop(work);

    let size = fs::metadata(&dmg)
        .map_err(|e| format!("{}: {e}", dmg.display()))?
        .len();
    tell!(out_stream, "{} {size}", dmg.display());
    Ok(0)
}
