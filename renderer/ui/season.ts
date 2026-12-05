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
  { look: 'winter', from: [12, 15], to: [1, 15], off: true },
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

/** Whether an event is running on a day: on and inside its dates, or switched on by `mm-look`. */
export function eventToday(look: Look, date: Date = new Date()): boolean {
  if (asked() === look) return true;
  return EVENTS.some((e) => e.look === look && !e.off && inDays(e, date));
}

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
