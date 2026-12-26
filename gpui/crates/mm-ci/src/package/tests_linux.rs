//! Unit tests for `package-linux` and `archive` (`.deb`, `.rpm`, AppImage, ELF reader), ported
//! from the JavaScript ones.

use std::collections::HashSet;
use std::fs;
use std::io::Read as _;
use std::path::PathBuf;
use std::process::Command;

use flate2::read::GzDecoder;
use indexmap::IndexMap;

use super::archive::{md5_hex, ArchiveFile};
use super::linux::{
    app_dir_files, build_deb, check_needs, deb_depends, ldd_paths, package_files, rpm_requires,
    rpm_spec, APPIMAGE, APP_ID, APP_RUN, DEB, RPM,
};
use super::programs::elf_needs;
use super::release::{
    format_iso_millis, make_temp_dir, read_package, sha512_base64, update_yml, TempDirGuard,
};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

const DATE_MS: i64 = 1_797_933_600_000; // 2026-12-22T10:00:00.000Z
const DATE_SECS: i64 = DATE_MS / 1000;

/// Minimal 64-bit ELF executable naming shared libraries and symbol versions.
pub(super) fn fake_elf(
    needs: &[(&str, &[&str])],
    machine: u16,
    weak: &[&str],
) -> Vec<u8> {
    let base: u64 = 0x40_0000;
    let mut buf = vec![0u8; 0x2000];
    buf[0..4].copy_from_slice(b"\x7fELF");
    buf[4] = 2;
    buf[5] = 1;
    buf[18..20].copy_from_slice(&machine.to_le_bytes());
    buf[32..40].copy_from_slice(&64u64.to_le_bytes());
    buf[54..56].copy_from_slice(&56u16.to_le_bytes());
    buf[56..58].copy_from_slice(&2u16.to_le_bytes());

    let len = buf.len() as u64;
    let mut segment = |at: usize, kind: u32, offset: u64, size: u64| {
        buf[at..at + 4].copy_from_slice(&kind.to_le_bytes());
        buf[at + 8..at + 16].copy_from_slice(&offset.to_le_bytes());
        buf[at + 16..at + 24].copy_from_slice(&(base + offset).to_le_bytes());
        buf[at + 32..at + 40].copy_from_slice(&size.to_le_bytes());
    };
    segment(64, 1, 0, len);
    segment(120, 2, 0x200, 0x400);

    let mut text = 0x1001usize;
    let mut write_name = |buf: &mut [u8], s: &str| -> u32 {
        let at = (text - 0x1000) as u32;
        buf[text..text + s.len()].copy_from_slice(s.as_bytes());
        buf[text + s.len()] = 0;
        text += s.len() + 1;
        at
    };

    let mut tags: Vec<(u64, u64)> = Vec::new();
    let mut need = 0x800usize;
    let versioned: Vec<&(&str, &[&str])> = needs.iter().filter(|(_, v)| !v.is_empty()).collect();
    for &(lib, _) in needs {
        let n = write_name(&mut buf, lib);
        tags.push((1, u64::from(n)));
    }
    for (i, &&(lib, versions)) in versioned.iter().enumerate() {
        buf[need + 2..need + 4].copy_from_slice(&(versions.len() as u16).to_le_bytes());
        let lib_off = write_name(&mut buf, lib);
        buf[need + 4..need + 8].copy_from_slice(&lib_off.to_le_bytes());
        buf[need + 8..need + 12].copy_from_slice(&16u32.to_le_bytes());
        for (n, &v) in versions.iter().enumerate() {
            let aux = need + 16 + n * 16;
            let flags: u16 = if weak.contains(&v) { 2 } else { 0 };
            buf[aux + 4..aux + 6].copy_from_slice(&flags.to_le_bytes());
            let v_off = write_name(&mut buf, v);
            buf[aux + 8..aux + 12].copy_from_slice(&v_off.to_le_bytes());
            let next: u32 = if n + 1 < versions.len() { 16 } else { 0 };
            buf[aux + 12..aux + 16].copy_from_slice(&next.to_le_bytes());
        }
        let size = (16 + versions.len() * 16) as u32;
        let next_vn: u32 = if i + 1 < versioned.len() { size } else { 0 };
        buf[need + 12..need + 16].copy_from_slice(&next_vn.to_le_bytes());
        need += size as usize;
    }
    tags.push((5, base + 0x1000));
    if !versioned.is_empty() {
        tags.push((0x6fff_fffe, base + 0x800));
        tags.push((0x6fff_ffff, versioned.len() as u64));
    }
    for (i, &(k, v)) in tags.iter().enumerate() {
        let at = 0x200 + i * 16;
        buf[at..at + 8].copy_from_slice(&k.to_le_bytes());
        buf[at + 8..at + 16].copy_from_slice(&v.to_le_bytes());
    }
    buf
}

