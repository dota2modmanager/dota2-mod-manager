#!/usr/bin/env node
/* global document, window, requestAnimationFrame, PerformanceObserver, getComputedStyle -- these run inside the page */
/**
 * How smooth the window is: the debug build on the sandbox, driven over DevTools, every tab opened
 * in turn and scrolled hard, with the frames and the long tasks counted.
 *
 *   node tools/dev/perf-stress.mjs [--theme=winter] [--cpu=4] [--out=e2e-output/perf.json] [--profile]
 *
 * For each tab: how long the switch took to settle, what the page costs while nobody touches it
 * (script, layout and style work per second, animation frames asked for), and a scroll of the
 * main pane by the wheel: frame times (p50, p95, worst), frames over 33 ms, long tasks.
 * --cpu slows the page's CPU by that factor, as a weak PC would. --profile writes a CPU profile of
 * the run beside --out (open it in DevTools' Performance panel), --profile=int of the presses and
 * keys only; build with MM_NOMINIFY=1 to read names in it. Always on the sandbox, always
 * with --write-jail=sandbox.
 *
 * Then the catalog's grid is walked the ways a list drawn only near the screen can go wrong, counting
 * what the eye would: a card in sight that stays invisible, an empty stretch where rows should be, a card
 * drawn twice. 4.15.1 went out with rows of cards at no opacity in every other
 * category, and every number above was good.
 *
 * --budget checks the run against tools/dev/perf-budget.json and exits 1 with what went over: a
 * window busy while idle, a jerky scroll, a long task, a slow press. Run it before a release
 * (node tools/dev/perf-stress.mjs --cpu=4 --theme=winter --budget); 4.15.0's idle loops would have
 * failed it on every screen.
 */
import fs from 'node:fs';
import path from 'node:path';
import { openWindow, root } from './tauri-window.mjs';

const opt = Object.fromEntries(process.argv.slice(2).map((a) => {
  const [k, v] = a.replace(/^--/, '').split('=');
  return [k, v ?? '1'];
}));
const out = path.resolve(root, opt.out || 'e2e-output/perf.json');
const cpu = Number(opt.cpu || 1);
if (!fs.existsSync(path.join(root, 'sandbox', 'userdata'))) { console.error('no sandbox: npm run sandbox:seed'); process.exit(1); }

const w = await openWindow({
  args: ['--user-data-dir=sandbox/userdata', '--write-jail=sandbox'],
  webviewData: path.join(root, 'sandbox', 'webview2'),
});
const { page } = w;
const cdp = await page.context().newCDPSession(page);
await cdp.send('Performance.enable');
if (cpu > 1) await cdp.send('Emulation.setCPUThrottlingRate', { rate: cpu });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

await page.waitForSelector('[data-view]', { timeout: 30000 });
await sleep(4000);
// the theme is worn the way a user's is, from the settings at start: the name on <html> alone gives the
// colours without the dressing, and the winter runs up to 4.15.1 were measured with no snow falling
let woreBefore;
if (opt.theme) {
  woreBefore = await page.evaluate(async (t) => {
    const was = (await window.api.settings.get()).theme;
    await window.api.settings.set('theme', t);
    return was;
  }, opt.theme);
  await page.reload();
  await page.waitForSelector('[data-view]', { timeout: 30000 });
  await sleep(4000);
}
// "what's new" opens over the window after a version bump and takes every wheel and press
for (let i = 0; i < 3 && await page.evaluate(() => [...document.querySelectorAll('.modal, [role="dialog"]')].some((e) => e.checkVisibility())); i++) {
  await page.keyboard.press('Escape');
  await sleep(600);
}

// the page keeps its own tally: every frame's time and every long task
await page.evaluate(() => {
  const raf = window.requestAnimationFrame.bind(window);
  const s = window.__perf = { frames: [], long: [], rafs: 0, on: false };
  // asks for frames only while a scroll is measured: a tally that always ran kept the page drawing at
  // the screen's full rate, and the idle numbers were partly its own
  let last = 0;
  const tick = (t) => { if (!s.on) { last = 0; return; } if (last) s.frames.push(t - last); last = t; raf(tick); };
  new PerformanceObserver((l) => { if (s.on) for (const e of l.getEntries()) s.long.push(Math.round(e.duration)); }).observe({ type: 'longtask', buffered: false });
  s.start = () => raf(tick);
  // every requestAnimationFrame the app asks for
  window.requestAnimationFrame = (cb) => { s.rafs++; return raf(cb); };
});

