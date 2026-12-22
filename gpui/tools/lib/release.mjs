// What the three package-*.mjs share: where the repository is, the version they are asked for, and
// the update file electron-updater reads.
import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

export const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..', '..');
export const PRODUCT = 'Dota 2 Mod Manager';

export const readPackage = () => JSON.parse(fs.readFileSync(path.join(ROOT, 'package.json'), 'utf8'));

/** The version asked for, or package.json's: x.y.z or x.y.z-beta.n, with a tag's v taken off. */
export function releaseVersion(asked) {
  const version = (asked || readPackage().version).replace(/^v/, '');
  if (!/^\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?$/.test(version)) throw new Error(`bad version "${version}": x.y.z or x.y.z-beta.n`);
  return version;
}

/**
 * latest.yml and latest-linux.yml as electron-builder writes them. `path` and the outer `sha512`
 * repeat the first file: older electron-updaters read those, and tools/gen-aur.js does. electron-updater
 * refuses a file without its sha512 and a version that is not semver, and compares the size with what
 * it downloaded.
 */
export function updateYml({ version, files, date }) {
  const listed = files.map(({ file, bytes }) => ({ file, size: bytes.length, sha512: crypto.createHash('sha512').update(bytes).digest('base64') }));
  return [
    `version: ${version}`,
    'files:',
    ...listed.flatMap(({ file, size, sha512 }) => [`  - url: ${file}`, `    sha512: ${sha512}`, `    size: ${size}`]),
    `path: ${listed[0].file}`,
    `sha512: ${listed[0].sha512}`,
    `releaseDate: '${date.toISOString()}'`,
    '',
  ].join('\n');
}

/** Run `main` when the module at `url` is the script node was started with, and not an import. */
export function runAsScript(url, main) {
  if (!process.argv[1] || path.resolve(process.argv[1]) !== fileURLToPath(url)) return;
  try {
    main();
  } catch (e) {
    console.error(e.message);
    process.exit(1);
  }
}
