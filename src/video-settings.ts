/* The player's video settings, for the 3D previews to draw what their Dota draws (main's
 * game/video_settings.rs). Dota keeps them per Steam account in userdata/<account>/570/local/cfg/
 * video.txt, a KeyValues block of `"setting.<convar>" "<value>"` pairs: shadows
 * (cl_globallight_shadow_mode), shine (r_deferred_specular), wind on trees, grass, cheap water and
 * the rest of the options screen. Read only, never written.
 */
import fs from 'node:fs';
import path from 'node:path';
import { steamAccountDir } from './gamelang-steam.ts';

type Setting = boolean | number | string;

const videoTxt = (account: string) => path.join(account, '570', 'local', 'cfg', 'video.txt');

/** The account's video.txt; when that account never ran Dota, the one Dota wrote last among the computer's accounts. */
export function videoFile(account: string): string | null {
  const own = videoTxt(account);
  if (fs.existsSync(own)) return own;
  let best: [number, string] | null = null;
  let names: string[] = [];
  try { names = fs.readdirSync(path.dirname(account)); } catch { return null; }
  for (const n of names) {
    const f = videoTxt(path.join(path.dirname(account), n));
    try { const at = fs.statSync(f).mtimeMs; if (!best || at > best[0]) best = [at, f]; } catch { /* no Dota on that account */ }
  }
  return best?.[1] ?? null;
}

/** The `"setting.<name>" "<value>"` pairs of a video.txt, by name: "true"/"false" as booleans, numbers as numbers. */
export function parseVideo(text: string): Record<string, Setting> {
  const out: Record<string, Setting> = {};
  for (const line of text.split(/\r?\n/)) {
    const quoted = line.split('"').filter((_, i) => i % 2 === 1);
    if (quoted.length !== 2 || !quoted[0].startsWith('setting.')) continue;
    const v = quoted[1];
    const n = Number(v);
    out[quoted[0].slice(8)] = v === 'true' ? true : v === 'false' ? false : v.trim() !== '' && Number.isFinite(n) ? n : v;
  }
  return out;
}

/** The settings of the account signed in to Steam; null when there is no account or no file. */
export function videoSettings(game: string | null): Record<string, Setting> | null {
  const account = steamAccountDir(game);
  const file = account ? videoFile(account) : null;
  if (!file) return null;
  try { const v = parseVideo(fs.readFileSync(file, 'utf8')); return Object.keys(v).length ? v : null; } catch { return null; }
}
