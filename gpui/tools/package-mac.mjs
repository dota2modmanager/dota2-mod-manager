#!/usr/bin/env node
/*
 * The macOS file of a release, out of one built mm-gpui: Dota-2-Mod-Manager-macOS-<arch>.dmg with
 * "Dota 2 Mod Manager.app" and a link to /Applications in it. Two arches, two runs. Nothing updates
 * from it by itself: the 5.x copies send their person to the release page.
 *
 * macOS has no Vulkan of its own, so the bundle carries MoltenVK, where mm-render looks for it. The
 * signature is ad hoc: without one a program does not start on Apple silicon at all.
 *
 * Usage: node gpui/tools/package-mac.mjs --exe <mm-gpui> --moltenvk <libMoltenVK.dylib> --arch arm64|x64
 *          [--version x.y.z] [--out dist]
 *
 * The .app is left in <out>/mac-<arch>, for whoever wants to start it.
 */
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { parseArgs } from 'node:util';
import { compareNumbers, machoSlices } from './lib/programs.mjs';
import { PRODUCT, ROOT, releaseVersion, runAsScript } from './lib/release.mjs';
import { FILE as LICENCES, licencesOf } from './licences.mjs';

const PLIST = path.join(ROOT, 'gpui', 'tools', 'macos', 'Info.plist');
export const dmgName = (arch) => `Dota-2-Mod-Manager-macOS-${arch}.dmg`;

/** Info.plist with the version in it. CFBundleVersion is numbers only: 6.0.0-beta.1 is 6.0.0. */
export function fillPlist(text, version) {
  return text.replace('@VERSION@', version).replace('@BUILD@', version.replace(/-.*$/, ''));
}

/** What Info.plist promises as the oldest macOS. */
export const minimumSystem = (plist) => /<key>LSMinimumSystemVersion<\/key>\s*<string>([\d.]+)<\/string>/.exec(plist)[1];

/**
 * Refuses a program or a library that somebody's Mac cannot load: for another processor, for a newer
 * macOS than Info.plist promises, or linked to a library of the machine it was built on (Homebrew's).
 */
export function checkMac(name, bytes, arch, minimum) {
  const slices = machoSlices(bytes);
  const slice = slices.find((s) => s.arch === arch);
  if (!slice) throw new Error(`${name} is for ${slices.map((s) => s.arch).join(' and ')}, not ${arch}`);
  if (slice.minimum && compareNumbers(slice.minimum, minimum) > 0) {
    throw new Error(`${name} starts on macOS ${slice.minimum} and newer, and Info.plist promises ${minimum}: `
      + 'build with MACOSX_DEPLOYMENT_TARGET, or raise LSMinimumSystemVersion');
  }
  const foreign = slice.libraries.filter((lib) => !/^(\/usr\/lib\/|\/System\/Library\/|@rpath\/libMoltenVK\.dylib$)/.test(lib));
  if (foreign.length) throw new Error(`${name} needs ${foreign.join(', ')}, which only the machine it was built on has`);
  return slices.length;
}

/** MoltenVK's licence, which its archive keeps a few folders above the library. */
export function moltenvkLicence(dylib) {
  for (let dir = path.dirname(path.resolve(dylib)), up = 0; up < 6; dir = path.dirname(dir), up++) {
    const file = path.join(dir, 'LICENSE');
    if (fs.existsSync(file) && fs.readFileSync(file, 'utf8').includes('Apache License')) return file;
  }
  throw new Error(`no LICENSE of MoltenVK in the folders above ${dylib}: unpack its whole archive`);
}

const run = (command, args) => execFileSync(command, args, { stdio: ['ignore', 'ignore', 'inherit'] });

function icns(work, file) {
  const set = path.join(work, 'icon.iconset');
  fs.mkdirSync(set);
  const png = path.join(ROOT, 'build', 'icon.png');
  for (const size of [16, 32, 128, 256, 512]) {
    run('sips', ['-z', `${size}`, `${size}`, png, '--out', path.join(set, `icon_${size}x${size}.png`)]);
    // the picture is 512 wide: a bigger one would only be blurred
    if (size < 512) run('sips', ['-z', `${size * 2}`, `${size * 2}`, png, '--out', path.join(set, `icon_${size}x${size}@2x.png`)]);
  }
  run('iconutil', ['-c', 'icns', '-o', file, set]);
}

