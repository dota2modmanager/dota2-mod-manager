/**
 * A set of picks built as the app builds them (src/schema-service.ts refreshSteps), into a folder of
 * the audit's own: never the game's. The same code runs: the table build of every pick
 * (src/schema-build.ts), then for each mode the pak the game would get:
 *   files  the default, "safe mode": the picks' pak in the language folder (src/item-files.ts);
 *   table  the item table on: its pak, every pick's files ahead of the arcana bases' (src/schema.ts deploySteps).
 * Each pak is written to `<dir>/<mode>/pak01_dir.vpk` and read back from there, so what is checked is
 * what a pak of the build holds. The settings that add more (the stock look, pedestals, everybody's
 * look) are left at their defaults, off.
 */
import fs from 'node:fs';
import path from 'node:path';
import { createTableBuild } from '../../src/schema-build.ts';
import { itemFilesSteps } from '../../src/item-files.ts';
import { buildVpk, entryAt, entryPath, openVpkIndex } from '../../src/vpk.ts';
import { drain } from '../../src/steps.ts';

/** The files under a folder, as paths relative to it with forward slashes. */
function walk(root, rel = '') {
  return fs.readdirSync(path.join(root, rel), { withFileTypes: true })
    .flatMap((e) => (e.isDirectory() ? walk(root, path.posix.join(rel, e.name)) : [path.posix.join(rel, e.name)]));
}

/**
 * The arcana bases from a checkout of their repository (hero-base-fixes/src), as the app's store
 * gives them (src/arcana-base-store.ts entries): each base's files at the paths of its folder.
 */
export function folderBases(dir) {
  const cache = new Map();
  const entries = (id) => {
    if (!cache.has(id)) {
      const at = path.join(dir, id);
      cache.set(id, fs.existsSync(at) ? walk(at).map((rel) => entryAt(rel, fs.readFileSync(path.join(at, rel)))) : null);
    }
    return cache.get(id);
  };
  return {
    entries,
    want: async () => false,
    /** the compiled paths a base has files at, lowercased; null when its folder is not there */
    paths: (id) => { const e = entries(id); return e ? new Set(e.map((x) => entryPath(x).toLowerCase())) : null; },
  };
}

/** The table's pak as deploySteps lays it: the first file of a path wins, every pick's ahead of the bases'. */
export function tableEntries(list, beneath) {
  const seen = new Map();
  for (const assets of [...list.map((p) => p.assets || []), beneath]) {
    for (const e of assets) { const key = entryPath(e).toLowerCase(); if (!seen.has(key)) seen.set(key, e); }
  }
  return [...seen.values()];
}

/**
 * A builder kept across picks, as the app keeps one: a pick built once is built once.
 * @param {{ game: string, text: string, bases: object, dir: string, keep?: boolean }} o
 */
export function createAuditBuild({ game, text, bases, dir, keep = false }) {
  let records = [];
  let logs = [];
  const table = createTableBuild({ library: { list: () => records }, bases, log: (m) => logs.push(m) });
  return {
    /**
     * The picks built, and for each mode the pak read back from the audit's folder.
     * @param {object[]} recs  library records
     * @param {string[]} modes  'files', 'table'
     * @param {string} name  a folder name for this build's paks, kept when `keep` is set
     */
    build(recs, modes, name) {
      records = recs;
      logs = [];
      const built = drain(table.buildSteps(text, game));
      const out = { list: built.list, beneath: built.beneath, logs, modes: {} };
      for (const mode of modes) {
        let entries, left = [];
        if (mode === 'files') ({ entries, left } = drain(itemFilesSteps(built.list, built.beneath, game, built.filesShared)));
        else entries = tableEntries(built.list, built.beneath);
        const at = path.join(dir, keep ? name.replace(/[^\w.+-]+/g, '_') : '', mode);
        fs.mkdirSync(at, { recursive: true });
        const file = path.join(at, 'pak01_dir.vpk');
        fs.writeFileSync(file, buildVpk(entries));
        out.modes[mode] = { pak: openVpkIndex(file), left, file };
      }
      return out;
    },
  };
}
