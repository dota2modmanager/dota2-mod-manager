/**
 * One share of the render 3d audit's heroes (tools/render3d-audit.mjs), in a process of its own: each
 * hero in its stock items, and with --items every item of the builder tried on in turn, opened as the
 * app opens it (src/render3d-host.ts). Writes what was left out, what failed, the formats of the
 * pictures and every program's GLSL, once each, as JSON.
 *
 *   node tools/render3d-audit/sweep.mjs <game> <share> <shares> <out.json> [--items] [--hero a,b]
 */
import crypto from 'node:crypto';
import fs from 'node:fs';
import { readGameSchema } from '../../src/schema-items.ts';
import { createHeroPreview } from '../../src/hero-preview.ts';
import { createRender3d } from '../../src/render3d-host.ts';
import { itemSlots } from '../../src/item-builder.ts';

const [game, share, shares, outFile] = process.argv.slice(2);
const items = process.argv.includes('--items');
const only = (() => { const i = process.argv.indexOf('--hero'); return i === -1 ? null : process.argv[i + 1].split(','); })();

const text = readGameSchema(game).text;
const slots = itemSlots(text).filter((s) => s.targetId && !s.abilityFx);
const heroes = [...new Set(slots.flatMap((s) => s.heroIds))].sort()
  .filter((h) => !only || only.includes(h))
  .filter((_, i) => i % Number(shares) === Number(share));
const preview = createHeroPreview({ glb: { glbs: async () => ({}) }, library: { list: () => [] }, gamePath: () => game, vanilla: () => text });
const said = [];
const render3d = createRender3d({ gamePath: () => game, plan: (h, s) => preview.plan(h, s), diag: (m) => said.push(m) });

const out = { opens: 0, left: [], errors: [], formats: {}, programs: {} };
const open = async (hero, worn, look) => {
  said.length = 0;
  try {
    const o = await render3d.open(hero, worn);
    out.opens++;
    for (const i of o.scene.images) {
      const seen = (out.formats[i.format] ??= { count: 0, first: look });
      seen.count++;
    }
    for (const p of o.scene.programs) {
      const id = crypto.createHash('sha1').update(`${p.vertex.source}\0${p.fragment.source}`).digest('hex').slice(0, 16);
      out.programs[id] ??= { vertex: p.vertex.source, fragment: p.fragment.source, first: look };
    }
    // what the host logs besides its timings is a draw left out
    for (const line of said) if (!/ (planned|open) in \d+ ms|decoded /.test(line)) out.left.push({ look, line: line.replace(/^render 3d: [^:]+: /, '') });
    render3d.close(o.id);
  } catch (e) {
    out.errors.push({ look, error: String(e?.message || e) });
  }
};

for (const hero of heroes) {
  const own = slots.filter((s) => s.heroIds.includes(hero));
  const stock = own.map((s) => ({ slot: s.slot, stock: String(s.targetId) }));
  await open(hero, stock, `${hero}, stock`);
  if (items) {
    for (const s of own) {
      for (const o of s.options ?? []) {
        await open(hero, stock.map((x) => (x.slot === s.slot ? { ...x, tryOn: { itemId: o.id, effectId: '' } } : x)), `${hero}, ${o.name} (${o.id})`);
      }
    }
  }
  process.stderr.write(`${hero} `);
}
fs.writeFileSync(outFile, JSON.stringify(out));
