/**
 * Draw the link preview card for every page, and the repository's own.
 *
 * Every page gets its own: the page's headline, set large enough to read at the size a chat client
 * draws it, beside a picture of what the page is about. The picture fades out under the words and
 * is there to be recognised, not read: a 1200x630 card is shown at about a third of that.
 *
 * The cards are HTML photographed by the installed Chrome, in the site's own fonts and colours, so
 * a card looks like the page it opens. They are written into public/og/ and committed, not drawn
 * during `astro build`, because the build machine has no pictures of the app in the right language
 * to choose from by eye.
 *
 * JPEG since 2026-12-25: with a picture on it a PNG card weighs half a megabyte. The new addresses
 * also made Discord, Telegram and the rest ask for the new picture instead of showing the one they
 * had kept; public/_redirects answers for the old ones.
 *
 * Titles come from the same modules the pages use, so a card cannot claim a headline the page
 * does not have. Node reads the TypeScript directly.
 *
 * Usage: npm run og, after `node ../tools/catalog/site-previews.mjs pull` for the catalog's pictures
 */
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { launch } from '../test/harness.mjs';
import { ogPath } from '../src/lib/og.ts';
import { docs, docsIndex, docSlugs } from '../src/i18n/docs.ts';
import { facts } from '../src/i18n/facts.ts';
import { heroCopy } from '../src/i18n/heroes.ts';
import { landing } from '../src/i18n/landing.ts';
import { siteStats } from '../src/lib/stats.ts';

const here = path.dirname(fileURLToPath(import.meta.url));
const site = path.resolve(here, '..');
const pub = path.join(site, 'public');
const out = path.join(pub, 'og');
const url = (...p) => pathToFileURL(path.join(...p)).href;
const esc = (s) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');

/* The faces the site is set in, from the same packages. */
const face = (pkg, name, sets) => sets.map((x) => `@font-face{font-family:${name};font-weight:100 900;src:url(${url(site, 'node_modules/@fontsource-variable', pkg, 'files', `${pkg}-${x}-wght-normal.woff2`)});unicode-range:${x === 'latin' ? 'U+0-24F,U+2000-206F,U+20A0-20CF,U+2190-21FF' : 'U+400-4FF'}}`).join('');
const css = `${face('unbounded', 'Unbounded', ['latin', 'cyrillic'])}${face('onest', 'Onest', ['latin', 'cyrillic'])}
*{box-sizing:border-box;margin:0}
body{width:var(--w);height:var(--h);overflow:hidden;position:relative;background:#141218;color:#f2ecf6;font-family:Onest,'Segoe UI',sans-serif}
.glow{position:absolute;inset:0;background:radial-gradient(circle at 82% 10%,#8b6ff066,transparent 60%),radial-gradient(circle at 0 100%,#4f378b55,transparent 45%)}
.art{position:absolute;inset:0 0 0 47%;-webkit-mask-image:linear-gradient(90deg,transparent,#000 34%)}
.win{position:absolute;left:40px;top:50%;height:116%;transform:translateY(-50%) rotate(-4deg);border-radius:20px;box-shadow:0 0 0 1px #ffffff26,0 40px 90px #000c}
.wall{position:absolute;left:0;top:-40px;width:760px;display:grid;grid-template-columns:repeat(2,1fr);gap:14px;transform:rotate(-6deg)}
.wall img{width:100%;aspect-ratio:16/9;object-fit:cover;border-radius:14px;box-shadow:0 14px 30px #0009}
.text{position:absolute;left:64px;top:56px;bottom:52px;width:600px;display:flex;flex-direction:column}
.brand{display:flex;align-items:center;gap:16px;font:650 23px Unbounded;letter-spacing:-.02em;color:#d0bcff}
.brand img{width:54px;height:54px}
.mid{flex:1;min-height:0;display:flex;flex-direction:column;justify-content:center;gap:20px}
h1{font:800 60px/1.1 Unbounded;letter-spacing:-.045em;overflow-wrap:break-word;text-shadow:0 2px 24px #141218}
p{font-size:27px;line-height:1.35;color:#d6cfdd;text-shadow:0 1px 14px #141218}
.foot{font-size:23px;font-weight:600;color:#b9b0c4}
.home h1{font-size:76px;line-height:1.02}.home h1 b{display:block;white-space:nowrap;font-weight:800;color:#d0bcff}
.home .tag{font:650 28px/1.25 Unbounded;letter-spacing:-.025em;color:#f2ecf6}
.chips{display:flex;flex-wrap:wrap;gap:10px;width:580px}.chips span{padding:9px 18px;border-radius:99px;font-size:21px;font-weight:600;background:#2b2930e6;box-shadow:inset 0 0 0 1px #ffffff2b}`;

