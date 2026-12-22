/**
 * One build of the pick audit checked (tools/pick-audit.mjs): for the pak a mode wrote,
 *  - at each pick's stock path, the pick's own model, or an arcana base's file that is that part;
 *  - every model in the pak names materials, meshes and other files that a pak has, and the
 *    textures of the pak's own materials too;
 *  - without the table, the material set the pick's style asks for, and each model of the hero with
 *    an "arcana" body group in the choice the worn arcana's level makes.
 */
import crypto from 'node:crypto';
import { modelFacts } from './model-facts.mjs';
import { judgeArcanaGroup, judgeOwnPath, judgeSkin, unresolved } from './checks.mjs';
import { findItem, itemFields, listItems } from '../../src/schema.ts';
import { effectKey, itemVisuals } from '../../src/item-builder.ts';
import { itemHeroes } from '../../src/item-builder-slots.ts';
import { compiledAssetPath, heroModelPath, wornSkin } from '../../src/item-builder-assets.ts';
import { styleOf, withStyle } from '../../src/item-builder-styles.ts';
import { pickModels, refitsOf } from '../../src/item-builder-refits.ts';
import { arcanaLevel } from '../../src/hero-preview-picks.ts';
import { entryPath } from '../../src/vpk.ts';

/**
 * What every build is checked against, read once: the game's paks, the item table, each hero's
 * stock paths, and the facts of each model seen, by its bytes.
 * @param {{ text: string, game: import('../../src/vpk.ts').VpkIndex, core?: import('../../src/vpk.ts').VpkIndex | null }} o
 */
export function createAuditContext({ text, game, core = null }) {
  const facts = new Map();
  const factsOf = (buf) => {
    if (!buf) return null;
    const key = crypto.createHash('sha1').update(buf).digest('hex');
    if (!facts.has(key)) facts.set(key, modelFacts(buf));
    return facts.get(key);
  };
  // each hero's stock items' models, and its body: the paths the game loads whatever the table says
  const stock = new Map();
  const add = (hero, p) => stock.set(hero, new Set([...(stock.get(hero) ?? []), p]));
  for (const i of listItems(text)) {
    if (i.prefab !== 'default_item' || !i.model) continue;
    for (const hero of itemHeroes(text, i)) add(hero, compiledAssetPath(i.model));
  }
  for (const hero of stock.keys()) { try { add(hero, compiledAssetPath(heroModelPath(game, hero))); } catch { /* a hero without a script */ } }
  return { text, game, core, factsOf, stock };
}

/** What a record wears: its model in its style, its material set, and the arcana level it gives. */
function wears(text, rec) {
  const item = findItem(text, rec.itemId);
  if (!item) return null;
  const style = styleOf(effectKey(rec.effectId));
  const styled = withStyle(itemVisuals(text, item) || '"visuals"\r\n{\r\n}', style);
  const model = styled.model || itemFields(text, item).get('model_player') || '';
  return { model: model ? compiledAssetPath(model) : null, skin: wornSkin(styled.visuals), level: arcanaLevel(styled.visuals, style), heroes: itemHeroes(text, item) };
}

/**
 * The failures of one build in one mode.
 * @param {ReturnType<typeof createAuditContext>} ctx
 * @param {{ records: object[], focus: object }} pick
 * @param {{ list: object[], beneath: object[], logs: string[], modes: Record<string, { pak: import('../../src/vpk.ts').VpkIndex, left: { source: string, what: string[] }[] }> }} built
 * @param {string} mode
 * @returns {{ kind: string, path: string, detail: string }[]}
 */
export function auditBuild(ctx, pick, built, mode) {
  const { text, game, core, factsOf } = ctx;
  const { pak, left } = built.modes[mode];
  const out = [];
  const seen = new Set();
  const fail = (kind, p, detail) => { const k = `${kind}|${p}|${detail}`; if (!seen.has(k)) { seen.add(k); out.push({ kind, path: p, detail }); } };
  const has = (p) => pak.has(p) || game.has(p) || !!core?.has(p);
  const readAny = (p) => pak.read(p) ?? game.read(p) ?? core?.read(p) ?? null;
  const base = new Map(built.beneath.map((e) => [entryPath(e).toLowerCase(), e.data]));
  const refits = refitsOf(new Map(pick.records.map((r) => [r, pickModels(text, r.itemId, r.effectId)]).filter(([, m]) => m)));
  const levels = new Map();

  for (const rec of pick.records) {
    const w = wears(text, rec);
    for (const hero of w?.heroes ?? []) if (w.level) levels.set(hero, Math.max(levels.get(hero) ?? 0, w.level));
    const patch = built.list.find((p) => p.source === rec.name);
    if (!patch) {
      const why = built.logs.find((m) => m.includes(`${rec.name} left out`));
      fail('build-error', '', why?.replace(/^schema: \S+ left out of the build: /, '') || 'not in the build');
      continue;
    }
    if (mode === 'files' && left.some((l) => l.source === rec.name && l.what.includes('its model'))) fail('unplaced', '', 'its model has no stock path and did not go into the body (the window says so)');
    // the arcana a pick is made with is checked where it is picked alone
    if (rec !== pick.focus || !patch.own || !w?.model) continue;
    const stockFacts = factsOf(game.read(patch.own));
    const want = [w.model, refits.get(rec) && compiledAssetPath(refits.get(rec))].filter(Boolean).map((m) => factsOf(game.read(m))).filter(Boolean);
    // the slot's own stock item picked for it (src/item-builder-empty.ts), or an item whose model is the stock one
    if (!want.length || want.some((f) => f.name && f.name === stockFacts?.name)) continue;
    const x = factsOf(pak.read(patch.own));
    const textures = (f) => f.materials.flatMap((m) => factsOf(readAny(`${m}_c`))?.refs.filter((r) => r.endsWith('.vtex')) ?? []);
    const body = w.heroes.map((h) => { try { return factsOf(base.get(compiledAssetPath(heroModelPath(game, h)))); } catch { return null; } }).find(Boolean) ?? null;
    const v = judgeOwnPath({ x, want, stock: stockFacts, base: factsOf(base.get(patch.own)), body, textures });
    if (!v.ok) fail(v.kind, patch.own, v.detail);
    else if (v.kind === 'own' && mode === 'files' && w.skin) {
      // against the model worn there: a refit numbers its materials its own way
      const s = judgeSkin(x, want.find((f) => f.name === x.name) ?? want[0], w.skin);
      if (!s.ok) fail(s.kind, patch.own, s.detail);
    }
  }

  // every model the pak carries names files that are there
  const materialRefs = (vmat) => factsOf(readAny(`${vmat}_c`))?.refs ?? [];
  for (const p of pak.paths()) {
    if (!p.endsWith('.vmdl_c')) continue;
    const f = factsOf(pak.read(p));
    if (!f) continue;
    const original = factsOf(game.read(`${f.name}_c`)) ?? factsOf(game.read(p));
    for (const u of unresolved(f, { has, inPak: (q) => pak.has(q), materialRefs }, original)) fail(u.kind, p, u.ref);
  }

  // without the table nothing sets an arcana's level: every model of its hero has to show it by default
  if (mode === 'files') {
    for (const [hero, level] of levels) {
      for (const p of ctx.stock.get(hero) ?? []) {
        const f = factsOf(pak.read(p) ?? game.read(p));
        const v = f && judgeArcanaGroup(f, level);
        if (v && !v.ok) fail(v.kind, p, `${pak.has(p) ? '' : "the game's own file: "}${v.detail}`);
      }
    }
  }
  return out;
}
