/**
 * The item builder's hero drawn by Dota's own shaders (renderer/catalog/preview3d/HeroPreview.tsx), the
 * way a player meets it: Cosmetics → Items, a hero, its 3D view. It is on unless the player turned it
 * off, so the view is Dota's shaders when the game has them and WebGL 2 is there:
 *
 *   - drawn: the hero is drawn by them, and how long a frame takes on this screen and renderer is
 *     measured over a few seconds of the hero standing (the stage's own size, the window's own frames:
 *     render3d:frame from asking to the pixels back, src/page/render3d-gl.js). The numbers are in the
 *     check's data, for the report;
 *   - not drawn: the usual view is there, the Vulkan button warns, and its note opened by itself with
 *     what is missing and the Steam button that brings it.
 *
 * It needs a game table with items in it, as the builder scenario does: a stub table (a CI runner,
 * no Dota) says so and stops. The sandbox's game has no Vulkan shaders, so there it checks the note;
 * run against a real game to measure:  MM_SIM=vulkan electron . --user-data-dir=<data with the game>
 * --write-jail=<that folder>. MM_SIM_HERO names the hero (the builder's label, Axe by default).
 */
const steps = require('../steps');

const HERO = process.env.MM_SIM_HERO || 'Axe';
const SECONDS = 6;

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

module.exports = async function vulkan(sim) {
  const status = await sim.js('window.api.render3d.status()');
  await steps.openSection(sim, 'items');
  const items = '.rail-item[data-cat="cosmetic:items"]';
  if (!await sim.until(`document.querySelector('${items}')`, 10000)) {
    sim.check('the game has a table with items to build', true, 'a stub table: no hero to show, nothing checked');
    await sim.shot('vulkan-no-items');
    return;
  }
  await sim.click(items);
  const card = `[data-item-hero="${HERO}"]`;
  if (!sim.check(`the builder lists ${HERO}`, await sim.until(`document.querySelector('${card}')`, 20000), 'no hero card after 20 s')) return;
  await sim.click(card);
  if (!await sim.until(`document.getElementById('preview3d')`, 3000)) {
    await sim.until(`document.getElementById('preview3dBtn')`, 8000);
    await sim.click('#preview3dBtn');
  }
  // drawn, failed, or the app's own view asking for the tool it reads models with
  const settled = `['shown', 'failed', 'no-tool'].includes(document.getElementById('preview3d')?.dataset.status)`;
  if (!sim.check('the 3D view settles', await sim.until(settled, 90000), 'neither drawn nor failed after 90 s')) {
    await sim.shot('vulkan-unsettled');
    return;
  }
  const view = await sim.js(`(() => { const p = document.getElementById('preview3d'), b = p.getBoundingClientRect();
    return { renderer: p.dataset.renderer || 'app', status: p.dataset.status, width: Math.round(b.width), height: Math.round(b.height), dpr: devicePixelRatio,
      warns: !!document.querySelector('#preview3dGame .ms'), help: document.getElementById('preview3dVulkanHelp')?.innerText || null,
      fix: !!document.getElementById('preview3dVulkanInstall') }; })()`);

  if (!status.ready) {
    sim.check('without Dota\'s shaders the usual view is there', view.renderer === 'app', JSON.stringify(view), { status, view });
    sim.check('the Vulkan button warns, and its note says what is missing', view.warns && !!view.help, JSON.stringify(view));
    sim.check('the note has the Steam button when Steam can fix it', view.fix === !!status.fix, JSON.stringify({ fix: status.fix, button: view.fix }));
    await sim.settle(1500);
    await sim.shot('vulkan-missing');
    return;
  }

  if (!sim.check('Dota\'s shaders draw the hero by default', view.renderer === 'game' && view.status === 'shown', JSON.stringify(view), { status, view })) {
    await sim.shot('vulkan-failed');
    return;
  }
  // every frame the stage asks for, timed from the call to the pixels back
  await sim.js(`(() => {
    const api = window.api.render3d, frame = api.frame;
    window.__frames = [];
    api.frame = async (id, shot) => { const t = performance.now(); const px = await frame(id, shot); window.__frames.push({ ms: performance.now() - t, at: t, width: shot.width, height: shot.height }); return px; };
  })()`);
  await sleep(SECONDS * 1000);
  const frames = await sim.js('window.__frames');
  const ms = frames.slice(1).map((f) => f.ms).sort((a, b) => a - b);
  const pick = (q) => ms[Math.min(ms.length - 1, Math.floor(q * ms.length))] ?? null;
  const span = frames.length > 1 ? (frames[frames.length - 1].at - frames[0].at) / 1000 : 0;
  const measured = {
    frames: frames.length, size: frames[0] ? `${frames[0].width}x${frames[0].height}` : null,
    medianMs: pick(0.5) && +pick(0.5).toFixed(1), p95Ms: pick(0.95) && +pick(0.95).toFixed(1), fps: span ? +((frames.length - 1) / span).toFixed(1) : 0,
  };
  sim.check(`a frame of ${HERO} is drawn (median ${measured.medianMs} ms, p95 ${measured.p95Ms} ms, ${measured.fps} fps at ${measured.size})`, frames.length > 1, JSON.stringify(measured), { status, view, measured });
  await sim.settle(1500);
  await sim.shot('vulkan-drawn');
};
