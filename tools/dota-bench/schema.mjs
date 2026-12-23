/**
 * An item table for the bench (--schema): the game reads scripts/items/items_game.txt only
 * through the folder the app's search-path patch registers (patcher.rs), never from the
 * language folder where the bench puts a mod. So a build that changes the table (an unusual
 * effect, another item's effect worn on the pick) is tried by putting the table where the app
 * deploys it, game/dota_mods/pak01_dir.vpk, for the run, and putting back what was there.
 *
 * It needs the patch in and signed, which is the app with safe mode off; the bench does not
 * patch the game itself.
 */
import fs from 'node:fs';
import path from 'node:path';
import { mmCi } from '../lib/mm-ci.mjs';
import { vpk } from '../../gpui/tools/lib/e2e-sandbox.mjs';

const TABLE = 'scripts/items/items_game.txt';

/**
 * The pak the table goes in: a VPK as given, or a text table packed as the one file the app's
 * deploy writes.
 */
export function schemaPak(file) {
  const data = fs.readFileSync(file);
  if (data.readUInt32LE(0) === 0x55aa1234) return data;
  if (!/"items_game"/.test(data.subarray(0, 4096).toString('latin1'))) throw new Error(`bench: ${file} is neither a VPK nor an items_game.txt`);
  return vpk({ [TABLE]: data });
}

/** A rename that answers whether there was anything to rename. */
function moveIfThere(from, to) {
  try {
    fs.renameSync(from, to);
    return true;
  } catch (err) {
    if (err.code === 'ENOENT') return false;
    throw err;
  }
}

/**
 * The table into the game for the run. Answers how to put back what was there: the app's own
 * deployed table, or nothing.
 * @param heal the owner turned safe mode off (settings.schemaPatch) and where the app keeps its
 *   backups of the patched files: a patch a Dota update unsigned or outdated is applied again,
 *   as the app does on its next start (schema_service.rs); without it the bench refuses
 * @param {string} file
 * @param {string} game
 * @param {{ backupDir: string } | null} [heal]
 */
export async function placeSchema(file, game, heal = null) {
  const st = mmCi(['patch-state', game, ...(heal ? [heal.backupDir] : [])]);
  if (!st.patched || (st.signable && !st.signed)) {
    throw new Error('bench: --schema needs the search-path patch in the game: turn safe mode off in the app once, then run the bench again');
  }
  const pak = schemaPak(file);
  const dir = path.join(game, st.folder);
  const dest = path.join(dir, 'pak01_dir.vpk');
  const keep = `${dest}.bench-kept`;
  fs.mkdirSync(dir, { recursive: true });
  // Moved, not asked about first: the rename says whether the file was there, so nothing can come
  // or go between a check and the move. A kept one from a run that died is the app's: it goes
  // back before this run takes its place.
  moveIfThere(keep, dest);
  const had = moveIfThere(dest, keep);
  fs.writeFileSync(dest, pak, { flag: 'wx' });
  return () => {
    fs.rmSync(dest, { force: true });
    if (had) fs.renameSync(keep, dest);
  };
}
