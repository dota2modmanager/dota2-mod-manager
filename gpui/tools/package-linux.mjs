#!/usr/bin/env node
/*
 * The Linux files of a release, out of one built mm-gpui:
 *
 *   Dota-2-Mod-Manager.AppImage       appimagetool over a folder made here
 *   Dota-2-Mod-Manager-amd64.deb      written here (lib/archive.mjs)
 *   Dota-2-Mod-Manager-x86_64.rpm     rpmbuild over the same files
 *   latest-linux.yml                  what electron-updater in the installed 5.x copies reads
 *
 * The names, the package's name and the folder are the ones electron-builder gave them. The 5.x copies
 * ask for the files by name, a package manager replaces a package by name, and after installing one
 * 5.x starts the program again at the path it ran from: /opt/Dota 2 Mod Manager/dota2-mod-manager.
 *
 * latest-linux.yml names no blockMapSize: without one AppImageUpdater downloads the whole file, and
 * there is nothing of the Electron AppImage to reuse in this one.
 *
 * It runs on the machine the program was built on, whose libraries the AppImage carries.
 *
 * Usage: node gpui/tools/package-linux.mjs --exe <mm-gpui> [--version x.y.z] [--out dist]
 *          --appimagetool <path> --runtime <path>   (or APPIMAGETOOL and APPIMAGE_RUNTIME)
 */
import { execFileSync } from 'node:child_process';
import crypto from 'node:crypto';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { parseArgs } from 'node:util';
import { deb, foldersOf } from './lib/archive.mjs';
import { compareNumbers, elfNeeds } from './lib/programs.mjs';
import { PRODUCT, ROOT, readPackage, releaseVersion, runAsScript, updateYml } from './lib/release.mjs';
import { FILE as LICENCES, licencesOf } from './licences.mjs';

export const APPIMAGE = 'Dota-2-Mod-Manager.AppImage';
export const DEB = 'Dota-2-Mod-Manager-amd64.deb';
export const RPM = 'Dota-2-Mod-Manager-x86_64.rpm';
/** The package manager's name for it, since 4.x. */
export const PACKAGE = 'dota-2-mod-manager';
/** The program, its icon, its .desktop file and the class of its window (app_id, deep_links.rs). */
export const APP_ID = 'dota2-mod-manager';
export const FOLDER = `/opt/${PRODUCT}`;
const PROGRAM = `${FOLDER}/${APP_ID}`;
const LINK = `/usr/bin/${APP_ID}`;
export const SYNOPSIS = 'Mods for Dota 2, without the file juggling';
/** Also the .rpm's vendor: zypper does not update a package to one of another vendor by itself. */
export const MAINTAINER = 'TheFleece <hello@dota2modmanager.com>';

/** The oldest glibc the program may need: Ubuntu 22.04's and Mint 21's (gpui/README.md). */
const GLIBC = '2.35';

/**
 * Debian's and Ubuntu's package for each library the program may name. A list of what is known, as
 * package-win.mjs has one: a library nobody thought of is the one that stops the app on somebody
 * else's machine. The .rpm asks for the library itself, which Fedora and openSUSE both understand.
 * tools/gen-aur.js has Arch's package for each of them.
 */
export const DEBIAN = {
  'ld-linux-x86-64.so.2': 'libc6',
  'libc.so.6': 'libc6',
  'libm.so.6': 'libc6',
  'libdl.so.2': 'libc6',
  'libpthread.so.0': 'libc6',
  'librt.so.1': 'libc6',
  'libgcc_s.so.1': 'libgcc-s1',
  'libstdc++.so.6': 'libstdc++6',
  'libz.so.1': 'zlib1g',
  // t64: the name since Ubuntu 24.04 and Debian 13
  'libssl.so.3': 'libssl3t64 | libssl3',
  'libcrypto.so.3': 'libssl3t64 | libssl3',
  'libfontconfig.so.1': 'libfontconfig1',
  'libfreetype.so.6': 'libfreetype6',
  'libxkbcommon.so.0': 'libxkbcommon0',
  'libxkbcommon-x11.so.0': 'libxkbcommon-x11-0',
  'libX11.so.6': 'libx11-6',
  'libX11-xcb.so.1': 'libx11-xcb1',
  'libxcb.so.1': 'libxcb1',
  'libxcb-randr.so.0': 'libxcb-randr0',
  'libxcb-render.so.0': 'libxcb-render0',
  'libxcb-shape.so.0': 'libxcb-shape0',
  'libxcb-shm.so.0': 'libxcb-shm0',
  'libxcb-xfixes.so.0': 'libxcb-xfixes0',
  'libxcb-xkb.so.1': 'libxcb-xkb1',
  'libwayland-client.so.0': 'libwayland-client0',
  'libvulkan.so.1': 'libvulkan1',
};

