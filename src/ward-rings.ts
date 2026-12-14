/* Rings on the ground around placed wards: yellow at the Observer's vision (1600), blue at the
 * Sentry's true sight (1050), both read from the game's unit and item scripts.
 *
 * Each ward carries a stock ambient particle (ward.vpcf for the Observer, ward_true_sight.vpcf for
 * the Sentry). The pak holds both as they are but for one more child in m_Children, a ring made
 * from the game's range_display_grnd.vpcf_c. They are plain compiled particles, so they go in a
 * pak of their own in the language folder (src/ward-rings-service.ts), with no item-table patch.
 *
 * The Tauri build's crates/mm-core/src/looks/ward_rings.rs, ported.
 */
import { readKv3, numberOf, type Kv3Block, type Kv3Node } from './kv3.ts';
import { writeKv3 } from './kv3-write.ts';
import { resourceBlock, withReferences } from './resource.ts';
import { blockBounds, eachChild, type Bounds } from './schema-kv.ts';
import { buildVpk, entryAt } from './vpk.ts';
import { t } from './i18n.ts';

/** The Observer's stock particle, carried again with the ring as a child. */
export const OBSERVER_WARD_PATH = 'particles/items2_fx/ward.vpcf_c';
/** The Sentry's stock particle, carried again with the ring as a child. */
export const SENTRY_WARD_PATH = 'particles/items2_fx/ward_true_sight.vpcf_c';
/** The game's ground range ring, which both rings are made from. */
export const RING_TEMPLATE_PATH = 'particles/ui_mouseactions/range_display_grnd.vpcf_c';

/** The Observer's ring as its ward names it (no _c). */
export const OBSERVER_RING_REF = 'particles/d2mm/ward_ring_observer.vpcf';
/** The Observer's ring as the pak holds it. */
export const OBSERVER_RING_PATH = 'particles/d2mm/ward_ring_observer.vpcf_c';
/** The Sentry's ring as its ward names it (no _c). */
export const SENTRY_RING_REF = 'particles/d2mm/ward_ring_sentry.vpcf';
/** The Sentry's ring as the pak holds it. */
export const SENTRY_RING_PATH = 'particles/d2mm/ward_ring_sentry.vpcf_c';

/** Where the Observer's vision radius is read from. */
export const UNITS_SCRIPT_PATH = 'scripts/npc/npc_units.txt';
/** Where the Sentry's true-sight radius is read from (and the Observer's, if the units say nothing). */
export const ITEMS_SCRIPT_PATH = 'scripts/npc/items.txt';

/** The Observer's radius when no script says. */
export const DEFAULT_OBSERVER_RADIUS = 1600;
/** The Sentry's radius when no script says. */
export const DEFAULT_SENTRY_RADIUS = 1050;

/** RGBA of the Observer's ring. */
export const OBSERVER_COLOR = [255, 214, 40, 85];
/** RGBA of the Sentry's ring. */
export const SENTRY_COLOR = [60, 150, 255, 85];

/** The rope's full width in world units (the stock C_OP_RenderRopes keeps m_flRadiusScale 0.5). */
export const RING_THICKNESS = 7;
/** Height above the ground: the depth-tested rope clears terrain bumps and map marks (8..11.5)
 *  and stays below units and tree blocks. */
export const RING_GROUND_OFFSET = 12;

// KV3 types as Valve's compiled vpcf45 particles have them
const DOUBLE = 5, OBJECT = 9, ARRAY_TYPED = 10, INT32 = 11, BOOL_TRUE = 13, RESOURCE_FLAG = 1;

const int = (v: number): Kv3Node => { const raw = Buffer.alloc(4); raw.writeInt32LE(v); return { kind: 'number', type: INT32, cell: null, typeAt: null, raw }; };
const double = (v: number): Kv3Node => { const raw = Buffer.alloc(8); raw.writeDoubleLE(v); return { kind: 'number', type: DOUBLE, cell: null, typeAt: null, raw }; };
const yes: Kv3Node = { kind: 'other', type: BOOL_TRUE };
const obj = (entries: [string, Kv3Node][]): Kv3Node => ({ kind: 'object', members: new Map(entries) });
const literal = (v: number) => obj([['m_nType', { kind: 'string', value: 'PF_TYPE_LITERAL' }], ['m_flLiteralValue', double(v)]]);
const typed = (items: Kv3Node[], type: number): Kv3Node => ({ kind: 'array', items, element: { type }, type: ARRAY_TYPED });

const member = (n: Kv3Node | undefined, key: string) => (n?.kind === 'object' ? n.members.get(key) : undefined);
const classOf = (n: Kv3Node) => { const c = member(n, '_class'); return c?.kind === 'string' ? c.value : ''; };
const itemsOf = (n: Kv3Node | undefined) => (n?.kind === 'array' ? n.items : null);

