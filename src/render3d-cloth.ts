/* Cloth and whatever hangs from a model, swung the way the game swings it (main's mm-render
 * cloth.rs, line for line).
 *
 * The `PHYS` block of a `.vmdl_c` holds nodes (points tied to bones) and the rules between them:
 * rods that keep two nodes within some distance, ropes that turn the bones of a chain along it,
 * capsules a cape may not enter. The game moves the nodes 60 times a second: each goes on as it went,
 * falls, is drawn to where the animation has it, then the rules put it right. The bones follow.
 *
 * Left out, as few models have them: bends, hinges, twists, triangles and quads, the pressure inside
 * a closed cloth, wind, and the solids marked for a painted part of the cloth. Main works in 32-bit
 * floats and this in 64: a cloth here settles a hair's breadth from main's. */
import { readKv3, type Kv3Block, type Kv3Node } from './kv3.ts';
import { resourceBlocks } from './resource.ts';
import type { Stand } from './render3d-animation.ts';
import { floats, get, items, number, text, whole } from './render3d-kv.ts';
import type { Bone } from './render3d-model.ts';
import { joined, rows, undone, STILL, type Rows } from './render3d-pose.ts';

/** One step of the cloth, in seconds: the game's 60 a second. */
export const STEP = Math.fround(1 / 60);

/** How high over the stage's floor the loadout's ground is for cloth, as measured in the game. */
const GROUND = 4;

type V = [number, number, number];

const add = (a: V, b: V): V => [a[0] + b[0], a[1] + b[1], a[2] + b[2]];
const sub = (a: V, b: V): V => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
const by = (a: V, s: number): V => [a[0] * s, a[1] * s, a[2] * s];
const dot = (a: V, b: V): number => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
const cross = (a: V, b: V): V => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
const length = (a: V): number => Math.sqrt(dot(a, a));
const unit = (a: V): V | null => { const l = length(a); return l > 1e-6 ? by(a, 1 / l) : null; };
const place = (r: Rows): V => [r[3], r[7], r[11]];
const column = (r: Rows, i: number): V => [r[i], r[4 + i], r[8 + i]];
const placed = (r: Rows, at: V): Rows => { const o = r.slice(); o[3] = at[0]; o[7] = at[1]; o[11] = at[2]; return o; };
const columns = (x: V, y: V, z: V): Rows => [x[0], y[0], z[0], 0, x[1], y[1], z[1], 0, x[2], y[2], z[2], 0];
const turned = (r: Rows, p: V): V => [0, 1, 2].map((i) => r[i * 4] * p[0] + r[i * 4 + 1] * p[1] + r[i * 4 + 2] * p[2]) as V;
/** A point of a bone's space, in the model's. */
const outOf = (r: Rows, p: V): V => add(place(r), turned(r, p));
const same = (a: Rows, b: Rows) => a.every((v, i) => v === b[i]);

const rowsOf = (axis: V, w: number): Rows => rows({ position: [0, 0, 0], rotation: [axis[0], axis[1], axis[2], w], scale: 1 });

function anySquare(a: V): V {
  const other: V = Math.abs(a[0]) < 0.7 ? [1, 0, 0] : [0, 1, 0];
  return unit(cross(a, other)) ?? [0, 0, 1];
}

/** The shortest turn that takes the direction of `a` to that of `b`. */
function swing(a0: V, b0: V): Rows {
  const a = unit(a0), b = unit(b0);
  if (!a || !b) return STILL;
  const half = unit(add(a, b));
  // right round: about anything square to it
  if (!half) return rowsOf(anySquare(a), 0);
  return rowsOf(cross(a, half), dot(a, half));
}

const turnOf = (r: Rows): Rows => placed(r, [0, 0, 0]);
/** What turns a bone's x axis along `way`. */
const swingOf = (bone: Rows, way: V): Rows => swing(column(bone, 0), way);

interface Rod { nodes: [number, number]; least: number; most: number; /** how much of the correction the first node takes */ weight: number; relax: number }