/** Opened by name once the program runs, so nothing in it tells the package manager. */
const OPENED = ['libvulkan.so.1', 'libwayland-client.so.0'];

/**
 * What the AppImage carries, for a system that has none: the AppImage project's list of what every
 * desktop has leaves these out. The rest is the system's, and has to be: its graphics driver is
 * built against its own copies.
 */
const CARRIED = ['libssl.so.3', 'libcrypto.so.3', 'libxkbcommon.so.0', 'libxkbcommon-x11.so.0', 'libxcb-xkb.so.1',
  'libxcb-randr.so.0', 'libxcb-render.so.0', 'libxcb-shape.so.0', 'libxcb-shm.so.0', 'libxcb-xfixes.so.0'];

/** Refuses a program that would not start on a system it is meant for. */
export function checkNeeds(needs) {
  const unknown = Object.keys(needs).filter((lib) => !DEBIAN[lib]);
  if (unknown.length) {
    throw new Error(`the program needs ${unknown.join(', ')}, and which package has it is not known.\n`
      + 'Add it to DEBIAN in gpui/tools/package-linux.mjs, and to CARRIED if a desktop may lack it.');
  }
  const newest = newestGlibc(needs);
  if (newest && compareNumbers(newest, GLIBC) > 0) {
    throw new Error(`the program needs glibc ${newest}, and ${GLIBC} is the newest that Ubuntu 22.04 and Mint 21 have: build it there`);
  }
}

const newestGlibc = (needs) => Object.values(needs).flat().map((v) => /^GLIBC_([\d.]+)$/.exec(v)?.[1]).filter(Boolean).sort(compareNumbers).at(-1);

/** The .deb's Depends. xdg-utils opens links, ca-certificates is what OpenSSL trusts. */
export function debDepends(needs) {
  const glibc = newestGlibc(needs);
  const packages = [...Object.keys(needs), ...OPENED].map((lib) => (DEBIAN[lib] === 'libc6' && glibc ? `libc6 (>= ${glibc})` : DEBIAN[lib]));
  return [...new Set([...packages, 'ca-certificates', 'xdg-utils'])].sort();
}

/** The .rpm's Requires, as rpm's own reader of programs would write them. */
export function rpmRequires(needs) {
  const libs = Object.entries({ ...Object.fromEntries(OPENED.map((lib) => [lib, []])), ...needs });
  return [...libs.flatMap(([lib, versions]) => [`${lib}()(64bit)`, ...versions.map((v) => `${lib}(${v})(64bit)`)]), 'ca-certificates', 'xdg-utils'].sort();
}

/** 6.0.0-beta.1 goes before 6.0.0 only with a tilde, for dpkg and rpm both. */
export const packageVersion = (version) => version.replace(/-/g, '~');

/** The menu entry, which is also what makes this the program for d2mm:// links and .d2mm files. */
export function desktopEntry(exec, extra = []) {
  return [
    '[Desktop Entry]',
    'Type=Application',
    `Name=${PRODUCT}`,
    `Comment=${SYNOPSIS}`,
    `Exec=${exec} %u`,
    `Icon=${APP_ID}`,
    // without the window's class the dock cannot tell the running window belongs to this entry
    `StartupWMClass=${APP_ID}`,
    'Categories=Game;',
    'Terminal=false',
    'MimeType=x-scheme-handler/d2mm;application/x-d2mm;',
    ...extra,
    '',
  ].join('\n');
}

