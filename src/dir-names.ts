/* A mod copied into the language folder by hand as `pakNN.vpk`, its name missing the `_dir`: the
 * game does not take it for a pak of its own, and with one in the folder Dota stopped at start on
 * "pakNN is corrupted", file after file, until each was renamed (Discord, 2026-11-22 and 24). My
 * mods listed it as a foreign mod and did nothing about it. Ported from main's #877
 * (`Installer::fix_dir_names`).
 */
import fs from 'node:fs';
import path from 'node:path';

import { MASTER_OFF } from './installer-files.ts';
import { VPK_SIGNATURE } from './vpk-read.ts';

const MISSING_DIR = /^pak(\d{2})\.vpk(\.off|\.moff)?$/i;

/** Whether a file starts as a VPK's index does. */
function isVpkIndex(abs: string): boolean {
  let fd: number | null = null;
  try {
    fd = fs.openSync(abs, 'r');
    const head = Buffer.alloc(4);
    return fs.readSync(fd, head, 0, 4, 0) === 4 && head.readUInt32LE(0) === VPK_SIGNATURE;
  } catch {
    return false;
  } finally {
    if (fd !== null) fs.closeSync(fd);
  }
}

/**
 * Every `pakNN.vpk` in the language folder (and one switched off, `.off` or `.moff`) named as the
 * game reads a pak, `pakNN_dir.vpk`: only a real VPK, and only where that name is free in every
 * state. Data volumes (`pakNN_000.vpk`) and every other name are left. The names it gave.
 * @param lang the language folder
 * @param log where each rename is told
 */
export function fixDirNames(lang: string, log: (msg: string) => void = () => {}): { from: string; to: string }[] {
  let names: string[];
  try { names = fs.readdirSync(lang); } catch { return []; }
  const taken = new Set(names.map((n) => n.toLowerCase()));
  const fixed: { from: string; to: string }[] = [];
  for (const name of names) {
    const m = name.match(MISSING_DIR);
    if (!m) continue;
    const from = path.join(lang, name);
    try { if (!fs.statSync(from).isFile()) continue; } catch { continue; }
    if (!isVpkIndex(from)) continue;
    const base = `pak${m[1]}_dir.vpk`;
    if (['', '.off', MASTER_OFF].some((s) => taken.has(`${base}${s}`))) continue;
    const off = (m[2] || '').toLowerCase();
    const to = `${base}${off}`;
    try {
      fs.renameSync(from, path.join(lang, to));
      taken.add(to);
      log(`named ${name} as the game reads a pak: ${to}`);
      fixed.push({ from: name, to });
    } catch (err) {
      log(`could not name ${name} as ${to}: ${(err as Error).message}`);
    }
  }
  return fixed;
}