/** How a node moves by itself. */
interface Pull {
  damping: number;
  /** towards the animation: one adds speed, the other moves the node and takes speed away */
  force: number;
  vertex: number;
  gravity: number;
  /** the two are a part of the way to the animation and a part of the speed to lose instead, and work between the rules */
  spring: boolean;
}
const NO_PULL: Pull = { damping: 0, force: 0, vertex: 0, gravity: 0, spring: false };

interface Stray { goal: number; node: number; most: number; relax: number }
/** Something solid on a bone: a ball, or two with everything between them. */
interface Solid { node: number; mask: number; ends: [number[], number[]] }
interface Slab { node: number; mask: number; frame: Rows; size: V }
/** The nodes that lie on the ground when they reach it; `slip` is how much of its speed a node keeps there. */
interface Ground { nodes: number[]; above: number; slip: number }
interface Basis { node: number; x: [number, number]; y: [number, number]; adjust: Rows }
/** A bone's place in another: `by` from `parent`; `keep` is how much of the child's own place stays. */
interface Offset { parent: number; child: number; by: V; keep: number }
interface Fit { node: number; bone: Rows; centre: V; weights: [number, number][] }

/** Where the nodes of a cloth are, where they were a step before, and as they were drawn before the last step. */
export interface Swing { now: V[]; before: V[]; shown: V[] }

/** The eight numbers of a transform: position, scale, turn. */
const stand = (v: number[]): Stand => ({ position: [v[0], v[1], v[2]], scale: v[3], rotation: [v[4], v[5], v[6], v[7]] });

class Reader {
  kv: Kv3Block;
  fe: Kv3Node;
  nodes: number;
  constructor(kv: Kv3Block, fe: Kv3Node, nodes: number) { this.kv = kv; this.fe = fe; this.nodes = nodes; }
  list(name: string): Kv3Node[] { return items(get(this.fe, name)); }
  count(name: string): number { return whole(this.kv, get(this.fe, name)) ?? 0; }
  float(n: Kv3Node, name: string): number { return Math.fround(number(this.kv, get(n, name)) ?? 0); }
  numbers(name: string): number[] { return this.list(name).map((n) => Math.fround(number(this.kv, n) ?? 0)); }
  many(n: Kv3Node, name: string, count: number): number[] | undefined { return floats(this.kv, get(n, name), count); }
  /** A node by its number, if there is such a node. */
  node(n: Kv3Node | undefined): number | undefined { const v = whole(this.kv, n); return v !== undefined && v < this.nodes ? v : undefined; }
  named(n: Kv3Node, name: string): number | undefined { return this.node(get(n, name)); }
  nodeList(name: string): number[] { return this.list(name).map((n) => this.node(n)).filter((n): n is number => n !== undefined); }
  read<T>(name: string, one: (n: Kv3Node) => T | undefined | null): T[] {
    return this.list(name).map(one).filter((x): x is T => x !== undefined && x !== null);
  }
  offsets(name: string, parent: string, child: string, keep: string | null): Offset[] {
    return this.read(name, (o) => {
      const p = this.named(o, parent), c = this.named(o, child), v = this.many(o, 'vOffset', 3);
      return p === undefined || c === undefined || !v ? undefined : { parent: p, child: c, by: v as V, keep: keep ? this.float(o, keep) : 0 };
    });
  }
  rods(): Rod[][] {
    const four = this.read('m_SimdRods', (r) => {
      const side = (i: number) => items(items(get(r, 'nNode'))[i]);
      const part = (name: string) => this.many(r, name, 4);
      const most = part('f4MaxDist'), least = part('f4MinDist'), weight = part('f4Weight0'), relax = part('f4RelaxationFactor');
      if (!most || !least || !weight || !relax) return undefined;
      const out: Rod[] = [];
      for (let i = 0; i < 4; i++) {
        const a = this.node(side(0)[i]), b = this.node(side(1)[i]);
        if (a !== undefined && b !== undefined) out.push({ nodes: [a, b], least: least[i], most: most[i], weight: weight[i], relax: relax[i] });
      }
      return out;
    });
    if (four.length) return four;
    return this.read('m_Rods', (r) => {
      const nodes = items(get(r, 'nNode'));
      const a = this.node(nodes[0]), b = this.node(nodes[1]);
      if (a === undefined || b === undefined) return undefined;
      return [{ nodes: [a, b] as [number, number], least: this.float(r, 'flMinDist'), most: this.float(r, 'flMaxDist'), weight: this.float(r, 'flWeight0'), relax: this.float(r, 'flRelaxationFactor') }];
    });
  }
  /** The list starts with where each rope ends in it. */
  ropes(): number[][] {
    const all = this.list('m_Ropes').map((n) => whole(this.kv, n) ?? 0);
    const count = this.count('m_nRopeCount');
    let start = count;
    const out: number[][] = [];
    for (const end of all.slice(0, count)) {
      const rope = start <= end && end <= all.length ? all.slice(start, end) : [];
      if (rope.length > 1 && rope.every((n) => n < this.nodes)) out.push(rope);
      start = end;
    }
    return out;
  }
  fits(): Fit[] {
    const weights = this.read('m_FitWeights', (w) => { const n = this.named(w, 'nNode'); return n === undefined ? undefined : [n, this.float(w, 'flWeight')] as [number, number]; });
    let start = 0;
    const out: Fit[] = [];
    for (const f of this.list('m_FitMatrices')) {
      const end = whole(this.kv, get(f, 'nEnd')) ?? start;
      const own = start <= end && end <= weights.length ? weights.slice(start, end) : [];
      start = end;
      const node = this.named(f, 'nNode'), bone = this.many(f, 'bone', 8), centre = this.many(f, 'vCenter', 3);
      if (node !== undefined && bone && centre) out.push({ node, bone: rows(stand(bone)), centre: centre as V, weights: own });
    }
    return out;
  }
}

