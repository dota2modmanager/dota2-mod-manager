// Our 3D preview of a hero in stock items, photographed the way the app shows it, beside the game's
// loadout reference. The real game is read through junctions; the app runs in a write jail.
//   node ourshot.mjs <hero, e.g. tidehunter> <out.png> [jail folder]
// Needs the repo's debug build (cargo build -p dota2-mod-manager).
import fs from 'node:fs';
import path from 'node:path';
import { openWindow } from 'file:///C:/Users/user/Desktop/dota2-mod-manager/tools/dev/tauri-window.mjs';

const [hero, out, jailArg] = process.argv.slice(2);
if (!hero || !out) { console.error('usage: node ourshot.mjs <hero> <out.png> [jail]'); process.exit(2); }
const JAIL = path.resolve(jailArg ?? 'C:/Users/user/Tools/re/jail');
const REAL = 'C:/Program Files (x86)/Steam/steamapps/common/dota 2 beta/game';
const GAME = path.join(JAIL, 'g', 'game');
const USER = path.join(JAIL, 'ud');
if (!fs.existsSync(GAME)) {
  fs.mkdirSync(path.join(GAME, 'dota_russian'), { recursive: true });
  for (const n of ['dota', 'bin', 'core']) fs.symlinkSync(path.join(REAL, n), path.join(GAME, n), 'junction');
}
fs.mkdirSync(USER, { recursive: true });
const HAVE = path.join(process.env.APPDATA, 'Dota 2 Mod Manager', 'toolchain');
if (!fs.existsSync(path.join(USER, 'toolchain')) && fs.existsSync(HAVE)) fs.symlinkSync(HAVE, path.join(USER, 'toolchain'), 'junction');
const settings = path.join(USER, 'settings.json');
// 'wx' writes only a file that is not there yet, in one step: no window between a check and the write
try { fs.writeFileSync(settings, JSON.stringify({ dotaGamePath: GAME, uiLang: 'en', langPromptSeen: true, toolsPromptSeen: true }), { flag: 'wx' }); } catch (e) { if (e.code !== 'EEXIST') throw e; }

const app = await openWindow({ args: [`--user-data-dir=${USER}`, `--write-jail=${JAIL}`], size: { width: 1600, height: 1000 } });
try {
  const { page } = app; page.on("console", (m) => { const t = m.text(); if (/3D preview|unsupported|warn/i.test(t)) console.log("CONSOLE", t.slice(0, 3000)); }); page.on("pageerror", (e) => console.log("PAGEERR", String(e).slice(0, 500)));
  // the first-run 18+ question, then the Items section
  await page.waitForTimeout(6000);
  for (const label of ['Do not show', 'Already done', 'Remind me later']) await page.getByText(label, { exact: true }).click({ timeout: 1500 }).catch(() => {});
  await page.keyboard.press('Escape');
  await page.waitForTimeout(800);
  await page.click('[data-view="items"]');
  await page.waitForSelector('.rail-item[data-cat="cosmetic:items"]', { timeout: 60000 });
  await page.click('.rail-item[data-cat="cosmetic:items"]');
  console.log(await page.evaluate(() => [...document.querySelectorAll("[data-item-hero]")].slice(0, 5).map((e) => e.dataset.itemHero).join(" ")));
  const tile = `[data-item-hero="${hero}"]`;
  await page.waitForSelector(tile, { timeout: 30000 });
  await page.evaluate(() => { const api = window.api.preview3d, orig = api.models; window.__probe = []; api.models = async (h, s) => { const r = await orig(h, s); window.__probe.push({ h, slots: s.map((x) => x.slot + "=" + x.stock), particles: (r.particles || []).map((p) => p.part + ":" + (p.def?.name || p.def?.path || Object.keys(p.def || {}).join("/"))), missing: r.missing }); return r; }; });
  await page.click(tile);
  await page.waitForSelector('#preview3d[data-status="shown"], #preview3d[data-status="failed"], #preview3d[data-status="no-tool"]', { timeout: 300000 });
  const status = await page.getAttribute('#preview3d', 'data-status');
  await page.waitForTimeout(5000);
  if (process.env.BD_OPACITY) await page.evaluate((v) => document.querySelectorAll('.preview3d-backdrop-image').forEach((e) => e.style.setProperty('--bd-opacity', v)), process.env.BD_OPACITY);
  if (process.env.BD_OPACITY) await page.waitForTimeout(300);
  if (process.env.PRE) { await page.evaluate(process.env.PRE); await page.waitForTimeout(1500); }
  await page.locator("#preview3d").screenshot({ path: out });
  await page.screenshot({ path: out.replace(/\.png$/, '.window.png') });
  console.log(status, out); if (process.env.DUMP) console.log(JSON.stringify(await page.evaluate(fs.readFileSync(process.env.DUMP, "utf8")), null, 0)); else console.log(JSON.stringify(await page.evaluate(() => window.__probe), null, 1));
} catch (e) {
  console.error(String(e)); await app.page.screenshot({ path: out.replace(/.png$/, '.fail.png') }).catch(() => {});
  console.error(app.log.join('').split('\n').slice(-30).join('\n'));
  process.exitCode = 1;
} finally {
  await app.close();
}
