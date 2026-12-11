/**
 * Winter's look, past its colours (site.css html.winter has those).
 *
 * Snow falling down the screen on one light canvas; a garland of snowflakes on a sagging thread
 * under the header; frost growing out of the corners of the hero block and a few hero tiles;
 * and a snowman standing on the footer's edge who blinks and waves now and then.
 *
 * Everything is built here, aria-hidden and out of the pointer's way, and taken down again when
 * the look comes off (scripts/look.ts says so with 'mm-look'). With less motion asked for, or on
 * a touch screen, nothing moves: the snow is drawn once and holds still (site.css, iOS budget).
 */

const SVG = 'http://www.w3.org/2000/svg';
const lively = () => matchMedia('(hover: hover) and (pointer: fine)').matches && !matchMedia('(prefers-reduced-motion: reduce)').matches;

function svg(tag: string, attrs: Record<string, string | number> = {}): SVGElement {
  const e = document.createElementNS(SVG, tag);
  for (const [k, v] of Object.entries(attrs)) e.setAttribute(k, String(v));
  return e;
}
function div(cls: string): HTMLDivElement {
  const d = document.createElement('div');
  d.className = cls;
  d.setAttribute('aria-hidden', 'true');
  return d;
}

/** A six-armed snowflake, each arm with two twigs of its own. */
function flake(): SVGElement {
  const s = svg('svg', { viewBox: '-12 -12 24 24', class: 'wt-flake' });
  for (let i = 0; i < 6; i++) {
    const g = svg('g', { transform: `rotate(${i * 60})` });
    g.appendChild(svg('line', { x1: 0, y1: 0, x2: 0, y2: -10 }));
    g.appendChild(svg('line', { x1: 0, y1: -6.5, x2: -3, y2: -9 }));
    g.appendChild(svg('line', { x1: 0, y1: -6.5, x2: 3, y2: -9 }));
    s.appendChild(g);
  }
  return s;
}

/** Frost out of one corner: three fronds fanning across the right angle, twigs along each. */
function frost(size: number): SVGElement {
  const s = svg('svg', { viewBox: `0 0 ${size} ${size}`, width: size, height: size });
  for (const a of [12, 45, 78]) {
    const rad = (a * Math.PI) / 180;
    const len = size * (a === 45 ? 0.95 : 0.7);
    const x = Math.cos(rad) * len, y = Math.sin(rad) * len;
    s.appendChild(svg('line', { x1: 0, y1: 0, x2: x.toFixed(1), y2: y.toFixed(1) }));
    for (let t = 0.3; t < 0.95; t += 0.22) {
      const bx = x * t, by = y * t, tw = len * 0.2 * (1 - t);
      for (const side of [-1, 1]) {
        const ta = rad + side * 0.7;
        s.appendChild(svg('line', {
          x1: bx.toFixed(1), y1: by.toFixed(1),
          x2: (bx + Math.cos(ta) * tw).toFixed(1), y2: (by + Math.sin(ta) * tw).toFixed(1),
        }));
      }
    }
  }
  return s;
}

/** A snowman: three balls, a scarf, a bucket, coal for eyes and buttons, one twig arm that waves. */
function snowman(): SVGElement {
  const s = svg('svg', { viewBox: '0 0 90 112' });
  s.appendChild(svg('path', { class: 'arm', d: 'M32 62 L12 50 M18 54 L12 44 M18 54 L8 52' }));
  const wave = svg('g', { class: 'arm wave' });
  wave.appendChild(svg('path', { d: 'M58 62 L80 48 M72 53 L80 42 M72 53 L84 52' }));
  s.appendChild(wave);
  for (const [cy, r] of [[90, 21], [62, 15.5], [38, 11.5]]) s.appendChild(svg('circle', { class: 'ball', cx: 45, cy, r }));
  s.appendChild(svg('path', { class: 'scarf', d: 'M35 47q10 6 20 0l2 5q-12 7-24 0z' }));
  s.appendChild(svg('path', { class: 'scarf', d: 'M50 50l6 12-5 2-4-12z' }));
  const eyes = svg('g', { class: 'eyes' });
  eyes.appendChild(svg('circle', { cx: 41, cy: 35, r: 1.7 }));
  eyes.appendChild(svg('circle', { cx: 49, cy: 35, r: 1.7 }));
  s.appendChild(eyes);
  s.appendChild(svg('path', { class: 'nose', d: 'M45 38l11 3-11 3z' }));
  s.appendChild(svg('circle', { class: 'coal', cx: 45, cy: 58, r: 1.6 }));
  s.appendChild(svg('circle', { class: 'coal', cx: 45, cy: 66, r: 1.6 }));
  s.appendChild(svg('path', { class: 'hat', d: 'M34 28h22l-3-12h-16z' }));
  return s;
}

let mounted: (() => void) | null = null;

