//! Linux release artifacts (`mm-ci package-linux`): `.deb`, `.rpm`, `.AppImage` and
//! `latest-linux.yml`, matching the names and install paths the released 5.x copies update from.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use indexmap::{IndexMap, IndexSet};

use super::archive::{deb, folders_of, md5_hex, ArchiveFile};
use super::licences::{licences_of, FILE as LICENCES};
use super::programs::{compare_numbers, elf_needs};
use super::release::{
    format_iso_millis, make_temp_dir, now_utc_millis, read_package, release_version, resolve_path,
    update_yml, PackageJson, TempDirGuard, PRODUCT,
};
use crate::sandbox::tree::repo_root;
use crate::Out;

pub const APPIMAGE: &str = "Dota-2-Mod-Manager.AppImage";
pub const DEB: &str = "Dota-2-Mod-Manager-amd64.deb";
pub const RPM: &str = "Dota-2-Mod-Manager-x86_64.rpm";
/// The package manager's name for it, since 4.x.
pub const PACKAGE: &str = "dota-2-mod-manager";
/// The program, its icon, its `.desktop` file and the class of its window (`app_id`, `deep_links.rs`).
pub const APP_ID: &str = "dota2-mod-manager";
pub const FOLDER: &str = "/opt/Dota 2 Mod Manager";
const PROGRAM: &str = "/opt/Dota 2 Mod Manager/dota2-mod-manager";
const LINK: &str = "/usr/bin/dota2-mod-manager";
pub const SYNOPSIS: &str = "Mods for Dota 2, without the file juggling";
/// Also the `.rpm`'s vendor: zypper does not update a package to one of another vendor by itself.
pub const MAINTAINER: &str = "TheFleece <hello@dota2modmanager.com>";

/// The oldest glibc the program may need: Ubuntu 22.04's and Mint 21's (`gpui/README.md`).
const GLIBC: &str = "2.35";

/// Debian's and Ubuntu's package for each library the program may name.
pub const DEBIAN: &[(&str, &str)] = &[
    ("ld-linux-x86-64.so.2", "libc6"),
    ("libc.so.6", "libc6"),
    ("libm.so.6", "libc6"),
    ("libdl.so.2", "libc6"),
    ("libpthread.so.0", "libc6"),
    ("librt.so.1", "libc6"),
    ("libgcc_s.so.1", "libgcc-s1"),
    ("libstdc++.so.6", "libstdc++6"),
    ("libz.so.1", "zlib1g"),
    // t64: the name since Ubuntu 24.04 and Debian 13
    ("libssl.so.3", "libssl3t64 | libssl3"),
    ("libcrypto.so.3", "libssl3t64 | libssl3"),
    ("libfontconfig.so.1", "libfontconfig1"),
    ("libfreetype.so.6", "libfreetype6"),
    ("libxkbcommon.so.0", "libxkbcommon0"),
    ("libxkbcommon-x11.so.0", "libxkbcommon-x11-0"),
    ("libX11.so.6", "libx11-6"),
    ("libX11-xcb.so.1", "libx11-xcb1"),
    ("libxcb.so.1", "libxcb1"),
    ("libxcb-randr.so.0", "libxcb-randr0"),
    ("libxcb-render.so.0", "libxcb-render0"),
    ("libxcb-shape.so.0", "libxcb-shape0"),
    ("libxcb-shm.so.0", "libxcb-shm0"),
    ("libxcb-xfixes.so.0", "libxcb-xfixes0"),
    ("libxcb-xkb.so.1", "libxcb-xkb1"),
    ("libwayland-client.so.0", "libwayland-client0"),
    ("libvulkan.so.1", "libvulkan1"),
];

/// Opened by name once the program runs, so nothing in it tells the package manager.
const OPENED: &[&str] = &["libvulkan.so.1", "libwayland-client.so.0"];