/** What a model's file says of its cloth. */
export class Cloth {
  /** the model's bone of each node */
  bones: (number | null)[] = [];
  /** where the nodes were as the cloth was made */
  made: V[] = [];
  /** the first so many follow the animation and nothing else */
  fixed = 0;
  /** of those, the first so many do not even turn */
  locked = 0;
  damped = false;
  attracted = false;
  pulls: Pull[] = [];
  rounds = 1;
  /** in how many of the last rounds the springs pull */
  springRounds = 1;
  /** four rods at once: each of the four sees the nodes as they were before any of them */
  rods: Rod[][] = [];
  strays: Stray[] = [];
  radii: number[] = [];
  masks: number[] = [];
  solids: Solid[] = [];
  slabs: Slab[] = [];
  follows: [number, number, number][] = [];
  offsets: Offset[] = [];
  soft: Offset[] = [];
  beside: [number, number][] = [];
  grounds: Ground[] = [];
  atGoal: number[] = [];
  bases: Basis[] = [];
  ropes: [number[], number][] = [];
  free: number[] = [];
  reverse: Offset[] = [];
  fits: Fit[] = [];
  onParent: Offset[] = [];

  /** The cloth of a compiled model whose skeleton is `bones`; null for a model without any. */
  static read(file: Buffer, bones: Bone[]): Cloth | null {
    const block = resourceBlocks(file).find((b) => b.name === 'PHYS');
    if (!block) return null;
    const kv = readKv3(file.subarray(block.at, block.at + block.size));
    const fe = get(kv.root, 'm_pFeModel');
    if (!fe) return null;
    const names = items(get(fe, 'm_CtrlName')).map(text);
    const r = new Reader(kv, fe, names.length);
    const made = r.read('m_InitPose', (p) => { const v = floats(kv, p, 8); return v ? rows(stand(v)) : undefined; });
    const fixed = r.count('m_nStaticNodes');
    const moving = Math.min(r.count('m_nNodeCount'), names.length);
    if (made.length < names.length || fixed >= moving) return null;
    const flags = r.count('m_nDynamicNodeFlags');
    const sprung = r.read('m_GoalDampedSpringIntegrators', (n) => whole(kv, n));
    const spring = (i: number) => {
      const own = Math.max(0, i - fixed);
      return (flags & 0x80) !== 0 && (!sprung.length || (sprung[Math.floor(own / 32)] !== undefined && ((sprung[Math.floor(own / 32)] >>> (own % 32)) & 1) !== 0));
    };
    const pulls = r.list('m_NodeIntegrator').map((n, i): Pull => ({
      damping: r.float(n, 'flPointDamping'), force: r.float(n, 'flAnimationForceAttraction'),
      vertex: r.float(n, 'flAnimationVertexAttraction'), gravity: r.float(n, 'flGravity'), spring: spring(i),
    }));
    // the marked ones hold a painted part of the cloth, and mostly from inside
    const plain = (s: Kv3Node) => (whole(kv, get(s, 'nFlags')) ?? 0) === 0;
    const solid = (s: Kv3Node, ends: [number[], number[]]): Solid | undefined => {
      if (!plain(s)) return undefined;
      const node = r.named(s, 'nNode'), m = whole(kv, get(s, 'nCollisionMask'));
      return node === undefined || m === undefined ? undefined : { node, mask: m >>> 0, ends };
    };
    const solids = r.read('m_TaperedCapsuleRigids', (s) => {
      const ends = items(get(s, 'vSphere'));
      const a = floats(kv, ends[0], 4), b = floats(kv, ends[1], 4);
      return a && b ? solid(s, [a, b]) : undefined;
    });
    solids.push(...r.read('m_SphereRigids', (s) => { const b = r.many(s, 'vSphere', 4); return b ? solid(s, [b, b]) : undefined; }));
    const signed = (rope: number[]): [number[], number] => {
      // a chain whose bones point back along it
      let along = 0;
      for (let k = 0; k + 1 < rope.length; k++) along += dot(column(made[rope[k]], 0), sub(place(made[rope[k + 1]]), place(made[rope[k]])));
      return [rope, along < 0 ? -1 : 1];
    };
    const find = (name: string) => { const i = bones.findIndex((b) => b.name.toLowerCase() === name.toLowerCase()); return i < 0 ? null : i; };
    const c = new Cloth();
    c.bones = names.map(find);
    c.made = made.map(place);
    c.fixed = fixed;
    c.locked = r.count('m_nRotLockStaticNodes');
    c.damped = (flags & 0x100) !== 0;
    c.attracted = (flags & 0x600) !== 0;
    c.pulls = Array.from({ length: moving }, (_, i) => pulls[i] ?? NO_PULL);
    c.rounds = Math.min(r.count('m_nExtraIterations') + 1, 16);
    c.springRounds = r.count('m_nExtraGoalIterations') + 1;
    c.rods = r.rods();
    c.strays = r.read('m_AnimStrayRadii', (s) => {
      const nodes = items(get(s, 'nNode'));
      const goal = r.node(nodes[0]), node = r.node(nodes[1]);
      return goal === undefined || node === undefined ? undefined : { goal, node, most: r.float(s, 'flMaxDist'), relax: r.float(s, 'flRelaxationFactor') };
    });
    c.radii = r.numbers('m_NodeCollisionRadii');
    c.masks = r.numbers('m_TreeCollisionMasks').map((m) => m >>> 0);
    c.solids = solids;
    c.slabs = r.read('m_BoxRigids', (s) => {
      if (!plain(s)) return undefined;
      const node = r.named(s, 'nNode'), m = whole(kv, get(s, 'nCollisionMask')), frame = r.many(s, 'tmFrame2', 8), size = r.many(s, 'vSize', 3);
      return node === undefined || m === undefined || !frame || !size ? undefined : { node, mask: m >>> 0, frame: rows(stand(frame)), size: size as V };
    });
    c.follows = r.read('m_FollowNodes', (f) => {
      const p = r.named(f, 'nParentNode'), ch = r.named(f, 'nChildNode');
      return p === undefined || ch === undefined ? undefined : [p, ch, r.float(f, 'flWeight')] as [number, number, number];
    });
    c.offsets = r.offsets('m_CtrlOffsets', 'nCtrlParent', 'nCtrlChild', null);
    c.soft = r.offsets('m_CtrlSoftOffsets', 'nCtrlParent', 'nCtrlChild', 'flAlpha');
    c.beside = r.read('m_CtrlOsOffsets', (o) => {
      const p = r.named(o, 'nCtrlParent'), ch = r.named(o, 'nCtrlChild');
      return p === undefined || ch === undefined ? undefined : [p, ch] as [number, number];
    });
    c.grounds = r.read('m_WorldCollisionParams', (w) => {
      const begin = whole(kv, get(w, 'nListBegin')), end = whole(kv, get(w, 'nListEnd'));
      const nodes = r.nodeList('m_WorldCollisionNodes');
      if (begin === undefined || end === undefined || begin > end || end > nodes.length) return undefined;
      return { nodes: nodes.slice(begin, end), above: Math.fround(number(kv, get(fe, 'm_flAddWorldCollisionRadius')) ?? 0), slip: r.float(w, 'flWorldFriction') * (1 - r.float(w, 'flGroundFriction')) };
    });
    c.atGoal = r.nodeList('m_LockToGoal');
    c.bases = r.read('m_NodeBases', (b) => {
      const turn = r.many(b, 'qAdjust', 4);
      const node = r.named(b, 'nNode'), x0 = r.named(b, 'nNodeX0'), x1 = r.named(b, 'nNodeX1'), y0 = r.named(b, 'nNodeY0'), y1 = r.named(b, 'nNodeY1');
      if (!turn || node === undefined || x0 === undefined || x1 === undefined || y0 === undefined || y1 === undefined) return undefined;
      return { node, x: [x0, x1] as [number, number], y: [y0, y1] as [number, number], adjust: rowsOf([turn[0], turn[1], turn[2]], turn[3]) };
    }).slice(r.count('m_nNodeBaseJiggleboneDependsCount'));
    c.ropes = r.ropes().map(signed);
    c.free = r.nodeList('m_FreeNodes');
    c.reverse = r.offsets('m_ReverseOffsets', 'nTargetNode', 'nBoneCtrl', null);
    c.fits = r.fits();
    c.onParent = r.offsets('m_LockToParent', 'nCtrlParent', 'nCtrlChild', null);
    c.holdAdrift();
    return c;
  }