const MIME = `<?xml version="1.0" encoding="utf-8"?>
<mime-info xmlns="http://www.freedesktop.org/standards/shared-mime-info">
<mime-type type="application/x-d2mm">
  <comment>${PRODUCT} preset</comment>
  <glob pattern="*.d2mm"/>
  <icon name="x-office-document"/>
</mime-type>
</mime-info>
`;

/** The PNGs inside an .ico, by their width. */
export function iconsOf(ico) {
  return Array.from({ length: ico.readUInt16LE(4) }, (_, i) => 6 + i * 16).map((at) => {
    const from = ico.readUInt32LE(at + 12);
    const png = ico.subarray(from, from + ico.readUInt32LE(at + 8));
    if (png.toString('latin1', 1, 4) !== 'PNG') throw new Error('an icon in the .ico is not a PNG');
    return { size: png.readUInt32BE(16), png };
  });
}

const asset = (...parts) => fs.readFileSync(path.join(ROOT, ...parts));

/** The icons in every size, and the type of a .d2mm file: the same in the packages and the AppImage. */
function sharedFiles() {
  const icons = [...iconsOf(asset('build', 'icon.ico')), { size: 512, png: asset('build', 'icon.png') }];
  return [
    ...icons.map(({ size, png }) => ({ path: `/usr/share/icons/hicolor/${size}x${size}/apps/${APP_ID}.png`, mode: 0o644, bytes: png })),
    { path: `/usr/share/mime/packages/${APP_ID}.xml`, mode: 0o644, bytes: Buffer.from(MIME) },
  ];
}

/** Every file a package installs. `kind` is 'deb' or 'rpm'. */
export function packageFiles(exe, kind, licences) {
  return [
    { path: PROGRAM, mode: 0o755, bytes: exe },
    { path: `${FOLDER}/LICENSE`, mode: 0o644, bytes: asset('LICENSE') },
    { path: `${FOLDER}/NOTICE`, mode: 0o644, bytes: asset('NOTICE') },
    { path: `${FOLDER}/${LICENCES}`, mode: 0o644, bytes: Buffer.from(licences) },
    // which of the two to update with, where electron-builder kept it
    { path: `${FOLDER}/resources/package-type`, mode: 0o644, bytes: Buffer.from(kind) },
    { path: `/usr/share/applications/${APP_ID}.desktop`, mode: 0o644, bytes: Buffer.from(desktopEntry(`"${PROGRAM}"`)) },
    ...sharedFiles(),
  ];
}

/*
 * The command in /usr/bin is made and removed by the packages' scripts, as 5.x did it, and is in no
 * package's list of files: going back to 5.x, rpm removes ours after 5.x made its own.
 *
 * 5.x registered it with update-alternatives, and its removal script takes it down whatever is being
 * done: on Debian before our script runs, with rpm after our %post, so only %posttrans is late
 * enough. The registration is dropped here as well, for a copy whose script failed. The menu and the
 * file types are read again here too, as 5.x did it: not every distribution does that by itself. Electron's chrome-sandbox and its
 * AppArmor profile have nothing to do here, and the 5.x script removes the profile.
 */
const READ_AGAIN = `if command -v update-mime-database >/dev/null 2>&1; then
  update-mime-database /usr/share/mime >/dev/null 2>&1 || true
fi
if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database /usr/share/applications >/dev/null 2>&1 || true
fi
`;
const PUT_LINK = `if command -v update-alternatives >/dev/null 2>&1; then
  update-alternatives --remove ${APP_ID} '${PROGRAM}' >/dev/null 2>&1 || true
fi
ln -sfn '${PROGRAM}' ${LINK}
${READ_AGAIN}`;
const DROP_LINK = `if [ "$(readlink ${LINK})" = '${PROGRAM}' ]; then rm -f ${LINK}; fi
${READ_AGAIN}`;

