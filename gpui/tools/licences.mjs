#!/usr/bin/env node
/*
 * The licences of the Rust crates linked into the program, each with its text: THIRD-PARTY-LICENSES.txt
 * in every package, and on the release for the portable copy, which is a single file.
 *
 * The crates are the SBOM's (sbom.mjs), and the texts are the files the crates themselves carry. A crate
 * that names its licence and carries no text gets the standard one from licences/; one whose licence
 * is not there stops the packing, since its terms would go out missing.
 *
 * Usage: node gpui/tools/licences.mjs [--out <file>] [--target <triple>]...
 */
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { parseArgs } from 'node:util';
import { runAsScript } from './lib/release.mjs';
import { TARGETS, cargoMetadata, linked } from './sbom.mjs';

export const FILE = 'THIRD-PARTY-LICENSES.txt';

const STANDARD = path.join(path.dirname(fileURLToPath(import.meta.url)), 'licences');
const TEXT_NAME = /^(licen[cs]es?|copying|copyright|unlicense|notice)([-_.].*)?$/i;
const RULE = '='.repeat(80);

const read = (file) => fs.readFileSync(file, 'utf8').replace(/^\uFEFF/, '').replace(/\r\n?/g, '\n').trim();
const standard = (name) => read(path.join(STANDARD, `${name}.txt`));

/** The licence files in a crate's folder, and the one its manifest names. */
function carried(pkg) {
  const dir = path.dirname(pkg.manifest_path);
  const files = fs.readdirSync(dir, { withFileTypes: true })
    .filter((f) => f.isFile() && TEXT_NAME.test(f.name)).map((f) => path.join(dir, f.name));
  if (pkg.license_file) files.push(path.resolve(dir, pkg.license_file));
  return [...new Set(files)].sort().map(read).filter(Boolean);
}

/** The standard text of a crate that carries none. Only a choice ("OR") may be answered with one licence. */
function byName(pkg) {
  const choices = (pkg.license ?? '').split(/\s+OR\s+|\s*\/\s*/);
  if (choices.includes('Apache-2.0')) return standard('Apache-2.0');
  if (choices.includes('MIT')) {
    const holders = pkg.authors?.length ? pkg.authors.map((a) => a.replace(/\s*<[^>]*>/, '')).join(', ') : `the ${pkg.name} authors`;
    return `MIT License\n\nCopyright (c) ${holders}\n\n${standard('MIT')}`;
  }
  throw new Error(`${pkg.name} ${pkg.version} (${pkg.license ?? 'no licence named'}) carries no licence text: add how to answer it to gpui/tools/licences.mjs`);
}

/** The document over `packages`, cargo metadata's. A text many crates share is printed once, under all of them. */
export function licencesText(packages) {
  const under = new Map();
  const crates = new Map(packages.filter((p) => p.source).map((p) => [`${p.name} ${p.version}`, p]));
  for (const key of [...crates.keys()].sort()) {
    const pkg = crates.get(key);
    const own = carried(pkg);
    for (const text of own.length ? own : [byName(pkg)]) {
      if (!under.has(text)) under.set(text, []);
      under.get(text).push(pkg);
    }
  }
  const line = (p) => `  ${p.name} ${p.version} (${p.license ?? 'see below'})  https://crates.io/crates/${p.name}/${p.version}`;
  return [
    'Dota 2 Mod Manager is built from the Rust crates below, each under its own licence.',
    'The source of each is at its address. The program itself is under the GPL-3.0-or-later (LICENSE).',
    ...[...under].map(([text, of]) => `\n${RULE}\n${of.map(line).join('\n')}\n${RULE}\n\n${text}`),
    '',
  ].join('\n');
}

/** The document for the systems named by their Rust targets. */
export const licencesOf = (targets) => licencesText(targets.flatMap((t) => [...linked(cargoMetadata(t)).values()].map((c) => c.pkg)));

function main() {
  const { values } = parseArgs({ options: { out: { type: 'string' }, target: { type: 'string', multiple: true, default: TARGETS } } });
  const text = licencesOf(values.target);
  if (values.out) fs.writeFileSync(values.out, text);
  else process.stdout.write(text);
}

runAsScript(import.meta.url, main);
