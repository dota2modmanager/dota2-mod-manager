// Our 3D map (the "Map of your own" window), photographed for comparison with the game.
//   node mapshot.mjs <out.png> [eval-js-before-shot]
// Needs the repo's debug build. Same jail as ourshot.mjs (the real game through junctions).
import fs from 'node:fs';
import path from 'node:path';
import { openWindow } from 'file:///C:/Users/user/Desktop/dota2-mod-manager/tools/dev/tauri-window.mjs';

const [out, pre] = process.argv.slice(2);
const JAIL = path.resolve('C:/Users/user/Tools/re/jail');
const USER = path.join(JAIL, 'ud');
const app = await openWindow({ args: [`--user-data-dir=${USER}`, `--write-jail=${JAIL}`], size: { width: 1600, height: 1000 } });
try {
  const { page } = app;
  await page.waitForTimeout(6000);
  for (const label of ['Do not show', 'Already done', 'Remind me later']) await page.getByText(label, { exact: true }).click({ timeout: 1500 }).catch(() => {});
  await page.keyboard.press('Escape');
  await page.waitForTimeout(800);
  for (const v of await page.$$eval('[data-view]', (els) => els.map((e) => e.dataset.view))) {
    await page.click(`[data-view="${v}"]`);
    if (await page.$('.rail-item[data-cat="terrains"]')) break;
  }
  await page.click('.rail-item[data-cat="terrains"]');
  await page.getByText('Map of your own', { exact: true }).first().click({ timeout: 30000 });
  // the map loads and compiles its materials
  await page.waitForTimeout(Number(process.env.WAIT || 60000));
  if (pre) { console.log(JSON.stringify(await page.evaluate(fs.readFileSync(pre, 'utf8')))); await page.waitForTimeout(1500); }
  const canvas = await page.$('.decor-modal canvas, .modal canvas');
  if (canvas) await canvas.screenshot({ path: out });
  await page.screenshot({ path: out.replace(/\.png$/, '.window.png') });
  console.log('ok', out);
} catch (e) {
  console.error(String(e)); await app.page.screenshot({ path: out.replace(/.png$/, '.fail.png') }).catch(() => {});
  console.error(app.log.join('').split('\n').slice(-30).join('\n'));
  process.exitCode = 1;
} finally {
  await app.close();
}