/** The members of the .deb's control.tar. */
export function debControl({ files, needs, version, pkg }) {
  const kilobytes = files.reduce((sum, f) => sum + Math.ceil(f.bytes.length / 1024), 0);
  const control = [
    `Package: ${PACKAGE}`,
    `Version: ${packageVersion(version)}`,
    `License: ${pkg.license}`,
    `Vendor: ${MAINTAINER}`,
    'Architecture: amd64',
    `Maintainer: ${MAINTAINER}`,
    `Installed-Size: ${kilobytes}`,
    `Depends: ${debDepends(needs).join(', ')}`,
    // the driver, the file dialogs, and a player for the sounds
    'Recommends: mesa-vulkan-drivers | vulkan-icd, xdg-desktop-portal, pipewire-bin | pulseaudio-utils | alsa-utils',
    'Section: games',
    'Priority: optional',
    `Homepage: ${pkg.homepage}`,
    `Description: ${SYNOPSIS}`,
    ` ${pkg.description}`,
    '',
  ].join('\n');
  const sums = files.map((f) => `${crypto.createHash('md5').update(f.bytes).digest('hex')}  ${f.path.slice(1)}\n`).join('');
  return [
    { path: '/control', mode: 0o644, bytes: Buffer.from(control) },
    { path: '/md5sums', mode: 0o644, bytes: Buffer.from(sums) },
    { path: '/postinst', mode: 0o755, bytes: Buffer.from(`#!/bin/sh\nset -e\n[ "$1" = configure ] || exit 0\n${PUT_LINK}`) },
    { path: '/postrm', mode: 0o755, bytes: Buffer.from(`#!/bin/sh\nset -e\n[ "$1" = remove ] || exit 0\n${DROP_LINK}`) },
  ];
}

export function buildDeb({ exe, version, pkg, date, licences }) {
  const files = packageFiles(exe, 'deb', licences);
  return deb({ control: debControl({ files, needs: elfNeeds(exe), version, pkg }), data: files, mtime: Math.floor(date.getTime() / 1000) });
}

/** The .rpm's spec over a folder that already holds its files. */
export function rpmSpec({ files, needs, version, pkg, stage }) {
  const text = (s) => s.replace(/%/g, '%%');
  const paths = files.map((f) => f.path);
  return `# the program goes in as it was built: nothing stripped, compressed or split off
%global debug_package %{nil}
%global __os_install_post %{nil}
%global _build_id_links none
%global _binary_payload w6.xzdio
%global _binary_filedigest_algorithm 8

Name: ${PACKAGE}
Version: ${packageVersion(version)}
Release: 1
Summary: ${text(SYNOPSIS)}
License: ${pkg.license}
URL: ${pkg.homepage}
Vendor: ${MAINTAINER}
Packager: ${MAINTAINER}
AutoReqProv: no
${rpmRequires(needs).map((r) => `Requires: ${r}`).join('\n')}
Recommends: xdg-desktop-portal
Recommends: (pipewire-utils or pulseaudio-utils or alsa-utils)

%description
${text(pkg.description)}

%install
mkdir -p "%{buildroot}"
cp -a "${text(stage)}/." "%{buildroot}/"

%files
${foldersOf(paths).filter((d) => d.startsWith(FOLDER)).map((d) => `%dir %attr(0755,root,root) "${d}"`).join('\n')}
${files.map((f) => `%attr(0${f.mode.toString(8)},root,root) "${f.path}"`).join('\n')}

%posttrans
# 5.x's package did not list its folders, so rpm leaves them behind, empty
find '${FOLDER}' -mindepth 1 -type d -empty -delete 2>/dev/null || true
${PUT_LINK}
%postun
if [ "$1" = 0 ]; then
${DROP_LINK.trim()}
fi
`;
}