const metrics = async () => Object.fromEntries((await cdp.send('Performance.getMetrics')).metrics.map((m) => [m.name, m.value]));
const stats = (a) => {
  if (!a.length) return { n: 0 };
  const s = [...a].sort((x, y) => x - y);
  const q = (p) => Math.round(s[Math.min(s.length - 1, Math.floor(p * s.length))] * 10) / 10;
  return { n: a.length, p50: q(0.5), p95: q(0.95), max: q(1), over33: a.filter((x) => x > 33).length, over50: a.filter((x) => x > 50).length };
};

const tabs = await page.$$eval('[data-view]', (els) => [...new Set(els.map((e) => e.getAttribute('data-view')))]);
const report = { cpu, theme: opt.theme || null, tabs: {} };
if (opt.profile && opt.profile !== 'int') { await cdp.send('Profiler.enable'); await cdp.send('Profiler.start'); }

for (const tab of tabs) {
  const r = {};
  // the switch: from the click to two quiet frames
  r.switchMs = await page.evaluate(async (v) => {
    const t0 = performance.now();
    document.querySelector(`[data-view="${v}"]`)?.click();
    await new Promise((res) => requestAnimationFrame(() => requestAnimationFrame(res)));
    return Math.round(performance.now() - t0);
  }, tab);
  await sleep(2500);

  // idle: nobody touches it for 3 s
  const m0 = await metrics();
  await page.evaluate(() => { window.__perf.rafs = 0; });
  await sleep(3000);
  const m1 = await metrics();
  const idleRafs = await page.evaluate(() => window.__perf.rafs);
  r.idle = {
    scriptMsPerS: Math.round((m1.ScriptDuration - m0.ScriptDuration) * 1000 / 3),
    layoutMsPerS: Math.round((m1.LayoutDuration - m0.LayoutDuration) * 1000 / 3),
    styleMsPerS: Math.round((m1.RecalcStyleDuration - m0.RecalcStyleDuration) * 1000 / 3),
    taskMsPerS: Math.round((m1.TaskDuration - m0.TaskDuration) * 1000 / 3),
    layoutsPerS: Math.round((m1.LayoutCount - m0.LayoutCount) / 3),
    rafsPerS: Math.round(idleRafs / 3),
  };
  r.nodes = m1.Nodes;
  r.ambient = await page.evaluate(() => `${document.documentElement.dataset.ambient || "run"} focus=${document.hasFocus()}`);

  // scroll: the wheel over the middle of the window, down hard then back up
  const box = await page.evaluate(() => {
    const el = [...document.querySelectorAll('*')].filter((e) => {
      const cs = getComputedStyle(e);
      return /(auto|scroll)/.test(cs.overflowY) && e.scrollHeight > e.clientHeight + 200 && e.getClientRects().length && e.offsetParent !== null;
    }).sort((a, b) => b.clientHeight * b.clientWidth - a.clientHeight * a.clientWidth)[0];
    if (!el) return null;
    const b = el.getBoundingClientRect();
    return { x: b.x + b.width / 2, y: b.y + b.height / 2, h: el.scrollHeight, cls: el.className.toString().slice(0, 40) };
  });
  if (box) {
    await page.mouse.move(box.x, box.y);
    const ms0 = await metrics();
    await page.evaluate(() => { const p = window.__perf; p.frames = []; p.long = []; p.on = true; p.start(); });
    for (let i = 0; i < 40; i++) { await page.mouse.wheel(0, 400); await sleep(16); }
    for (let i = 0; i < 40; i++) { await page.mouse.wheel(0, -400); await sleep(16); }
    await sleep(300);
    const got = await page.evaluate(() => { const p = window.__perf; p.on = false; return { frames: p.frames, long: p.long }; });
    const ms1 = await metrics();
    r.scroll = {
      pane: box.cls, height: box.h, frames: stats(got.frames), longTasks: got.long.length, longestTask: Math.max(0, ...got.long),
      scriptMs: Math.round((ms1.ScriptDuration - ms0.ScriptDuration) * 1000),
      layoutMs: Math.round((ms1.LayoutDuration - ms0.LayoutDuration) * 1000),
      styleMs: Math.round((ms1.RecalcStyleDuration - ms0.RecalcStyleDuration) * 1000),
    };
  }
  report.tabs[tab] = r;
  console.log(tab.padEnd(10), JSON.stringify(r));
}

