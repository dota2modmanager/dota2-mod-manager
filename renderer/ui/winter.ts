/* The window's winter dressing, worn with the winter theme while the event runs (ui/theme.ts,
 * ui/season.ts; the colours are themes.css [data-theme='winter'], the rest styles/winter.css).
 *
 * A garland of snowflakes on threads under the title bar, a snowman over the status bar on the
 * left whose eyes follow the pointer and whose hat jumps when he is clicked, a sack of sweets on
 * the right that spills them when it is clicked, the snow itself (ui/snow.ts) and, once a drift
 * is deep enough, the shovel that clears it.
 *
 * One layer over the window, out of the pointer's way (the snowman, the sack and the shovel's
 * button apart) and outside the title bar, so the title bar's drag region is not touched. Placed
 * from where the two bars are, and again whenever they change size. The snowfall and the best
 * score of each game are the one setting, `winter`.
 */
import { state } from '../core/store.ts';
import { startSnow, type Snow } from './snow.ts';

const SVG = 'http://www.w3.org/2000/svg';
const still = () => matchMedia('(prefers-reduced-motion: reduce)').matches;
/** the drift has to be this deep for the shovel to appear (ui/snow.ts) */
const SHOVEL_DEPTH = 14;
const DEFAULT_SNOW = 2;

export interface WinterPrefs { snow?: number; bests?: Record<string, number> }

function svg(tag: string, attrs: Record<string, string | number> = {}): SVGElement {
  const e = document.createElementNS(SVG, tag);
  for (const [k, v] of Object.entries(attrs)) e.setAttribute(k, String(v));
  return e;
}
function div(cls: string): HTMLDivElement {
  const d = document.createElement('div');
  d.className = cls;
  return d;
}

let undress: (() => void) | null = null;
let snow: Snow | null = null;

// ---- the settings: how much snow, and the best of each game ----
/** What the setting holds, with anything that is not a number dropped. */
export function winterPrefs(): WinterPrefs {
  const w = state.settings?.winter;
  if (!w || typeof w !== 'object') return {};
  const bests: Record<string, number> = {};
  for (const [k, v] of Object.entries(w.bests ?? {})) if (typeof v === 'number' && v > 0) bests[k] = v;
  return { snow: typeof w.snow === 'number' ? w.snow : undefined, bests };
}
/** Keep the choice, in the window's settings at once (what is drawn next reads them) and on disk. */
function savePrefs(next: WinterPrefs): void {
  if (state.settings) state.settings = { ...state.settings, winter: next };
  void window.api.settings.set('winter', next).then((cfg) => { if (cfg) state.settings = cfg; }, () => {});
}

/** How much snow falls, 0 (none) to 3 (blizzard). */
export const snowAmount = (): number => {
  const n = winterPrefs().snow;
  return typeof n === 'number' ? Math.max(0, Math.min(3, Math.round(n))) : DEFAULT_SNOW;
};

/** Choose how much snow falls: the sky changes now and the choice is kept. */
export function setSnow(n: number): void {
  const level = Math.max(0, Math.min(3, Math.round(n)));
  savePrefs({ ...winterPrefs(), snow: level });
  snow?.setAmount(level);
}

/** Keep a game's score if it is the best so far. Returns the best, this score or an earlier one. */
export function keepBest(game: string, score: number): number {
  const prefs = winterPrefs();
  const best = prefs.bests?.[game] ?? 0;
  if (score <= best) return best;
  savePrefs({ ...prefs, bests: { ...prefs.bests, [game]: score } });
  return score;
}

// ---- the drawings ----
/** The mascot of the winter theme: a snowman, as a data: address for the mascot's <img>. */
export function snowmanMascot(): string {
  const svgText = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">`
    + `<circle cx="32" cy="46" r="15" fill="#f4f9ff" stroke="#9db8d0" stroke-width="1.5"/>`
    + `<circle cx="32" cy="27" r="12" fill="#ffffff" stroke="#9db8d0" stroke-width="1.5"/>`
    + `<rect x="21" y="19" width="22" height="3" rx="1.5" fill="#1e2630"/>`
    + `<rect x="25" y="6" width="14" height="14" rx="1.5" fill="#1e2630"/>`
    + `<rect x="25" y="15" width="14" height="3.4" fill="#d8283c"/>`
    + `<circle cx="28" cy="26" r="1.7" fill="#1e2630"/><circle cx="36" cy="26" r="1.7" fill="#1e2630"/>`
    + `<path d="M32 28.5l9 2.6-9 1.6z" fill="#ff8a1f"/>`
    + `<path d="M21 36q11 6 22 0l1 5q-12 6-24 0z" fill="#d8283c"/>`
    + `<path d="M38 40l3 10-5 1-1-9z" fill="#b01c2e"/>`
    + `<circle cx="32" cy="46" r="1.4" fill="#1e2630"/><circle cx="32" cy="52" r="1.4" fill="#1e2630"/>`
    + `</svg>`;
  return `data:image/svg+xml;utf8,${encodeURIComponent(svgText)}`;
}