  /** Nodes that nothing ties to the skeleton would fall for ever: they stay with the animation. */
  holdAdrift(): void {
    const held = this.made.map((_, i) => i < this.fixed || i >= this.pulls.length);
    this.pulls.forEach((pull, i) => {
      const drawn = pull.spring ? pull.force > 0 : this.attracted && pull.force + pull.vertex > 0;
      held[i] ||= drawn || pull.gravity === 0;
    });
    for (const i of this.atGoal) held[i] = true;
    for (const s of this.strays) held[s.node] = true;
    for (;;) {
      let more = false;
      for (const rod of this.rods.flat().filter((x) => x.relax > 0)) {
        const [a, b] = rod.nodes;
        more ||= held[a] !== held[b];
        held[a] ||= held[b];
        held[b] = held[a];
      }
      if (!more) break;
    }
    held.forEach((h, i) => { if (!h) this.atGoal.push(i); });
  }

  /** Where the animation has each node. */
  private animated(stands: Rows[]): Rows[] {
    const out = this.bones.map((b, i) => (b !== null && stands[b] ? stands[b] : placed(STILL, this.made[i])));
    for (const o of this.offsets) out[o.child] = placed(out[o.parent], outOf(out[o.parent], o.by));
    for (const o of this.soft) {
      const at = outOf(out[o.parent], o.by);
      out[o.child] = placed(out[o.child], add(by(place(out[o.child]), o.keep), by(at, 1 - o.keep)));
    }
    for (const [parent, child] of this.beside) out[child] = placed(out[parent], add(place(out[parent]), [0, -20, 0]));
    return out;
  }