/**
 * What the AppImage starts. electron-updater in 5.x, updating as it quits, runs the new file with
 * APPIMAGE_EXIT_AFTER_INSTALL and waits for it to end: a window opened there would hang it.
 *
 * Each carried library lies in a folder of its own, and only the ones the system lacks are put in
 * front of the loader: a second copy of one the graphics driver also uses is what broke 4.x's
 * AppImage (mm-core's host_env.rs). One found may name another that is missing, hence the rounds.
 */
export const APP_RUN = `#!/bin/sh
[ -z "$APPIMAGE_EXIT_AFTER_INSTALL" ] || exit 0
unset APPIMAGE_SILENT_INSTALL
here=$(dirname "$(readlink -f "$0")")
program="$here/usr/bin/${APP_ID}"
for round in 1 2 3; do
  found=
  for lib in $(LD_TRACE_LOADED_OBJECTS=1 "$program" 2>/dev/null | sed -n 's/^[[:space:]]*\\([^ ]*\\) => not found.*/\\1/p'); do
    [ -d "$here/usr/lib/$lib" ] || continue
    LD_LIBRARY_PATH="\${LD_LIBRARY_PATH:+$LD_LIBRARY_PATH:}$here/usr/lib/$lib"
    found=1
  done
  [ -n "$found" ] || break
  # APPDIR is how the app knows to keep these from the programs it starts
  APPDIR=$here
  export APPDIR LD_LIBRARY_PATH
done
exec "$program" "$@"
`;

/** `ldd`'s answer as { library: path }. */
export function lddPaths(text) {
  return Object.fromEntries([...text.matchAll(/^\s*(\S+) => (\/\S+)/gm)].map((m) => [m[1], m[2]]));
}

/** The carried libraries off this machine, each with its package's licence. */
function carriedFiles(exeFile) {
  const found = lddPaths(execFileSync('ldd', [exeFile], { encoding: 'utf8' }));
  const libs = CARRIED.filter((lib) => found[lib]);
  const licences = [...new Set(libs.map((lib) => {
    const texts = DEBIAN[lib].split(' | ').map((name) => `/usr/share/doc/${name}/copyright`);
    const text = texts.find((file) => fs.existsSync(file));
    if (!text) throw new Error(`no licence of ${lib} at ${texts.join(' or ')}: the AppImage cannot carry the library without it`);
    return text;
  }))];
  return [
    ...libs.map((lib) => ({ path: `/usr/lib/${lib}/${lib}`, mode: 0o644, bytes: fs.readFileSync(found[lib]) })),
    ...licences.map((file) => ({ path: file, mode: 0o644, bytes: fs.readFileSync(file) })),
  ];
}

/** Everything inside the AppImage; appimagetool wants the entry and its icon at the top. */
export function appDirFiles({ exe, version, licences, carried = [] }) {
  return [
    { path: '/AppRun', mode: 0o755, bytes: Buffer.from(APP_RUN) },
    { path: `/${APP_ID}.desktop`, mode: 0o644, bytes: Buffer.from(desktopEntry('AppRun', [`X-AppImage-Version=${version}`])) },
    { path: `/${APP_ID}.png`, mode: 0o644, bytes: asset('build', 'icon.png') },
    { path: '/.DirIcon', mode: 0o644, bytes: asset('build', 'icon.png') },
    { path: '/LICENSE', mode: 0o644, bytes: asset('LICENSE') },
    { path: '/NOTICE', mode: 0o644, bytes: asset('NOTICE') },
    { path: `/${LICENCES}`, mode: 0o644, bytes: Buffer.from(licences) },
    { path: `/usr/bin/${APP_ID}`, mode: 0o755, bytes: exe },
    ...sharedFiles(),
    ...carried,
  ];
}

/** Write `files` under `dir`, with their modes whatever the umask is. */
function lay(dir, files) {
  for (const folder of ['', ...foldersOf(files.map((f) => f.path))]) {
    fs.mkdirSync(path.join(dir, folder), { recursive: true });
    fs.chmodSync(path.join(dir, folder), 0o755);
  }
  for (const f of files) {
    fs.writeFileSync(path.join(dir, f.path), f.bytes);
    fs.chmodSync(path.join(dir, f.path), f.mode);
  }
}