fn sample_needs() -> IndexMap<String, Vec<String>> {
    let mut m = IndexMap::new();
    m.insert("libxkbcommon-x11.so.0".into(), vec![]);
    m.insert("libssl.so.3".into(), vec!["OPENSSL_3.0.0".into()]);
    m.insert("libc.so.6".into(), vec!["GLIBC_2.2.5".into(), "GLIBC_2.34".into()]);
    m.insert("libm.so.6".into(), vec!["GLIBC_2.29".into()]);
    m
}

const SAMPLE_NEEDS_SLICE: &[(&str, &[&str])] = &[
    ("libxkbcommon-x11.so.0", &[]),
    ("libssl.so.3", &["OPENSSL_3.0.0"]),
    ("libc.so.6", &["GLIBC_2.2.5", "GLIBC_2.34"]),
    ("libm.so.6", &["GLIBC_2.29"]),
];

fn ar_members(buf: &[u8]) -> Vec<(String, Vec<u8>)> {
    assert_eq!(&buf[0..8], b"!<arch>\n");
    let mut out = Vec::new();
    let mut at = 8usize;
    while at < buf.len() {
        assert_eq!(&buf[at + 58..at + 60], b"`\n");
        let size: usize = std::str::from_utf8(&buf[at + 48..at + 58])
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        let name = std::str::from_utf8(&buf[at..at + 16])
            .unwrap()
            .trim()
            .to_string();
        out.push((name, buf[at + 60..at + 60 + size].to_vec()));
        at += 60 + size + (size % 2);
    }
    out
}

struct TarEntry {
    mode: u32,
    kind: u8,
    owner: (u32, u32),
    bytes: Vec<u8>,
}

fn tar_entries(buf: &[u8]) -> IndexMap<String, TarEntry> {
    let mut out = IndexMap::new();
    let cstr = |at: usize, n: usize| -> String {
        let slice = &buf[at..at + n];
        let end = slice.iter().position(|&b| b == 0).unwrap_or(slice.len());
        String::from_utf8_lossy(&slice[..end]).into_owned()
    };
    let mut at = 0usize;
    while at < buf.len() && buf[at] != 0 {
        let mut header = buf[at..at + 512].to_vec();
        header[148..156].fill(b' ');
        let stored = u32::from_str_radix(cstr(at + 148, 8).trim(), 8).unwrap();
        let computed: u32 = header.iter().map(|&b| u32::from(b)).sum();
        assert_eq!(stored, computed);
        let size = usize::from_str_radix(cstr(at + 124, 12).trim(), 8).unwrap();
        let mode = u32::from_str_radix(cstr(at + 100, 8).trim(), 8).unwrap();
        let uid = u32::from_str_radix(cstr(at + 108, 8).trim(), 8).unwrap();
        let gid = u32::from_str_radix(cstr(at + 116, 8).trim(), 8).unwrap();
        out.insert(
            cstr(at, 100),
            TarEntry {
                mode,
                kind: buf[at + 156],
                owner: (uid, gid),
                bytes: buf[at + 512..at + 512 + size].to_vec(),
            },
        );
        at += 512 + size.div_ceil(512) * 512;
    }
    out
}

fn gunzip(bytes: &[u8]) -> Vec<u8> {
    let mut dec = GzDecoder::new(bytes);
    let mut out = Vec::new();
    dec.read_to_end(&mut out).unwrap();
    out
}

struct BuiltDeb {
    exe: Vec<u8>,
    members: Vec<(String, Vec<u8>)>,
    control: IndexMap<String, TarEntry>,
    data: IndexMap<String, TarEntry>,
}

