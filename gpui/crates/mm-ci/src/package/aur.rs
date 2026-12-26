//! Arch Linux AUR package (`mm-ci aur [<version>]`): generates `packaging/aur/PKGBUILD` and
//! `packaging/aur/.SRCINFO` from a release's `latest-linux.yml`.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use base64::Engine as _;

use super::linux::DEBIAN;
use crate::dota_watch::http::{Http, UreqHttp};
use crate::sandbox::tree::repo_root;
use crate::Out;

pub const REPO: &str = "dota2modmanager/dota2-mod-manager";
pub const PKGNAME: &str = "dota2-mod-manager-appimage";
const PKGDESC: &str = "Mods for Dota 2 without the file juggling: browse, install, toggle and share cosmetic mods from the open D2PFX catalog";
const URL: &str = "https://dota2modmanager.com";
const LICENSE: &str = "GPL-3.0-or-later";

/// Arch's package for each library the program may name or open: the same list as the `.deb`'s.
pub const ARCH: &[(&str, &str)] = &[
    ("ld-linux-x86-64.so.2", "glibc"),
    ("libc.so.6", "glibc"),
    ("libm.so.6", "glibc"),
    ("libdl.so.2", "glibc"),
    ("libpthread.so.0", "glibc"),
    ("librt.so.1", "glibc"),
    ("libgcc_s.so.1", "gcc-libs"),
    ("libstdc++.so.6", "gcc-libs"),
    ("libz.so.1", "zlib"),
    ("libssl.so.3", "openssl"),
    ("libcrypto.so.3", "openssl"),
    ("libfontconfig.so.1", "fontconfig"),
    ("libfreetype.so.6", "freetype2"),
    ("libxkbcommon.so.0", "libxkbcommon"),
    ("libxkbcommon-x11.so.0", "libxkbcommon-x11"),
    ("libX11.so.6", "libx11"),
    ("libX11-xcb.so.1", "libx11"),
    ("libxcb.so.1", "libxcb"),
    ("libxcb-randr.so.0", "libxcb"),
    ("libxcb-render.so.0", "libxcb"),
    ("libxcb-shape.so.0", "libxcb"),
    ("libxcb-shm.so.0", "libxcb"),
    ("libxcb-xfixes.so.0", "libxcb"),
    ("libxcb-xkb.so.1", "libxcb"),
    ("libwayland-client.so.0", "wayland"),
    ("libvulkan.so.1", "vulkan-icd-loader"),
];

/// What the `.deb` recommends, by Arch's names.
pub const OPTIONAL: &[&str] = &[
    "vulkan-driver: draws the window and the 3D preview",
    "xdg-desktop-portal: the open and save dialogs",
    "libpulse: the sounds of a mod, through PulseAudio or PipeWire",
    "alsa-utils: the sounds of a mod, without a sound server",
];

fn arch_pkg(lib: &str) -> Option<&'static str> {
    ARCH.iter().find(|&&(k, _)| k == lib).map(|&(_, v)| v)
}

/// Everything the package depends on; the last three are not libraries.
pub fn depends(libraries: &[&str]) -> Result<Vec<String>, String> {
    let unknown: Vec<&str> = libraries
        .iter()
        .copied()
        .filter(|lib| arch_pkg(lib).is_none())
        .collect();
    if !unknown.is_empty() {
        return Err(format!(
            "no Arch package is known for {}: add it to ARCH in gpui/crates/mm-ci/src/package/aur.rs",
            unknown.join(", ")
        ));
    }
    let mut set = BTreeSet::new();
    for &lib in libraries {
        if let Some(pkg) = arch_pkg(lib) {
            set.insert(pkg.to_string());
        }
    }
    set.insert("ca-certificates".to_string());
    set.insert("xdg-utils".to_string());
    set.insert("hicolor-icon-theme".to_string());
    Ok(set.into_iter().collect())
}