/** Orbit segments around a ring of `radius` units: about one ground-snapped point per 100 units. */
export function ringSegments(radius: number): number {
  return Math.min(128, Math.max(64, Math.round(radius * 0.06)));
}

/** The text without `//` comments, which NPC scripts carry inline, sometimes with a brace in them. */
function uncommented(text: string): string {
  let out = '', i = 0;
  while (i < text.length) {
    const c = text[i];
    if (c === '"') { const e = text.indexOf('"', i + 1); const end = e === -1 ? text.length : e + 1; out += text.slice(i, end); i = end; }
    else if (c === '/' && text[i + 1] === '/') { const nl = text.indexOf('\n', i); i = nl === -1 ? text.length : nl; }
    else { out += c; i++; }
  }
  return out;
}

/** A direct child of `bounds` by key, case ignored: its value, or its body when it is a block. */
function child(text: string, bounds: Bounds, want: string): { value: string | null; body: Bounds | null } | null {
  let found: { value: string | null; body: Bounds | null } | null = null;
  eachChild(text, bounds, (c) => { if (!found && c.key.toLowerCase() === want.toLowerCase()) found = { value: c.value, body: c.body }; });
  return found;
}

function positive(s: string | null | undefined): number | null {
  const v = Number((s ?? '').trim().split(/\s+/)[0]);
  return Number.isFinite(v) && v > 0 ? v : null;
}

/** A number at `path` under the script's root, the last step either `"key" "1050"` or `"key" { "value" "1050" }`. */
function scriptValue(raw: Buffer | null, path: string[]): number | null {
  if (!raw) return null;
  try {
    const text = uncommented(raw.toString('utf8'));
    let at: Bounds = blockBounds(text, 0);
    for (const [k, key] of path.entries()) {
      const got = child(text, at, key);
      if (!got) return null;
      if (k === path.length - 1) return got.value !== null ? positive(got.value) : got.body && positive(child(text, got.body, 'value')?.value);
      if (!got.body) return null;
      at = got.body;
    }
  } catch { /* a script the parser cannot follow: the default */ }
  return null;
}

/** The Observer's vision radius and the Sentry's true-sight radius, as the game's scripts say, else the defaults. */
export function readRadii(read: (p: string) => Buffer | null): [number, number] {
  const units = read(UNITS_SCRIPT_PATH), items = read(ITEMS_SCRIPT_PATH);
  const observer = scriptValue(units, ['npc_dota_observer_wards', 'VisionDaytimeRange'])
    ?? scriptValue(items, ['item_ward_observer', 'AbilityValues', 'vision_range_tooltip']) ?? DEFAULT_OBSERVER_RADIUS;
  const sentry = scriptValue(items, ['item_ward_sentry', 'AbilityValues', 'true_sight_range']) ?? DEFAULT_SENTRY_RADIUS;
  return [observer, sentry];
}

/** An operator that fades the particle out. */
export const isDecay = (n: Kv3Node) => classOf(n).endsWith('Decay');

/** An initializer that gives the particle a lifespan (InitFloat writing field 1 is one too). */
export function isLifespan(kv: Kv3Block, n: Kv3Node): boolean {
  const cls = classOf(n);
  if (cls === 'C_INIT_RandomLifeTime') return true;
  const field = member(n, 'm_nOutputField');
  return cls === 'C_INIT_InitFloat' && field?.kind === 'number' && numberOf(kv, field) === 1;
}

/**
 * A ground ring made from the stock range_display_grnd.vpcf_c: a fixed radius and colour, enough
 * ground-snapped points closed back onto the first, a rope that can be seen, bounds wide enough that
 * the ring stays when the ward is off screen, and no decay or lifespan, so it lasts as long as the ward.
 */
