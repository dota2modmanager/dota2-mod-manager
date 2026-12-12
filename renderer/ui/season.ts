/* What the ninth theme looks like today (ui/theme.ts).
 *
 * The theme is the one the pumpkin opens, and what it wears follows the calendar: during an
 * event the event's own look, the rest of the year the rainbow. The same table as the site's
 * (site/src/scripts/look.ts), and test/season.test.ts holds the two to each other, so the reward
 * on the site and in the window always match.
 */

export type Look = 'rainbow' | 'halloween' | 'winter';

/** Each event's look and the days it is worn, as [month, day], both ends included. `off` puts an
 *  event away without losing its dates: off, its look never comes round, and Halloween also hides
 *  the pumpkin and the bloody night it opens (ui/pumpkin.ts, ui/theme.ts) until it is back on. */
export const EVENTS: Array<{ look: Look; from: [number, number]; to: [number, number]; off?: boolean }> = [
  { look: 'halloween', from: [10, 15], to: [11, 10], off: true },
  { look: 'winter', from: [12, 11], to: [1, 15] },
];

/** `mm-look` in localStorage switches an event on outright, for trying it outside its dates and
 *  while it is still `off`. */
function asked(): string | null {
  try { return localStorage.getItem('mm-look'); } catch { return null; }
}

/** Whether an event is on this year at all, whatever the date. */
export const eventOn = (look: Look): boolean => asked() === look || EVENTS.some((e) => e.look === look && !e.off);

const inDays = (e: { from: [number, number]; to: [number, number] }, date: Date): boolean => {
  const md = (date.getMonth() + 1) * 100 + date.getDate();
  const from = e.from[0] * 100 + e.from[1];
  const to = e.to[0] * 100 + e.to[1];
  return from <= to ? md >= from && md <= to : md >= from || md <= to;
};

/** An event's exact window, where it has one: the same instants as the event's worker (start
 *  inclusive, end exclusive), so the tab opens when downloads start to count and not at midnight.
 *  Kept apart from EVENTS, which the site shares by the day. */
const WINDOWS: Partial<Record<Look, [number, number]>> = {
  winter: [Date.parse('2026-12-11T15:00:00Z'), Date.parse('2027-01-15T21:00:00Z')],
};

/** Whether an event is running now: on, inside its dates and its exact window if it has one, or
 *  switched on by `mm-look`. */
export function eventToday(look: Look, date: Date = new Date()): boolean {
  if (asked() === look) return true;
  const w = WINDOWS[look];
  if (w && (date.getTime() < w[0] || date.getTime() >= w[1])) return false;
  return EVENTS.some((e) => e.look === look && !e.off && (w ? true : inDays(e, date)));
}

/** When an event ends, where it has an exact window: the event screen counts down to it. */
export const eventEnds = (look: Look): number | null => WINDOWS[look]?.[1] ?? null;

/** The look of a day: an event's, when one is on, and the rainbow otherwise. */
export function lookOn(date: Date): Look {
  const md = (date.getMonth() + 1) * 100 + date.getDate();
  for (const e of EVENTS) {
    if (e.off) continue;
    const from = e.from[0] * 100 + e.from[1];
    const to = e.to[0] * 100 + e.to[1];
    if (from <= to ? md >= from && md <= to : md >= from || md <= to) return e.look;
  }
  return 'rainbow';
}