fn built_deb(version: &str) -> BuiltDeb {
    let root = repo_root();
    let pkg = read_package(&root).unwrap();
    let exe = fake_elf(SAMPLE_NEEDS_SLICE, 62, &[]);
    let file = build_deb(&root, &exe, version, &pkg, DATE_SECS, "the crates").unwrap();
    let members = ar_members(&file);
    let control = tar_entries(&gunzip(&members[1].1));
    let data = tar_entries(&gunzip(&members[2].1));
    BuiltDeb {
        exe,
        members,
        control,
        data,
    }
}

#[test]
fn md5_matches_rfc1321_vectors() {
    assert_eq!(md5_hex(b""), "d41d8cd98f00b204e9800998ecf8427e");
    assert_eq!(md5_hex(b"a"), "0cc175b9c0f1b6a831c399e269772661");
    assert_eq!(md5_hex(b"abc"), "900150983cd24fb0d6963f7d28e17f72");
    assert_eq!(md5_hex(b"message digest"), "f96b697d7cb7938d525a2f31aaf161d0");
    assert_eq!(
        md5_hex(b"abcdefghijklmnopqrstuvwxyz"),
        "c3fcd3d76192e4007dfb496cca67e13b"
    );
}

#[test]
fn elf_needs_reads_libraries_and_non_weak_versions() {
    assert_eq!(elf_needs(&fake_elf(SAMPLE_NEEDS_SLICE, 62, &[])).unwrap(), sample_needs());
    let mut want: IndexMap<String, Vec<String>> = IndexMap::new();
    want.insert("libc.so.6".into(), vec!["GLIBC_2.34".into()]);
    assert_eq!(
        elf_needs(&fake_elf(
            &[("libc.so.6", &["GLIBC_2.34", "GLIBC_2.39"])],
            62,
            &["GLIBC_2.39"]
        ))
        .unwrap(),
        want
    );
    assert!(elf_needs(&fake_elf(&[], 62, &[])).unwrap().is_empty());
    assert!(elf_needs(b"MZ").unwrap_err().contains("not a 64-bit Linux program"));
    assert!(elf_needs(&fake_elf(&[], 183, &[])).unwrap_err().contains("another processor"));
}

#[test]
fn check_needs_refuses_unknown_library_and_newer_glibc() {
    check_needs(&sample_needs()).unwrap();
    let mut bad_lib = IndexMap::new();
    bad_lib.insert("libgtk-3.so.0".into(), vec![]);
    assert!(check_needs(&bad_lib).unwrap_err().contains("needs libgtk-3.so.0"));

    let mut bad_glibc = IndexMap::new();
    bad_glibc.insert("libc.so.6".into(), vec!["GLIBC_2.4".into(), "GLIBC_2.39".into()]);
    assert!(check_needs(&bad_glibc).unwrap_err().contains("needs glibc 2.39"));
}

#[test]
fn deb_depends_and_rpm_requires_include_named_and_opened_libs() {
    let needs = sample_needs();
    assert_eq!(
        deb_depends(&needs),
        vec![
            "ca-certificates",
            "libc6 (>= 2.34)",
            "libssl3t64 | libssl3",
            "libvulkan1",
            "libwayland-client0",
            "libxkbcommon-x11-0",
            "xdg-utils",
        ]
    );
    let requires = rpm_requires(&needs);
    for want in [
        "libc.so.6()(64bit)",
        "libc.so.6(GLIBC_2.34)(64bit)",
        "libssl.so.3(OPENSSL_3.0.0)(64bit)",
        "libvulkan.so.1()(64bit)",
        "xdg-utils",
    ] {
        assert!(requires.iter().any(|r| r == want), "missing {want}");
    }
}

