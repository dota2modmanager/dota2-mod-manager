/* Console variables the game reads at start from the ConVars block of gameinfo.gi: two switches in
 * Settings, one forcing Dota Plus on the client and one unlocking every chat emoticon.
 *
 * The lines go into the game's own gameinfo.gi, each ending in the marker the search-path patch uses,
 * so taking them out again is dropping every line that carries it: the file is Valve's again byte for
 * byte. A Dota update or Steam's file check puts Valve's file back, so the lines are written again at
 * every start (src/game-upkeep.ts) and whenever a switch flips. Where the game keeps a signature list
 * (Windows), it records gameinfo.gi too, so our line for the edited file goes after the DIGEST, the
 * way src/patcher.ts signs the branch file.
 *
 * Texts here are the files as latin1: one char per byte. The Tauri build's
 * crates/mm-core/src/game/gameinfo_convars.rs, ported.
 */
import fs from 'node:fs';

import { MARKER, paths, writeAtomic } from './patcher.ts';
import { withGameinfoLine } from './patcher-signatures.ts';

type Pair = readonly [string, string];

/** Dota Plus on the client: the Plus-only parts of the game shown as if subscribed. */
export const DOTA_PLUS: readonly Pair[] = [
  ['dota_force_plus', '1'],
  ['dota_override_plus_status', '1'],
  ['dota_versus_scene_featured_hero_force_plus_subscriber', '1'],
];

/** Every chat emoticon usable, not only the owned ones. */
export const EMOTICONS: readonly Pair[] = [['dota_hud_chat_enable_all_emoticons', '1']];

/** The settings that switch each group on. */
export const SETTINGS = ['forceDotaPlus', 'allEmoticons'] as const;

/** The variables the settings ask for, in a fixed order. */
export function wanted(settings: { get(key: string): unknown }): Pair[] {
  return [
    ...(settings.get('forceDotaPlus') === true ? DOTA_PLUS : []),
    ...(settings.get('allEmoticons') === true ? EMOTICONS : []),
  ];
}

/** The file without any line of ours. */
export const strip = (text: string): string => (text.match(/[^\n]*\n|[^\n]+$/g) ?? []).filter((l) => !l.includes(MARKER)).join('');

/** The index of the brace that closes the one at `open`, or -1. */
function blockEnd(text: string, open: number): number {
  let depth = 0;
  for (let i = open; i < text.length; i++) {
    if (text[i] === '{') depth++;
    else if (text[i] === '}' && --depth === 0) return i;
  }
  return -1;
}

/** Where the ConVars block's braces are, or null when the file has none. */
function convarsAt(text: string): [number, number] | null {
  const m = /^[ \t]*"?ConVars"?[ \t]*(\/\/[^\n]*)?\r?$/m.exec(text);
  if (!m) return null;
  const open = text.indexOf('{', m.index + m[0].length);
  if (open === -1) return null;
  const close = blockEnd(text, open);
  return close === -1 ? null : [open, close];
}

const escape = (s: string) => s.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');

/** Whether the block already sets `key` to `value` on a line of Valve's. */
const valveSets = (block: string, key: string, value: string) =>
  new RegExp(`^[ \\t]*"?${escape(key)}"?[ \\t]+"?${escape(value)}"?[ \\t]*(//.*)?\\r?$`, 'm').test(block);

const lineStart = (text: string, at: number) => text.lastIndexOf('\n', at - 1) + 1;

/** Valve's file (no line of ours in it) with the variables added: at the end of its ConVars block, or
 *  in a block of our own before the file's last brace when it has none. A variable Valve already sets
 *  to the same value is left to Valve's line. */
export function withConvars(base: string, convars: readonly Pair[]): string {
  const eol = base.includes('\r\n') ? '\r\n' : '\n';
  const row = (indent: string, k: string, v: string) => `${indent}"${k}"\t"${v}"\t// ${MARKER}${eol}`;
  const at = convarsAt(base);
  if (at) {
    const [open, close] = at;
    const block = base.slice(open, close);
    const start = lineStart(base, close);
    // whole lines only: a line of Valve's with the marker in it would go when ours are taken out
    if (base.slice(start, close).trim()) throw new Error('gameinfo.gi: the ConVars block closes on a line of its own content');
    const indent = `${base.slice(start, close)}\t`;
    const rows = convars.filter(([k, v]) => !valveSets(block, k, v)).map(([k, v]) => row(indent, k, v)).join('');
    return base.slice(0, start) + rows + base.slice(start);
  }
  const last = base.lastIndexOf('}');
  if (last === -1) throw new Error('gameinfo.gi: no closing brace');
  const start = lineStart(base, last);
  if (base.slice(start, last).trim()) throw new Error('gameinfo.gi: the last brace shares its line');
  const rows = convars.map(([k, v]) => row('\t\t', k, v)).join('');
  return `${base.slice(0, start)}\tConVars\t// ${MARKER}${eol}\t{\t// ${MARKER}${eol}${rows}\t}\t// ${MARKER}${eol}${base.slice(start)}`;
}

/** What gameinfo.gi should read with these variables in it. */
export function target(text: string, convars: readonly Pair[]): string {
  const base = strip(text);
  return convars.length ? withConvars(base, convars) : base;
}

/** Bring the game's gameinfo.gi, and its signature list where there is one, to what the settings ask
 *  for. Writes nothing when both already agree. Answers whether a file was written. */
export function sync(game: string, convars: readonly Pair[]): boolean {
  const p = paths(game);
  if (!fs.existsSync(p.gameinfo)) return false;
  const text = fs.readFileSync(p.gameinfo, 'latin1');
  const want = target(text, convars);
  let wrote = false;
  if (want !== text) {
    writeAtomic(p.gameinfo, Buffer.from(want, 'latin1'));
    wrote = true;
  }
  if (fs.existsSync(p.signatures)) {
    const sig = fs.readFileSync(p.signatures, 'latin1');
    const next = withGameinfoLine(sig, want.includes(MARKER) ? Buffer.from(want, 'latin1') : null);
    if (next !== sig) {
      writeAtomic(p.signatures, Buffer.from(next, 'latin1'));
      wrote = true;
    }
  }
  return wrote;
}

/** At start and when a switch flips: the settings' variables written, a line to the log when anything
 *  changed. With every mod switched off (`modsOff`) the file is Valve's whatever the settings say, and
 *  they are kept for when the mods are back. No game path, nothing to do. */
export function reconcile(game: string | null | undefined, settings: { get(key: string): unknown }, log: (msg: string) => void, modsOff: () => boolean = () => false): void {
  if (!game) return;
  const convars = modsOff() ? [] : wanted(settings);
  if (sync(game, convars)) log(convars.length ? `gameinfo convars: ${convars.map(([k]) => k).join(', ')}` : 'gameinfo convars: taken out');
}