/// What the AppImage carries, for a system that has none.
const CARRIED: &[&str] = &[
    "libssl.so.3",
    "libcrypto.so.3",
    "libxkbcommon.so.0",
    "libxkbcommon-x11.so.0",
    "libxcb-xkb.so.1",
    "libxcb-randr.so.0",
    "libxcb-render.so.0",
    "libxcb-shape.so.0",
    "libxcb-shm.so.0",
    "libxcb-xfixes.so.0",
];

fn debian_pkg(lib: &str) -> Option<&'static str> {
    DEBIAN.iter().find(|&&(k, _)| k == lib).map(|&(_, v)| v)
}

fn newest_glibc(needs: &IndexMap<String, Vec<String>>) -> Option<String> {
    let mut versions: Vec<&str> = needs
        .values()
        .flatten()
        .filter_map(|v| {
            let num = v.strip_prefix("GLIBC_")?;
            (!num.is_empty() && num.bytes().all(|b| b.is_ascii_digit() || b == b'.')).then_some(num)
        })
        .collect();
    versions.sort_by(|a, b| compare_numbers(a, b));
    versions.last().map(|s| (*s).to_string())
}

/// Refuses a program that would not start on a system it is meant for.
pub fn check_needs(needs: &IndexMap<String, Vec<String>>) -> Result<(), String> {
    let unknown: Vec<&str> = needs
        .keys()
        .map(String::as_str)
        .filter(|lib| debian_pkg(lib).is_none())
        .collect();
    if !unknown.is_empty() {
        return Err(format!(
            "the program needs {}, and which package has it is not known.\nAdd it to DEBIAN in gpui/crates/mm-ci/src/package/linux.rs, and to CARRIED if a desktop may lack it.",
            unknown.join(", ")
        ));
    }
    if let Some(newest) = newest_glibc(needs) {
        if compare_numbers(&newest, GLIBC).is_gt() {
            return Err(format!(
                "the program needs glibc {newest}, and {GLIBC} is the newest that Ubuntu 22.04 and Mint 21 have: build it there"
            ));
        }
    }
    Ok(())
}

/// The `.deb`'s `Depends`. `xdg-utils` opens links, `ca-certificates` is what OpenSSL trusts.
pub fn deb_depends(needs: &IndexMap<String, Vec<String>>) -> Vec<String> {
    let glibc = newest_glibc(needs);
    let mut set = BTreeSet::new();
    for lib in needs.keys().map(String::as_str).chain(OPENED.iter().copied()) {
        if let Some(pkg) = debian_pkg(lib) {
            if pkg == "libc6" {
                if let Some(ref g) = glibc {
                    set.insert(format!("libc6 (>= {g})"));
                    continue;
                }
            }
            set.insert(pkg.to_string());
        }
    }
    set.insert("ca-certificates".to_string());
    set.insert("xdg-utils".to_string());
    set.into_iter().collect()
}

/// The `.rpm`'s `Requires`, as rpm's own reader of programs would write them.
pub fn rpm_requires(needs: &IndexMap<String, Vec<String>>) -> Vec<String> {
    let mut libs: IndexMap<&str, &[String]> = IndexMap::new();
    for &lib in OPENED {
        libs.insert(lib, &[]);
    }
    for (lib, versions) in needs {
        libs.insert(lib.as_str(), versions.as_slice());
    }
    let mut out = Vec::new();
    for (lib, versions) in libs {
        out.push(format!("{lib}()(64bit)"));
        for v in versions {
            out.push(format!("{lib}({v})(64bit)"));
        }
    }
    out.push("ca-certificates".to_string());
    out.push("xdg-utils".to_string());
    out.sort();
    out
}

/// `6.0.0-beta.1` goes before `6.0.0` only with a tilde, for dpkg and rpm both.
pub fn package_version(version: &str) -> String {
    version.replace('-', "~")
}

