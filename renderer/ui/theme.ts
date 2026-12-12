/* Which hero the window is wearing.
 *
 * Eight palettes, the same eight the catalog's own site has, switched by clicking the mascot
 * in the title bar - h6rd let us bring both across (2026-08-01). The colours themselves live
 * in styles/themes.css; all this does is put the name on <html> and keep the picture in step.
 *
 * The mascots are animated GIFs from the catalog repository, listed there in GIF_CONFIG. We
 * fetch them the same way as every other picture in the app, so the first switch after a
 * fresh install needs the network and everything after it comes out of the cache.
 *
 * A ninth, 'secret', joins the round once the pumpkin has been opened (ui/pumpkin.ts) (settings `secret`).
 * What it wears follows the calendar (ui/season.ts): an event's own look while one is on, with
 * its dressing (ui/halloween.ts), and the rainbow the rest of the year. The rainbow wears all
 * eight in turn: every few seconds the mascot spins to the next hero and the accent goes with it,
 * the same spin the eight use, so it reads as the window that cannot pick one, not as a flicker.
 *
 * A tenth, 'blood', comes after it once the pumpkin has taken a key (settings `blood`): the bloody
 * night, its colours in themes.css and its dressing in ui/blood.ts. It is not tied to the calendar:
 * it was earned with a key, and it stays earned.
 *
 * Six more are the app's own, not a hero's (ui/theme-list.ts): Sunset, Abyss and Neon, each
 * with a gradient trim along the title bar, and RGB, Plasma and Toxic, which glow like a backlight. They are worn from Settings only, not
 * in the mascot's round, and wear the mascot of the hero closest to their colours. Settings has all of them as cards (settings/ThemesBlock.tsx).
 *
 * One more, 'custom', is the user's own, read from a JSON file (ui/custom-theme.ts, issue #432): it
 * joins the round once one is loaded, and the mascot's right-click menu loads, saves and drops it.
 */
import { state } from '../core/store.ts';
import { RAW_BASE } from '../core/constants.ts';
import { tokenMs } from '../core/css-time.ts';
import { eventOn, eventToday, lookOn } from './season.ts';
import { dressHalloween } from './halloween.ts';
import { pumpkinMascot } from './pumpkin-art.ts';
import { dressWinter, snowmanMascot } from './winter.ts';

// The bloody night's dressing is asked for the first time it is worn, not with every start:
// nearly nobody has it, and its drawings were code each start had to compile.
let blood: Promise<typeof import('./blood.ts')> | null = null;
function dressBlood(on: boolean): void {
  if (!on && !blood) return;
  (blood ||= import('./blood.ts')).then((m) => m.dressBlood(on));
}
import { bindThemeMenu, customCss, hasCustom } from './theme-menu.ts';
import { BLOOD, CUSTOM, HEROES as HERO_LIST, MASCOT, SECRET, themeChoices as choices, themeRound, WINTER } from './theme-list.ts';

const HEROES: string[] = [...HERO_LIST];
/** knocks on the mascot that bring the pumpkin out */
const KNOCKS = 20;
/** how long the rainbow wears each hero */
const HUE_MS = 6000;

const unlocked = () => state.settings?.secret === true;
// The bloody night is Halloween's and is put away with it (ui/season.ts `off`): out of the round,
// and a window that was wearing it starts in the first hero's. The setting itself is kept.
const bled = () => state.settings?.blood === true && eventOn('halloween');
// The winter theme is the event's: in the round while it runs, whoever has opened what.
const has = () => ({ custom: hasCustom(), secret: unlocked(), blood: bled(), winter: eventToday('winter') });
/** every theme there is to wear; the mascot goes round only `round()` */
const themes = () => choices(has());
const round = () => themeRound(has());
/** the theme the window wears by name: the hero's, or 'secret' whatever look that has today */
let current = HEROES[0];

function mascotUrl(theme: string): string {
  const cfg = state.catalog?.constants?.GIF_CONFIG;
  const i = HEROES.indexOf(theme);
  const at = cfg?.themes?.indexOf(theme) ?? -1;
  const fromCatalog = at >= 0 ? cfg?.gifs?.[at] : null;
  return `${RAW_BASE}/${fromCatalog || `assets/previews/hueta/${HEROES[i < 0 ? 0 : i]}.gif`}`;
}

const setMascot = (hero: string) => {
  const img = document.querySelector<HTMLImageElement>('#themeMascot img');
  if (img) img.src = mascotUrl(hero);
};
/* The two themes the pumpkin opens wear the pumpkin as their mascot, not a hero's face: with a
   hero's there, the Halloween look read as that hero's theme gone wrong (Ursa's, since it was hers). */
const setPumpkin = (bloody: boolean) => {
  const img = document.querySelector<HTMLImageElement>('#themeMascot img');
  if (img) img.src = pumpkinMascot(bloody);
};

/* The winter theme wears a snowman, drawn here rather than fetched: it has no GIF in the catalog. */
const setSnowman = () => {
  const img = document.querySelector<HTMLImageElement>('#themeMascot img');
  if (img) img.src = snowmanMascot();
};

