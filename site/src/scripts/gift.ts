/**
 * The gift game's side of the worker (d2pfx-event, src/gift.js in its own repository).
 *
 * A run starts on the worker: it deals the seed and a signed ticket, and the finish replays the
 * whole run from the seed and the input log with the same simulation this site draws by
 * (gift-sim.js, one file in both homes). Nothing here decides the score or holds a key: the
 * worker does, with a secret that is not in any repository.
 *
 * The key is kept in this browser (mm-gift-key) so it is not lost on a reload; it is spent in
 * the app, once, on the account that brings it.
 */
export const GIFT_WORKER = 'https://d2pfx-event.u2777052587.workers.dev';

const KEY = 'mm-gift-key';

export type GiftStart = { seed: number; ticket: string };
export type GiftFinish =
  | { ok: true; score: number; key: string }
  | { ok: false; reason: 'score' | 'limit'; score: number }
  | { error: string };

/** Ask for a run. Null when the worker cannot be reached or refuses (the page says so). */
export async function giftStart(): Promise<GiftStart | null> {
  try {
    const r = await fetch(`${GIFT_WORKER}/api/gift/start`, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: '{}' });
    const j = await r.json().catch(() => null);
    if (r.ok && j && Number.isInteger(j.seed) && typeof j.ticket === 'string') return { seed: j.seed, ticket: j.ticket };
    return null;
  } catch {
    return null;
  }
}

/** Hand the run back: the ticket and the bag's positions as [tick, x] changes. */
export async function giftFinish(ticket: string, log: Array<[number, number]>): Promise<GiftFinish> {
  try {
    const r = await fetch(`${GIFT_WORKER}/api/gift/finish`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ ticket, log }),
    });
    const j = await r.json().catch(() => null);
    if (!j) return { error: 'broken' };
    if (j.ok === true && typeof j.key === 'string') return { ok: true, score: j.score, key: j.key };
    if (j.ok === false && (j.reason === 'score' || j.reason === 'limit')) return { ok: false, reason: j.reason, score: j.score };
    return { error: typeof j.error === 'string' ? j.error : 'broken' };
  } catch {
    return { error: 'offline' };
  }
}

/** The key this browser was given last, if any. */
export function keptGiftKey(): string | null {
  try { return localStorage.getItem(KEY); } catch { return null; }
}

export function keepGiftKey(key: string): void {
  try { localStorage.setItem(KEY, key); } catch { /* private mode */ }
}