/// The menu entry, which is also what makes this the program for `d2mm://` links and `.d2mm` files.
pub fn desktop_entry(exec: &str, extra: &[&str]) -> String {
    let mut lines = vec![
        "[Desktop Entry]".to_string(),
        "Type=Application".to_string(),
        format!("Name={PRODUCT}"),
        format!("Comment={SYNOPSIS}"),
        format!("Exec={exec} %u"),
        format!("Icon={APP_ID}"),
        // without the window's class the dock cannot tell the running window belongs to this entry
        format!("StartupWMClass={APP_ID}"),
        "Categories=Game;".to_string(),
        "Terminal=false".to_string(),
        "MimeType=x-scheme-handler/d2mm;application/x-d2mm;".to_string(),
    ];
    for &line in extra {
        lines.push(line.to_string());
    }
    lines.push(String::new());
    lines.join("\n")
}

const MIME: &str = "<?xml version=\"1.0\" encoding=\"utf-8\"?>
<mime-info xmlns=\"http://www.freedesktop.org/standards/shared-mime-info\">
<mime-type type=\"application/x-d2mm\">
  <comment>Dota 2 Mod Manager preset</comment>
  <glob pattern=\"*.d2mm\"/>
  <icon name=\"x-office-document\"/>
</mime-type>
</mime-info>
";

/// The PNGs inside an `.ico`, by their width.
pub fn icons_of(ico: &[u8]) -> Result<Vec<(u32, Vec<u8>)>, String> {
    if ico.len() < 6 {
        return Err("invalid .ico: too short".into());
    }
    let count = usize::from(u16::from_le_bytes([ico[4], ico[5]]));
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let at = 6 + i * 16;
        if at + 16 > ico.len() {
            return Err("invalid .ico: truncated directory".into());
        }
        let len = u32::from_le_bytes([ico[at + 8], ico[at + 9], ico[at + 10], ico[at + 11]]) as usize;
        let from = u32::from_le_bytes([ico[at + 12], ico[at + 13], ico[at + 14], ico[at + 15]]) as usize;
        let png = ico
            .get(from..from.checked_add(len).ok_or_else(|| "invalid .ico offset".to_string())?)
            .ok_or_else(|| "invalid .ico: entry outside file".to_string())?;
        if png.len() < 24 || &png[1..4] != b"PNG" {
            return Err("an icon in the .ico is not a PNG".into());
        }
        let size = u32::from_be_bytes([png[16], png[17], png[18], png[19]]);
        out.push((size, png.to_vec()));
    }
    Ok(out)
}

fn read_asset(root: &Path, rel: &[&str]) -> Result<Vec<u8>, String> {
    let mut p = root.to_path_buf();
    for part in rel {
        p.push(part);
    }
    fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))
}

fn shared_files(root: &Path) -> Result<Vec<ArchiveFile>, String> {
    let mut icons = icons_of(&read_asset(root, &["build", "icon.ico"])?)?;
    icons.push((512, read_asset(root, &["build", "icon.png"])?));
    let mut out = Vec::with_capacity(icons.len() + 1);
    for (size, png) in icons {
        out.push(ArchiveFile {
            path: format!("/usr/share/icons/hicolor/{size}x{size}/apps/{APP_ID}.png"),
            mode: 0o644,
            bytes: png,
        });
    }
    out.push(ArchiveFile {
        path: format!("/usr/share/mime/packages/{APP_ID}.xml"),
        mode: 0o644,
        bytes: MIME.as_bytes().to_vec(),
    });
    Ok(out)
}