function bundle({ app, exe, moltenvk, thin, arch, plist, work }) {
  const contents = path.join(app, 'Contents');
  for (const dir of ['MacOS', 'Frameworks', 'Resources']) fs.mkdirSync(path.join(contents, dir), { recursive: true });
  fs.writeFileSync(path.join(contents, 'Info.plist'), plist);
  const program = path.join(contents, 'MacOS', PRODUCT);
  fs.copyFileSync(exe, program);
  fs.chmodSync(program, 0o755);
  const library = path.join(contents, 'Frameworks', 'libMoltenVK.dylib');
  // MoltenVK comes for both processors in one file, and a Mac needs half of it
  if (thin) run('lipo', [moltenvk, '-thin', arch === 'x64' ? 'x86_64' : arch, '-output', library]);
  else fs.copyFileSync(moltenvk, library);
  fs.chmodSync(library, 0o755);
  const resources = path.join(contents, 'Resources');
  for (const name of ['LICENSE', 'NOTICE']) fs.copyFileSync(path.join(ROOT, name), path.join(resources, name));
  fs.writeFileSync(path.join(resources, LICENCES), licencesOf([arch === 'x64' ? 'x86_64-apple-darwin' : 'aarch64-apple-darwin']));
  fs.copyFileSync(moltenvkLicence(moltenvk), path.join(resources, 'MoltenVK-LICENSE'));
  icns(work, path.join(resources, 'icon.icns'));
  // the inside first: the bundle's signature covers it
  for (const target of [library, app]) run('codesign', ['--force', '--sign', '-', target]);
  run('codesign', ['--verify', '--deep', '--strict', app]);
}

function image(app, work, dmg) {
  const folder = path.join(work, 'image');
  fs.mkdirSync(folder);
  run('ditto', [app, path.join(folder, path.basename(app))]);
  fs.symlinkSync('/Applications', path.join(folder, 'Applications'));
  for (let left = 3; ; left--) {
    try {
      run('hdiutil', ['create', '-volname', PRODUCT, '-srcfolder', folder, '-fs', 'HFS+', '-format', 'UDZO', '-ov', dmg]);
      return;
    } catch (e) {
      // "Resource busy": Spotlight looks into the image while it is being made
      if (left === 1) throw e;
      run('sleep', ['5']);
    }
  }
}

function main() {
  const { values } = parseArgs({
    options: { exe: { type: 'string' }, moltenvk: { type: 'string' }, arch: { type: 'string' }, version: { type: 'string' }, out: { type: 'string', default: 'dist' } },
  });
  const { exe, moltenvk, arch } = values;
  if (!exe || !moltenvk || !['arm64', 'x64'].includes(arch)) {
    throw new Error('usage: node gpui/tools/package-mac.mjs --exe <mm-gpui> --moltenvk <libMoltenVK.dylib> --arch arm64|x64 [--version x.y.z] [--out dist]');
  }
  if (process.platform !== 'darwin') throw new Error('the .dmg is made on macOS only');
  const plist = fillPlist(fs.readFileSync(PLIST, 'utf8'), releaseVersion(values.version));
  const minimum = minimumSystem(plist);
  checkMac(path.basename(exe), fs.readFileSync(exe), arch, minimum);
  const thin = checkMac(path.basename(moltenvk), fs.readFileSync(moltenvk), arch, minimum) > 1;

  const out = path.resolve(values.out);
  const dmg = path.join(out, dmgName(arch));
  const app = path.join(out, `mac-${arch}`, `${PRODUCT}.app`);
  // a failed build must not leave an earlier run's image to be published as this one
  for (const old of [dmg, path.dirname(app)]) fs.rmSync(old, { recursive: true, force: true });
  fs.mkdirSync(path.dirname(app), { recursive: true });
  const work = fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-package-'));
  try {
    bundle({ app, exe, moltenvk, thin, arch, plist, work });
    image(app, work, dmg);
  } finally {
    fs.rmSync(work, { recursive: true, force: true });
  }
  console.log(dmg, fs.statSync(dmg).size);
}

runAsScript(import.meta.url, main);