  /** The nodes standing still where the animation has them. */
  still(stands: Rows[]): Swing {
    const now = this.animated(stands).map(place);
    return { now, before: now.map((v) => [...v] as V), shown: now.map((v) => [...v] as V) };
  }

  /** One step, to the moment when the bones stand so. `keep` is how much of its speed a node keeps
   *  besides what the model says. */
  step(sw: Swing, stands: Rows[], keep: number): void {
    const moved = this.animated(stands);
    const goals = moved.map(place);
    sw.shown = sw.now.map((v) => [...v] as V);
    const now = sw.now;
    // the pulled ones: as fast as they went, and down
    const before = now.map((v) => [...v] as V);
    const last = sw.before;
    for (let i = 0; i < this.fixed; i++) now[i] = [...goals[i]];
    for (const [parent, child, weight] of this.follows) {
      const d = by(sub(now[parent], before[parent]), weight);
      before[child] = add(before[child], d);
      last[child] = add(last[child], d);
    }
    for (let i = this.fixed; i < this.pulls.length; i++) {
      const pull = this.pulls[i];
      const k = keep * (this.damped ? Math.max(0, 1 - STEP * pull.damping) : 1);
      now[i] = add(before[i], by(sub(before[i], last[i]), k));
      now[i][2] -= pull.gravity * STEP * STEP;
      if (this.attracted && !pull.spring) {
        const way = sub(goals[i], now[i]);
        const hold = Math.min(pull.vertex * STEP, 1);
        before[i] = add(before[i], by(way, (1 - hold) * hold));
        now[i] = add(now[i], by(way, 2 * pull.force * STEP + hold));
      }
    }
    for (let i = this.pulls.length; i < now.length; i++) now[i] = [...goals[i]];
    const [solids, slabs] = this.placedSolids(moved);
    for (let round = 0; round < this.rounds; round++) {
      for (const four of this.rods) {
        const put = four.flatMap((rod) => rodPut(rod, now));
        for (const [node, at] of put) now[node] = at;
      }
      for (const s of this.strays) {
        const way = sub(now[s.node], goals[s.goal]);
        const far = length(way);
        if (far > s.most && far > 0) now[s.node] = add(now[s.node], by(way, (s.most / far - 1) * s.relax));
      }
      this.pushOut(now, solids, slabs);
      if (round + this.springRounds < this.rounds) continue;
      for (let i = this.fixed; i < this.pulls.length; i++) {
        const pull = this.pulls[i];
        if (!pull.spring) continue;
        const near = Math.min(Math.max(pull.force, 0), 1);
        let calm = Math.min(Math.max(pull.vertex, 0), 1);
        now[i] = add(now[i], by(sub(goals[i], now[i]), near));
        if (near > 0.999) calm = 1;
        before[i] = add(before[i], by(sub(now[i], before[i]), calm));
      }
    }
    for (const ground of this.grounds) {
      for (const i of ground.nodes) {
        if (now[i][2] < GROUND + ground.above) {
          now[i][2] = GROUND + ground.above;
          before[i] = add(by(before[i], ground.slip), by(now[i], 1 - ground.slip));
        }
      }
    }
    for (const i of this.atGoal) now[i] = [...goals[i]];
    for (let i = 0; i < this.fixed; i++) before[i] = [...now[i]];
    sw.before = before;
    if (!now.every((v) => v.every(Number.isFinite))) Object.assign(sw, this.still(stands));
  }