function buildRpm({ exe, version, pkg, work, out, licences }) {
  const files = packageFiles(exe, 'rpm', licences);
  const stage = path.join(work, 'rpm-files');
  lay(stage, files);
  const spec = path.join(work, 'package.spec');
  fs.writeFileSync(spec, rpmSpec({ files, needs: elfNeeds(exe), version, pkg, stage }));
  const top = path.join(work, 'rpmbuild');
  execFileSync('rpmbuild', ['-bb', '--target', 'x86_64', '--define', `_topdir ${top}`, '--define', `_rpmdir ${top}/out`, '--define', '_rpmfilename built.rpm', spec], { stdio: 'inherit' });
  fs.copyFileSync(path.join(top, 'out', 'built.rpm'), out);
}

function buildAppImage({ exe, exeFile, version, work, out, tool, runtime, licences }) {
  const dir = path.join(work, 'AppDir');
  lay(dir, appDirFiles({ exe, version, licences, carried: carriedFiles(exeFile) }));
  // appimagetool is an AppImage too, and a runner may have no FUSE to mount it with
  execFileSync(tool, ['--no-appstream', '--runtime-file', runtime, dir, out], { stdio: 'inherit', env: { ...process.env, ARCH: 'x86_64', VERSION: version, APPIMAGE_EXTRACT_AND_RUN: '1' } });
  fs.chmodSync(out, 0o755);
}

function fileNamed(named, what) {
  if (!named || !fs.existsSync(named)) throw new Error(named ? `no ${what[0]} at ${named}` : `name ${what[0]} with ${what[1]} or ${what[2]}`);
  return path.resolve(named);
}

function main() {
  const { values } = parseArgs({
    options: {
      exe: { type: 'string' },
      version: { type: 'string' },
      out: { type: 'string', default: 'dist' },
      appimagetool: { type: 'string', default: process.env.APPIMAGETOOL },
      runtime: { type: 'string', default: process.env.APPIMAGE_RUNTIME },
    },
  });
  if (!values.exe) throw new Error('usage: node gpui/tools/package-linux.mjs --exe <mm-gpui> [--version x.y.z] [--out dist] --appimagetool <path> --runtime <path>');
  if (process.platform !== 'linux') throw new Error('the AppImage and the .rpm are made on Linux only');
  const tool = fileNamed(values.appimagetool, ['appimagetool', '--appimagetool', 'APPIMAGETOOL']);
  const runtime = fileNamed(values.runtime, ["the AppImage's runtime", '--runtime', 'APPIMAGE_RUNTIME']);
  const pkg = readPackage();
  const version = releaseVersion(values.version);
  const exeFile = path.resolve(values.exe);
  const exe = fs.readFileSync(exeFile);
  checkNeeds(elfNeeds(exe));
  const licences = licencesOf(['x86_64-unknown-linux-gnu']);

  const out = path.resolve(values.out);
  const at = (name) => path.join(out, name);
  fs.mkdirSync(out, { recursive: true });
  // a failed build must not leave an earlier run's file to be published as this one
  for (const name of [APPIMAGE, DEB, RPM, 'latest-linux.yml']) fs.rmSync(at(name), { force: true });
  const date = new Date();
  const work = fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-package-'));
  try {
    fs.writeFileSync(at(DEB), buildDeb({ exe, version, pkg, date, licences }));
    buildRpm({ exe, version, pkg, work, out: at(RPM), licences });
    buildAppImage({ exe, exeFile, version, work, out: at(APPIMAGE), tool, runtime, licences });
  } finally {
    fs.rmSync(work, { recursive: true, force: true });
  }
  const files = [APPIMAGE, DEB, RPM].map((file) => ({ file, bytes: fs.readFileSync(at(file)) }));
  fs.writeFileSync(at('latest-linux.yml'), updateYml({ version, files, date }));
  for (const name of [APPIMAGE, DEB, RPM, 'latest-linux.yml']) console.log(at(name), fs.statSync(at(name)).size);
}

runAsScript(import.meta.url, main);
