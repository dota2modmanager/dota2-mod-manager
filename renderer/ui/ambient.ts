/* The window's ambient motion: the loops that run for looks only (the garland, the glows, the
 * badges, the event's twinkles, the snow) and how often and when they may move.
 *
 * In WebView2 a running CSS animation, even one the compositor could turn alone, costs a full
 * frame of the page at every display refresh: style, paint and commit for the whole document,
 * 60 to 180 times a second. Measured on the sandbox with the processor slowed four times
 * (tools/dev/perf-stress.mjs, 2026-12-11), an untouched window spent 400-600 ms of every second
 * on them in the plain themes and 700-1000 ms in the winter one: the page's thread was busy almost
 * all the time, so a click, a key or a press on the title bar waited behind frames nobody needed.
 * A press on the title bar that reached Windows after the button was up left the window following
 * the mouse with nothing to let go of.
 *
 * So the loops do not run on the display's clock. Every loop that repeats forever is taken over
 * here: paused, then moved on by hand STEP_MS at a time. A glow or a slow swing looks the same at
 * 20 steps a second and costs a third to a ninth of what it did. And they stop whenever they are
 * in the way, and nothing about them is lost:
 * - the window is hidden, minimised or in the tray: nobody sees them;
 * - the window is not the one in front (the game is): they wait until it is again;
 * - the user is doing something (a wheel, a press, a key): they hold still until a moment after.
 *   Not the winter dressing (.wsn): the snow falls over the whole window, and a snowfall that
 *   hangs in the air on every turn of the wheel reads as broken (4.15.1). With the
 *   processor slowed four times a catalog scroll went from 5.7 to 6.3 ms a frame at p95 for it.
 * A loop that shows work going on (a loading ring) keeps its own clock: it is how the user knows.
 * It holds still only while it is out of the window, where nobody sees it.
 * So does a card's glow, which runs only while the card is under the pointer by its own rule.
 *
 * Code with its own loop (ui/snow.ts) asks ambientState() and listens with onAmbient(). */

/** what holds the loops still: 'hidden', 'away' (another window in front), 'busy' (the user acts) */
type Reason = 'hidden' | 'away' | 'busy';
const reasons = new Set<Reason>();
/** how long after the last wheel, press or key the loops stay still, ms */
const BUSY_MS = 650;
/** one step of the ambient clock, ms: 20 steps a second */
const STEP_MS = 50;
/** how often the page is looked over for loops that started since, ms */
const SCAN_MS = 1000;
/** loops that show work going on, left on the display's clock: the loading rings of base.css,
 *  catalog.css (the 3D preview's) and creator.css */
const WORKING = new Set(['spin', 'preview3dSpin', 'creatorSpin']);

export type AmbientState = 'run' | 'busy' | 'off';
const listeners = new Set<(s: AmbientState) => void>();

/** 'run': loops may run; 'busy': the user is acting, loops hold still; 'off': nobody sees the window. */
export function ambientState(): AmbientState {
  if (reasons.has('hidden') || reasons.has('away')) return 'off';
  return reasons.size ? 'busy' : 'run';
}
/** Call `cb` whenever ambientState() changes; returns the way to stop listening. */
export function onAmbient(cb: (s: AmbientState) => void): () => void {
  listeners.add(cb);
  return () => { listeners.delete(cb); };
}

/** Whether an animation is a loop this clock should drive. */
export function isAmbientLoop(name: string, iterations: number, target: Element | null): boolean {
  if (iterations !== Infinity || WORKING.has(name)) return false;
  // a card's glow is run and stopped by its own :hover rule (themes.css); a paused-by-hand
  // animation no longer listens to that rule
  return !target?.closest('.card');
}

/** the loops taken over, each with where its timeline started, in performance.now() time */
const driven = new Map<Animation, number>();
let lastScan = -Infinity;
/** when the loops were last moved on; `driven` is kept as of this moment */
let stepped = 0;
/** loops that go on while the user is busy */
const WINTER = '.wsn';

/* A loading ring keeps the display's clock only while it can be seen. The catalog's cards each
 * show one until their picture arrives, and a lazy picture below the fold does not start to load
 * until it is scrolled near: six of them turning out of sight kept the idle catalog at 54 ms of
 * every second instead of 5 (tools/dev/perf-stress.mjs, 4x slower processor, 2026-12-12). So a
 * ring whose element is out of the window holds still and turns again the moment it comes in. */
/** whether each element with a loading ring is in sight, as the observer last said */
const inSight = new WeakMap<Element, boolean>();
const ringsOf = (el: Element) =>
  el.getAnimations({ subtree: true }).filter((a) => WORKING.has((a as CSSAnimation).animationName || ''));
