#!/usr/bin/env node
/*
 * What the released program is made of: the crates linked into mm-gpui on each system it ships for,
 * at the versions gpui/Cargo.lock pins, as a CycloneDX 1.5 document (dota2-mod-manager.cdx.json on the
 * release).
 *
 * Left out is what only builds it: build and test dependencies, macros that run inside the compiler,
 * and whatever only those bring. A crate of one system carries that system in its properties, so a
 * finding in it can be read as "Windows only".
 *
 * Usage: node gpui/tools/sbom.mjs [--out <file>] [--target <triple>]...
 */
import { execFileSync } from 'node:child_process';
import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { parseArgs } from 'node:util';
import { ROOT, readPackage, runAsScript } from './lib/release.mjs';

const GPUI = path.join(ROOT, 'gpui');
const PROGRAM = 'mm-gpui';
/** What release.yml builds for. */
export const TARGETS = ['x86_64-pc-windows-msvc', 'x86_64-unknown-linux-gnu', 'aarch64-apple-darwin', 'x86_64-apple-darwin'];

/** The checksum of each registry package in Cargo.lock, by "name@version". */
export function lockChecksums(text) {
  const sums = new Map();
  for (const block of text.replace(/\r\n/g, '\n').split('[[package]]').slice(1)) {
    const field = (name) => new RegExp(`^${name} = "([^"]+)"$`, 'm').exec(block)?.[1];
    if (field('checksum')) sums.set(`${field('name')}@${field('version')}`, field('checksum'));
  }
  return sums;
}

/** The packages linked into the program, out of one target's `cargo metadata`: each with the ids it links. */
export function linked(metadata) {
  const packages = new Map(metadata.packages.map((p) => [p.id, p]));
  const nodes = new Map(metadata.resolve.nodes.map((n) => [n.id, n]));
  const root = metadata.packages.find((p) => p.name === PROGRAM && metadata.workspace_members.includes(p.id));
  if (!root) throw new Error(`cargo metadata names no ${PROGRAM}`);
  const ships = (dep) => dep.dep_kinds.some((k) => k.kind === null)
    && !packages.get(dep.pkg).targets.some((t) => t.kind.includes('proc-macro'));
  const found = new Map();
  for (const queue = [root.id]; queue.length;) {
    const id = queue.pop();
    if (found.has(id)) continue;
    const deps = nodes.get(id).deps.filter(ships).map((d) => d.pkg);
    found.set(id, { pkg: packages.get(id), deps, root: id === root.id });
    queue.push(...deps);
  }
  return found;
}

const refOf = (pkg) => `${pkg.name}@${pkg.version}`;

/** One component of the document; a crate of this repository has no address on crates.io. */
function component(pkg, targets, sums) {
  const sum = sums.get(refOf(pkg));
  return {
    type: 'library',
    'bom-ref': refOf(pkg),
    name: pkg.name,
    version: pkg.version,
    scope: 'required',
    ...(sum ? { hashes: [{ alg: 'SHA-256', content: sum }] } : {}),
    // crates older than SPDX expressions wrote "MIT/Apache-2.0"
    ...(pkg.license ? { licenses: [{ expression: pkg.license.replace(/\s*\/\s*/g, ' OR ') }] } : {}),
    ...(pkg.source ? { purl: `pkg:cargo/${pkg.name}@${pkg.version}` } : {}),
    ...(pkg.repository ? { externalReferences: [{ type: 'vcs', url: pkg.repository }] } : {}),
    properties: targets.map((value) => ({ name: 'd2mm:target', value })),
  };
}

/**
 * The document. `perTarget` is [target, its cargo metadata] for each system.
 * GitHub's attest action takes a CycloneDX document only with a serial number in it.
 */
export function sbom({ perTarget, sums, pkg, date = new Date(), serial = crypto.randomUUID() }) {
  const seen = new Map();
  const app = `${pkg.name}@${pkg.version}`;
  const links = new Map([[app, new Set()]]);
  for (const [target, metadata] of perTarget) {
    const found = linked(metadata);
    for (const { pkg: crate, deps, root } of found.values()) {
      // the program's own crate is the document's subject, under the name and version it is released by
      const ref = root ? app : refOf(crate);
      if (!links.has(ref)) links.set(ref, new Set());
      for (const id of deps) links.get(ref).add(refOf(found.get(id).pkg));
      if (root) continue;
      if (!seen.has(ref)) seen.set(ref, { crate, targets: [] });
      seen.get(ref).targets.push(target);
    }
  }
  const byName = (a, b) => (a < b ? -1 : 1);
  return {
    $schema: 'http://cyclonedx.org/schema/bom-1.5.schema.json',
    bomFormat: 'CycloneDX',
    specVersion: '1.5',
    serialNumber: `urn:uuid:${serial}`,
    version: 1,
    metadata: {
      timestamp: date.toISOString(),
      component: {
        type: 'application',
        'bom-ref': app,
        name: pkg.name,
        version: pkg.version,
        description: pkg.description,
        licenses: [{ expression: pkg.license }],
        externalReferences: [{ type: 'website', url: pkg.homepage }],
      },
    },
    components: [...seen.keys()].sort(byName).map((ref) => component(seen.get(ref).crate, seen.get(ref).targets, sums)),
    dependencies: [...links.keys()].sort(byName).map((ref) => ({ ref, dependsOn: [...links.get(ref)].sort(byName) })),
  };
}

/** `cargo metadata` as one system sees it; it fetches the source of a crate that is not here yet. */
export const cargoMetadata = (target) => JSON.parse(execFileSync(
  'cargo', ['metadata', '--locked', '--format-version', '1', '--filter-platform', target],
  { cwd: GPUI, encoding: 'utf8', maxBuffer: 1 << 28, stdio: ['ignore', 'pipe', 'inherit'] },
));

function main() {
  const { values } = parseArgs({ options: { out: { type: 'string' }, target: { type: 'string', multiple: true, default: TARGETS } } });
  const perTarget = values.target.map((target) => [target, cargoMetadata(target)]);
  const sums = lockChecksums(fs.readFileSync(path.join(GPUI, 'Cargo.lock'), 'utf8'));
  const doc = sbom({ perTarget, sums, pkg: readPackage() });
  const text = `${JSON.stringify(doc, null, 2)}\n`;
  if (values.out) fs.writeFileSync(values.out, text);
  else process.stdout.write(text);
  console.error(`${doc.components.length} crates in ${PROGRAM} for ${values.target.join(', ')}`);
}

runAsScript(import.meta.url, main);
