/* The particle functions the current game still has (report M8M75J; main's #1064). A compiled
 * particle instantiates its initializers, operators and renderers by class name; a patch can take
 * a class away (C_INIT_RandomLifeTime was one), and a particle that still names it stays invisible
 * or crashes the game that loads it. The class names in the game's own particles say what is still
 * there: an enabled mod whose particles name one outside that set is marked (`staleParticles` on
 * its record: the file and the classes) and named in the log. Nothing is written into the game and
 * nothing is switched off. The app's own generated paks are left out: their generators build them.
 */
import fs from 'node:fs';
import path from 'node:path';

import { readKv3, type Kv3Node } from './kv3.ts';
import { resourceBlock } from './resource.ts';
import { sharedVpkIndexSteps } from './vpk-shared.ts';
import { openVpkIndex } from './vpk-read.ts';
import { gameStamp } from './patch-watch.ts';
import { PAUSE, drain, runSteps } from './steps.ts';
import { errorText } from './error-text.ts';
import type { Library } from './library.ts';
import type { LibRecord } from './types.ts';

/** The factory lists of a compiled particle: each item names the class it instantiates. */
const LISTS = ['m_Renderers', 'm_Operators', 'm_Initializers', 'm_Emitters', 'm_ForceGenerators', 'm_Constraints', 'm_PreEmissionOperators'];

/** A scan that read fewer of the game's own particles than this is not trusted: an empty or
 *  mid-update pak01 would flag every mod against a partial set, and the next pass looks again. */
export const MIN_VANILLA = 1000;

/** How many particles are read between two pauses, so the window keeps drawing. */
const PER_STEP = 200;

const isParticle = (p: string) => p.toLowerCase().endsWith('.vpcf_c');

/** What a mod's particle names that the game no longer has. */
export type StaleParticle = { file: string; classes: string[] };

/**
 * The class names a compiled particle's functions instantiate, each once, list by list; null
 * when the bytes are not a particle the readers know.
 * @param file the compiled particle's bytes
 */
export function classesIn(file: Buffer): string[] | null {
  let root: Kv3Node;
  try { root = readKv3(resourceBlock(file, 'DATA').data).root; } catch { return null; }
  if (root.kind !== 'object') return null;
  const out: string[] = [];
  for (const list of LISTS) {
    const n = root.members.get(list);
    for (const f of n?.kind === 'array' ? n.items : []) {
      const c = f.kind === 'object' ? f.members.get('_class') : undefined;
      if (c?.kind === 'string' && !out.includes(c.value)) out.push(c.value);
    }
  }
  return out;
}

/** The game's own particles' classes, and how many particles read, a few hundred at a time. */
function* scanVanilla(game: string): Generator<typeof PAUSE, { classes: Set<string>; read: number }> {
  const ix = yield* sharedVpkIndexSteps(path.join(game, 'dota', 'pak01_dir.vpk'));
  const classes = new Set<string>();
  let read = 0;
  let since = 0;
  for (const p of ix.paths()) {
    const low = p.toLowerCase();
    if (!low.startsWith('particles/') || !low.endsWith('.vpcf_c')) continue;
    const found = classesIn(ix.read(p) ?? Buffer.alloc(0));
    if (found) { read++; for (const c of found) classes.add(c); }
    if (++since >= PER_STEP) { since = 0; yield PAUSE; }
  }
  return { classes, read };
}

/**
 * By record id, each enabled mod the player put on whose compiled particles name a class the game
 * no longer has: the file and the classes. The app's own generated paks are left out.
 * @param records the library's records
 * @param lang the language folder the mods are in
 * @param known the classes the game's own particles use
 */
export function flagRecords(records: readonly LibRecord[], lang: string, known: ReadonlySet<string>): Map<string, StaleParticle[]> {
  return drain(flagRecordsSteps(records, lang, known));
}