function flake(): SVGElement {
  const s = svg('svg', { viewBox: '-10 -10 20 20', class: 'wsn-flake' });
  for (let i = 0; i < 3; i++) {
    const g = svg('g', { transform: `rotate(${i * 60})` });
    g.appendChild(svg('path', { d: 'M0-9V9M-2.6-6.4L0-4l2.6-2.4M-2.6 6.4L0 4l2.6 2.4' }));
    s.appendChild(g);
  }
  return s;
}

function snowman(): SVGElement {
  const s = svg('svg', { viewBox: '0 0 62 87', width: 62, height: 87, class: 'wsn-man' });
  s.appendChild(svg('ellipse', { cx: 31, cy: 62, rx: 21, ry: 21, class: 'sm-body' }));
  s.appendChild(svg('circle', { cx: 31, cy: 36, r: 15, class: 'sm-head' }));
  const hat = svg('g', { class: 'sm-hat' });
  hat.appendChild(svg('rect', { x: 14, y: 24, width: 34, height: 4, rx: 2, class: 'sm-felt' }));
  hat.appendChild(svg('rect', { x: 19, y: 5, width: 24, height: 21, rx: 2, class: 'sm-felt' }));
  hat.appendChild(svg('rect', { x: 19, y: 18, width: 24, height: 5, class: 'sm-band' }));
  s.appendChild(hat);
  for (const x of [25.5, 36.5]) {
    s.appendChild(svg('circle', { cx: x, cy: 34, r: 3.2, class: 'sm-eye' }));
    s.appendChild(svg('circle', { cx: x, cy: 34, r: 1.5, class: 'sm-pupil' }));
  }
  s.appendChild(svg('path', { d: 'M31 38l13 3.6-13 2.2z', class: 'sm-nose' }));
  s.appendChild(svg('path', { d: 'M16 49q15 8 30 0l1.5 7q-16.5 8-33 0z', class: 'sm-scarf' }));
  s.appendChild(svg('path', { d: 'M39 54l4 14-7 1.2-1-12z', class: 'sm-scarf tail' }));
  for (const y of [62, 71]) s.appendChild(svg('circle', { cx: 31, cy: y, r: 2, class: 'sm-button' }));
  return s;
}

function bag(): SVGElement {
  const s = svg('svg', { viewBox: '0 0 60 64', width: 60, height: 64, class: 'wsn-sack' });
  s.appendChild(svg('path', { d: 'M12 20q-8 10-8 28 0 12 26 12t26-12q0-18-8-28z', class: 'sk-body' }));
  s.appendChild(svg('path', { d: 'M12 20q4-6 6-12 4 3 12 3t12-3q2 6 6 12q-18 6-36 0z', class: 'sk-neck' }));
  s.appendChild(svg('path', { d: 'M10 21q20 8 40 0', class: 'sk-rope' }));
  s.appendChild(svg('circle', { cx: 21, cy: 40, r: 4, class: 'sk-dot a' }));
  s.appendChild(svg('circle', { cx: 37, cy: 46, r: 4, class: 'sk-dot b' }));
  s.appendChild(svg('circle', { cx: 32, cy: 33, r: 3, class: 'sk-dot c' }));
  return s;
}

const CANDY = ['#ff5a6e', '#ffd34d', '#6fd16f', '#5cb6ff', '#c58bff', '#ff9a3c'];
function candy(i: number): HTMLElement {
  const c = document.createElement('i');
  c.className = 'wsn-candy';
  c.style.setProperty('--c', CANDY[i % CANDY.length]);
  c.style.setProperty('--dx', `${Math.round(-70 + (i / 5) * 90 + (Math.random() * 20 - 10))}px`);
  c.style.setProperty('--rot', `${Math.round(Math.random() * 720 - 360)}deg`);
  c.style.setProperty('--hop', `${Math.round(50 + Math.random() * 40)}px`);
  return c;
}

