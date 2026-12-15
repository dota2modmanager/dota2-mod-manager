/**
 * The render 3d audit's GPU half (tools/render3d-audit.mjs), in Electron with a renderer's switches
 * from tools/sim/profiles.json:
 *
 *   compile <job.json> <out.json>   every program the sweep found, compiled and linked by this
 *                                   WebGL: the ones that fail, with the GPU's log
 *   bench <job.json> <out.json>     a hero opened and drawn as the window draws it: the host and its
 *                                   channels in this process (src/render3d-host.ts, src/ipc-render3d.ts),
 *                                   src/page/render3d-gl.js in the page. With `plain` the page's
 *                                   WebGL says it has no compressed formats, so the host decodes them.
 *                                   The last frame is saved beside <out.json> as a PNG.
 *
 * A job is JSON: { programs } for compile; { game, hero, frames, width, height, plain } for bench.
 */
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { app, BrowserWindow, nativeImage } from 'electron';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
const [kind, jobFile, outFile] = process.argv.slice(-3);
const job = JSON.parse(fs.readFileSync(jobFile, 'utf8'));

/** The page's GPU, as a sentence, and the extensions the scene's pictures need. */
const ABOUT = `(() => {
  const gl = document.createElement('canvas').getContext('webgl2');
  if (!gl) return { webgl2: false };
  const dbg = gl.getExtension('WEBGL_debug_renderer_info');
  return { webgl2: true, gpu: dbg ? gl.getParameter(dbg.UNMASKED_RENDERER_WEBGL) : gl.getParameter(gl.RENDERER),
    formats: ['WEBGL_compressed_texture_s3tc', 'WEBGL_compressed_texture_s3tc_srgb', 'EXT_texture_compression_rgtc', 'EXT_texture_compression_bptc'].filter((e) => gl.getExtension(e)) };
})()`;

async function compile(win) {
  const programs = JSON.parse(fs.readFileSync(job.programs, 'utf8'));
  const failed = await win.webContents.executeJavaScript(`(() => {
    const programs = ${JSON.stringify(programs)};
    const gl = document.createElement('canvas').getContext('webgl2');
    if (!gl) return null;
    const failed = [];
    for (const [id, p] of Object.entries(programs)) {
      const stage = (type, source) => { const s = gl.createShader(type); gl.shaderSource(s, source); gl.compileShader(s); return s; };
      const vs = stage(gl.VERTEX_SHADER, p.vertex), fs = stage(gl.FRAGMENT_SHADER, p.fragment);
      const pr = gl.createProgram();
      gl.attachShader(pr, vs); gl.attachShader(pr, fs); gl.linkProgram(pr);
      if (!gl.getProgramParameter(pr, gl.LINK_STATUS)) failed.push({ id, first: p.first, log: [gl.getShaderInfoLog(vs), gl.getShaderInfoLog(fs), gl.getProgramInfoLog(pr)].filter(Boolean).join('\\n') });
      gl.deleteProgram(pr); gl.deleteShader(vs); gl.deleteShader(fs);
    }
    return failed;
  })()`);
  return { total: Object.keys(programs).length, failed };
}

async function bench(win) {
  const { readGameSchema } = await import('../../src/schema-items.ts');
  const { createHeroPreview } = await import('../../src/hero-preview.ts');
  const { createRender3d } = await import('../../src/render3d-host.ts');
  const { registerRender3dIpc } = await import('../../src/ipc-render3d.ts');
  const { itemSlots } = await import('../../src/item-builder.ts');
  const text = readGameSchema(job.game).text;
  const slots = itemSlots(text).filter((s) => s.targetId && !s.abilityFx && s.heroIds.includes(job.hero)).map((s) => ({ slot: s.slot, stock: String(s.targetId) }));
  const preview = createHeroPreview({ glb: { glbs: async () => ({}) }, library: { list: () => [] }, gamePath: () => job.game, vanilla: () => text });
  const said = [];
  const diag = (m) => said.push(m);
  registerRender3dIpc({ render3d: createRender3d({ gamePath: () => job.game, plan: (h, s) => preview.plan(h, s), diag }), diag });
  const page = fs.readFileSync(path.join(root, 'src', 'page', 'render3d-gl.js'), 'utf8');
  const result = await win.webContents.executeJavaScript(`(async () => {
    ${job.plain ? `const own = WebGL2RenderingContext.prototype.getExtension;
    WebGL2RenderingContext.prototype.getExtension = function (name) { return /compressed_texture|texture_compression/.test(name) ? null : own.call(this, name); };` : ''}
    const { ipcRenderer } = require('electron');
    ${page}
    const render3d = makeRender3d((channel, ...args) => ipcRenderer.invoke(channel, ...args));
    const status = await render3d('render3d:status', []);
    if (!status?.ready) return { status };
    let t = performance.now();
    const opened = await render3d('render3d:open', [${JSON.stringify(job.hero)}, ${JSON.stringify(slots)}]);
    const openMs = performance.now() - t;
    if (!opened?.ok) return { status, error: opened?.error };
    const frames = [];
    let last = null;
    for (let i = 0; i < ${Number(job.frames)}; i++) {
      t = performance.now();
      last = await render3d('render3d:frame', [opened.id, { clip: '', seconds: i / 30, turn: 0, width: ${job.width}, height: ${job.height}, position: opened.camera.position, angles: opened.camera.angles }]);
      frames.push(performance.now() - t);
    }
    await render3d('render3d:close', [opened.id]);
    let picture = '';
    for (let i = 0; i < last.length; i += 0x8000) picture += String.fromCharCode(...last.subarray(i, i + 0x8000));
    return { status, openMs, frames, picture: btoa(picture) };
  })()`);
  // the last frame, as a PNG beside the report: RGBA rows from the top, which a bitmap wants as BGRA
  const { picture, ...rest } = result;
  if (picture) {
    const rgba = Buffer.from(picture, 'base64');
    for (let i = 0; i < rgba.length; i += 4) [rgba[i], rgba[i + 2]] = [rgba[i + 2], rgba[i]];
    fs.writeFileSync(outFile.replace(/\.json$/, '.png'), nativeImage.createFromBitmap(rgba, { width: job.width, height: job.height }).toPNG());
  }
  return { ...rest, log: said.filter((l) => !/planned in/.test(l)) };
}

app.whenReady().then(async () => {
  const win = new BrowserWindow({ show: false, width: 640, height: 480, webPreferences: { nodeIntegration: true, contextIsolation: false, sandbox: false } });
  await win.loadURL('data:text/html,<!doctype html><title>render 3d audit</title>');
  let out;
  try {
    out = { about: await win.webContents.executeJavaScript(ABOUT), ...(kind === 'compile' ? await compile(win) : await bench(win)) };
  } catch (e) {
    out = { error: String(e?.stack || e) };
  }
  fs.writeFileSync(outFile, JSON.stringify(out));
  app.quit();
});
