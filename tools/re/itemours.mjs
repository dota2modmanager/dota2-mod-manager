// Our 3D preview of a hero trying on one item (the item builder's try-on, nothing installed), to set
// beside the game's item page (itemshot.sh). The real game is read through junctions; the app runs in
// a write jail.
//   node itemours.mjs <hero name as its tile says, e.g. Anti-Mage> <item id> <out.png> [jail folder]
//   node itemours.mjs - list -            every row of items.tsv (id, hero), saved as ref/our_<id>.png
//                                          (ONLY=id,id to pick rows), one app session for all
// Needs the repo's debug build (cargo build -p dota2-mod-manager).
import fs from 'node:fs';
import path from 'node:path';
import { openWindow } from 'file:///C:/Users/user/Desktop/dota2-mod-manager/tools/dev/tauri-window.mjs';

const [heroArg, itemArg, outArg, jailArg] = process.argv.slice(2);
if (!heroArg || !itemArg || !outArg) { console.error('usage: node itemours.mjs <hero> <item id> <out.png> [jail]'); process.exit(2); }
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

const only = process.env.ONLY ? process.env.ONLY.split(',') : null;
const list = itemArg === 'list'
  ? fs.readFileSync('C:/Users/user/Tools/re/items.tsv', 'utf8').trim().split(/\r?\n/).map((l) => l.split('\t')).filter((r) => !only || only.includes(r[0]))
  : [[itemArg, heroArg]];
const shown = '#preview3d[data-status="shown"], #preview3d[data-status="failed"], #preview3d[data-status="no-tool"]';
const status = (page) => page.evaluate(() => document.querySelector('#preview3d')?.dataset.status ?? null);

const app = await openWindow({ args: [`--user-data-dir=${USER}`, `--write-jail=${JAIL}`], size: { width: 1600, height: 1000 } });
try {
  const { page } = app;
  await page.waitForTimeout(6000);
  for (const label of ['Do not show', 'Already done', 'Remind me later']) await page.getByText(label, { exact: true }).click({ timeout: 1500 }).catch(() => {});
  await page.keyboard.press('Escape');
  await page.waitForTimeout(800);
  await page.click('[data-view="items"]');
  await page.waitForSelector('.rail-item[data-cat="cosmetic:items"]', { timeout: 60000 });
  await page.click('.rail-item[data-cat="cosmetic:items"]');
  for (const [item, hero] of list) {
    const out = itemArg === 'list' ? `C:/Users/user/Tools/re/ref/our_${item}.png` : outArg;
    const t0 = Date.now();
    try {
      if (await page.$('#modalCloseBtn')) { await page.click('#modalCloseBtn'); await page.waitForTimeout(1200); }
      const tile = `[data-item-hero="${hero}"]`;
      await page.waitForSelector(tile, { timeout: 30000 });
      await page.click(tile);
      await page.waitForSelector(shown, { timeout: 300000 });
      // the slot whose pane lists the item
      const slots = await page.$$eval('[data-item-slot]', (els) => els.map((e) => e.dataset.itemSlot));
      let found = null;
      for (const s of slots) {
        await page.click(`[data-item-slot="${s}"]`);
        await page.waitForTimeout(700);
        if (await page.$(`[data-item-option="${item}"]`)) { found = s; break; }
      }
      if (!found) throw new Error(`no slot lists item ${item} (slots: ${slots.join(' ')})`);
      await page.click(`[data-item-option="${item}"]`);
      // the stage leaves "shown" while it loads the new look, then comes back
      await page.waitForFunction(() => document.querySelector('#preview3d')?.dataset.status !== 'shown', null, { timeout: 8000 }).catch(() => {});
      await page.waitForSelector(shown, { timeout: 600000 });
      // a look made for the first time (an arcana's body) builds for a minute or more under "Equipping skin..."
      await page.waitForFunction(() => !/Equipping skin/.test(document.body.innerText), null, { timeout: 600000 }).catch(() => {});
      await page.waitForSelector(shown, { timeout: 600000 });
      await page.waitForTimeout(Number(process.env.WAIT || 6000));
      // the window's picture cut to the stage (an element's own screenshot can come out a frame behind)
      const box = await page.locator('#preview3d').boundingBox();
      await page.screenshot({ path: out, clip: box });
      if (process.env.FULL) await page.screenshot({ path: out.replace(/\.png$/, '.window.png') });
      if (process.env.PROBE) {
        const [fx, fy] = process.env.PROBE.split(',').map(Number);
        const rows = await page.evaluate(([fx, fy]) => {
          const v = globalThis.__probeViewer; if (!v) return ['no viewer'];
          const cam = v.camera, out = [];
          v.scene.updateMatrixWorld(true);
          v.scene.traverseVisible((o) => {
            if (!o.isMesh && !o.isPoints && !o.isLine && !o.isSprite) return;
            o.geometry.computeBoundingBox?.(); const b = o.geometry.boundingBox; if (!b) return;
            const c = b.min.clone().add(b.max).multiplyScalar(0.5).applyMatrix4(o.matrixWorld).project(cam);
            const x = (c.x + 1) / 2, y = (1 - c.y) / 2;
            const d = Math.hypot(x - fx, y - fy);
            const chain = []; for (let t = o; t; t = t.parent) chain.push((t.name || t.type) + (t.userData && Object.keys(t.userData).length ? JSON.stringify(t.userData).slice(0, 120) : ''));
            out.push([d, `${x.toFixed(2)},${y.toFixed(2)} ${o.type} mat=${o.material?.name || o.material?.type} ${chain.slice(0, 6).join(' < ')}`]);
          });
          return out.sort((a, b) => a[0] - b[0]).slice(0, 25).map((r) => r[0].toFixed(3) + ' ' + r[1]);
        }, [fx, fy]);
        console.log(rows.join(String.fromCharCode(10)));
      }
      if (process.env.EVAL) console.log(JSON.stringify(await page.evaluate(process.env.EVAL), null, 1));
      if (process.env.EVALSHOT) { await page.waitForTimeout(800); await page.screenshot({ path: out.replace(/\.png$/, '.eval.png') }); }
      if (process.env.PROBE2) {
        const rows = await page.evaluate((needle) => {
          const v = globalThis.__probeViewer, out = [];
          v.scene.traverse((o) => { if (!o.isMesh || !o.name.includes(needle)) return;
            const m = o.material; const u = m.userData?.hero || m.uniforms || {};
            const keys = Object.keys(u).filter((k) => /Warp|Detail|Masks|Illum|Fresnel|Rim/.test(k)).map((k) => k + '=' + (u[k].value?.isTexture ? (u[k].value.image ? 'tex' : 'tex-empty') : JSON.stringify(u[k].value)).slice(0, 60));
            out.push(`${o.name} ${m.type} ${m.name} map=${!!m.map} emissive=${m.emissive?.getHexString()} ${JSON.stringify(m.userData).slice(0, 200)} :: ${keys.join(' ')}`); });
          return out;
        }, process.env.PROBE2);
        console.log(rows.join(String.fromCharCode(10)));
      }
      console.log(await status(page), found, out, `${Math.round((Date.now() - t0) / 1000)}s`);
    } catch (e) {
      console.error(item, String(e).split('\n')[0]);
      await page.screenshot({ path: out.replace(/\.png$/, '.fail.png') }).catch(() => {});
    }
  }
} catch (e) {
  console.error(String(e));
  console.error(app.log.join('').split('\n').slice(-30).join('\n'));
  process.exitCode = 1;
} finally {
  await app.close();
}