  /** The solid things where the animation has them, in the model's space. */
  private placedSolids(moved: Rows[]): [Solid[], Slab[]] {
    const ball = (frame: Rows, b: number[]) => { const at = outOf(frame, [b[0], b[1], b[2]]); return [at[0], at[1], at[2], b[3] * length(column(frame, 0))]; };
    const solids = this.solids.map((s) => ({ ...s, ends: [ball(moved[s.node], s.ends[0]), ball(moved[s.node], s.ends[1])] as [number[], number[]] }));
    const slabs = this.slabs.map((s) => ({ ...s, frame: joined(moved[s.node], s.frame) }));
    return [solids, slabs];
  }

  private pushOut(now: V[], solids: Solid[], slabs: Slab[]): void {
    if (!solids.length && !slabs.length) return;
    // both lists leave the fixed nodes out
    for (let i = this.fixed; i < this.pulls.length; i++) {
      const own = i - this.fixed;
      const radius = this.radii[own] ?? 0;
      const m = this.masks[own] ?? 0xffffffff;
      for (const s of solids) if ((s.mask & m) !== 0) now[i] = solidOutside(s, now[i], radius);
      for (const s of slabs) if ((s.mask & m) !== 0) now[i] = slabOutside(s, now[i], radius);
    }
  }