/* Pictures of the app, in the page's language, and walls of the catalog's own renders. */
const win = (file) => `<img class="win" src="${file}">`;
const shot = (name) => (lang) => win(url(pub, 'screenshots', `dota-2-mod-manager-${name}-${lang}.webp`));
const guide = (name) => (lang) => win(url(pub, 'guides', `${name}-${lang}.webp`));
const builder = (lang) => win(url(here, 'og-art', `builder-${lang}.webp`));
const heroes = JSON.parse(fs.readFileSync(path.join(site, 'src/data/heroes.json'), 'utf-8')).heroes;
const categories = JSON.parse(fs.readFileSync(path.join(site, 'src/data/categories.json'), 'utf-8')).categories;
const pictures = (names) => names.map((n) => heroes.flatMap((h) => h.mods).find((m) => m.name === n)?.image?.src).filter(Boolean);
const wall = (srcs) => () => `<div class="wall">${srcs.slice(0, 8).map((s) => `<img src="${url(pub, s)}">`).join('')}</div>`;
/* arcanas a player knows on sight, the ones the landing shows (Landing.astro) */
const skins = pictures(['Shadow Fiend Arcana', 'Crystal Maiden Immortal Arcana', 'Terrorblade Arcana Midnight Blue', 'Juggernaut Arcana', 'Windranger Arcana Prismatic', 'Queen of Pain Arcana']);
const ofKind = (id) => categories.find((c) => c.id === id)?.mods.find((m) => m.image)?.image.src;
const kinds = ['terrains', 'couriers', 'river', 'wards', 'trees', 'cursors', 'roshan', 'shaders'].map(ofKind).filter(Boolean);
const heroWall = wall([...skins, ...skins]);

const art = {
  '/': builder, '/docs/': shot('workshop'), '/facts/': shot('home'), '/catalog/': wall([skins[0], ...kinds]), '/heroes/': heroWall,
  install: guide('mod-window'), skins: heroWall, publish: guide('presets'), features: shot('workshop'), uninstall: guide('my-mods'),
  builder, workshop: shot('workshop'), 'ai-mods': shot('effects'), 'item-mods': builder, terrain: guide('terrains'),
  announcer: guide('announcers'), cosmetics: guide('cosmetics'), troubleshooting: guide('my-mods'), vpk: guide('my-mods'),
  language: guide('game-files'), 'own-mods': guide('my-mods'), safe: guide('item-table-confirm'), copies: shot('home'),
  creators: shot('home'), catalog: shot('catalog'), minify: guide('my-mods'), compare: shot('catalog'),
};

const browser = await launch();

/** One card. The headline takes the largest size at which it fits four lines and leaves the caption room. */
async function card(page, { file, w = 1200, h = 630, lang, title, sub, section, pic, home }, worker) {
  const text = home
    ? `<div class="mid"><h1>Dota 2<b>Mod Manager</b></h1><p class="tag">${esc(landing[lang].heroTag)}</p><div class="chips">${home.map((c) => `<span>${esc(c)}</span>`).join('')}</div></div>`
    : `<div class="mid"><h1>${esc(title)}</h1>${sub ? `<p>${esc(sub)}</p>` : ''}</div>`;
  const html = `<!doctype html><meta charset="utf-8"><style>:root{--w:${w}px;--h:${h}px}${css}</style><body class="${home ? 'home' : ''}"><div class="glow"></div><div class="art">${pic ? pic(lang) : ''}</div>
    <div class="text"><div class="brand"><img src="${url(pub, 'icon.png')}">${home ? '' : 'Dota 2 Mod Manager'}</div>${text}<div class="foot">dota2modmanager.com${section ? ` · ${esc(section)}` : ''}</div></div>`;
  const tmp = path.join(out, `.card-${worker}.html`);
  fs.writeFileSync(tmp, html);
  await page.setViewportSize({ width: w, height: h });
  await page.goto(pathToFileURL(tmp).href, { waitUntil: 'load' });
  const fits = await page.evaluate(async () => {
    await document.fonts.ready;
    const mid = document.querySelector('.mid'), h1 = document.querySelector('h1'), p = document.querySelector('p');
    const over = () => mid.scrollHeight > mid.clientHeight || h1.scrollWidth > h1.clientWidth || h1.offsetHeight / parseFloat(getComputedStyle(h1).lineHeight) > 4.2;
    let size = parseFloat(getComputedStyle(h1).fontSize);
    while (over() && size > 38) h1.style.fontSize = `${(size -= 2)}px`;
    if (over() && p && !document.body.className) p.remove();
    return !over() && [...document.images].every((i) => i.naturalWidth);
  });
  if (!fits) throw new Error(`${file}: the headline does not fit, or a picture is missing`);
  await page.screenshot({ path: file, type: 'jpeg', quality: 86 });
  fs.rmSync(tmp);
  return fs.statSync(file).size;
}