const sight = typeof IntersectionObserver === 'undefined' ? null : new IntersectionObserver((entries) => {
  for (const e of entries) {
    // an element taken out of the page is let go, or the observer would keep it alive
    if (!e.target.isConnected) { sight?.unobserve(e.target); inSight.delete(e.target); continue; }
    inSight.set(e.target, e.isIntersecting);
    for (const a of ringsOf(e.target)) {
      if (e.isIntersecting && a.playState === 'paused') a.play();
      else if (!e.isIntersecting && a.playState === 'running') a.pause();
    }
  }
});

/** A loading ring found running: watched from now on, and held still while out of sight. */
function watchRing(a: Animation, target: Element | null): void {
  if (!sight || !target) return;
  if (!inSight.has(target)) {
    // the observer answers at once with where it stands; until then it counts as seen
    inSight.set(target, true);
    sight.observe(target);
  } else if (!inSight.get(target)) {
    a.pause();
  }
}

/** Take over the loops that started since; step() or the clock's return brings them to the present. */
function scan(now: number): void {
  lastScan = now;
  for (const a of document.getAnimations()) {
    if (driven.has(a) || a.playState !== 'running') continue;
    const timing = a.effect?.getTiming();
    const target = (a.effect as KeyframeEffect | null)?.target ?? null;
    if (WORKING.has((a as CSSAnimation).animationName || '')) { watchRing(a, target); continue; }
    if (!timing || !isAmbientLoop((a as CSSAnimation).animationName || '', Number(timing.iterations), target)) continue;
    const at = Number(a.currentTime) || 0;
    a.pause();
    driven.set(a, stepped - at);
  }
}

function step(now: number): void {
  const busyNow = ambientState() === 'busy';
  const gap = now - stepped;
  stepped = now;
  for (const [a, from] of driven) {
    const target = (a.effect as KeyframeEffect | null)?.target;
    // a loop whose rule went away (the element left, the class changed) is done
    if (a.playState === 'idle' || !target?.isConnected) { driven.delete(a); continue; }
    // held still: its start moves along with the clock, so it goes on from where it stands
    if (busyNow && !target.closest(WINTER)) { driven.set(a, from + gap); continue; }
    a.currentTime = now - from;
  }
}

let timer: ReturnType<typeof setTimeout> | null = null;
/** Whether the clock goes in this state: for all the loops, or the winter's alone while the user is busy. */
const ticks = (s: AmbientState) => s === 'run' || (s === 'busy' && document.querySelector(WINTER) !== null);
function tick(): void {
  timer = null;
  requestAnimationFrame((now) => {
    if (!ticks(ambientState())) return;
    if (now - lastScan >= SCAN_MS) scan(now);
    step(now);
    schedule();
  });
}
function schedule(): void {
  if (!timer) timer = setTimeout(tick, STEP_MS);
}

let last: AmbientState = 'run';
function apply(): void {
  const now = ambientState();
  if (now === last) return;
  const was = last;
  last = now;
  document.documentElement.dataset.ambient = now;
  const t = performance.now();
  if (was === 'run') {
    // whatever runs on its own goes under the clock before the clock stops
    scan(t);
  }
  if (!ticks(was)) {
    // the loops go on from where they stood, not from where they would be
    const gap = t - stepped;
    for (const [a, from] of driven) driven.set(a, from + gap);
    stepped = t;
  }
  if (ticks(now)) schedule();
  for (const cb of listeners) cb(now);
}

function set(r: Reason, on: boolean): void {
  if (on === reasons.has(r)) return;
  if (on) reasons.add(r); else reasons.delete(r);
  apply();
}

let busyTimer: ReturnType<typeof setTimeout> | null = null;
let pressed = false;
function busy(): void {
  set('busy', true);
  if (busyTimer) clearTimeout(busyTimer);
  busyTimer = setTimeout(() => { busyTimer = null; if (!pressed) set('busy', false); }, BUSY_MS);
}

if (typeof document !== 'undefined') {
  const hidden = () => set('hidden', document.hidden);
  document.addEventListener('visibilitychange', hidden);
  window.addEventListener('blur', () => set('away', true));
  window.addEventListener('focus', () => set('away', false));
  hidden();
  if (!document.hasFocus()) set('away', true);
  const opts = { capture: true, passive: true } as const;
  for (const type of ['wheel', 'keydown', 'touchmove'] as const) document.addEventListener(type, busy, opts);
  // a scroll from a scrollbar or the keyboard: wheel alone misses those
  document.addEventListener('scroll', busy, opts);
  document.addEventListener('pointerdown', (e) => {
    // a press on the title bar moves the window and the snow follows that move (ui/snow.ts); a
    // press on the winter layer is the shovel, the snowman or the sack: those are the motion itself
    if (e.target instanceof Element && e.target.closest('#titlebar, .wsn')) return;
    pressed = true;
    busy();
  }, opts);
  const up = () => { if (pressed) { pressed = false; busy(); } };
  document.addEventListener('pointerup', up, opts);
  document.addEventListener('pointercancel', up, opts);
  if (ambientState() === 'run') schedule();
}
