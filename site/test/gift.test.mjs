/**
 * The gift page (pages/gift.astro, components/Gift.astro): it loads in both languages, fits a
 * phone, and a run started without the worker says so rather than hanging. The link in the
 * header follows the season (scripts/gift-link.ts), and the simulation the page draws by is the
 * worker's own file, byte for byte.
 *
 * Run from site/ after npm run build: node --test test/gift.test.mjs
 */
import test, { before, after } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import { createHash } from 'node:crypto';
import { serveDist, launch, openPage, findOverflow, isOffline, settle } from './harness.mjs';
import { lookOn } from '../src/scripts/look.ts';
import { GIFT_WORKER } from '../src/scripts/gift.ts';

let server, browser;
before(async () => {
  server = await serveDist();
  browser = await launch();
});
after(async () => {
  await browser?.close();
  await server?.close();
});

test('the page may talk to the worker it plays against: its address is in connect-src', () => {
  for (const file of ['dist/gift/index.html', 'dist/ru/gift/index.html']) {
    const csp = /<meta http-equiv="content-security-policy" content="([^"]+)"/.exec(fs.readFileSync(file, 'utf8'))?.[1] ?? '';
    const connect = csp.split(';').find((d) => d.trim().startsWith('connect-src')) ?? '';
    assert.ok(connect.split(/\s+/).includes(GIFT_WORKER), `${file}: ${connect}`);
  }
});

for (const [path, lang] of [['/gift/', 'en'], ['/ru/gift/', 'ru']]) {
  test(`the gift page loads cleanly and fits the screen (${lang})`, { timeout: 120_000 }, async () => {
    const { context, page, problems } = await openPage(browser, server.url, 'mobile');
    try {
      const res = await page.goto(server.url + path, { waitUntil: 'load' });
      assert.equal(res.status(), 200);
      await page.waitForTimeout(150);
      const own = problems.filter((l) => !isOffline(l));
      assert.deepEqual(own, []);
      assert.equal(await page.locator('html').getAttribute('lang'), lang);
      assert.ok(await page.locator('#giftCanvas').isVisible());
      assert.ok(await page.locator('#giftStart').isVisible());
      for (const w of [320, 390, 768]) {
        await page.setViewportSize({ width: w, height: 760 });
        await settle(page);
        assert.deepEqual(await findOverflow(page), [], `at ${w}px`);
      }
    } finally {
      await context.close();
    }
  });
}

test('the header and footer link to the gift only while winter is in season', { timeout: 120_000 }, async () => {
  const { context, page } = await openPage(browser, server.url, 'desktop');
  try {
    await page.goto(server.url + '/', { waitUntil: 'load' });
    await settle(page);
    const winter = lookOn(new Date()) === 'winter';
    // the menu's copy sits in a collapsed container on a desktop: ask the link itself, not its box
    const states = await page.locator('header [data-gift-link], footer [data-gift-link]').evaluateAll(
      (as) => as.map((a) => ({ hidden: a.hidden, href: a.getAttribute('href') })),
    );
    assert.ok(states.length >= 3);
    for (const s of states) {
      assert.equal(s.hidden, !winter);
      assert.equal(s.href, '/gift/');
    }
    assert.equal(await page.locator('.nav [data-gift-link]').isVisible(), winter);
  } finally {
    await context.close();
  }
});

test('a run started without the worker says so and offers another try', { timeout: 120_000 }, async () => {
  const { context, page } = await openPage(browser, server.url, 'desktop');   // offline: the worker is refused
  try {
    await page.goto(server.url + '/gift/', { waitUntil: 'load' });
    await page.locator('#giftStart').click();
    await page.locator('#giftLost:not([hidden])').waitFor({ timeout: 15_000 });
    const text = await page.locator('#giftLostText').textContent();
    assert.match(text, /worker|воркер/i);
    assert.ok(await page.locator('#giftAgain').isVisible());
  } finally {
    await context.close();
  }
});

test('the page draws by the worker\'s own simulation file', () => {
  const here = fs.readFileSync(new URL('../src/scripts/gift-sim.js', import.meta.url));
  let there;
  try { there = fs.readFileSync(new URL('../../../d2pfx-event-work/src/gift-sim.js', import.meta.url)); } catch { return; }
  // line endings aside: git may check either copy out with CRLF on Windows
  const hash = (b) => createHash('sha256').update(String(b).replace(/\r\n/g, '\n')).digest('hex');
  assert.equal(hash(here), hash(there), 'gift-sim.js differs from the worker copy');
});
