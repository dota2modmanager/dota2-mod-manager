// The map window's frame times while the camera moves: node mapperf.mjs <out.json> [cpuprofile]
// Same jail as mapshot-multi.mjs (the real game read only, writes held to Tools/re/jail).
import fs from 'node:fs';
import path from 'node:path';
import { openWindow } from 'file:///C:/Users/user/Desktop/dota2-mod-manager/tools/dev/tauri-window.mjs';

const [out, prof] = process.argv.slice(2);
const JAIL = path.resolve('C:/Users/user/Tools/re/jail');
const USER = path.join(JAIL, 'ud');
const app = await openWindow({ args: [`--user-data-dir=${USER}`, `--write-jail=${JAIL}`], size: { width: 1440, height: 900 }, ...(process.env.WV ? { webviewData: process.env.WV } : {}) });
const result = {};
try {
  const { page } = app;
  // count the draws and triangles of each frame, before the map makes its context
  await page.evaluate(() => {
    const w = globalThis;
    w.__perf = { draws: 0, tris: 0, frames: [], long: [] };
    for (const P of [WebGL2RenderingContext.prototype]) {
      for (const name of ['drawElements', 'drawArrays', 'drawElementsInstanced', 'drawArraysInstanced', 'drawRangeElements']) {
        const f = P[name];
        P[name] = function (...a) { w.__perf.draws++; const n = name.startsWith('drawArrays') ? a[2] : a[1]; w.__perf.tris += (n / 3) * (name.endsWith('Instanced') ? a[a.length - 1] : 1); return f.apply(this, a); };
      }
    }
    w.__perf.links = [];
    const ss = P => { const f = P.shaderSource; P.shaderSource = function (sh, src) { sh.__name = (/#define SHADER_NAME (.*)/.exec(src) || [])[1] || src.slice(0, 80).replace(/\s+/g, ' '); sh.__len = src.length; sh.__src = src; return f.call(this, sh, src); }; };
    ss(WebGL2RenderingContext.prototype);
    const at = WebGL2RenderingContext.prototype.attachShader;
    WebGL2RenderingContext.prototype.attachShader = function (pr, sh) { if (sh.__name) pr.__name = sh.__name; (pr.__srcs ||= []).push(sh.__src); return at.call(this, pr, sh); };
    const gi = WebGL2RenderingContext.prototype.getProgramInfoLog;
    WebGL2RenderingContext.prototype.getProgramInfoLog = function (pr) { const t = performance.now(); const r = gi.call(this, pr); const d = performance.now() - t; w.__perf.links.push([Math.round(t), Math.round(d), pr.__name + (d > 5 && performance.now() > 0 ? ' fb=' + !!this.getParameter(this.FRAMEBUFFER_BINDING) + ' ' + (new Error().stack || '').split(String.fromCharCode(10)).slice(2, 9).map((l) => l.trim()).join(' < ') : '')]); if (d > 300) (w.__perf.slow ||= []).push(pr.__srcs); return r; };
    new PerformanceObserver((l) => { for (const e of l.getEntries()) w.__perf.long.push([Math.round(e.startTime), Math.round(e.duration)]); }).observe({ type: 'longtask', buffered: true });
  });
  await page.waitForTimeout(6000);
  for (const label of ['Do not show', 'Already done', 'Remind me later', 'Не показывать', 'Уже сделал', 'Напомнить позже']) await page.getByText(label, { exact: true }).click({ timeout: 800 }).catch(() => {});
  await page.keyboard.press('Escape');
  await page.waitForTimeout(800);
  for (const v of await page.$$eval('[data-view]', (els) => els.map((e) => e.dataset.view))) {
    await page.click(`[data-view="${v}"]`);
    if (await page.$('.rail-item[data-cat="terrains"]')) break;
  }
  await page.click('.rail-item[data-cat="terrains"]');
  await page.getByText(/^(Map of your own|Своя карта)$/).first().click({ timeout: 30000 });
  const t0 = Date.now();
  // wait until the map's own progress line is gone (the first build of its cache takes minutes)
  await page.waitForTimeout(3000);
  await page.waitForFunction(() => { const c = document.querySelector('canvas'); const host = c?.parentElement?.parentElement ?? document.body;
    return c && !/Getting the map|Loading the map|Putting the map|Готовлю карту|Загружаю карту|Собираю карту|Режу|Достаю/.test(host.innerText); }, null, { timeout: 900000, polling: 1000 });
  await page.waitForTimeout(Number(process.env.WAIT || 8000));
  result.loadWaitMs = Date.now() - t0;
  const canvas = await page.$('canvas');
  const b = await canvas.boundingBox();
  const cx = b.x + b.width / 2, cy = b.y + b.height / 2;
  const sample = async (label, act) => {
    await page.evaluate(() => {
      const p = globalThis.__perf; p.draws = 0; p.tris = 0; p.frames = []; p.long = []; p.t0 = performance.now();
      let last = performance.now(); const gen = (p.gen = (p.gen || 0) + 1);
      const loop = (t) => { if (p.gen !== gen) return; p.frames.push(t - last); last = t; requestAnimationFrame(loop); };
      requestAnimationFrame(loop);
    });
    const cdp = prof ? await page.context().newCDPSession(page) : null;
    if (cdp) { await cdp.send('Profiler.enable'); await cdp.send('Profiler.setSamplingInterval', { interval: 200 }); await cdp.send('Profiler.start'); }
    const w0 = Date.now();
    await act();
    const wall = Date.now() - w0;
    if (cdp) { const { profile } = await cdp.send('Profiler.stop'); fs.writeFileSync(`${prof}-${label}.cpuprofile`, JSON.stringify(profile)); }
    const r = await page.evaluate(() => {
      const p = globalThis.__perf; p.gen++;
      const f = p.frames.slice(1).sort((a, b) => a - b);
      const q = (x) => Math.round(f[Math.min(f.length - 1, Math.floor(x * f.length))] || 0);
      return { frames: f.length, p50: q(0.5), p90: q(0.9), p99: q(0.99), max: Math.round(f[f.length - 1] || 0),
        drawsPerFrame: Math.round(p.draws / Math.max(1, f.length)), mtrisPerFrame: +(p.tris / Math.max(1, f.length) / 1e6).toFixed(2),
        long: p.long.filter(([s]) => s >= p.t0).map(([, d]) => d),
        links: p.links.filter(([s]) => s >= p.t0).map(([, d, n]) => `${d}ms ${n}`) };
    });
    result[label] = { wallMs: wall, ...r };
    console.log(label, JSON.stringify(result[label]));
  };
  await sample('idle', () => page.waitForTimeout(3000));
  await sample('drag', async () => {
    await page.mouse.move(cx, cy); await page.mouse.down();
    for (let i = 0; i < 120; i++) { await page.mouse.move(cx + Math.sin(i / 10) * 300, cy + Math.cos(i / 13) * 200); await page.waitForTimeout(16); }
    await page.mouse.up();
  });
  await sample('keys', async () => {
    await page.mouse.move(cx, cy);
    for (const k of ['w', 'd', 's', 'a']) { await page.keyboard.down(k); await page.waitForTimeout(1200); await page.keyboard.up(k); }
  });
  await sample('tour', async () => {
    await page.mouse.move(cx, cy);
    await page.keyboard.down('Shift');
    for (const [k, ms] of [['s', 2500], ['a', 2500], ['w', 5000], ['d', 5000], ['s', 5000], ['a', 2500], ['w', 2500]]) { await page.keyboard.down(k); await page.waitForTimeout(ms); await page.keyboard.up(k); }
    await page.keyboard.up('Shift');
  });
  await sample('wheel', async () => {
    for (let i = 0; i < 6; i++) { await page.mouse.wheel(0, i < 3 ? 120 : -120); await page.waitForTimeout(400); }
  });
  fs.writeFileSync(out + '.slow.json', JSON.stringify(await page.evaluate(() => globalThis.__perf.slow || []), null, 1));
  if (process.env.SHOT) await page.screenshot({ path: process.env.SHOT });
} catch (e) {
  console.error(String(e));
  console.error(app.log.join('').split('\n').slice(-30).join('\n'));
  process.exitCode = 1;
} finally {
  fs.writeFileSync(out, JSON.stringify(result, null, 2));
  await app.close();
}