pub fn default_depends() -> Result<Vec<String>, String> {
    let libs: Vec<&str> = DEBIAN.iter().map(|&(k, _)| k).collect();
    depends(&libs)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AurRelease {
    pub version: String,
    pub sha512: String,
}

/// What `latest-linux.yml` says of the AppImage.
pub fn read_manifest(yml: &str, at: &str) -> Result<AurRelease, String> {
    // electron-builder wrote the size of the AppImage's block map, and package-linux writes none
    if yml.lines().any(|l| l.trim_start().starts_with("blockMapSize:")) {
        return Err(format!(
            "{at} is of an Electron build (5.x and older), which needs other packages than this writes"
        ));
    }
    let mut version: Option<String> = None;
    let mut sha_b64: Option<String> = None;
    for line in yml.lines() {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if version.is_none() {
            if let Some(rest) = line.strip_prefix("version:") {
                let v = rest.trim();
                if !v.is_empty() {
                    version = Some(v.to_string());
                }
            }
        }
        if sha_b64.is_none() {
            if let Some(rest) = line.strip_prefix("sha512:") {
                let v = rest.trim();
                if !v.is_empty() && !v.bytes().any(|b| b.is_ascii_whitespace()) {
                    sha_b64 = Some(v.to_string());
                }
            }
        }
    }
    let (Some(version), Some(sha_b64)) = (version, sha_b64) else {
        return Err(format!("latest-linux.yml at {at} is not the shape this expects"));
    };
    let raw = base64::engine::general_purpose::STANDARD
        .decode(sha_b64.as_bytes())
        .map_err(|e| format!("bad sha512 base64 in {at}: {e}"))?;
    Ok(AurRelease {
        version,
        sha512: crate::hex(&raw),
    })
}

pub fn pkgbuild(v: &AurRelease) -> Result<String, String> {
    let deps: Vec<String> = default_depends()?
        .into_iter()
        .map(|d| format!("'{d}'"))
        .collect();
    let optdeps: Vec<String> = OPTIONAL.iter().map(|d| format!("'{d}'")).collect();
    Ok(format!(
        "# Maintainer: TheFleece <linnik.misha.2007@gmail.com>
#
# Generated by mm-ci aur in the upstream repository. Edit that, not this.
# The checksum comes from latest-linux.yml, the same manifest the app's own updater verifies
# against, so this package and an in-app update trust the same digest.

pkgname={PKGNAME}
_appname=dota2-mod-manager
pkgver={}
pkgrel=1
pkgdesc=\"{PKGDESC}\"
arch=('x86_64')
url=\"{URL}\"
license=('{LICENSE}')
depends=({})
optdepends=({})
options=('!strip')
source=(\"${{_appname}}-${{pkgver}}.AppImage::https://github.com/{REPO}/releases/download/v${{pkgver}}/Dota-2-Mod-Manager.AppImage\")
sha512sums=('{}')
noextract=(\"${{_appname}}-${{pkgver}}.AppImage\")

prepare() {{
  # Unpacked rather than run through FUSE: one less runtime dependency, and the desktop entry
  # and icons end up where a desktop environment looks for them.
  chmod +x \"${{_appname}}-${{pkgver}}.AppImage\"
  \"./${{_appname}}-${{pkgver}}.AppImage\" --appimage-extract >/dev/null

  # The entry inside an AppImage points at AppRun; here it points at the installed binary.
  sed -i -E 's|^Exec=.*|Exec=/usr/bin/'\"${{_appname}}\"' %u|' squashfs-root/*.desktop
  sed -i -E 's|^Icon=.*|Icon='\"${{_appname}}\"'|' squashfs-root/*.desktop
}}

package() {{
  install -dm755 \"${{pkgdir}}/opt/${{_appname}}\"
  cp -a squashfs-root/. \"${{pkgdir}}/opt/${{_appname}}/\"

  # AppImage extraction leaves the tree group- and world-writable on some setups
  chmod -R go-w \"${{pkgdir}}/opt/${{_appname}}\"
  chmod 755 \"${{pkgdir}}/opt/${{_appname}}/AppRun\"

  install -dm755 \"${{pkgdir}}/usr/bin\"
  ln -s \"/opt/${{_appname}}/AppRun\" \"${{pkgdir}}/usr/bin/${{_appname}}\"

  install -Dm644 squashfs-root/*.desktop -t \"${{pkgdir}}/usr/share/applications/\"

  # the icons in every size, and the type of a .d2mm file
  install -dm755 \"${{pkgdir}}/usr/share\"
  cp -a squashfs-root/usr/share/icons squashfs-root/usr/share/mime \"${{pkgdir}}/usr/share/\"
}}
",
        v.version,
        deps.join(" "),
        optdeps.join("\n            "),
        v.sha512,
    ))
}

/// `.SRCINFO` is the machine-readable half, and the AUR refuses a push where it disagrees.
pub fn srcinfo(v: &AurRelease) -> Result<String, String> {
    let mut deps_block = String::new();
    for d in default_depends()? {
        deps_block.push_str(&format!("\tdepends = {d}\n"));
    }
    let mut opt_block = String::new();
    for d in OPTIONAL {
        opt_block.push_str(&format!("\toptdepends = {d}\n"));
    }
    Ok(format!(
        "pkgbase = {PKGNAME}
\tpkgdesc = {PKGDESC}
\tpkgver = {}
\tpkgrel = 1
\turl = {URL}
\tarch = x86_64
\tlicense = {LICENSE}
{deps_block}{opt_block}\toptions = !strip
\tnoextract = dota2-mod-manager-{}.AppImage
\tsource = dota2-mod-manager-{}.AppImage::https://github.com/{REPO}/releases/download/v{}/Dota-2-Mod-Manager.AppImage
\tsha512sums = {}

pkgname = {PKGNAME}
",
        v.version, v.version, v.version, v.version, v.sha512
    ))
}

pub fn fetch_release(http: &dyn Http, version: Option<&str>) -> Result<AurRelease, String> {
    let at = match version.filter(|s| !s.is_empty()) {
        Some(ver) => format!("https://github.com/{REPO}/releases/download/v{ver}/latest-linux.yml"),
        None => format!("https://github.com/{REPO}/releases/latest/download/latest-linux.yml"),
    };
    let res = http.request(&at, "GET", &at, &[("user-agent", "gen-aur")], None)?;
    if res.status != 200 {
        return Err(format!("{} for {at}", res.status));
    }
    read_manifest(&String::from_utf8_lossy(&res.body), &at)
}

pub fn write_aur(root: &Path, http: &dyn Http, asked: Option<&str>, out: Out) -> Result<u8, String> {
    let asked = asked.map(|s| s.strip_prefix('v').unwrap_or(s));
    let v = fetch_release(http, asked)?;
    let dir = root.join("packaging").join("aur");
    fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    fs::write(dir.join("PKGBUILD"), pkgbuild(&v)?)
        .map_err(|e| format!("{}: {e}", dir.join("PKGBUILD").display()))?;
    fs::write(dir.join(".SRCINFO"), srcinfo(&v)?)
        .map_err(|e| format!("{}: {e}", dir.join(".SRCINFO").display()))?;
    tell!(out, "packaging/aur written for {}", v.version);
    let prefix = &v.sha512[..24.min(v.sha512.len())];
    tell!(out, "sha512 {prefix}... (from latest-linux.yml, no download)");
    Ok(0)
}

pub fn run(args: &[String], out: Out) -> Result<u8, String> {
    let root = repo_root()?;
    let http = UreqHttp::new();
    write_aur(&root, &http, args.first().map(String::as_str), out)
}