// ---------------------------------------------------------------------------

fs.mkdirSync(out, { recursive: true });

const stats = await siteStats();

/** "1 102 мода", not "1 102 модов": the landing already owns the three forms, so borrow them. */
function mods(lang) {
  const locale = lang === 'ru' ? 'ru-RU' : 'en-US';
  const forms = landing[lang].statWords[0];
  const form = new Intl.PluralRules(locale).select(stats.mods);
  const noun = form === 'one' ? forms[0] : form === 'few' ? forms[1] : forms[2];
  return `${new Intl.NumberFormat(locale).format(stats.mods)} ${noun}`;
}

/** What the front page's card and the repository's name under the tagline. */
const home = {
  en: ['Custom skins', 'Workshop', 'Upload your own', 'Author profiles', 'Free'],
  ru: ['Кастомные скины', 'Мастерская', 'Загрузка своих', 'Профили авторов', 'Бесплатно'],
};

const jobs = [];

for (const lang of ['en', 'ru']) {
  const guides = lang === 'ru' ? 'Гайды' : 'Guides';

  jobs.push({
    lang,
    file: path.basename(ogPath(lang, '/')),
    home: home[lang],
    pic: art['/'],
  });

  jobs.push({
    lang,
    file: path.basename(ogPath(lang, '/docs/')),
    title: docsIndex[lang].h1,
    sub: docsIndex[lang].lead,
    section: guides,
    pic: art['/docs/'],
  });

  jobs.push({
    lang,
    file: path.basename(ogPath(lang, '/facts/')),
    title: facts[lang].h1,
    sub: facts[lang].lead,
    section: lang === 'ru' ? 'Цифры и факты' : 'Facts',
    pic: art['/facts/'],
  });

  // The hero index gets a card; the 126 hero pages send the mod art instead, which is a
  // better picture than their own name set in type would be.
  jobs.push({
    lang,
    file: path.basename(ogPath(lang, '/catalog/')),
    title: lang === 'ru' ? 'Моды и скины для Доты 2' : 'Dota 2 mods and skins',
    sub: lang === 'ru'
      ? `${mods('ru')}: герои, курьеры, варды, ландшафты, курсоры, эффекты и звуки.`
      : `${mods('en')}: heroes, couriers, wards, terrains, cursors, effects and sounds.`,
    section: lang === 'ru' ? 'Каталог' : 'Catalog',
    pic: art['/catalog/'],
  });

  jobs.push({
    lang,
    file: path.basename(ogPath(lang, '/heroes/')),
    title: heroCopy[lang].indexH1,
    sub: heroCopy[lang].indexLead,
    section: lang === 'ru' ? 'Герои' : 'Heroes',
    pic: art['/heroes/'],
  });

  for (const slug of docSlugs) {
    jobs.push({
    lang,
      file: path.basename(ogPath(lang, `/docs/${slug}/`)),
      title: docs[lang][slug].h1,
      sub: docs[lang][slug].card,
      section: guides,
      pic: art[slug],
    });
  }
}

// The picture GitHub shows for a link to the repository. GitHub has no API for it: upload this file
// by hand in the repository's Settings, General, Social preview.
jobs.push({ lang: 'en', w: 1280, h: 640, home: home.en, pic: art['/'], file: path.resolve(site, '..', '.github', 'social-preview.jpg') });

// four pages at a time: they are independent, and one after another they took a minute
const queue = jobs.map((j) => ({ ...j, file: path.resolve(out, j.file) }));
await Promise.all([0, 1, 2, 3].map(async (n) => {
  const page = await (await browser.newContext()).newPage();
  for (let job; (job = queue.shift());) {
    const bytes = await card(page, job, n);
    console.log(`${path.basename(job.file).padEnd(30)} ${String(bytes).padStart(7)} bytes`);
  }
}));
await browser.close();

console.log(`\n${jobs.length} cards`);
if (!stats.live) console.warn('stats: the catalog count is the committed fallback, not a fresh read');