#[test]
fn deb_archive_matches_dpkg_layout_and_checksums() {
    let BuiltDeb { exe, members, control, data } = built_deb("6.0.0");
    let names: Vec<&str> = members.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names, vec!["debian-binary", "control.tar.gz", "data.tar.gz"]);
    assert_eq!(members[0].1, b"2.0\n");

    for (name, entry) in control.iter().chain(data.iter()) {
        assert_eq!(entry.owner, (0, 0), "{name}");
        if entry.kind == b'5' {
            assert_eq!(entry.mode, 0o755, "{name}");
        }
    }
    let app = &data["./opt/Dota 2 Mod Manager/dota2-mod-manager"];
    assert_eq!(app.mode, 0o755);
    assert_eq!(app.bytes, exe);
    assert_eq!(control["./postinst"].mode, 0o755);
    assert_eq!(control["./postrm"].mode, 0o755);
    assert_eq!(data["./usr/share/applications/dota2-mod-manager.desktop"].mode, 0o644);

    // every folder comes before what lies in it, or dpkg has nowhere to put it
    let mut seen: HashSet<&str> = HashSet::new();
    for name in data.keys() {
        let trimmed = name.strip_suffix('/').unwrap_or(name);
        let parent = match trimmed.rfind('/') {
            Some(i) => &trimmed[..=i],
            None => "",
        };
        assert!(parent.is_empty() || seen.contains(parent), "{name} missing parent {parent}");
        seen.insert(name.as_str());
    }

    // md5sums match every file in data.tar
    let sums = std::str::from_utf8(&control["./md5sums"].bytes).unwrap();
    for line in sums.trim().lines() {
        let (sum, file) = line.split_once("  ").unwrap();
        assert_eq!(md5_hex(&data[&format!("./{file}")].bytes), sum, "{file}");
    }
}

#[test]
fn real_tar_unpacks_written_data_tar() {
    let BuiltDeb { members, data, .. } = built_deb("6.0.0");
    let dir = TempDirGuard(make_temp_dir("d2mm-deb-").unwrap());
    fs::write(dir.0.join("data.tar"), gunzip(&members[2].1)).unwrap();
    let out = match Command::new("tar")
        .args(["-tf", "data.tar"])
        .current_dir(&dir.0)
        .output()
    {
        Ok(o) if o.status.success() => o,
        // GNU/BSD tar may be absent or fail under Windows sandbox; skip cleanly like the JS test
        _ => return,
    };
    let listed: Vec<&str> = std::str::from_utf8(&out.stdout)
        .unwrap()
        .trim()
        .lines()
        .collect();
    let want: Vec<&str> = data.keys().map(String::as_str).collect();
    assert_eq!(listed, want);
}

#[test]
fn deb_control_replaces_released_package_and_handles_beta_tilde() {
    let BuiltDeb { control, .. } = built_deb("6.0.0-beta.1");
    let text = std::str::from_utf8(&control["./control"].bytes).unwrap();
    let field = |name: &str| -> Option<&str> {
        let prefix = format!("{name}: ");
        text.lines().find_map(|l| l.strip_prefix(&prefix))
    };
    assert_eq!(field("Package"), Some("dota-2-mod-manager"));
    assert_eq!(field("Version"), Some("6.0.0~beta.1"));
    assert_eq!(field("Architecture"), Some("amd64"));
    assert_eq!(field("Maintainer"), Some("TheFleece <hello@dota2modmanager.com>"));
    assert_eq!(field("Description"), Some("Mods for Dota 2, without the file juggling"));
    assert!(text.ends_with('\n') && !text.contains("\n\n"));
}

#[test]
fn deb_scripts_take_over_update_alternatives_symlink() {
    let BuiltDeb { control, .. } = built_deb("6.0.0");
    let postinst = std::str::from_utf8(&control["./postinst"].bytes).unwrap();
    assert!(postinst.contains("update-alternatives --remove dota2-mod-manager '/opt/Dota 2 Mod Manager/dota2-mod-manager'"));
    assert!(postinst.contains("ln -sfn '/opt/Dota 2 Mod Manager/dota2-mod-manager' /usr/bin/dota2-mod-manager"));
    let postrm = std::str::from_utf8(&control["./postrm"].bytes).unwrap();
    assert!(postrm.contains("\"$1\" = remove ] || exit 0"));
}

#[test]
fn rpm_spec_lists_every_file_and_links_in_posttrans() {
    let root = repo_root();
    let mut pkg = read_package(&root).unwrap();
    pkg.description = "100% mods".into();
    let files = package_files(&root, &fake_elf(SAMPLE_NEEDS_SLICE, 62, &[]), "rpm", "the crates").unwrap();
    let spec = rpm_spec(&files, &sample_needs(), "6.0.0-beta.1", &pkg, "/tmp/x");
    assert!(spec.lines().any(|l| l == "Version: 6.0.0~beta.1"));
    assert!(spec.lines().any(|l| l == "100%% mods"));
    assert!(spec.lines().any(|l| l == "Requires: libxkbcommon-x11.so.0()(64bit)"));
    assert!(spec.contains("%attr(0755,root,root) \"/opt/Dota 2 Mod Manager/dota2-mod-manager\""));
    assert!(spec.contains("%dir %attr(0755,root,root) \"/opt/Dota 2 Mod Manager\""));
    for f in &files {
        assert!(spec.contains(&format!("\"{}\"", f.path)), "missing {}", f.path);
    }
    assert!(!spec.contains("\"/usr/share\""), "system folders must not be owned by the package");
    assert!(spec.find("ln -sfn").unwrap() > spec.find("%posttrans").unwrap());
    assert!(!spec.lines().any(|l| l == "%post"));
}

