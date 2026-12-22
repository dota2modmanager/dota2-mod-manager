/**
 * The pick audit's judgments (tools/pick-audit.mjs), each on the facts of models (model-facts.mjs)
 * and nothing else, so a test can give them made-up ones.
 *
 * Every failure has a kind, and the report ranks kinds by how many picks they break and how badly.
 */
import { lastChoice, shownChoice } from './model-facts.mjs';

/** @typedef {import('./model-facts.mjs').ModelFacts} ModelFacts */
/** @typedef {{ ok: boolean, kind?: string, detail?: string }} Verdict */

/** What each kind of failure means in the game, and how much it weighs in the ranking (3 the worst). */
export const KINDS = {
  'build-error': { weight: 3, means: 'the build refused the pick: nothing of it reaches the game' },
  missing: { weight: 3, means: "nothing at the pick's stock path: the game draws its own stock item" },
  stock: { weight: 3, means: "the game's own stock model at the pick's stock path: the pick does not show" },
  'base-stock': { weight: 3, means: "an arcana base's file at the pick's stock path is the stock item compiled again: the pick shows as the stock item" },
  'base-empty': { weight: 3, means: "an arcana base's file at the pick's stock path draws nothing: the pick is invisible" },
  other: { weight: 3, means: "another model than the pick's at its stock path" },
  'unresolved-mesh': { weight: 3, means: 'a model names a mesh no pak has: the game draws its ERROR model' },
  'unresolved-material': { weight: 2, means: 'a model names a material no pak has: drawn with the error material' },
  'unresolved-texture': { weight: 2, means: "a material names a texture no pak has: drawn black or checkered" },
  'unresolved-other': { weight: 1, means: 'a model names another file no pak has (animations, physics, effects)' },
  'arcana-group': { weight: 2, means: "a model's \"arcana\" body group shows another choice than the worn arcana's level: the piece is invisible or in the other style" },
  'style-skin': { weight: 2, means: 'the model does not wear the material set its style asks for: the pick shows in another colour' },
  'base-unsure': { weight: 1, means: "an arcana base's file at the pick's stock path names neither the pick's materials nor the stock ones: needs a look in game" },
  'audit-error': { weight: 1, means: 'the audit could not check the pick: a bug of the audit, not of the build' },
  unplaced: { weight: 1, means: 'without the table, a model with no stock path that did not go into the body: the window already says so' },
};

/** @param {string[]} a @param {string[]} b */
const overlap = (a, b) => a.some((x) => b.includes(x));

/**
 * Who is at a pick's own stock path. `x` the built file there, `want` the models the pick may wear
 * there (its model in its style, the refit another pick makes of it), `stock` the game's own file
 * there, `base` an arcana base's file there (null when no base on has one), `body` that base's
 * body, which some bases carry the parts in (Windranger's, Spectre's). `textures` gives the
 * textures a model's materials name, as the built pak reads them, for a base that names materials of
 * its own.
 * @param {{ x: ModelFacts | null, want: ModelFacts[], stock: ModelFacts | null, base: ModelFacts | null, body?: ModelFacts | null, textures?: (f: ModelFacts) => string[] }} o
 * @returns {Verdict}
 */
export function judgeOwnPath({ x, want, stock, base, body = null, textures }) {
  if (!x) return { ok: false, kind: 'missing', detail: 'no file' };
  const names = want.map((w) => w.name).filter(Boolean);
  if (x.name && names.includes(x.name)) return { ok: true, kind: 'own', detail: x.name };
  // a base compiled at the stock path names that path, as the game's own file does: its file is
  // told from the game's by being the base's
  if (base && (x.name === base.name || sameRefs(x, base))) return judgeBase({ x, want, stock, body, textures });
  if (stock && x.name === stock.name) return { ok: false, kind: 'stock', detail: `${x.name} (${x.materials.join(', ') || 'no materials'})` };
  return { ok: false, kind: 'other', detail: `${x.name || 'a model without a name'} where ${names.join(' or ') || 'its own'} should be` };
}

/** @param {ModelFacts} a @param {ModelFacts} b */
const sameRefs = (a, b) => a.refs.length === b.refs.length && a.refs.every((r, i) => r === b.refs[i]);

/**
 * A base's file at a part's path: the part compiled again, or the stock item compiled again, or
 * nothing at all, which is right where the base's body carries the part (Windranger's and
 * Spectre's bases empty the slots and draw the set in the body). What says "the part" is what the part names and the stock item does not: its
 * materials, its meshes' names, its materials' textures. A texture both name (a default mask, a
 * shared detail map) says nothing, and Planetfall's stock bracers passed for its arms on one.
 * @param {{ x: ModelFacts, want: ModelFacts[], stock: ModelFacts | null, body?: ModelFacts | null, textures?: (f: ModelFacts) => string[] }} o
 * @returns {Verdict}
 */