/** flagRecords, a few hundred particles at a time. */
function* flagRecordsSteps(records: readonly LibRecord[], lang: string, known: ReadonlySet<string>): Generator<typeof PAUSE, Map<string, StaleParticle[]>> {
  const out = new Map<string, StaleParticle[]>();
  let since = 0;
  for (const rec of records) {
    if (rec.enabled === false || rec.generated) continue;
    const found: StaleParticle[] = [];
    for (const f of rec.files || []) {
      if (f.root !== 'lang' || !/_dir\.vpk$/i.test(f.relPath)) continue;
      let ix;
      try { ix = openVpkIndex(path.join(lang, f.relPath)); } catch { continue; }
      for (const p of ix.paths()) {
        if (!isParticle(p)) continue;
        const data = ix.read(p);
        const all = data && classesIn(data);
        const gone = all ? all.filter((c) => !known.has(c)) : [];
        if (gone.length) found.push({ file: p, classes: gone });
        if (++since >= PER_STEP) { since = 0; yield PAUSE; }
      }
    }
    if (found.length) out.set(rec.id, found);
  }
  return out;
}

/**
 * The library's marks brought in step with what was found: a flagged record carries its files and
 * classes, a clean one loses the mark. The names of the newly flagged, for the log.
 * @param library the library the marks are kept in
 * @param flags what flagRecords found
 */
export function markStale(library: Pick<Library, 'list' | 'update'>, flags: ReadonlyMap<string, StaleParticle[]>): string[] {
  const newly: string[] = [];
  for (const rec of [...library.list()]) {
    const had = rec.staleParticles as StaleParticle[] | undefined;
    const f = flags.get(rec.id);
    if (f) {
      if (had && JSON.stringify(had) === JSON.stringify(f)) continue;
      library.update(rec.id, { staleParticles: f });
      if (!had) newly.push(rec.name || rec.id);
    } else if (had) {
      library.update(rec.id, { staleParticles: undefined });
    }
  }
  return newly;
}

/**
 * The check over the game, the library and a cache of the game's classes per build: the scan reads
 * every particle the game has, so it runs once per patch.
 */
export function createParticleCheck({ gamePath, langFolder, library, storeFile, masterIsOff = () => false, log = () => {} }: {
  gamePath: () => string | null;
  langFolder: () => string;
  library: Pick<Library, 'list' | 'update'>;
  /** particle-classes.json in the user data folder */
  storeFile: string;
  /** the mods-off switch: with every mod off there is nothing to mark */
  masterIsOff?: () => boolean;
  log?: (msg: string) => void;
}) {
  let running: Promise<void> | null = null;

  function cached(build: string): Set<string> | null {
    try {
      const s = JSON.parse(fs.readFileSync(storeFile, 'utf8')) as { build?: unknown; classes?: unknown };
      return s.build === build && Array.isArray(s.classes) ? new Set(s.classes.map(String)) : null;
    } catch { return null; }
  }

  /** The classes the current build has; null with no game to read or a scan not trusted. */
  async function known(): Promise<Set<string> | null> {
    const game = gamePath();
    const build = game ? gameStamp(game) : null;
    if (!game || !build) return null;
    const have = cached(build);
    if (have) return have;
    const { classes, read } = await runSteps(scanVanilla(game));
    if (read < MIN_VANILLA) return null;
    try {
      fs.mkdirSync(path.dirname(storeFile), { recursive: true });
      fs.writeFileSync(storeFile, JSON.stringify({ build, classes: [...classes].sort() }, null, 1));
    } catch { /* next time, if it does not go now */ }
    return classes;
  }

  /** Scan and mark, in the background; a second call while one runs waits for that one. */
  function run(): Promise<void> {
    running ??= (async () => {
      try {
        if (masterIsOff()) return;
        const set = await known();
        if (!set) return;
        const flags = await runSteps(flagRecordsSteps([...library.list()], langFolder(), set));
        for (const name of markStale(library, flags)) log(`particle check: ${name} names a function this game no longer has; it is marked`);
      } catch (err) {
        log(`particle check skipped: ${errorText(err)}`);
      } finally {
        running = null;
      }
    })();
    return running;
  }

  return { known, run };
}
