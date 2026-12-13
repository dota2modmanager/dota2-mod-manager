/* A face's morph made to fit another model's, for a model carried inside another
 * (src/model-merge.ts): a hat with a beard (Brewmaster's) moves its beard with the face it sits on.
 * Effect Studio does it the same way (patcher/ModelMerge.cs; main's #872).
 */
import type { Kv3Block, Kv3Node } from './kv3.ts';
import { detached, items, member, nameOf, numberLike, val } from './kv3-nodes.ts';

/** The operators a fitted morph may hold: the ones whose numbers this knows how to read. */
const FLEX_OPS = new Set(['FLEX_OP_CONST', 'FLEX_OP_FETCH1', 'FLEX_OP_FETCH2', 'FLEX_OP_ADD', 'FLEX_OP_SUB', 'FLEX_OP_MUL', 'FLEX_OP_DIV', 'FLEX_OP_NEG', 'FLEX_OP_MAX', 'FLEX_OP_MIN']);

/**
 * The morph of a second model fitted to the first's face controllers, as Effect Studio does it: a
 * controller the first has is driven by the first's number for it, its range carried over by a
 * scale and a bias, and one it has not got goes on the end of the first's list, so the first's own
 * numbers, which its animations drive, stay where they are. False where it cannot be fitted (a
 * controller of another type, an operator this does not renumber); both blocks are left as they were then.
 */
export function fittedMorph(host: Kv3Block, donor: Kv3Block): boolean {
  const source = items(member(donor.root, 'm_FlexControllers'));
  const target = items(member(host.root, 'm_FlexControllers')).map((c) => ({ node: detached(host, c), kv: host, orig: c }));
  const names = source.map((c) => nameOf(c, 'm_szName'));
  if (new Set(names).size !== names.length) return false;
  const mapping: number[] = [];
  const transforms: [number, number][] = [];
  for (const [i, c] of source.entries()) {
    let at = target.findIndex((t) => nameOf(t.node, 'm_szName') === names[i]);
    if (at >= 0) { if (nameOf(target[at].node, 'm_szType') !== nameOf(c, 'm_szType')) return false; }
    else { target.push({ node: detached(donor, c), kv: donor, orig: c }); at = target.length - 1; }
    const t = target[at];
    const [sMin, sMax, tMin, tMax] = [val(donor, member(c, 'min')), val(donor, member(c, 'max')), val(t.kv, member(t.orig, 'min')), val(t.kv, member(t.orig, 'max'))];
    if (![sMin, sMax, tMin, tMax].every(Number.isFinite) || sMax <= sMin || tMax <= tMin) return false;
    const scale = (sMax - sMin) / (tMax - tMin);
    transforms.push([scale, sMin - tMin * scale]);
    mapping.push(at);
  }
  const rulesIn = items(member(donor.root, 'm_FlexRules'));
  // a constant to copy the shape of a new operator from: every face the game ships has some
  const constantAt = rulesIn.flatMap((r) => items(member(r, 'm_FlexOps'))).find((op) => nameOf(op, 'm_OpCode') === 'FLEX_OP_CONST');
  const constant = constantAt && detached(donor, constantAt);
  const rules: Kv3Node[] = [];
  for (const rule of rulesIn) {
    const out: Kv3Node[] = [];
    for (const opIn of items(member(rule, 'm_FlexOps'))) {
      const code = nameOf(opIn, 'm_OpCode');
      if (!FLEX_OPS.has(code)) return false;
      const op = detached(donor, opIn);
      if (code !== 'FLEX_OP_FETCH1') { out.push(op); continue; }
      const index = val(donor, member(opIn, 'm_Data'));
      if (!(index >= 0) || !Number.isInteger(index) || index >= mapping.length) return false;
      const [scale, bias] = transforms[index];
      const data = member(op, 'm_Data');
      if (op.kind !== 'object' || data?.kind !== 'number') return false;
      op.members.set('m_Data', numberLike(data, mapping[index]));
      out.push(op);
      const then = (c: string, v: number): boolean => {
        if (constant?.kind !== 'object') return false;
        const like = constant.members.get('m_Data');
        // a number stored as its type alone has no width to write a fraction in
        if (like?.kind !== 'number' || !like.raw) return false;
        const made: Kv3Node = { ...constant, members: new Map(constant.members) };
        made.members.set('m_OpCode', { ...(constant.members.get('m_OpCode') as Kv3Node), kind: 'string', value: c } as Kv3Node);
        made.members.set('m_Data', numberLike(like, v));
        out.push(made);
        return true;
      };
      if (scale !== 1 && !(then('FLEX_OP_CONST', scale) && then('FLEX_OP_MUL', 0))) return false;
      if (bias !== 0 && !(then('FLEX_OP_CONST', bias) && then('FLEX_OP_ADD', 0))) return false;
    }
    const made = detached(donor, rule);
    if (made.kind !== 'object') return false;
    const list = made.members.get('m_FlexOps');
    if (list?.kind === 'array') made.members.set('m_FlexOps', { ...list, items: out });
    rules.push(made);
  }
  const put = (kv: Kv3Block, key: string, list: Kv3Node[]) => {
    const held = member(kv.root, key);
    if (held?.kind === 'array' && kv.root.kind === 'object') kv.root.members.set(key, { ...held, items: list });
  };
  put(donor, 'm_FlexRules', rules);
  put(donor, 'm_FlexControllers', target.map((t) => t.node));
  put(host, 'm_FlexControllers', target.map((t) => t.node));
  return true;
}