export function judgeBase({ x, want, stock, body = null, textures }) {
  /** @param {string[]} list @param {string[]} stockList */
  const own = (list, stockList) => [...new Set(list)].filter((v) => !stockList.includes(v) && !v.startsWith('materials/default/'));
  const stockMats = stock?.materials ?? [];
  const wanted = own(want.flatMap((w) => w.materials), stockMats);
  if (!x.materials.length && !want.some((w) => w.materials.length)) return { ok: true, kind: 'base-part', detail: 'both draw nothing' };
  if (!x.materials.length && body && overlap(body.materials, wanted)) return { ok: true, kind: 'base-body', detail: "the base's body carries the part" };
  if (overlap(x.materials, wanted)) return { ok: true, kind: 'base-part', detail: "names the part's materials" };
  if (overlap(x.parts, own(want.flatMap((w) => w.parts), stock?.parts ?? []))) return { ok: true, kind: 'base-part', detail: "names the part's meshes" };
  const tex = textures?.(x) ?? [];
  const stockTex = stock ? textures?.(stock) ?? [] : [];
  if (overlap(tex, own(want.flatMap((w) => textures?.(w) ?? []), stockTex))) return { ok: true, kind: 'base-part', detail: "its materials name the part's textures" };
  const looksStock = (x.materials.length && x.materials.every((m) => stockMats.includes(m)) && tex.every((t) => stockTex.includes(t)))
    || (x.parts.length && stock?.parts.length && x.parts.every((p) => stock.parts.includes(p)));
  if (looksStock) return { ok: false, kind: 'base-stock', detail: `names ${x.materials.join(', ') || x.parts.join(', ')}, the stock item's; the part names ${wanted.join(', ') || '-'}` };
  if (!x.materials.length) return { ok: false, kind: 'base-empty', detail: 'names no material' };
  return { ok: false, kind: 'base-unsure', detail: `names ${x.materials.join(', ')}; the part names ${wanted.join(', ') || '-'}` };
}

/** What a reference is, for the kind of failure a missing one makes. @param {string} ref */
function refKind(ref) {
  if (ref.endsWith('.vmesh')) return 'unresolved-mesh';
  if (ref.endsWith('.vmat')) return 'unresolved-material';
  if (ref.endsWith('.vtex')) return 'unresolved-texture';
  return 'unresolved-other';
}

/**
 * The files a model names that neither the built pak nor the game has, and the textures its
 * materials from the built pak name. A file the game's own copy of the model misses as well, and a
 * texture a material of the game's own misses, are Valve's, not the build's, and are left out.
 * @param {ModelFacts} facts
 * @param {{ has: (p: string) => boolean, inPak: (p: string) => boolean, materialRefs: (p: string) => string[] }} where
 *   `has` whether a compiled path is in the built pak or the game, `inPak` in the built pak,
 *   `materialRefs` the files a material names as the built pak has it
 * @param {ModelFacts | null} original  the game's model under the name the built one has
 * @returns {{ kind: string, ref: string }[]}
 */
export function unresolved(facts, { has, inPak, materialRefs }, original) {
  const out = [];
  const valve = new Set(original?.refs ?? []);
  for (const ref of facts.refs) {
    if (!has(`${ref}_c`)) { if (!valve.has(ref)) out.push({ kind: refKind(ref), ref }); continue; }
    if (!ref.endsWith('.vmat') || !inPak(`${ref}_c`)) continue;
    for (const tex of materialRefs(ref)) if (!has(`${tex}_c`)) out.push({ kind: refKind(tex), ref: `${tex} (in ${ref})` });
  }
  return out;
}

/**
 * Whether a model wears material set `skin` by default, as a pick without the table has to: the
 * game draws a wearable in its set 0 when the table does not say otherwise. `want` the item's model
 * as the game has it. A second model carried inside adds its materials after the set's own, every
 * set's of them (src/model-merge.ts): what it draws says whether it is in the set.
 * @param {ModelFacts} x  @param {ModelFacts | null} want  @param {number} skin
 * @returns {Verdict}
 */
export function judgeSkin(x, want, skin) {
  if (!skin || !want?.groups[skin]) return { ok: true };
  const asked = want.groups[skin].materials;
  const first = x.groups[0]?.materials ?? [];
  // the set's materials replace set 0's by place; a mesh still drawing one it replaces is in set 0
  const replaced = (want.groups[0]?.materials ?? []).filter((m, i) => asked[i] && asked[i] !== m && !asked.includes(m));
  const stale = x.drawn.filter((m) => replaced.includes(m));
  if (asked.every((m, i) => first[i] === m) && !stale.length) return { ok: true };
  return { ok: false, kind: 'style-skin', detail: `set ${skin} asks for ${asked.join(', ')}; set 0 has ${first.join(', ') || '-'}` };
}

/**
 * Whether a model with an "arcana" body group shows the choice the worn arcana's level makes: a
 * level past the model's last choice is its last (src/model-bodygroups.ts arcanaGroups). Without the
 * item table nothing sets the group, so the default has to be that choice.
 * @param {ModelFacts} x  @param {number} level
 * @returns {Verdict}
 */
export function judgeArcanaGroup(x, level) {
  const shown = shownChoice(x, 'arcana');
  if (shown === null) return { ok: true };
  const want = Math.min(level, lastChoice(x, 'arcana'));
  if (shown === want) return { ok: true };
  /** @param {number} c */
  const part = (c) => x.choices.find((y) => y.group === 'arcana' && y.choice === c)?.part || 'nothing';
  return { ok: false, kind: 'arcana-group', detail: `shows arcana @${shown} (${part(shown)}); level ${level} wants @${want} (${part(want)})` };
}