  /** The bones with the cloth's own put where its nodes are. `part` is how much of the last step has passed. */
  onBones(sw: Swing, stands: Rows[], bones: Bone[], part: number): void {
    const nodes = this.nodes(sw, stands, part);
    const old = stands.map((r) => r.slice());
    const own: (Rows | null)[] = stands.map(() => null);
    for (let node = this.fixed; node < this.bones.length; node++) {
      const b = this.bones[node];
      if (b !== null && b < own.length) own[b] = nodes[node];
    }
    // what hangs from such a bone goes with it
    for (let i = 0; i < Math.min(bones.length, stands.length); i++) {
      const p = bones[i].parent;
      const at = own[i];
      if (at) stands[i] = at;
      else if (p !== null && p < i && !same(stands[p], old[p])) stands[i] = joined(stands[p], joined(undone(old[p]), old[i]));
      else stands[i] = old[i];
    }
  }

  private nodes(sw: Swing, stands: Rows[], part: number): Rows[] {
    const moved = this.animated(stands);
    const p = moved.map((m, i) => (i < this.fixed ? place(m) : add(by(sw.shown[i], 1 - part), by(sw.now[i], part))));
    const out = moved.slice();
    for (const b of this.bases) {
      const size = length(column(moved[b.node], 0));
      out[b.node] = placed(joined(basisTurn(b, p).map((v) => v * size), b.adjust), p[b.node]);
    }
    for (const [rope, sign] of this.ropes) {
      const along = (from: number, way0: V): Rows => {
        const way = by(way0, sign);
        return length(way) <= 0.03 ? moved[from] : joined(swingOf(moved[from], way), turnOf(moved[from]));
      };
      for (let k = 0; k + 1 < rope.length; k++) {
        const from = rope[k], to = rope[k + 1];
        if (k > 0 || from >= this.locked) out[from] = placed(along(from, sub(p[to], p[from])), p[from]);
      }
      const first = rope[0], last = rope[rope.length - 1];
      out[last] = rope.length === 2 ? placed(along(last, sub(p[last], p[first])), p[last]) : placed(out[rope[rope.length - 2]], p[last]);
    }
    for (const i of this.free) out[i] = placed(moved[i], p[i]);
    for (const o of this.reverse) out[o.child] = placed(out[o.child], sub(p[o.parent], turned(out[o.child], o.by)));
    for (const f of this.fits) { const at = fitStand(f, p, this.made); if (at) out[f.node] = at; }
    for (const i of this.atGoal) out[i] = placed(out[i], p[i]);
    for (const o of this.onParent) out[o.child] = placed(out[o.child], outOf(out[o.parent], o.by));
    return out;
  }
}

/** Where a rod's two nodes should go. */
function rodPut(rod: Rod, now: V[]): [number, V][] {
  const [a, b] = rod.nodes;
  const way = sub(now[b], now[a]);
  const far = length(way);
  const off = far > 1e-6 ? (Math.min(Math.max(far, rod.least), rod.most) / far - 1) * rod.relax : 0;
  return [[a, sub(now[a], by(way, rod.weight * off))], [b, add(now[b], by(way, (1 - rod.weight) * off))]];
}

/** The nearest place outside a solid for a ball of this radius. */
function solidOutside(s: Solid, at: V, radius: number): V {
  const a: V = [s.ends[0][0], s.ends[0][1], s.ends[0][2]], b: V = [s.ends[1][0], s.ends[1][1], s.ends[1][2]];
  const axis = sub(b, a);
  const long = dot(axis, axis);
  const along = long > 1e-6 ? Math.min(Math.max(dot(sub(at, a), axis) / long, 0), 1) : 0;
  const near = add(a, by(axis, along));
  const clear = s.ends[0][3] + (s.ends[1][3] - s.ends[0][3]) * along + radius;
  const way = sub(at, near);
  const far = length(way);
  return far >= clear || far < 1e-6 ? at : add(near, by(way, clear / far));
}