// interactions: real presses and keys through the input pipeline, each timed by the page's Event
// Timing from the press to the frame that showed its answer (what INP measures on the web)
await page.evaluate(() => {
  const s = window.__perf; s.events = [];
  new PerformanceObserver((l) => {
    for (const e of l.getEntries()) s.events.push({ name: e.name, dur: e.duration, delay: Math.round(e.processingStart - e.startTime), work: Math.round(e.processingEnd - e.processingStart) });
  }).observe({ type: 'event', durationThreshold: 16, buffered: false });
});
const centre = (sel) => page.evaluate((s) => {
  const el = [...document.querySelectorAll(s)].find((e) => e.checkVisibility() && e.getBoundingClientRect().width > 0);
  if (!el) return null;
  const b = el.getBoundingClientRect();
  return { x: b.x + b.width / 2, y: b.y + b.height / 2 };
}, sel);
const press = async (sel) => { const c = await centre(sel); if (c) await page.mouse.click(c.x, c.y); return !!c; };
const timed = async (label, fn) => {
  await page.evaluate(() => { window.__perf.events = []; });
  const t0 = Date.now();
  await fn();
  await sleep(400);
  const ev = await page.evaluate(() => window.__perf.events);
  const worst = ev.reduce((m, e) => (e.dur > m.dur ? e : m), { dur: 0 });
  report.interactions ||= {};
  report.interactions[label] = { worstMs: Math.round(worst.dur), name: worst.name, delay: worst.delay, work: worst.work, slow: ev.length, wallMs: Date.now() - t0 - 400 };
  console.log('  ', label.padEnd(22), JSON.stringify(report.interactions[label]));
};
console.log('interactions');
if (opt.profile === 'int') { await cdp.send('Profiler.enable'); await cdp.send('Profiler.setSamplingInterval', { interval: 200 }); await cdp.send('Profiler.start'); }
for (let round = 0; round < 2; round++) {
  for (const tab of tabs) await timed(`tab ${tab}#${round}`, () => press(`[data-view="${tab}"]`));
}
await press('[data-view="catalog"]'); await sleep(1500);
await timed('rail category', () => press('.rail-item:nth-child(3)'));
await sleep(1500);
await timed('open card', () => press('.card'));
await sleep(1200);
await timed('close card', () => page.keyboard.press('Escape'));
await sleep(600);
await timed('type search', async () => { await press('#globalSearch'); await page.keyboard.type('pudge arcana', { delay: 60 }); });
await sleep(1500);
await timed('clear search', async () => { await page.keyboard.press('Control+A'); await page.keyboard.press('Backspace'); });
await sleep(1000);
// a burst: the tabs pressed as fast as a hand can, then what the page still owes
await timed('tab burst', async () => { for (let i = 0; i < 3; i++) for (const tab of tabs) { const c = await centre(`[data-view="${tab}"]`); if (c) await page.mouse.click(c.x, c.y); } });