function mount(): () => void {
  const made: Element[] = [];
  const add = <T extends Element>(e: T, into: Element = document.body) => { into.appendChild(e); made.push(e); return e; };
  const live = lively();
  const stops: Array<() => void> = [];

  // ---- snow down the screen, on one canvas ----
  // 60-120 flakes by the size of the window, each its own size, speed and sway, a slow wind
  // across them all. The backing store follows the device pixel ratio (capped at 2); the loop
  // does nothing while the page is hidden, and a still screen gets one drawn frame instead.
  const canvas = add(document.createElement('canvas')) as HTMLCanvasElement;
  canvas.className = 'wt-snow';
  canvas.setAttribute('aria-hidden', 'true');
  const ctx = canvas.getContext('2d');
  type Flake = { x: number; y: number; r: number; v: number; sway: number; phase: number; a: number };
  let flakes: Flake[] = [];
  let w = 0, h = 0;
  const spawn = (anywhere: boolean): Flake => ({
    x: Math.random() * w, y: anywhere ? Math.random() * h : -4,
    r: 0.8 + Math.random() * 2.2, v: 18 + Math.random() * 34,
    sway: 3 + Math.random() * 7, phase: Math.random() * Math.PI * 2, a: 0.25 + Math.random() * 0.5,
  });
  const draw = (t: number) => {
    if (!ctx) return;
    ctx.clearRect(0, 0, w, h);
    ctx.fillStyle = '#eaf6ff';
    for (const f of flakes) {
      ctx.globalAlpha = f.a;
      ctx.beginPath();
      ctx.arc(f.x + Math.sin(t * 0.6 + f.phase) * f.sway, f.y, f.r, 0, Math.PI * 2);
      ctx.fill();
    }
    ctx.globalAlpha = 1;
  };
  const resize = () => {
    const dpr = Math.min(2, devicePixelRatio || 1);
    w = document.documentElement.clientWidth; h = innerHeight;
    canvas.width = Math.round(w * dpr); canvas.height = Math.round(h * dpr);
    ctx?.setTransform(dpr, 0, 0, dpr, 0, 0);
    const n = Math.max(60, Math.min(120, Math.round((w * h) / 14000)));
    flakes = Array.from({ length: n }, () => spawn(true));
    if (!live) draw(0);
  };
  resize();
  addEventListener('resize', resize);
  stops.push(() => removeEventListener('resize', resize));
  if (live && ctx) {
    let raf = 0, last = performance.now(), t = 0;
    const frame = (now: number) => {
      raf = requestAnimationFrame(frame);
      const dt = Math.min(0.05, (now - last) / 1000);
      last = now;
      if (document.hidden) return;
      t += dt;
      const wind = Math.sin(t * 0.25) * 12;
      for (const f of flakes) {
        f.y += f.v * dt * (0.6 + f.r / 3);
        f.x += wind * dt;
        if (f.y > h + 4) Object.assign(f, spawn(false));
        if (f.x < -20) f.x = w + 10; else if (f.x > w + 20) f.x = -10;
      }
      draw(t);
    };
    raf = requestAnimationFrame(frame);
    stops.push(() => cancelAnimationFrame(raf));
  }

  // ---- a garland of snowflakes on a thread under the header ----
  const bar = document.querySelector('.topbar');
  if (bar) {
    const g = add(div('wt-garland'), bar);
    const string = svg('svg', { viewBox: '0 0 1000 60', preserveAspectRatio: 'none', class: 'wt-string' });
    const n = Math.max(6, Math.min(14, Math.round(innerWidth / 110)));
    let d = 'M0 6';
    const span = 1000 / Math.ceil(n / 2);
    for (let x = 0; x < 999; x += span) d += ` Q${(x + span / 2).toFixed(0)} 46 ${Math.min(1000, x + span).toFixed(0)} 8`;
    string.appendChild(svg('path', { d }));
    g.appendChild(string);
    for (let i = 0; i < n; i++) {
      const l = document.createElement('span');
      l.style.setProperty('--x', `${((i + 0.5) / n) * 100}%`);
      l.style.setProperty('--i', String(i));
      l.appendChild(flake());
      g.appendChild(l);
    }
  }

  // ---- frost in the corners of the hero block and a few hero tiles ----
  const hero = document.querySelector<HTMLElement>('.hero, .page-hero');
  if (hero) {
    for (const corner of ['tl', 'tr']) {
      const f = add(div(`wt-frost ${corner}`), hero);
      f.appendChild(frost(90));
    }
  }
  const tiles = [...document.querySelectorAll<HTMLElement>('.htile')].filter((_, i) => i % 4 === 1).slice(0, 8);
  for (const tile of tiles) {
    const f = add(div(`wt-frost ${Math.random() < 0.5 ? 'tl' : 'br'}`), tile);
    f.appendChild(frost(46));
  }

  // ---- a snowman on the footer's edge ----
  // In page coordinates beside the column, the way Halloween's splats sit: the footer clips its
  // own children, so he stands just above its top edge rather than inside it.
  const foot = document.querySelector('.foot');
  if (foot) {
    const sm = add(div('wt-snowman'));
    sm.appendChild(snowman());
    const place = () => {
      const vw = document.documentElement.clientWidth;
      const gut = Math.max(0, (vw - Math.min(1200, vw)) / 2);
      sm.style.top = `${Math.round(foot.getBoundingClientRect().top + scrollY - 104)}px`;
      sm.style.right = `${Math.round(Math.max(10, gut * 0.35))}px`;
    };
    place();
    addEventListener('resize', place);
    stops.push(() => removeEventListener('resize', place));
  }

  return () => { for (const s of stops) s(); for (const e of made) e.remove(); };
}

/** Put winter's dressing up while the page wears it, and take it down when it does not. */
export function mountWinter(): void {
  const sync = () => {
    const on = document.documentElement.classList.contains('winter');
    if (on && !mounted) mounted = mount();
    else if (!on && mounted) { mounted(); mounted = null; }
  };
  sync();
  document.addEventListener('mm-look', sync);
}