export function buildRing(template: Buffer, radius: number, color: number[]): Buffer {
  if (!Number.isFinite(radius) || radius <= 0) throw new Error(`ward rings: invalid radius ${radius}`);
  const block = resourceBlock(template, 'DATA');
  const kv = readKv3(block.data);
  const segments = ringSegments(radius);
  // one more point closes the rope: evenly spread, point `segments` lands at 2*pi, which is 0
  const points = segments + 1;
  if (kv.root.kind !== 'object') throw new Error('ward rings: template root is not an object');
  const map = kv.root.members;
  map.set('m_nMaxParticles', int(points));
  map.set('m_flConstantRadius', double(RING_THICKNESS));
  map.set('m_ConstantColor', typed(color.map(int), INT32));
  // an Observer ring is 3200 units across: keep it from being culled while the ward is off screen
  const bound = radius + 64;
  map.set('m_flCullRadius', double(-1));
  map.set('m_BoundingBoxMin', typed([-bound, -bound, -512].map(double), DOUBLE));
  map.set('m_BoundingBoxMax', typed([bound, bound, 512].map(double), DOUBLE));

  const ops = itemsOf(map.get('m_Operators'));
  if (ops) {
    ops.splice(0, ops.length, ...ops.filter((n) => !isDecay(n)));
    for (const op of ops) {
      if (classOf(op) !== 'C_OP_MovementPlaceOnGround' || op.kind !== 'object') continue;
      // from the high ward cliffs down to the river, just over bumps and marks, under the units
      op.members.set('m_flOffset', double(RING_GROUND_OFFSET));
      op.members.set('m_flMaxTraceLength', double(1536));
      op.members.set('m_flTraceOffset', double(768));
    }
  }
  // The template darkens the ground (MOD2X) with no Z-buffer, drawn over everything. Without both,
  // the ring blends and depth-tests under heroes and props, as the game's own ground rings do.
  for (const r of itemsOf(map.get('m_Renderers')) ?? []) {
    if (r.kind !== 'object') continue;
    r.members.delete('m_nOutputBlendMode');
    r.members.delete('m_bDisableZBuffering');
  }
  const inits = itemsOf(map.get('m_Initializers'));
  let ringWave = false;
  if (inits) {
    inits.splice(0, inits.length, ...inits.filter((n) => !isLifespan(kv, n)));
    for (const init of inits) {
      if (classOf(init) !== 'C_INIT_RingWave' || init.kind !== 'object') continue;
      ringWave = true;
      const m = init.members;
      m.set('m_bEvenDistribution', yes);
      m.set('m_flParticlesPerOrbit', double(segments));
      m.set('m_flInitialRadius', literal(radius));
      // no reading of control point 1: the ward particles write their own there
      m.set('m_flThickness', literal(0));
      m.set('m_flInitialSpeedMin', literal(0));
      m.set('m_flInitialSpeedMax', literal(0));
    }
  }
  if (!ringWave) throw new Error('ward rings: template has no C_INIT_RingWave');
  let emitter = false;
  for (const em of itemsOf(map.get('m_Emitters')) ?? []) {
    if (classOf(em) !== 'C_OP_InstantaneousEmitter' || em.kind !== 'object') continue;
    emitter = true;
    em.members.set('m_nParticlesToEmit', literal(points));
  }
  if (!emitter) throw new Error('ward rings: template has no C_OP_InstantaneousEmitter');
  return block.replace(writeKv3(kv));
}

/** The ward particle as it was but for `childRef` (no _c) among its children and its references.
 *  Adding it twice adds it once. */
export function attachChild(ward: Buffer, childRef: string): Buffer {
  const ref = childRef.replace(/_c$/, '');
  const block = resourceBlock(ward, 'DATA');
  const kv = readKv3(block.data);
  if (kv.root.kind !== 'object') throw new Error('ward rings: ward particle root is not an object');
  const children = kv.root.members.get('m_Children');
  const refs = (itemsOf(children) ?? []).map((c) => member(c, 'm_ChildRef'));
  const flag = refs.find((r) => r?.flag)?.flag ?? RESOURCE_FLAG;
  if (!refs.some((r) => r?.kind === 'string' && r.value === ref)) {
    const node = obj([['m_ChildRef', { kind: 'string', value: ref, flag }]]);
    if (children?.kind === 'array') children.items.push(node);
    else kv.root.members.set('m_Children', typed([node], OBJECT));
  }
  return withReferences(block.replace(writeKv3(kv)), [ref]);
}

/** The four compiled particles, two rings and the two wards that carry them, made from `read`. */
export function buildFiles(read: (p: string) => Buffer | null): [string, Buffer][] {
  const need = (p: string) => { const b = read(p); if (!b) throw new Error(t('В игре нет файла {0}', p)); return b; };
  const template = need(RING_TEMPLATE_PATH), observerWard = need(OBSERVER_WARD_PATH), sentryWard = need(SENTRY_WARD_PATH);
  const [observer, sentry] = readRadii(read);
  return [
    [OBSERVER_RING_PATH, buildRing(template, observer, OBSERVER_COLOR)],
    [SENTRY_RING_PATH, buildRing(template, sentry, SENTRY_COLOR)],
    [OBSERVER_WARD_PATH, attachChild(observerWard, OBSERVER_RING_REF)],
    [SENTRY_WARD_PATH, attachChild(sentryWard, SENTRY_RING_REF)],
  ];
}

/** The four files in one pak. */
export const buildWardRingsVpk = (read: (p: string) => Buffer | null): Buffer => buildVpk(buildFiles(read).map(([p, b]) => entryAt(p, b)));
