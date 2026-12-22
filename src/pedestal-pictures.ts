/* The pedestal picker's pictures (renderer/catalog/builder/PedestalPane.tsx): the window draws each
 * once out of its model (preview3d/model-thumb.ts) and hands it here, so the next time the list opens
 * with every picture at once. Kept in the app's folder under a hash of the model's path.
 *
 * From the Tauri build's crates/mm-core/src/item_builder/hero_pedestals.rs. */
import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { cleanModel } from './hero-pedestals.ts';

/** The largest picture kept: a card's is a few dozen kilobytes. */
export const PICTURE_MAX = 2 * 1024 * 1024;

/** Where a pedestal's picture is kept, or null for a path that is not a model's. */
export function picturePath(userData: string, model: unknown): string | null {
  const m = cleanModel(model);
  if (!m) return null;
  const name = crypto.createHash('sha1').update(m).digest('hex').slice(0, 20);
  return path.join(userData, 'pedestal-pictures', `${name}.webp`);
}

/** A pedestal's picture kept before, or null. */
export function keptPicture(userData: string, model: unknown): Buffer | null {
  const at = picturePath(userData, model);
  if (!at) return null;
  try {
    const b = fs.readFileSync(at);
    return b.length && b.length <= PICTURE_MAX ? b : null;
  } catch { return null; }
}

/** Keep a pedestal's picture for the next time; a WebP only. */
export function keepPicture(userData: string, model: unknown, webp: Uint8Array): void {
  const at = picturePath(userData, model);
  if (!at) throw new Error('not a model');
  const b = Buffer.from(webp);
  if (b.length > PICTURE_MAX || b.length < 12 || b.toString('latin1', 0, 4) !== 'RIFF' || b.toString('latin1', 8, 12) !== 'WEBP') throw new Error('not a picture');
  fs.mkdirSync(path.dirname(at), { recursive: true });
  const tmp = `${at}.tmp`;
  fs.writeFileSync(tmp, b);
  fs.renameSync(tmp, at);
}