function dress(): () => void {
  const layer = div('wsn');
  layer.setAttribute('aria-hidden', 'true');

  // the garland: nine flakes on threads of different lengths, swinging out of step
  const garland = div('wsn-garland');
  for (let i = 0; i < 9; i++) {
    const hang = div('wsn-hang');
    hang.style.setProperty('--x', `${((i + 0.5) / 9) * 100}%`);
    hang.style.setProperty('--len', `${12 + ((i * 7) % 5) * 7}px`);
    hang.style.setProperty('--d', `${-Math.random() * 6}s`);
    hang.style.setProperty('--t', `${4 + Math.random() * 3}s`);
    hang.append(div('wsn-thread'), div('wsn-bob'));
    hang.lastElementChild!.appendChild(flake());
    garland.appendChild(hang);
  }
  layer.appendChild(garland);

  const man = div('wsn-snowman');
  man.appendChild(snowman());
  const sack = div('wsn-bag');
  sack.appendChild(bag());
  const spade = document.createElement('button');
  spade.type = 'button';
  spade.className = 'wsn-spade';
  spade.title = L`Лопата`;
  spade.setAttribute('aria-label', L`Лопата`);
  spade.innerHTML = '<span class="ms">hardware</span>';
  layer.append(man, sack, spade);

  const showSpade = () => {
    const on = sky.holding() || sky.depth() >= SHOVEL_DEPTH;
    spade.dataset.show = on ? '1' : '';
    spade.classList.toggle('on', sky.holding());
  };
  const sky = startSnow(layer, showSpade);
  snow = sky;
  // the canvas goes under the rest of the layer, so the snowman and the sack stand over the snow
  layer.prepend(layer.querySelector('canvas')!);
  sky.setAmount(snowAmount());
  spade.addEventListener('click', () => { sky.shovel(!sky.holding()); showSpade(); });
  showSpade();

  // inside #app, which is a layer of its own (shell.css): on <body> the dressing sat over the
  // mod window and every other dialog
  (document.getElementById('app') ?? document.body).appendChild(layer);

  const place = () => {
    const top = document.getElementById('titlebar')?.getBoundingClientRect().bottom ?? 46;
    const bar = document.getElementById('statusbar');
    const bottom = bar && bar.offsetParent ? bar.getBoundingClientRect().top : innerHeight;
    layer.style.setProperty('--top', `${Math.round(top)}px`);
    layer.style.setProperty('--bottom', `${Math.round(innerHeight - bottom)}px`);
  };
  place();
  const watch = new ResizeObserver(place);
  for (const id of ['titlebar', 'statusbar']) { const e = document.getElementById(id); if (e) watch.observe(e); }
  addEventListener('resize', place);

  // the snowman's eyes follow the pointer, a pupil at most a pixel and a half off centre
  const pupils = [...man.querySelectorAll<SVGElement>('.sm-pupil')];
  const look = (e: PointerEvent) => {
    if (still() || document.hidden) return;
    const r = man.getBoundingClientRect();
    const dx = e.clientX - (r.left + r.width / 2), dy = e.clientY - (r.top + r.height * 0.4);
    const d = Math.hypot(dx, dy) || 1;
    const k = Math.min(1.5, d / 40);
    const tx = (dx / d) * k, ty = (dy / d) * k;
    for (const p of pupils) p.style.transform = `translate(${tx.toFixed(2)}px, ${ty.toFixed(2)}px)`;
  };
  document.addEventListener('pointermove', look);

  // a click: the hat jumps, or the sack rocks and spills its sweets
  const retrigger = (el: Element, cls: string) => {
    el.classList.remove(cls);
    void (el as HTMLElement).offsetWidth;
    el.classList.add(cls);
  };
  man.addEventListener('click', () => retrigger(man, 'jump'));
  sack.addEventListener('click', () => {
    retrigger(sack, 'rock');
    for (let i = 0; i < 6; i++) {
      const c = candy(i);
      sack.appendChild(c);
      c.addEventListener('animationend', () => c.remove(), { once: true });
    }
  });

  return () => {
    snow?.stop();
    snow = null;
    watch.disconnect();
    removeEventListener('resize', place);
    document.removeEventListener('pointermove', look);
    layer.remove();
  };
}

/** Put the dressing on or take it off. Called on every theme change; only the change does anything. */
export function dressWinter(on: boolean): void {
  if (on && !undress) undress = dress();
  else if (!on && undress) { undress(); undress = null; }
}

/** Whether the dressing is on the window. */
export const winterDressed = (): boolean => undress !== null;