/// Every file a package installs. `kind` is `"deb"` or `"rpm"`.
pub fn package_files(root: &Path, exe: &[u8], kind: &str, licences: &str) -> Result<Vec<ArchiveFile>, String> {
    let mut out = vec![
        ArchiveFile {
            path: PROGRAM.to_string(),
            mode: 0o755,
            bytes: exe.to_vec(),
        },
        ArchiveFile {
            path: format!("{FOLDER}/LICENSE"),
            mode: 0o644,
            bytes: read_asset(root, &["LICENSE"])?,
        },
        ArchiveFile {
            path: format!("{FOLDER}/NOTICE"),
            mode: 0o644,
            bytes: read_asset(root, &["NOTICE"])?,
        },
        ArchiveFile {
            path: format!("{FOLDER}/{LICENCES}"),
            mode: 0o644,
            bytes: licences.as_bytes().to_vec(),
        },
        // which of the two to update with, where electron-builder kept it
        ArchiveFile {
            path: format!("{FOLDER}/resources/package-type"),
            mode: 0o644,
            bytes: kind.as_bytes().to_vec(),
        },
        ArchiveFile {
            path: format!("/usr/share/applications/{APP_ID}.desktop"),
            mode: 0o644,
            bytes: desktop_entry(&format!("\"{PROGRAM}\""), &[]).into_bytes(),
        },
    ];
    out.extend(shared_files(root)?);
    Ok(out)
}

const READ_AGAIN: &str = "if command -v update-mime-database >/dev/null 2>&1; then
  update-mime-database /usr/share/mime >/dev/null 2>&1 || true
fi
if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database /usr/share/applications >/dev/null 2>&1 || true
fi
";

fn put_link() -> String {
    format!(
        "if command -v update-alternatives >/dev/null 2>&1; then
  update-alternatives --remove {APP_ID} '{PROGRAM}' >/dev/null 2>&1 || true
fi
ln -sfn '{PROGRAM}' {LINK}
{READ_AGAIN}"
    )
}

fn drop_link() -> String {
    format!(
        "if [ \"$(readlink {LINK})\" = '{PROGRAM}' ]; then rm -f {LINK}; fi
{READ_AGAIN}"
    )
}

/// The members of the `.deb`'s `control.tar`.
pub fn deb_control(
    files: &[ArchiveFile],
    needs: &IndexMap<String, Vec<String>>,
    version: &str,
    pkg: &PackageJson,
) -> Vec<ArchiveFile> {
    let kilobytes: usize = files.iter().map(|f| f.bytes.len().div_ceil(1024)).sum();
    let control = [
        format!("Package: {PACKAGE}"),
        format!("Version: {}", package_version(version)),
        format!("License: {}", pkg.license),
        format!("Vendor: {MAINTAINER}"),
        "Architecture: amd64".to_string(),
        format!("Maintainer: {MAINTAINER}"),
        format!("Installed-Size: {kilobytes}"),
        format!("Depends: {}", deb_depends(needs).join(", ")),
        // the driver, the file dialogs, and a player for the sounds
        "Recommends: mesa-vulkan-drivers | vulkan-icd, xdg-desktop-portal, pipewire-bin | pulseaudio-utils | alsa-utils".to_string(),
        "Section: games".to_string(),
        "Priority: optional".to_string(),
        format!("Homepage: {}", pkg.homepage),
        format!("Description: {SYNOPSIS}"),
        format!(" {}", pkg.description),
        String::new(),
    ]
    .join("\n");

    let mut sums = String::new();
    for f in files {
        let rel = f.path.strip_prefix('/').unwrap_or(&f.path);
        sums.push_str(&format!("{}  {rel}\n", md5_hex(&f.bytes)));
    }

    vec![
        ArchiveFile {
            path: "/control".to_string(),
            mode: 0o644,
            bytes: control.into_bytes(),
        },
        ArchiveFile {
            path: "/md5sums".to_string(),
            mode: 0o644,
            bytes: sums.into_bytes(),
        },
        ArchiveFile {
            path: "/postinst".to_string(),
            mode: 0o755,
            bytes: format!("#!/bin/sh\nset -e\n[ \"$1\" = configure ] || exit 0\n{}", put_link())
                .into_bytes(),
        },
        ArchiveFile {
            path: "/postrm".to_string(),
            mode: 0o755,
            bytes: format!("#!/bin/sh\nset -e\n[ \"$1\" = remove ] || exit 0\n{}", drop_link())
                .into_bytes(),
        },
    ]
}

