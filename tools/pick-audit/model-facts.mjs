/**
 * What a compiled model says about itself, for the pick audit (tools/pick-audit.mjs): the name it
 * was compiled under, the files it names, its body groups and the choice of each it shows by
 * default, its material sets, and the materials its own meshes draw with.
 *
 * The name is what tells a pick's model at a stock path: the builder copies the item's file there
 * byte for byte, or with its skin, effects or body groups changed, and none of that touches the name.
 * A base compiled by hand at the stock path carries the stock path as its name, like the game's own
 * file, so for those the materials and the parts' names have to say what it is.
 */
import { references, resourceBlock, resourceBlocks } from '../../src/resource.ts';
import { numberOf, readKv3 } from '../../src/kv3.ts';

/**
 * @typedef {{ group: string, choice: number, part: string }} Choice  a body group's choice, and the part it draws
 * @typedef {{ name: string, refs: string[], materials: string[], choices: Choice[], shown: Choice[],
 *   groups: { name: string, materials: string[] }[], drawn: string[], parts: string[], error: string | null }} ModelFacts
 */

/** "default_@0_#&totem_model": choice 0 of group "default", drawing the part totem_model. */
const CHOICE = /^(.+?)_@(\d+)_#&(.*)$/;
/** Parts that draw nothing, which say nothing about whose model it is. */
const BLANK = /^(?:_?dummy|empty(?:_copy)?|invisible.*|null)$/i;

const member = (n, key) => (n?.kind === 'object' ? n.members.get(key) : undefined);
const items = (n) => (n?.kind === 'array' ? n.items : []);
const text = (n) => (n?.kind === 'string' ? n.value : '');

/** Every m_material string under a node: the draw calls of a mesh. */
function drawMaterials(n, out) {
  if (n?.kind === 'object') for (const [k, v] of n.members) { if (k === 'm_material' && v.kind === 'string') out.add(v.value.toLowerCase()); else drawMaterials(v, out); }
  else if (n?.kind === 'array') for (const v of n.items) drawMaterials(v, out);
  return out;
}

/**
 * The facts of a model, or null for no file. A file this cannot read keeps the files it names and
 * says why in `error`.
 * @param {Buffer | null | undefined} buf
 * @returns {ModelFacts | null}
 */
export function modelFacts(buf) {
  if (!buf) return null;
  let refs = [];
  try { refs = references(buf).map((r) => r.toLowerCase()); } catch { /* a file without a readable RERL names nothing */ }
  /** @type {ModelFacts} */
  const facts = { name: '', refs, materials: refs.filter((r) => r.endsWith('.vmat')), choices: [], shown: [], groups: [], drawn: [], parts: [], error: null };
  try {
    const kv = readKv3(resourceBlock(buf, 'DATA').data);
    facts.name = text(member(kv.root, 'm_name')).toLowerCase();
    facts.choices = items(member(kv.root, 'm_meshGroups')).map((n) => {
      const m = CHOICE.exec(text(n));
      return m ? { group: m[1].toLowerCase(), choice: Number(m[2]), part: m[3].toLowerCase() } : { group: text(n).toLowerCase(), choice: 0, part: '' };
    });
    const held = member(kv.root, 'm_nDefaultMeshGroupMask');
    const mask = held?.kind === 'number' ? BigInt(Math.round(numberOf(kv, held) ?? 0)) : null;
    facts.shown = mask === null ? [] : facts.choices.filter((_, bit) => (mask >> BigInt(bit)) & 1n);
    facts.groups = items(member(kv.root, 'm_materialGroups')).map((g) => ({ name: text(member(g, 'm_name')), materials: items(member(g, 'm_materials')).map((x) => text(x).toLowerCase()) }));
  } catch (err) {
    facts.error = String(/** @type {Error} */ (err)?.message || err);
    return facts;
  }
  const drawn = new Set();
  const meshes = resourceBlocks(buf).filter((b) => b.name === 'MDAT').length;
  for (let k = 0; k < meshes; k++) {
    try { drawMaterials(readKv3(resourceBlock(buf, 'MDAT', k).data).root, drawn); } catch { /* a mesh of the older binary kind */ }
  }
  facts.drawn = [...drawn];
  facts.parts = [...new Set(facts.choices.map((c) => c.part).filter((p) => p && !BLANK.test(p)))];
  return facts;
}

/**
 * The choice of a body group a model shows by default, null when it has no such group. With more
 * than one shown (a mask this did not expect), the lowest.
 * @param {ModelFacts | null} facts
 * @param {string} group
 */
export function shownChoice(facts, group) {
  if (!facts?.choices.some((c) => c.group === group)) return null;
  const on = facts.shown.filter((c) => c.group === group).map((c) => c.choice);
  return on.length ? Math.min(...on) : -1;
}

/**
 * The highest choice a model has for a body group, -1 for none.
 * @param {ModelFacts | null} facts
 * @param {string} group
 */
export function lastChoice(facts, group) {
  return Math.max(-1, ...(facts?.choices ?? []).filter((c) => c.group === group).map((c) => c.choice));
}