// the grid, after each thing that moves its window of drawn rows or changes the list
report.grid = {};
const pane = `(() => { let e = [...document.querySelectorAll('.grid')].find((g) => g.checkVisibility()); while (e && !/(auto|scroll)/.test(getComputedStyle(e).overflowY)) e = e.parentElement; return e; })()`;
const look = async (label) => {
  await sleep(1300); // past the longest entrance (catalog.css cardIn)
  const got = await page.evaluate((p) => {
    const box = eval(p);
    if (!box) return null;
    const b = box.getBoundingClientRect();
    const inSight = (el) => { const r = el.getBoundingClientRect(); return Math.min(r.bottom, b.bottom) - Math.max(r.top, b.top) > 4; };
    const cards = [...box.querySelectorAll('.grid .card')].filter(inSight);
    const keys = cards.map((c) => c.dataset.key).filter(Boolean); // a cosmetic's card has none
    return {
      cards: cards.length,
      unseen: cards.filter((c) => Number(getComputedStyle(c).opacity) < 0.95).length,
      twice: keys.length - new Set(keys).size,
      empty: [...box.querySelectorAll('.grid-more')].filter((g) => g.checkVisibility() && inSight(g)).length,
    };
  }, pane);
  report.grid[label] = got;
  console.log('  ', label.padEnd(26), JSON.stringify(got));
};
const toCategory = (id) => page.evaluate((c) => document.querySelector(`.rail [data-cat="${c}"], [data-cat="${c}"]`)?.click(), id);
const jump = (share) => page.evaluate(([p, k]) => { const e = eval(p); if (e) e.scrollTop = k * (e.scrollHeight - e.clientHeight); }, [pane, share]);
console.log('grid');
await press('[data-view="catalog"]'); await sleep(800);
for (const id of ['terrains', 'hero-items', 'hero-sounds', 'music']) {
  await toCategory(id); await look(`${id} open`);
  await jump(1); await look(`${id} end`);
  await jump(0.5); await look(`${id} middle`);
  await jump(0); await look(`${id} top`);
}
for (const id of ['terrains', 'hero-items', 'hero-sounds', 'music', 'hero-items']) { await toCategory(id); await sleep(60); }
await look('categories in a hurry');
await jump(0.4); await sleep(100);
await press('[data-view="library"]'); await sleep(400); await press('[data-view="catalog"]');
await look('back from another tab');
await press('#globalSearch'); await page.keyboard.type('a', { delay: 40 }); await look('search, one letter');
await page.keyboard.type('xe', { delay: 40 }); await look('search, narrowed');
await page.keyboard.press('Backspace'); await page.keyboard.press('Backspace'); await look('search, widened');
await page.keyboard.press('Backspace'); await look('search cleared');

if (opt.profile) {
  const { profile } = await cdp.send('Profiler.stop');
  fs.mkdirSync(path.dirname(out), { recursive: true });
  fs.writeFileSync(out.replace(/\.json$/, '.cpuprofile'), JSON.stringify(profile));
  // the heaviest functions by self time, to read without DevTools
  const self = new Map();
  const dt = profile.timeDeltas; const byId = new Map(profile.nodes.map((n) => [n.id, n]));
  profile.samples.forEach((id, i) => {
    const n = byId.get(id); const f = n.callFrame;
    const k = `${f.functionName || '(anon)'} ${path.basename(f.url || '')}:${f.lineNumber + 1}`;
    self.set(k, (self.get(k) || 0) + (dt[i] || 0) / 1000);
  });
  report.top = [...self].sort((a, b) => b[1] - a[1]).slice(0, 25).map(([k, v]) => `${Math.round(v)}ms ${k}`);
  console.log(report.top.join('\n'));
}

fs.mkdirSync(path.dirname(out), { recursive: true });
fs.writeFileSync(out, JSON.stringify(report, null, 2));
if (woreBefore !== undefined) await page.evaluate((t) => window.api.settings.set('theme', t), woreBefore);
await w.close();

if (opt.budget) {
  const budget = JSON.parse(fs.readFileSync(path.join(root, 'tools', 'dev', 'perf-budget.json'), 'utf8'));
  const over = overBudget(report, budget, cpu);
  console.log(over.length ? `over budget (${over.length}):\n  ${over.join('\n  ')}` : 'within budget');
  process.exitCode = over.length ? 1 : 0;
}

/** What in a run went past the budget, one line each. The millisecond limits are for --cpu=4 and scale
 *  with it; a frame's time does not, since it is held to the screen's refresh whatever the CPU. */
function overBudget(r, b, rate) {
  const k = rate / 4;
  const out = [];
  const check = (what, got, limit, scale = true) => {
    const at = scale ? Math.round(limit * k) : limit;
    if (got > at) out.push(`${what}: ${got} > ${at}`);
  };
  for (const [tab, t] of Object.entries(r.tabs)) {
    check(`${tab} idle ms/s`, t.idle.taskMsPerS, b.idleTaskMsPerS);
    if (t.scroll?.frames?.n) check(`${tab} scroll p95 ms`, t.scroll.frames.p95, b.scrollP95Ms, false);
    if (t.scroll) check(`${tab} scroll longest task ms`, t.scroll.longestTask, b.scrollLongestTaskMs);
  }
  for (const [label, g] of Object.entries(r.grid || {})) {
    if (g && g.unseen + g.twice + g.empty > 0) out.push(`grid, ${label}: ${g.unseen} cards unseen, ${g.twice} drawn twice, ${g.empty} empty stretches in sight`);
  }
  for (const [label, i] of Object.entries(r.interactions || {})) check(`${label} ms`, i.worstMs, b.interactionWorstMs);
  return out;
}