pub fn build_deb(
    root: &Path,
    exe: &[u8],
    version: &str,
    pkg: &PackageJson,
    mtime: i64,
    licences: &str,
) -> Result<Vec<u8>, String> {
    let files = package_files(root, exe, "deb", licences)?;
    let needs = elf_needs(exe)?;
    let control = deb_control(&files, &needs, version, pkg);
    deb(&control, &files, mtime)
}

/// The `.rpm`'s spec over a folder that already holds its files.
pub fn rpm_spec(
    files: &[ArchiveFile],
    needs: &IndexMap<String, Vec<String>>,
    version: &str,
    pkg: &PackageJson,
    stage: &str,
) -> String {
    let text = |s: &str| s.replace('%', "%%");
    let paths: Vec<&str> = files.iter().map(|f| f.path.as_str()).collect();
    let requires: Vec<String> = rpm_requires(needs)
        .into_iter()
        .map(|r| format!("Requires: {r}"))
        .collect();
    let dirs: Vec<String> = folders_of(&paths)
        .into_iter()
        .filter(|d| d.starts_with(FOLDER))
        .map(|d| format!("%dir %attr(0755,root,root) \"{d}\""))
        .collect();
    let file_lines: Vec<String> = files
        .iter()
        .map(|f| format!("%attr(0{:o},root,root) \"{}\"", f.mode, f.path))
        .collect();
    let drop_trimmed = drop_link();
    let drop_trimmed = drop_trimmed.trim();

    format!(
        "# the program goes in as it was built: nothing stripped, compressed or split off
%global debug_package %{{nil}}
%global __os_install_post %{{nil}}
%global _build_id_links none
%global _binary_payload w6.xzdio
%global _binary_filedigest_algorithm 8

Name: {PACKAGE}
Version: {}
Release: 1
Summary: {}
License: {}
URL: {}
Vendor: {MAINTAINER}
Packager: {MAINTAINER}
AutoReqProv: no
{}
Recommends: xdg-desktop-portal
Recommends: (pipewire-utils or pulseaudio-utils or alsa-utils)

%description
{}

%install
mkdir -p \"%{{buildroot}}\"
cp -a \"{}/.\" \"%{{buildroot}}/\"

%files
{}
{}

%posttrans
# 5.x's package did not list its folders, so rpm leaves them behind, empty
find '{FOLDER}' -mindepth 1 -type d -empty -delete 2>/dev/null || true
{}
%postun
if [ \"$1\" = 0 ]; then
{drop_trimmed}
fi
",
        package_version(version),
        text(SYNOPSIS),
        pkg.license,
        pkg.homepage,
        requires.join("\n"),
        text(&pkg.description),
        text(stage),
        dirs.join("\n"),
        file_lines.join("\n"),
        put_link(),
    )
}

/// What the AppImage starts.
pub const APP_RUN: &str = "#!/bin/sh
[ -z \"$APPIMAGE_EXIT_AFTER_INSTALL\" ] || exit 0
unset APPIMAGE_SILENT_INSTALL
here=$(dirname \"$(readlink -f \"$0\")\")
program=\"$here/usr/bin/dota2-mod-manager\"
for round in 1 2 3; do
  found=
  for lib in $(LD_TRACE_LOADED_OBJECTS=1 \"$program\" 2>/dev/null | sed -n 's/^[[:space:]]*\\([^ ]*\\) => not found.*/\\1/p'); do
    [ -d \"$here/usr/lib/$lib\" ] || continue
    LD_LIBRARY_PATH=\"${LD_LIBRARY_PATH:+$LD_LIBRARY_PATH:}$here/usr/lib/$lib\"
    found=1
  done
  [ -n \"$found\" ] || break
  # APPDIR is how the app knows to keep these from the programs it starts
  APPDIR=$here
  export APPDIR LD_LIBRARY_PATH
done
exec \"$program\" \"$@\"
";

/// `ldd`'s answer as `{ library: path }`.
pub fn ldd_paths(text: &str) -> IndexMap<String, String> {
    let mut out = IndexMap::new();
    for line in text.lines() {
        let trimmed = line.trim_start();
        let Some((lib, rest)) = trimmed.split_once(" => ") else {
            continue;
        };
        if lib.is_empty() || lib.bytes().any(|b| b.is_ascii_whitespace()) {
            continue;
        }
        if !rest.starts_with('/') {
            continue;
        }
        let target = rest.split_whitespace().next().unwrap_or("");
        if !target.is_empty() {
            out.insert(lib.to_string(), target.to_string());
        }
    }
    out
}

/// Everything inside the AppImage; `appimagetool` wants the entry and its icon at the top.
pub fn app_dir_files(
    root: &Path,
    exe: &[u8],
    version: &str,
    licences: &str,
    carried: Vec<ArchiveFile>,
) -> Result<Vec<ArchiveFile>, String> {
    let ver_line = format!("X-AppImage-Version={version}");
    let icon = read_asset(root, &["build", "icon.png"])?;
    let mut out = vec![
        ArchiveFile {
            path: "/AppRun".to_string(),
            mode: 0o755,
            bytes: APP_RUN.as_bytes().to_vec(),
        },
        ArchiveFile {
            path: format!("/{APP_ID}.desktop"),
            mode: 0o644,
            bytes: desktop_entry("AppRun", &[&ver_line]).into_bytes(),
        },
        ArchiveFile {
            path: format!("/{APP_ID}.png"),
            mode: 0o644,
            bytes: icon.clone(),
        },
        ArchiveFile {
            path: "/.DirIcon".to_string(),
            mode: 0o644,
            bytes: icon,
        },
        ArchiveFile {
            path: "/LICENSE".to_string(),
            mode: 0o644,
            bytes: read_asset(root, &["LICENSE"])?,
        },
        ArchiveFile {
            path: "/NOTICE".to_string(),
            mode: 0o644,
            bytes: read_asset(root, &["NOTICE"])?,
        },
        ArchiveFile {
            path: format!("/{LICENCES}"),
            mode: 0o644,
            bytes: licences.as_bytes().to_vec(),
        },
        ArchiveFile {
            path: format!("/usr/bin/{APP_ID}"),
            mode: 0o755,
            bytes: exe.to_vec(),
        },
    ];
    out.extend(shared_files(root)?);
    out.extend(carried);
    Ok(out)
}

#[cfg(unix)]
fn set_mode(path: &Path, mode: u32) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(mode))
        .map_err(|e| format!("chmod {}: {e}", path.display()))
}

#[cfg(not(unix))]
fn set_mode(_path: &Path, _mode: u32) -> Result<(), String> {
    Ok(())
}

/// Write `files` under `dir`, with their modes whatever the umask is.
fn lay(dir: &Path, files: &[ArchiveFile]) -> Result<(), String> {
    let paths: Vec<&str> = files.iter().map(|f| f.path.as_str()).collect();
    fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    set_mode(dir, 0o755)?;
    for folder in folders_of(&paths) {
        let rel = folder.strip_prefix('/').unwrap_or(&folder);
        let full = dir.join(rel);
        fs::create_dir_all(&full).map_err(|e| format!("{}: {e}", full.display()))?;
        set_mode(&full, 0o755)?;
    }
    for f in files {
        let rel = f.path.strip_prefix('/').unwrap_or(&f.path);
        let full = dir.join(rel);
        fs::write(&full, &f.bytes).map_err(|e| format!("{}: {e}", full.display()))?;
        set_mode(&full, f.mode)?;
    }
    Ok(())
}

fn carried_files(exe_file: &Path) -> Result<Vec<ArchiveFile>, String> {
    let out = Command::new("ldd")
        .arg(exe_file)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .output()
        .map_err(|e| format!("ldd {}: {e}", exe_file.display()))?;
    if !out.status.success() {
        return Err(format!("ldd exited with {}", out.status));
    }
    let found = ldd_paths(&String::from_utf8_lossy(&out.stdout));
    let libs: Vec<&str> = CARRIED
        .iter()
        .copied()
        .filter(|lib| found.contains_key(*lib))
        .collect();
    let mut licence_paths: IndexSet<String> = IndexSet::new();
    for &lib in &libs {
        let pkg = debian_pkg(lib).unwrap_or("");
        let texts: Vec<String> = pkg
            .split(" | ")
            .map(|name| format!("/usr/share/doc/{name}/copyright"))
            .collect();
        let chosen = texts.iter().find(|file| Path::new(file).exists()).cloned();
        match chosen {
            Some(file) => {
                licence_paths.insert(file);
            }
            None => {
                return Err(format!(
                    "no licence of {lib} at {}: the AppImage cannot carry the library without it",
                    texts.join(" or ")
                ));
            }
        }
    }
    let mut files = Vec::with_capacity(libs.len() + licence_paths.len());
    for lib in libs {
        let src = &found[lib];
        let bytes = fs::read(src).map_err(|e| format!("{src}: {e}"))?;
        files.push(ArchiveFile {
            path: format!("/usr/lib/{lib}/{lib}"),
            mode: 0o644,
            bytes,
        });
    }
    for file in licence_paths {
        let bytes = fs::read(&file).map_err(|e| format!("{file}: {e}"))?;
        files.push(ArchiveFile {
            path: file,
            mode: 0o644,
            bytes,
        });
    }
    Ok(files)
}

fn build_rpm(
    root: &Path,
    exe: &[u8],
    version: &str,
    pkg: &PackageJson,
    work: &Path,
    out: &Path,
    licences: &str,
) -> Result<(), String> {
    let files = package_files(root, exe, "rpm", licences)?;
    let stage = work.join("rpm-files");
    lay(&stage, &files)?;
    let spec = work.join("package.spec");
    let stage_str = stage.to_string_lossy();
    let spec_text = rpm_spec(&files, &elf_needs(exe)?, version, pkg, &stage_str);
    fs::write(&spec, spec_text).map_err(|e| format!("{}: {e}", spec.display()))?;
    let top = work.join("rpmbuild");
    let status = Command::new("rpmbuild")
        .args([
            "-bb",
            "--target",
            "x86_64",
            "--define",
            &format!("_topdir {}", top.display()),
            "--define",
            &format!("_rpmdir {}/out", top.display()),
            "--define",
            "_rpmfilename built.rpm",
        ])
        .arg(&spec)
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .status()
        .map_err(|e| format!("rpmbuild: {e}"))?;
    if !status.success() {
        return Err(format!("rpmbuild exited with {status}"));
    }
    let built = top.join("out").join("built.rpm");
    fs::copy(&built, out).map_err(|e| format!("copy {} to {}: {e}", built.display(), out.display()))?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn build_appimage(
    root: &Path,
    exe: &[u8],
    exe_file: &Path,
    version: &str,
    work: &Path,
    out: &Path,
    tool: &Path,
    runtime: &Path,
    licences: &str,
) -> Result<(), String> {
    let dir = work.join("AppDir");
    let files = app_dir_files(root, exe, version, licences, carried_files(exe_file)?)?;
    lay(&dir, &files)?;
    // appimagetool is an AppImage too, and a runner may have no FUSE to mount it with
    let status = Command::new(tool)
        .arg("--no-appstream")
        .arg("--runtime-file")
        .arg(runtime)
        .arg(&dir)
        .arg(out)
        .env("ARCH", "x86_64")
        .env("VERSION", version)
        .env("APPIMAGE_EXTRACT_AND_RUN", "1")
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .status()
        .map_err(|e| format!("{}: {e}", tool.display()))?;
    if !status.success() {
        return Err(format!("{} exited with {status}", tool.display()));
    }
    set_mode(out, 0o755)?;
    Ok(())
}

fn file_named(named: Option<&str>, what: (&str, &str, &str)) -> Result<PathBuf, String> {
    let Some(named) = named.filter(|s| !s.is_empty()) else {
        return Err(format!("name {} with {} or {}", what.0, what.1, what.2));
    };
    let p = Path::new(named);
    if !p.exists() {
        return Err(format!("no {} at {named}", what.0));
    }
    resolve_path(p)
}

pub struct LinuxArgs {
    pub exe: String,
    pub version: Option<String>,
    pub out: String,
    pub appimagetool: Option<String>,
    pub runtime: Option<String>,
}

pub fn run(opts: LinuxArgs, out_stream: Out) -> Result<u8, String> {
    if !cfg!(target_os = "linux") {
        return Err("the AppImage and the .rpm are made on Linux only".into());
    }
    let tool = file_named(
        opts.appimagetool.as_deref(),
        ("appimagetool", "--appimagetool", "APPIMAGETOOL"),
    )?;
    let runtime = file_named(
        opts.runtime.as_deref(),
        ("the AppImage's runtime", "--runtime", "APPIMAGE_RUNTIME"),
    )?;
    let root = repo_root()?;
    let pkg = read_package(&root)?;
    let version = release_version(opts.version.as_deref(), &pkg)?;
    let exe_file = resolve_path(Path::new(&opts.exe))?;
    let exe = fs::read(&exe_file).map_err(|e| format!("{}: {e}", exe_file.display()))?;
    check_needs(&elf_needs(&exe)?)?;
    let licences = licences_of(&root, &["x86_64-unknown-linux-gnu"])?;

    let out_dir = resolve_path(Path::new(&opts.out))?;
    fs::create_dir_all(&out_dir).map_err(|e| format!("{}: {e}", out_dir.display()))?;
    // a failed build must not leave an earlier run's file to be published as this one
    for name in [APPIMAGE, DEB, RPM, "latest-linux.yml"] {
        let p = out_dir.join(name);
        let _ = fs::remove_file(&p);
    }

    let now_ms = now_utc_millis();
    let mtime = now_ms.div_euclid(1_000);
    let date_iso = format_iso_millis(now_ms);
    let work = TempDirGuard(make_temp_dir("d2mm-package-")?);

    let deb_bytes = build_deb(&root, &exe, &version, &pkg, mtime, &licences)?;
    fs::write(out_dir.join(DEB), deb_bytes)
        .map_err(|e| format!("{}: {e}", out_dir.join(DEB).display()))?;
    build_rpm(&root, &exe, &version, &pkg, &work.0, &out_dir.join(RPM), &licences)?;
    build_appimage(
        &root,
        &exe,
        &exe_file,
        &version,
        &work.0,
        &out_dir.join(APPIMAGE),
        &tool,
        &runtime,
        &licences,
    )?;
    drop(work);

    let mut file_bytes: Vec<(&str, Vec<u8>)> = Vec::with_capacity(3);
    for name in [APPIMAGE, DEB, RPM] {
        let p = out_dir.join(name);
        let b = fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        file_bytes.push((name, b));
    }
    let refs: Vec<(&str, &[u8])> = file_bytes.iter().map(|(n, b)| (*n, b.as_slice())).collect();
    let yml = update_yml(&version, &refs, &date_iso)?;
    fs::write(out_dir.join("latest-linux.yml"), yml)
        .map_err(|e| format!("{}: {e}", out_dir.join("latest-linux.yml").display()))?;

    for name in [APPIMAGE, DEB, RPM, "latest-linux.yml"] {
        let p = out_dir.join(name);
        let size = fs::metadata(&p)
            .map_err(|e| format!("{}: {e}", p.display()))?
            .len();
        tell!(out_stream, "{} {size}", p.display());
    }
    Ok(0)
}