#[test]
fn desktop_entry_and_licences_match_core_app_id() {
    let root = repo_root();
    let BuiltDeb { data, .. } = built_deb("6.0.0");
    let deep_links = fs::read_to_string(
        root.join("gpui/crates/mm-core/src/catalog/deep_links.rs"),
    )
    .unwrap();
    let core_id = deep_links
        .lines()
        .find_map(|l| {
            l.split_once("const APP_ID: &str = \"")
                .and_then(|(_, r)| r.split_once('"'))
                .map(|(v, _)| v)
        })
        .unwrap();
    assert_eq!(APP_ID, core_id);

    let image: IndexMap<String, ArchiveFile> = app_dir_files(
        &root,
        &fake_elf(&[], 62, &[]),
        "6.0.0",
        "the crates",
        vec![],
    )
    .unwrap()
    .into_iter()
    .map(|f| (f.path.clone(), f))
    .collect();

    let installed =
        std::str::from_utf8(&data[&format!("./usr/share/applications/{APP_ID}.desktop")].bytes)
            .unwrap();
    let appimage_desktop = std::str::from_utf8(&image[&format!("/{APP_ID}.desktop")].bytes).unwrap();
    assert!(installed.lines().any(|l| l == "Exec=\"/opt/Dota 2 Mod Manager/dota2-mod-manager\" %u"));
    for text in [installed, appimage_desktop] {
        assert!(text.lines().any(|l| l == format!("StartupWMClass={APP_ID}")));
        assert!(text.lines().any(|l| l == format!("Icon={APP_ID}")));
        assert!(text.lines().any(|l| l == "MimeType=x-scheme-handler/d2mm;application/x-d2mm;"));
    }
    assert_eq!(
        std::str::from_utf8(&data["./opt/Dota 2 Mod Manager/THIRD-PARTY-LICENSES.txt"].bytes).unwrap(),
        "the crates"
    );
    assert_eq!(
        std::str::from_utf8(&image["/THIRD-PARTY-LICENSES.txt"].bytes).unwrap(),
        "the crates"
    );
    assert!(image.contains_key(&format!("/{APP_ID}.png")));
    assert!(image.contains_key("/AppRun"));

    let mime = std::str::from_utf8(&data[&format!("./usr/share/mime/packages/{APP_ID}.xml")].bytes)
        .unwrap();
    assert!(mime.contains("type=\"application/x-d2mm\"") && mime.contains("pattern=\"*.d2mm\""));
}

#[test]
fn every_icon_lies_in_its_own_size_folder() {
    let BuiltDeb { data, .. } = built_deb("6.0.0");
    let icons: Vec<(&String, &TarEntry)> = data.iter().filter(|(n, _)| n.ends_with(".png")).collect();
    assert!(icons.iter().any(|(n, _)| n.contains("/48x48/")));
    assert!(icons.iter().any(|(n, _)| n.contains("/512x512/")));
    for (name, entry) in icons {
        let w = u32::from_be_bytes(entry.bytes[16..20].try_into().unwrap());
        let h = u32::from_be_bytes(entry.bytes[20..24].try_into().unwrap());
        assert!(name.contains(&format!("/{w}x{h}/")), "{name}");
    }
}

