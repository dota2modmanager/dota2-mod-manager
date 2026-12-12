/* Game State Integration: Valve's feed of the player's own match, which Dota posts to a program that
 * asks for it. It is the only way match mode (src/match-mode.ts) learns anything about a match:
 * nothing here reads the game's memory or files.
 *
 * Two halves. A file in game/dota/cfg/gamestate_integration/ names an address on this machine; Dota
 * reads it once, when it starts. A listener at that address takes the JSON Dota posts each time the
 * match changes, and a heartbeat in between.
 *
 * The listener is opened first and the file written after it, with the port the listener really got:
 * another program may hold the first port, and a file naming a port nobody listens on would leave
 * Dota posting to nothing. Dota only reads the file at its start, so a port that changes while it is
 * open is picked up at its next one (match mode says so in the pill).
 *
 * The guides say Dota posts nothing unless Steam starts it with -gamestateintegration, so whether the
 * flag is there is asked too (launchFlag), and the dialog offers it.
 *
 * Only `provider`, `map` and `hero` are asked for. `player` would bring the Steam id and the account's
 * name, and match mode needs neither.
 *
 * The Tauri build's crates/mm-core/src/game/gsi.rs, ported.
 */
import fs from 'node:fs';
import http from 'node:http';
import path from 'node:path';

import { writeFileAtomic } from './atomic-file.ts';

/** Where Dota posts, the first try. 53174 is the Discord sign-in's (src/discord-auth.ts). */
export const PORT = 53176;
/** How many ports from PORT up are tried when another program holds the one before. */
export const PORT_SPAN = 10;
const HOST = '127.0.0.1';
/** All the time one post has to arrive in. */
const READ_MAX_MS = 5000;
/** A post with map, hero and Dota's previously/added diffs runs to a few KB. */
const BODY_MAX = 64 * 1024;
/** Dota loads every file in the folder whose name starts with gamestate_integration_. */
export const FILE_NAME = 'gamestate_integration_dota2modmanager.cfg';
const PREFIX = 'npc_dota_hero_';

/** The file that tells Dota where to post. */
export function cfgPath(game: string): string {
  return path.join(game, 'dota', 'cfg', 'gamestate_integration', FILE_NAME);
}

/** The file's text. The token comes back in every post, so a post without it, from some other
 *  program on this machine, is not taken for Dota's. */
export function cfgText(port: number, token: string): string {
  return `"Dota 2 Mod Manager"\n{\n\t"uri"\t\t"http://${HOST}:${port}/"\n\t"timeout"\t"5.0"\n\t"buffer"\t"0.1"\n\t"throttle"\t"0.1"\n\t"heartbeat"\t"10.0"\n\t"data"\n\t{\n\t\t"provider"\t"1"\n\t\t"map"\t\t"1"\n\t\t"hero"\t\t"1"\n\t}\n\t"auth"\n\t{\n\t\t"token"\t"${token}"\n\t}\n}\n`;
}

/** Put the file in, or leave it when it already says this: true when it was written. */
export function writeCfg(game: string, port: number, token: string): boolean {
  const file = cfgPath(game);
  const text = cfgText(port, token);
  try {
    if (fs.readFileSync(file, 'utf8') === text) return false;
  } catch { /* not there yet */ }
  fs.mkdirSync(path.dirname(file), { recursive: true });
  writeFileAtomic(file, text);
  return true;
}

/** Take the file out; true when there was one. The folder stays: other programs keep theirs there. */
export function removeCfg(game: string): boolean {
  try {
    fs.unlinkSync(cfgPath(game));
    return true;
  } catch (e) {
    if ((e as NodeJS.ErrnoException).code === 'ENOENT') return false;
    throw e;
  }
}

/** The ports to try, in order: the one used last time first, so the file stays as it was, then PORT
 *  and the PORT_SPAN - 1 after it. */
export function ports(last: number | null | undefined): number[] {
  const all = Array.from({ length: PORT_SPAN }, (_, i) => PORT + i);
  return last != null && all.includes(last) ? [last, ...all.filter((p) => p !== last)] : all;
}

/** Whether Steam starts Dota with -gamestateintegration: `options` is what Steam has, `steamFound`
 *  whether Steam's own settings were found at all. null when they were not, so a machine whose Steam
 *  cannot be read is not told the flag is missing. */
export function launchFlag(options: string | null | undefined, steamFound: boolean): boolean | null {
  const has = !!options && options.split(/\s+/).some((w) => w.toLowerCase() === '-gamestateintegration');
  if (has) return true;
  return steamFound ? false : null;
}

/** What one post says of the match, as Dota wrote it: nothing is read into it here, so the log shows
 *  which states Dota really reports. */
