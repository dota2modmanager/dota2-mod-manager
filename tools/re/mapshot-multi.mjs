// One window, several shots: node mapshot-multi.mjs <prefix> <cam.js> <variants.json>
//   variants.json: [{"name":"a","js":"globalThis.x=1"}, ...]; each shot after its js and a wait.
import fs from 'node:fs';
import path from 'node:path';
import { openWindow } from 'file:///C:/Users/user/Desktop/dota2-mod-manager/tools/dev/tauri-window.mjs';

const [prefix, pre, vfile] = process.argv.slice(2);
const variants = JSON.parse(fs.readFileSync(vfile, 'utf8'));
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
  await page.waitForTimeout(Number(process.env.WAIT || 60000));
  if (pre) { await page.evaluate(fs.readFileSync(pre, 'utf8')); await page.waitForTimeout(1500); }
  for (const v of variants) {
    const got = await page.evaluate(v.js); if (got !== undefined) console.log(v.name, JSON.stringify(got).slice(0, +(process.env.MAXOUT || 6000)));
    await page.waitForTimeout(Number(process.env.STEP || 2500));
    await page.screenshot({ path: `${prefix}${v.name}.window.png` });
    console.log('ok', v.name);
  }
} catch (e) {
  console.error(String(e));
  console.error(app.log.join('').split('\n').slice(-30).join('\n'));
  process.exitCode = 1;
} finally {
  await app.close();
}