#[test]
fn app_run_handles_exit_after_install_and_missing_libs() {
    let asked = "LD_TRACE_LOADED_OBJECTS=1 \"$program\"";
    assert!(APP_RUN.contains(asked));
    // Run the shell behaviour check on Unix where POSIX `sh` is native
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let dir = TempDirGuard(make_temp_dir("d2mm-apprun-").unwrap());
        fs::create_dir_all(dir.0.join("usr/bin")).unwrap();
        fs::create_dir_all(dir.0.join("usr/lib/libb.so.1")).unwrap();
        let app_run = dir.0.join("AppRun");
        fs::write(&app_run, APP_RUN.replace(asked, "TRACED=1 \"$program\"")).unwrap();
        fs::set_permissions(&app_run, fs::Permissions::from_mode(0o755)).unwrap();
        let prog = dir.0.join("usr/bin/dota2-mod-manager");
        fs::write(
            &prog,
            "#!/bin/sh
if [ -n \"$TRACED\" ]; then
  printf '\\tlibc.so.6 => /lib/libc.so.6 (0x0)\\n\\tliba.so.1 => not found\\n'
  case \"$LD_LIBRARY_PATH\" in *libb*) ;; *) printf '\\tlibb.so.1 => not found\\n' ;; esac
  exit 0
fi
printf '%s|' \"$#\" \"$@\" \"${LD_LIBRARY_PATH##*/}\" \"${APPIMAGE_SILENT_INSTALL-none}\"
",
        )
        .unwrap();
        fs::set_permissions(&prog, fs::Permissions::from_mode(0o755)).unwrap();

        let run_sh = |extra_env: Option<(&str, &str)>| -> Option<String> {
            let mut cmd = Command::new("sh");
            cmd.args(["AppRun", "d2mm://preset/a b", "c"])
                .current_dir(&dir.0)
                .env("LD_LIBRARY_PATH", "")
                .env("APPIMAGE_SILENT_INSTALL", "true");
            if let Some((k, v)) = extra_env {
                cmd.env(k, v);
            }
            let out = cmd.output().ok()?;
            assert!(out.status.success());
            Some(String::from_utf8_lossy(&out.stdout).into_owned())
        };
        if let Some(got) = run_sh(None) {
            assert_eq!(got, "2|d2mm://preset/a b|c|libb.so.1|none|");
            assert_eq!(run_sh(Some(("APPIMAGE_EXIT_AFTER_INSTALL", "true"))).unwrap(), "");
        }
    }
}

#[test]
fn latest_linux_yml_lists_all_three_files_appimage_first() {
    let files: Vec<(&str, &[u8])> = vec![
        (APPIMAGE, APPIMAGE.as_bytes()),
        (DEB, DEB.as_bytes()),
        (RPM, RPM.as_bytes()),
    ];
    let yml = update_yml("6.0.0", &files, &format_iso_millis(DATE_MS)).unwrap();
    let expected = format!(
        "version: 6.0.0\nfiles:\n  - url: {APPIMAGE}\n    sha512: {}\n    size: {}\n  - url: {DEB}\n    sha512: {}\n    size: {}\n  - url: {RPM}\n    sha512: {}\n    size: {}\npath: {APPIMAGE}\nsha512: {}\nreleaseDate: '2026-12-22T10:00:00.000Z'\n",
        sha512_base64(APPIMAGE.as_bytes()),
        APPIMAGE.len(),
        sha512_base64(DEB.as_bytes()),
        DEB.len(),
        sha512_base64(RPM.as_bytes()),
        RPM.len(),
        sha512_base64(APPIMAGE.as_bytes()),
    );
    assert_eq!(yml, expected);
}

#[test]
fn release_file_names_match_tauri_release_constants() {
    assert_eq!(
        [APPIMAGE, DEB, RPM],
        [
            "Dota-2-Mod-Manager.AppImage",
            "Dota-2-Mod-Manager-amd64.deb",
            "Dota-2-Mod-Manager-x86_64.rpm",
        ]
    );
    let tauri = fs::read_to_string(repo_root().join("tools/tauri-release.mjs")).unwrap();
    for (name, val) in [("APPIMAGE", APPIMAGE), ("DEB", DEB), ("RPM", RPM)] {
        assert!(
            tauri.contains(&format!("export const {name} = '{val}';")),
            "tools/tauri-release.mjs disagrees on {name}"
        );
    }
}

#[test]
fn ldd_paths_skips_missing_and_vdso_entries() {
    let got = ldd_paths(
        "\tlinux-vdso.so.1 (0x1)\n\tlibssl.so.3 => /lib/x/libssl.so.3 (0x2)\n\tliba.so => not found\n\t/lib64/ld-linux-x86-64.so.2 (0x3)\n",
    );
    let mut want: IndexMap<String, String> = IndexMap::new();
    want.insert("libssl.so.3".into(), "/lib/x/libssl.so.3".into());
    assert_eq!(got, want);
}
