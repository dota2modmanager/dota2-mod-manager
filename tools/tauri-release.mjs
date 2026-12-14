#!/usr/bin/env node
/*
 * The way over from the Rust build (4.0 to 4.15), which updates through tauri-plugin-updater.
 *
 * Those copies read latest.json (beta.json for the testers) beside the release: one entry per
 * platform, each with the file's address and its minisign signature, made with the project's
 * Tauri key (the TAURI_SIGNING_PRIVATE_KEY secret, `tauri signer sign`). A copy installs a file
 * only when the signature checks out against the public key built into it, PUBKEY below. So this
 * build's own files, signed the same way, are what those copies install as their next version:
 * the Setup.exe on Windows (any NSIS exe will do; it is started with /P /UPDATE, which this
 * installer ignores), the AppImage over the AppImage, and the .deb and .rpm over the packages of
 * the same name (package.json build.deb/rpm packageName). From then on electron-updater and
 * latest.yml take over, as before 4.0.
 *
 * Usage:
 *   node tools/tauri-release.mjs verify <file>...                    each <file>.sig checked against PUBKEY
 *   node tools/tauri-release.mjs feeds <dir> <version> [notes.md]    latest.json and beta.json from the .sig files in <dir>
 */
import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

export const REPO = 'dota2modmanager/dota2-mod-manager';
export const SETUP = 'Dota-2-Mod-Manager-Setup.exe';
export const APPIMAGE = 'Dota-2-Mod-Manager.AppImage';
export const DEB = 'Dota-2-Mod-Manager-amd64.deb';
export const RPM = 'Dota-2-Mod-Manager-x86_64.rpm';

/** The public half of the Tauri key, as main's src-tauri/tauri.conf.json plugins.updater.pubkey has it. */
export const PUBKEY = 'dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IEVGMEE2MUM0M0JBRjI1NEUKUldST0phODd4R0VLN3lRVWZGdWs2QlE5WUlGNVl3N015dnZDYzVXTlc4UVdTL2pkbnlPcCsrckUK';

/**
 * tauri-plugin-updater's names for what a release carries. The plugin looks for
 * `{os}-{arch}-{bundle}` first and `{os}-{arch}` after it, so an installed .deb has to find its own
 * entry: given the AppImage it refuses the file as not a .deb, and never updates.
 */
const PLATFORMS = { [SETUP]: 'windows-x86_64', [APPIMAGE]: 'linux-x86_64', [DEB]: 'linux-x86_64-deb', [RPM]: 'linux-x86_64-rpm' };

/** The download address of a file attached to release `version` (no leading v). */
export const releaseUrl = (version, file) => `https://github.com/${REPO}/releases/download/v${version}/${file}`;

/**
 * tauri-plugin-updater's feed: every platform whose signature is here, pointing at its file.
 * @param {{version: string, notes?: string, date?: string, signatures: Record<string, string>, url: (file: string) => string}} o
 *   signatures by release file name (the .sig file's text)
 */
export function tauriFeed({ version, notes = '', date = new Date().toISOString(), signatures, url }) {
  const platforms = {};
  for (const [file, platform] of Object.entries(PLATFORMS)) {
    const signature = signatures[file];
    if (signature) platforms[platform] = { signature: signature.trim(), url: url(file) };
  }
  if (!Object.keys(platforms).length) throw new Error('no signature for any platform: was TAURI_SIGNING_PRIVATE_KEY set for the build?');
  return `${JSON.stringify({ version, notes, pub_date: date, platforms }, null, 2)}\n`;
}

/** A minisign key or signature as Tauri stores it: base64 of the text, whose second line is base64 again. */
const minisignLine = (b64, n) => Buffer.from(Buffer.from(String(b64).trim(), 'base64').toString('utf8').split('\n')[n] || '', 'base64');

/**
 * Whether `sig` (a .sig file as `tauri signer sign` writes it) is a signature of `bytes` by the key
 * whose public half is `pubkey`. Every installed Rust copy makes this same check, so a file signed
 * with any other key would be refused by all of them: the release stops here instead.
 * @returns {string|null} what is wrong, or null
 */
export function checkSignature(pubkey, sig, bytes) {
  const pk = minisignLine(pubkey, 1);
  if (pk.length !== 42 || pk.subarray(0, 2).toString() !== 'Ed') return 'the public key is not a minisign Ed25519 key';
  const text = Buffer.from(String(sig).trim(), 'base64').toString('utf8').split('\n');
  const s = Buffer.from(text[1] || '', 'base64');
  if (s.length !== 74) return 'the signature is not a minisign signature';
  const alg = s.subarray(0, 2).toString();
  if (!s.subarray(2, 10).equals(pk.subarray(2, 10))) return 'the signature was made with another key than the one the Rust copies hold';
  const key = crypto.createPublicKey({ key: Buffer.concat([Buffer.from('302a300506032b6570032100', 'hex'), pk.subarray(10)]), format: 'der', type: 'spki' });
  // "ED" signs the BLAKE2b-512 of the file, "Ed" the file itself
  const message = alg === 'ED' ? crypto.createHash('blake2b512').update(bytes).digest() : bytes;
  if (!crypto.verify(null, message, key, s.subarray(10))) return 'the signature does not match the file';
  const trusted = (text[2] || '').replace(/^trusted comment: /, '');
  const global = Buffer.from(text[3] || '', 'base64');
  if (!crypto.verify(null, Buffer.concat([s.subarray(10), Buffer.from(trusted)]), key, global)) return "the signature's trusted comment does not match it";
  return null;
}

function verify(files) {
  for (const file of files) {
    const wrong = checkSignature(PUBKEY, fs.readFileSync(`${file}.sig`, 'utf8'), fs.readFileSync(file));
    if (wrong) throw new Error(`${path.basename(file)}: ${wrong}`);
    console.log(`${path.basename(file)}: signed with the key the Rust copies hold`);
  }
}

function feeds(dir, version, notesFile) {
  const signatures = {};
  for (const file of Object.keys(PLATFORMS)) {
    const sig = path.join(dir, `${file}.sig`);
    if (fs.existsSync(sig)) signatures[file] = fs.readFileSync(sig, 'utf8');
  }
  const notes = notesFile && fs.existsSync(notesFile) ? fs.readFileSync(notesFile, 'utf8').trim() : '';
  const text = tauriFeed({ version, notes, signatures, url: (file) => releaseUrl(version, file) });
  // a tester reads beta.json: for a beta it is the beta, for a release it moves them onto it
  for (const name of ['latest.json', 'beta.json']) fs.writeFileSync(path.join(dir, name), text);
  console.log(text);
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const [cmd, ...rest] = process.argv.slice(2);
  if (cmd === 'verify' && rest.length) {
    verify(rest);
  } else if (cmd === 'feeds' && rest[0] && /^v?\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?$/.test(String(rest[1]))) {
    feeds(rest[0], String(rest[1]).replace(/^v/, ''), rest[2]);
  } else {
    console.error('usage: node tools/tauri-release.mjs verify <file>... | feeds <dir> <version> [notes.md]');
    process.exit(1);
  }
}