// ---- the rainbow's round of the eight ----
let hueTimer = 0;
const stopHues = () => { clearInterval(hueTimer); hueTimer = 0; delete document.documentElement.dataset.hue; };
function startHues(): void {
  stopHues();
  let at = 0;
  document.documentElement.dataset.hue = HEROES[at];
  setMascot(HEROES[at]);
  // asked for less motion, it keeps the first and wears the rainbow only in its trim
  if (matchMedia('(prefers-reduced-motion: reduce)').matches) return;
  hueTimer = window.setInterval(() => {
    if (document.hidden) return;
    at = (at + 1) % HEROES.length;
    const next = HEROES[at];
    spin(() => { document.documentElement.dataset.hue = next; setMascot(next); });
  }, HUE_MS);
}

/** Put a theme on the window. Unknown names, and a secret not yet earned, fall back to the one the app ships on. */
function applyTheme(name: unknown): string {
  const theme = typeof name === 'string' && themes().includes(name) ? name : HEROES[0];
  current = theme;
  const look = theme === SECRET ? lookOn(new Date()) : null;
  document.documentElement.dataset.theme = look ?? theme;
  customCss(theme === CUSTOM);
  if (look === 'rainbow') startHues();
  else {
    stopHues();
    if (theme === WINTER) setSnowman();
    else if (look === 'halloween' || theme === BLOOD) setPumpkin(theme === BLOOD);
    else setMascot(look ? HEROES[0] : MASCOT[theme] ?? theme);
  }
  dressHalloween(look === 'halloween');
  dressWinter(theme === WINTER || look === 'winter');
  dressBlood(theme === BLOOD);
  // the cards in Settings follow, whichever way the theme was changed
  document.dispatchEvent(new CustomEvent('mm-theme', { detail: theme }));
  return theme;
}

/** The theme the window wears now, by name. */
export const currentTheme = (): string => current;

/** Every theme there is to wear now, in the mascot's order. */
export const themeChoices = (): string[] => themes();

/** What the secret theme looks like today (ui/season.ts): its card is drawn in that. */
export const secretLook = (): string => lookOn(new Date());

/** Wear a theme picked in Settings: the mascot spins to it, as if it had been clicked there. */
export function wearTheme(name: string): void {
  if (name === current) return;
  spin(() => window.api.settings.set('theme', applyTheme(name)));
}

/** Wear the user's own theme now, or the first hero's once it is dropped: the mascot's menu calls this. */
export function wearCustom(on: boolean): void {
  window.api.settings.set('theme', applyTheme(on ? CUSTOM : HEROES[0]));
}

/** Wear the secret theme now: the pumpkin calls this the moment its lock opens. */
export function wearSecret(): void {
  window.api.settings.set('theme', applyTheme(SECRET));
}

/** Wear the winter theme now: the event's tab and its first start call this. */
export function wearWinter(): void {
  window.api.settings.set('theme', applyTheme(WINTER));
}

/** Whether the window is wearing the winter theme. */
export const wearingWinter = (): boolean => current === WINTER;

/** Wear the bloody night now: the pumpkin calls this the moment it takes a key. */
export function wearBlood(): void {
  window.api.settings.set('theme', applyTheme(BLOOD));
}

/* The spin has to end on a clock, not only on its own event.
 *
 * `spinning` is what stops a second click landing mid-turn, and it used to come off in
 * animationend alone. Turn animations off in Windows and the stylesheet answers with
 * `animation: none !important` for everything, so the animation never runs, the event
 * never fires, and the class stays on the button forever: the colour changed once and the
 * mascot was dead for the rest of the session. Reported by somebody who had exactly that
 * setting, and it would have been every such person.
 *
 * So the timer is the guarantee and the event is only the early finish. Both call the same
 * idempotent pair, so whichever arrives first is the one that counts.
 */
function spin(swapTo: () => void): void {
  const mascot = document.querySelector<HTMLElement>('#themeMascot');
  if (!mascot || mascot.classList.contains('spinning')) { swapTo(); return; }
  // The hero turns away and the new one turns back: the window changes colour at the point
  // of the spin where the face is smallest, so the two look like one event rather than a
  // recolour with a spin thrown over it. Same trick the catalog's own site uses.
  mascot.classList.add('spinning');
  let swapped = false;
  const swap = () => { if (!swapped) { swapped = true; swapTo(); } };
  const end = () => {
    clearTimeout(timer);
    mascot.removeEventListener('animationend', end);
    mascot.classList.remove('spinning');
    swap();
  };
  const ms = spinMs();
  setTimeout(swap, ms / 2);
  const timer = setTimeout(end, ms + 50);
  mascot.addEventListener('animationend', end);
}

export function initTheme(): void {
  applyTheme(state.settings?.theme);
  const mascot = document.querySelector<HTMLElement>('#themeMascot');
  if (!mascot) return;
  bindThemeMenu(mascot, () => current === CUSTOM, wearCustom);
  // Knocks on the mascot, this session, counted from the first: at the twentieth the pumpkin
  // rolls out (ui/pumpkin.ts). A click that lands mid-spin still counts as a knock.
  let knocks = 0;
  mascot.addEventListener('click', () => {
    if (++knocks === KNOCKS) document.dispatchEvent(new Event('mm-knocks'));
    if (mascot.classList.contains('spinning')) return;
    // from one of the app's own themes, which are not in the round, the next is the first hero's
    const list = round();
    const next = list[(list.indexOf(current) + 1) % list.length];
    spin(() => {
      applyTheme(next);
      window.api.settings.set('theme', next);
    });
  });
}

// the length of the spin, read from the stylesheet so the two cannot drift apart
const spinMs = () => tokenMs('--dur-medium-long');
