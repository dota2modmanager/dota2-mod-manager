/* Songs of the user's own as the game's background music (src/own-music-service.ts builds the pak).
 *
 * Every music pack has its events in soundevents/music/<pack>/soundevents_music.vsndevts_c, the same
 * set in each: the menu's (types dota_update_ui_startup and dota_update_ui_main, a list of files the
 * game picks one from) and the calm music of a match, three tracks of three layers each (type
 * dota_update_music_3layer; "track" explore1 is the layer always heard, explore2 and 3 come in as
 * the fight draws near). The songs go in as the menu's list and as the first layer of every calm
 * track; the other two layers play the game's silence, so a song is never mixed with another.
 *
 * The game tells a fight itself: an event of type dota_update_battle_music when heroes clash near
 * the player, dota_update_battle_end when it is over. Songs marked for fights go there (from their
 * start: the game's loop points are cut for its own track) and the closing stinger is silent.
 * Roshan's fight is told the same way (dota_update_roshan, dota_update_roshan_end). Smoke, ganks and
 * the win and loss stingers stay the game's. Every pack is rewritten, so the songs play whichever
 * music pack the player has on. From main's looks/own_music.rs.
 */
import { kvText, wavProblem } from './ability-sounds.ts';
import type { Kv3Block, Kv3Node } from './kv3.ts';

/** The game's silent sound, what the layers a song does not use play. */
export const SILENCE = 'sounds/music/null.vsnd';
const HEADER = '<!-- kv3 encoding:text:version{e21c7f3c-8a33-41c5-9977-a76d3a32aa0d} format:generic:version{7412167c-06e9-4698-aff2-e63eb59037e7} -->';

/** Where the user's music goes: the calm songs and the fights' (compiled sound paths, .vsnd). */
export interface MusicPlan { calm: string[]; fights: string[]; roshan: string[]; menu: boolean; game: boolean }

/** The events file of every music pack in `paths` (pak01's), sorted. */
export function packEvents(paths: Iterable<string>): string[] {
  return [...paths].filter((p) => /^soundevents\/music\/[a-z0-9_]+\/soundevents_music\.vsndevts_c$/.test(p)).sort();
}

/** The path a song is compiled to, by the id it is kept under. */
export const songPath = (id: string): string => `sounds/d2mm/music/${id}.vsnd`;

const str = (value: string): Kv3Node => ({ kind: 'string', value });
const files = (list: string[]): Kv3Node => ({ kind: 'array', items: list.map(str) });
const CUT = new Set(['vsnd_duration', 'weights', 'restart_time', 'start_point', 'end_point', 'syncpoints']);

/** One event with the user's files in place of its own; what the compiler fills (the duration), what
 *  picks among the game's files (weights) and the loop points cut for the game's track go. */
function withFiles(members: Map<string, Kv3Node>, f: Kv3Node): Kv3Node {
  const m = new Map(members);
  m.set('vsnd_files', f);
  for (const k of CUT) m.delete(k);
  return { kind: 'object', members: m };
}

/** A pack's events with the user's songs where `plan` puts them, as the KV3 text the compiler
 *  reads, and how many events changed. */
export function musicEvents(kv: Kv3Block, plan: MusicPlan): { text: string; changed: number } {
  if (kv.root.kind !== 'object') throw new Error('the music events file has no events');
  let changed = 0;
  const events = new Map<string, Kv3Node>();
  for (const [name, ev] of kv.root.members) {
    let made: Kv3Node | null = null;
    if (ev.kind === 'object') {
      const field = (k: string) => { const v = ev.members.get(k); return v?.kind === 'string' ? v.value : ''; };
      const m = ev.members;
      const type = field('type');
      const calm = plan.calm.length > 0;
      if ((type === 'dota_update_ui_main' || type === 'dota_update_ui_startup') && plan.menu && calm) made = withFiles(m, files(plan.calm));
      else if (type === 'dota_update_music_3layer' && plan.game && calm) made = withFiles(m, field('track') === 'explore1' ? files(plan.calm) : str(SILENCE));
      else if (type === 'dota_update_battle_music' && plan.fights.length) made = withFiles(m, files(plan.fights));
      else if (type === 'dota_update_battle_end' && plan.fights.length) made = withFiles(m, str(SILENCE));
      else if (type === 'dota_update_roshan' && plan.roshan.length) made = withFiles(m, files(plan.roshan));
      else if (type === 'dota_update_roshan_end' && plan.roshan.length) made = withFiles(m, str(SILENCE));
    }
    if (made) changed++;
    events.set(name, made ?? ev);
  }
  return { text: `${HEADER}\n${kvText(kv, { kind: 'object', members: events })}\n`, changed };
}

/** What a song file is, by its first bytes: 'mp3', 'wav' (16-bit PCM the compiler takes), or null. */
export function songKind(b: Buffer): 'mp3' | 'wav' | null {
  if (b.length > 12 && b.toString('latin1', 0, 4) === 'RIFF' && b.toString('latin1', 8, 12) === 'WAVE') return wavProblem(b) === null ? 'wav' : null;
  // an ID3 tag, or an MPEG audio frame sync
  const mp3 = b.length > 4 && (b.toString('latin1', 0, 3) === 'ID3' || (b[0] === 0xff && (b[1] & 0xe0) === 0xe0));
  return mp3 ? 'mp3' : null;
}
