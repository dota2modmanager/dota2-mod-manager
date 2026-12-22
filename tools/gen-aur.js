#!/usr/bin/env node
/*
 * The Arch package, written from the release rather than by hand.
 *
 * An AUR package is two files that repeat facts held somewhere else: a version, a checksum, a
 * description and a licence. Kept by hand they go stale one release after somebody stops paying
 * attention, and a stale PKGBUILD fails at the checksum, which reads to the user as "this
 * project is abandoned" rather than "nobody regenerated a file".
 *
 * So both are generated. The checksum does not need the AppImage downloaded: latest-linux.yml lies
 * beside it with the sha512 in it, which is the same digest the updater checks, so the package and
 * the in-app update trust exactly the same number. What the package depends on follows the list the
 * .deb is made with (gpui/tools/package-linux.mjs).
 *
 *   node tools/gen-aur.js              the newest published release
 *   node tools/gen-aur.js 2.6.4        a particular one
 *
 * Publishing is a separate act and needs an AUR account: clone ssh://aur@aur.archlinux.org/
 * dota2-mod-manager-appimage.git, copy both files in, commit, push. Nothing here touches it.
 */
const fs = require('fs');
const path = require('path');
const https = require('https');
const { DEBIAN } = require('../gpui/tools/package-linux.mjs');

const OUT = path.resolve(__dirname, '..', 'packaging', 'aur');
const REPO = 'dota2modmanager/dota2-mod-manager';
const PKGNAME = 'dota2-mod-manager-appimage';

/**
 * Arch's package for each library the program may name or open: the same list as the .deb's, so a
 * library added there without a package here fails test/gen-aur.test.js, not somebody's machine.
 */
const ARCH = {
  'ld-linux-x86-64.so.2': 'glibc',
  'libc.so.6': 'glibc',
  'libm.so.6': 'glibc',
  'libdl.so.2': 'glibc',
  'libpthread.so.0': 'glibc',
  'librt.so.1': 'glibc',
  'libgcc_s.so.1': 'gcc-libs',
  'libstdc++.so.6': 'gcc-libs',
  'libz.so.1': 'zlib',
  'libssl.so.3': 'openssl',
  'libcrypto.so.3': 'openssl',
  'libfontconfig.so.1': 'fontconfig',
  'libfreetype.so.6': 'freetype2',
  'libxkbcommon.so.0': 'libxkbcommon',
  'libxkbcommon-x11.so.0': 'libxkbcommon-x11',
  'libX11.so.6': 'libx11',
  'libX11-xcb.so.1': 'libx11',
  'libxcb.so.1': 'libxcb',
  'libxcb-randr.so.0': 'libxcb',
  'libxcb-render.so.0': 'libxcb',
  'libxcb-shape.so.0': 'libxcb',
  'libxcb-shm.so.0': 'libxcb',
  'libxcb-xfixes.so.0': 'libxcb',
  'libxcb-xkb.so.1': 'libxcb',
  'libwayland-client.so.0': 'wayland',
  'libvulkan.so.1': 'vulkan-icd-loader',
};

/** Everything the package depends on; the last three are not libraries. */
function depends(libraries = Object.keys(DEBIAN)) {
  const unknown = libraries.filter((lib) => !ARCH[lib]);
  if (unknown.length) throw new Error(`no Arch package is known for ${unknown.join(', ')}: add it to ARCH in tools/gen-aur.js`);
  return [...new Set([...libraries.map((lib) => ARCH[lib]), 'ca-certificates', 'xdg-utils', 'hicolor-icon-theme'])].sort();
}

/** What the .deb recommends, by Arch's names. */
const OPTIONAL = [
  'vulkan-driver: draws the window and the 3D preview',
  'xdg-desktop-portal: the open and save dialogs',
  'libpulse: the sounds of a mod, through PulseAudio or PipeWire',
  'alsa-utils: the sounds of a mod, without a sound server',
];

function get(url, depth = 0) {
  return new Promise((resolve, reject) => {
    if (depth > 5) return reject(new Error('too many redirects'));
    https.get(url, { headers: { 'user-agent': 'gen-aur' } }, (res) => {
      if (res.statusCode >= 300 && res.statusCode < 400 && res.headers.location) {
        res.resume();
        return resolve(get(new URL(res.headers.location, url).toString(), depth + 1));
      }
      if (res.statusCode !== 200) {
        res.resume();
        return reject(new Error(`${res.statusCode} for ${url}`));
      }
      const chunks = [];
      res.on('data', (c) => chunks.push(c));
      res.on('end', () => resolve(Buffer.concat(chunks).toString('utf8')));
    }).on('error', reject);
  });
}

/** Version and AppImage digest, taken from the manifest the app's own updater reads. */
async function release(version) {
  const at = version
    ? `https://github.com/${REPO}/releases/download/v${version}/latest-linux.yml`
    : `https://github.com/${REPO}/releases/latest/download/latest-linux.yml`;
  return readManifest(await get(at), at);
}