function slabOutside(s: Slab, at: V, radius: number): V {
  const inside = outOf(undone(s.frame), at);
  const grown = s.size.map((v) => v + radius) as V;
  const left = [0, 1, 2].map((i) => grown[i] - Math.abs(inside[i]));
  let side = 0;
  for (let i = 1; i < 3; i++) if (left[i] < left[side]) side = i;
  if (!(left[side] > 0)) return at;
  const out = [...inside] as V;
  out[side] = Math.abs(grown[side]) * (inside[side] < 0 || Object.is(inside[side], -0) ? -1 : 1);
  return outOf(s.frame, out);
}

/** The turn two lines between nodes give: y along one, x as near to the other as may be. */
function basisTurn(b: Basis, p: V[]): Rows {
  const y = unit(sub(p[b.y[1]], p[b.y[0]])) ?? [0, 1, 0];
  let x = sub(p[b.x[1]], p[b.x[0]]);
  x = sub(x, by(y, dot(x, y)));
  x = length(x) > 0.05 ? by(x, 1 / length(x)) : anySquare(y);
  return columns(x, y, cross(x, y));
}

/** The bone moved as its nodes moved from where they were made, all at once. */
function fitStand(f: Fit, p: V[], made: V[]): Rows | null {
  const all = f.weights.reduce((s, w) => s + w[1], 0);
  if (all <= 1e-6) return null;
  const centre = by(f.weights.reduce<V>((c, [n, w]) => add(c, by(p[n], w)), [0, 0, 0]), 1 / all);
  const spread = [[0, 0, 0], [0, 0, 0], [0, 0, 0]];
  for (const [n, w] of f.weights) {
    const to = sub(p[n], centre), from = sub(made[n], f.centre);
    for (let r = 0; r < 3; r++) for (let c = 0; c < 3; c++) spread[r][c] += w * to[r] * from[c];
  }
  const turn = nearestTurn(spread);
  return placed(joined(turn, turnOf(f.bone)), add(centre, turned(turn, place(f.bone))));
}

/** The turn closest to what a 3x3 does (Horn): the quaternion that the largest eigenvalue of a 4x4
 *  belongs to, found by stepping towards it. */
function nearestTurn(m: number[][]): Rows {
  // m takes the made to the moved, Horn's S the other way round
  const s = (a: number, b: number) => m[b][a];
  const n = [
    [s(0, 0) + s(1, 1) + s(2, 2), s(1, 2) - s(2, 1), s(2, 0) - s(0, 2), s(0, 1) - s(1, 0)],
    [s(1, 2) - s(2, 1), s(0, 0) - s(1, 1) - s(2, 2), s(0, 1) + s(1, 0), s(2, 0) + s(0, 2)],
    [s(2, 0) - s(0, 2), s(0, 1) + s(1, 0), s(1, 1) - s(0, 0) - s(2, 2), s(1, 2) + s(2, 1)],
    [s(0, 1) - s(1, 0), s(2, 0) + s(0, 2), s(1, 2) + s(2, 1), s(2, 2) - s(0, 0) - s(1, 1)],
  ];
  // enough to make every eigenvalue positive
  const lift = Math.max(0, ...n.map((r) => r.reduce((t, v) => t + Math.abs(v), 0)));
  if (lift < 1e-9) return STILL;
  let q = [1, 0.01, 0.01, 0.01];
  for (let k = 0; k < 40; k++) {
    const next = [0, 1, 2, 3].map((i) => n[i].reduce((t, v, j) => t + v * q[j], 0) + lift * q[i]);
    const l = Math.hypot(...next);
    q = next.map((v) => v / l);
  }
  return rowsOf([q[1], q[2], q[3]], q[0]);
}

/** A cloth built by hand, for tests: what read() would give, from parts. */
export function clothOf(parts: Partial<Cloth>): Cloth {
  return Object.assign(new Cloth(), parts);
}