export interface Report {
  /** map.game_state, DOTA_GAMERULES_STATE_HERO_SELECTION; null outside a match */
  phase: string | null;
  /** map.matchid */
  matchId: string | null;
  /** hero.name, npc_dota_hero_luna; null before a pick */
  hero: string | null;
  /** hero.id, the game's number for the hero */
  heroId: number | null;
  /** the sections the post carried, auth left out */
  sections: string[];
}

/** npc_dota_hero_luna is luna; a name without the prefix, or with nothing after it, is no hero. */
export function shortId(hero: string | null | undefined): string | null {
  if (!hero || !hero.startsWith(PREFIX)) return null;
  const id = hero.slice(PREFIX.length);
  return id || null;
}

/** The hero as the item builder's slots (item:luna:head) name him: luna. */
export const shortHero = (r: Report | null | undefined): string | null => shortId(r?.hero);

/** The same match as `b` says it: the heartbeat in between changes nothing, and the sections a post
 *  carries come and go with Dota's own diffs. */
export function sameMatch(a: Report, b: Report): boolean {
  return a.phase === b.phase && a.matchId === b.matchId && a.hero === b.hero && a.heroId === b.heroId;
}

/** One line for the app's log, every field verbatim but the match id, which says only whether there
 *  was one: a match id with the hero played finds the player's account on OpenDota. */
export function logLine(r: Report): string {
  const s = (v: string | null) => v ?? '-';
  return `match: state=${s(r.phase)} hero=${s(r.hero)} heroId=${r.heroId ?? '-'} matchId=${r.matchId ? 'yes' : 'no'} sections=${r.sections.join(',')}`;
}

/** A post's report, or null when it is not JSON or does not carry the token the file gave Dota. */
export function parse(body: string | Buffer, token: string): Report | null {
  let v: unknown;
  try { v = JSON.parse(String(body)); } catch { return null; }
  if (!v || typeof v !== 'object' || Array.isArray(v)) return null;
  const o = v as Record<string, Record<string, unknown> | undefined>;
  if (o.auth?.token !== token) return null;
  // matchid is a string in the posts seen so far; a number is taken as well, as its digits
  const text = (x: unknown) => (typeof x === 'string' && x ? x : typeof x === 'number' && Number.isFinite(x) ? String(x) : null);
  const name = text(o.hero?.name);
  const id = o.hero?.id;
  return {
    phase: text(o.map?.game_state),
    matchId: text(o.map?.matchid),
    hero: name && shortId(name) ? name : null,
    heroId: typeof id === 'number' && Number.isInteger(id) ? id : null,
    sections: Object.keys(o).filter((k) => k !== 'auth'),
  };
}

/** A listener that is open, and how to close it. */
export interface Listener { port: number; close(): Promise<void> }

/** A listener on this machine only, on the first of `tryPorts` that is free, handing each post's body
 *  to `onPost`. A port 0 asks the system for one, which is what the tests do. The error is the last
 *  port's when none was free (its code EADDRINUSE). */
export async function listen(tryPorts: number[], onPost: (body: Buffer) => void): Promise<Listener> {
  let last: NodeJS.ErrnoException | null = null;
  for (const p of tryPorts) {
    const server = http.createServer((req, res) => {
      const chunks: Buffer[] = [];
      let size = 0;
      let over = false;
      req.on('data', (c: Buffer) => {
        size += c.length;
        if (size > BODY_MAX) { over = true; req.destroy(); return; }
        chunks.push(c);
      });
      req.on('end', () => {
        // answered at once, so Dota never waits on the app
        res.writeHead(200, { 'content-length': '0', connection: 'close' });
        res.end();
        if (!over && req.method === 'POST') onPost(Buffer.concat(chunks));
      });
      req.on('error', () => {});
    });
    // a client that trickles bytes cannot hold the listener
    server.requestTimeout = READ_MAX_MS;
    server.headersTimeout = READ_MAX_MS;
    try {
      const port = await new Promise<number>((resolve, reject) => {
        server.once('error', reject);
        server.listen(p, HOST, () => {
          server.off('error', reject);
          const addr = server.address();
          resolve(typeof addr === 'object' && addr ? addr.port : p);
        });
      });
      return {
        port,
        close: () => new Promise<void>((resolve) => { server.close(() => resolve()); server.closeAllConnections(); }),
      };
    } catch (e) {
      const err = e as NodeJS.ErrnoException;
      // Windows answers a port inside its reserved ranges with "permission denied"
      if (err.code !== 'EADDRINUSE' && err.code !== 'EACCES') throw err;
      last = err;
    }
  }
  throw last ?? Object.assign(new Error('no port to try'), { code: 'EADDRNOTAVAIL' });
}
