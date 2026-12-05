// node ours.mjs <base video.txt> <out dir>: the 3D map at that profile, then each setting flipped,
// one window, the map's window opened again for each (the app reads MM_VIDEO_TXT each time)
import fs from 'node:fs';
import path from 'node:path';
import { steps, readProfile, writeProfile } from './settings.mjs';
const [baseFile, out] = process.argv.slice(2);
const text = fs.readFileSync(baseFile, 'utf8');
const base = readProfile(text);
const cams = JSON.parse(fs.readFileSync(new URL('./cams.json', import.meta.url), 'utf8'));
fs.mkdirSync(path.join(out, 'ours'), { recursive: true });
const vfile = path.resolve(out, 'ours-video.txt');
fs.writeFileSync(vfile, text);
process.env.MM_VIDEO_TXT = vfile;
const { openWindow } = await import('file:///C:/Users/user/Desktop/dota2-mod-manager/tools/dev/tauri-window.mjs');
const JAIL = path.resolve('C:/Users/user/Tools/re/jail');
const app = await openWindow({ args: [`--user-data-dir=${path.join(JAIL, 'ud')}`, `--write-jail=${JAIL}`], size: { width: 1600, height: 1000 } });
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
  let first = true;
  for (const s of steps(base)) {
    fs.writeFileSync(vfile, writeProfile(text, s.set));
    await page.getByText('Map of your own', { exact: true }).first().click({ timeout: 30000 });
    await page.waitForTimeout(first ? Number(process.env.WAIT || 150000) : Number(process.env.REWAIT || 60000));
    first = false;
    for (const [spot, js] of Object.entries(cams)) {
      await page.evaluate('globalThis.__mmTime = 30;' + js);
      await page.waitForTimeout(Number(process.env.STEP || 3000));
      await page.screenshot({ path: path.join(out, 'ours', `step-${s.name}-${spot}.png`) });
    }
    console.log('ok', s.name);
    await page.keyboard.press('Escape');
    await page.waitForTimeout(2000);
  }
} finally { await app.close(); }