/** What latest-linux.yml says of the AppImage. */
function readManifest(yml, at = 'latest-linux.yml') {
  // electron-builder wrote the size of the AppImage's block map, and package-linux.mjs writes none
  if (/^\s*blockMapSize:/m.test(yml)) throw new Error(`${at} is of an Electron build (5.x and older), which needs other packages than this writes`);
  const v = /^version:\s*(.+)$/m.exec(yml);
  // the top-level sha512 is the one for `path:`, which is the AppImage itself
  const sha = /^sha512:\s*(\S+)$/m.exec(yml);
  if (!v || !sha) throw new Error(`latest-linux.yml at ${at} is not the shape this expects`);

  return {
    version: v[1].trim(),
    // base64 in the manifest, hex in a PKGBUILD, same bytes
    sha512: Buffer.from(sha[1].trim(), 'base64').toString('hex'),
  };
}

const FIELDS = (v) => ({
  pkgname: PKGNAME,
  pkgver: v.version,
  pkgrel: '1',
  pkgdesc: 'Mods for Dota 2 without the file juggling: browse, install, toggle and share cosmetic mods from the open D2PFX catalog',
  arch: 'x86_64',
  url: 'https://dota2modmanager.com',
  license: 'GPL-3.0-or-later',
});

function pkgbuild(v) {
  const f = FIELDS(v);
  return `# Maintainer: TheFleece <linnik.misha.2007@gmail.com>
#
# Generated by tools/gen-aur.js in the upstream repository. Edit that, not this.
# The checksum comes from latest-linux.yml, the same manifest the app's own updater verifies
# against, so this package and an in-app update trust the same digest.

pkgname=${f.pkgname}
_appname=dota2-mod-manager
pkgver=${f.pkgver}
pkgrel=${f.pkgrel}
pkgdesc="${f.pkgdesc}"
arch=('${f.arch}')
url="${f.url}"
license=('${f.license}')
depends=(${depends().map((d) => `'${d}'`).join(' ')})
optdepends=(${OPTIONAL.map((d) => `'${d}'`).join('\n            ')})
options=('!strip')
source=("\${_appname}-\${pkgver}.AppImage::https://github.com/${REPO}/releases/download/v\${pkgver}/Dota-2-Mod-Manager.AppImage")
sha512sums=('${v.sha512}')
noextract=("\${_appname}-\${pkgver}.AppImage")

prepare() {
  # Unpacked rather than run through FUSE: one less runtime dependency, and the desktop entry
  # and icons end up where a desktop environment looks for them.
  chmod +x "\${_appname}-\${pkgver}.AppImage"
  "./\${_appname}-\${pkgver}.AppImage" --appimage-extract >/dev/null

  # The entry inside an AppImage points at AppRun; here it points at the installed binary.
  sed -i -E 's|^Exec=.*|Exec=/usr/bin/'"\${_appname}"' %u|' squashfs-root/*.desktop
  sed -i -E 's|^Icon=.*|Icon='"\${_appname}"'|' squashfs-root/*.desktop
}

package() {
  install -dm755 "\${pkgdir}/opt/\${_appname}"
  cp -a squashfs-root/. "\${pkgdir}/opt/\${_appname}/"

  # AppImage extraction leaves the tree group- and world-writable on some setups
  chmod -R go-w "\${pkgdir}/opt/\${_appname}"
  chmod 755 "\${pkgdir}/opt/\${_appname}/AppRun"

  install -dm755 "\${pkgdir}/usr/bin"
  ln -s "/opt/\${_appname}/AppRun" "\${pkgdir}/usr/bin/\${_appname}"

  install -Dm644 squashfs-root/*.desktop -t "\${pkgdir}/usr/share/applications/"

  # the icons in every size, and the type of a .d2mm file
  install -dm755 "\${pkgdir}/usr/share"
  cp -a squashfs-root/usr/share/icons squashfs-root/usr/share/mime "\${pkgdir}/usr/share/"
}
`;
}

/** .SRCINFO is the machine-readable half, and the AUR refuses a push where it disagrees. */
function srcinfo(v) {
  const f = FIELDS(v);
  return `pkgbase = ${f.pkgname}
\tpkgdesc = ${f.pkgdesc}
\tpkgver = ${f.pkgver}
\tpkgrel = ${f.pkgrel}
\turl = ${f.url}
\tarch = ${f.arch}
\tlicense = ${f.license}
${depends().map((d) => `\tdepends = ${d}\n`).join('')}${OPTIONAL.map((d) => `\toptdepends = ${d}\n`).join('')}\toptions = !strip
\tnoextract = dota2-mod-manager-${f.pkgver}.AppImage
\tsource = dota2-mod-manager-${f.pkgver}.AppImage::https://github.com/${REPO}/releases/download/v${f.pkgver}/Dota-2-Mod-Manager.AppImage
\tsha512sums = ${v.sha512}

pkgname = ${f.pkgname}
`;
}

async function main() {
  const asked = process.argv[2] && process.argv[2].replace(/^v/, '');
  const v = await release(asked);

  fs.mkdirSync(OUT, { recursive: true });
  fs.writeFileSync(path.join(OUT, 'PKGBUILD'), pkgbuild(v));
  fs.writeFileSync(path.join(OUT, '.SRCINFO'), srcinfo(v));
  console.log(`packaging/aur written for ${v.version}`);
  console.log(`sha512 ${v.sha512.slice(0, 24)}... (from latest-linux.yml, no download)`);
}

if (require.main === module) {
  main().catch((e) => { console.error(e.message); process.exit(1); });
}

module.exports = { pkgbuild, srcinfo, release, readManifest, depends };
