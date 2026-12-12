/* The two windows over the 3D map, each a record of its own in My mods. "Своя карта" makes the map
 * (crates/mm-core/src/looks/map_make.rs): its card is first among the terrains. "Оптимизация" takes
 * things off the map that is on (crates/mm-core/src/looks/map_decor.rs): its card is first in its own
 * section. Both are built in Rust; this file only keeps what is picked and puts it on. */
import { refreshInstalledIndex } from '../../core/installed.ts';
import { state as store } from '../../core/store.ts';
import { toast } from '../../ui/toast.ts';
import { showDecorModal } from '../../catalog/modal/root.tsx';
import type { DecorCardModel } from '../../catalog/decor/DecorCard.tsx';
import type { DecorModalModel, Sides } from '../../catalog/decor/DecorModal.tsx';
import type { MapLineStyle } from '../../api/app.ts';
import type { DecorGroup, MapKind } from '../../api/content.ts';
import { LOOK_GROUPS, fromRecord, groupsOf, lookOfRecord, withLevel, withStep } from '../../catalog/decor/levels.ts';
import { DEFAULT_LINE_STYLE, normalizeLineStyle, sameLineStyle } from '../../catalog/decor/line-style.ts';
import { catalogData } from '../../catalog/data.ts';
import type { Mod } from '../../catalog/types.ts';
import { closeOverlay, openOverlay, sharesOverlay, takeOverlay } from './overlay.ts';
import { screen } from './state.ts';

let open = false;
let lineStyleTimer: ReturnType<typeof setTimeout> | null = null;
let pendingLineStyle: MapLineStyle | null = null;
let m: DecorModalModel = { kind: 'optimize', groups: groupsOf('medium'), installed: null, counts: null, samples: null, looks: null, installedDark: [], installedAny: false,
  groundFacets: null, installedGroundFacets: null, terrains: [], catalogTerrains: [], terrainLook: null, terrain: null, installedTerrain: null, weathers: [], weather: null, installedWeather: null,
  catalogTrees: [], modTree: null, installedModTree: null, oneSize: false, installedOneSize: false, treesBySide: false, installedTreesBySide: false, highgroundLine: false, installedHighgroundLine: false, campBorders: false, installedCampBorders: false, wardSpots: false, installedWardSpots: false, noWardZones: false, installedNoWardZones: false, runeSpots: false, installedRuneSpots: false, wardVision: false, installedWardVision: false, roshanPit: false, installedRoshanPit: false, tormentorArea: false, installedTormentorArea: false, lineStyle: DEFAULT_LINE_STYLE, installedLineStyle: DEFAULT_LINE_STYLE, modTreeModels: null, modTreeNote: null, weatherLight: null, video: null, mapName: null, busy: false };

async function flushLineStyleSave(): Promise<void> {
  if (lineStyleTimer) { clearTimeout(lineStyleTimer); lineStyleTimer = null; }
  const next = pendingLineStyle;
  if (!next) return;
  pendingLineStyle = null;
  const saved = await window.api.settings.set('mapLineStyle', next).catch(() => null);
  if (saved) store.settings = saved;
}

function scheduleLineStyleSave(next: MapLineStyle): void {
  pendingLineStyle = normalizeLineStyle(next);
  if (lineStyleTimer) clearTimeout(lineStyleTimer);
  lineStyleTimer = setTimeout(() => { void flushLineStyleSave(); }, 200);
}

/** The catalog's mods of a category with a file of their own, grouped or not. */
function catalogMods(category: 'trees' | 'terrains'): (Mod & { file: string })[] {
  const d = catalogData()?.mods?.modsData?.[category];
  const mods = Array.isArray(d) ? d : (d?.groups ?? []).flatMap((g) => g.mods ?? []);
  return mods.filter((x): x is Mod & { file: string } => !!x.file);
}

/** A catalog terrain picked: what it is read (downloaded first, as an install would), for the 3D map. */
async function pickTerrain(id: string | null): Promise<void> {
  m = { ...m, terrain: id, terrainLook: null };
  draw();
  const file = id?.startsWith('catalog:') ? id.slice('catalog:'.length) : null;
  if (!file) return;
  const r = await window.api.decor.paint(file).catch((e: unknown) => ({ error: String((e as Error)?.message || e) }));
  if (m.terrain !== id) return;
  if (r && 'error' in r) { toast(r.error, 'error', 8000); return; }
  m = { ...m, terrainLook: r && 'kind' in r ? r : null };
  draw();
}

const records = () => [...store.installedIndex.values()];
const on = (r: { enabled?: boolean }) => r.enabled !== false;

/** The catalog Trees mod on now, its library record. */
const modTreeRecord = () => records().find((r) => r.categoryId === 'trees' && on(r) && !!r.fileRef);

/** A catalog terrain put on from the catalog itself, not by the map's window. */
const catalogTerrainRecord = () => records().find((r) => r.categoryId === 'terrains' && on(r) && !!r.fileRef && !r.generated);

/** A catalog Trees mod picked: its tree models read (the mod downloaded first, as an install would). */
async function pickModTree(file: string | null): Promise<void> {
  m = { ...m, modTree: file, modTreeModels: null, modTreeNote: file ? L`Скачиваю мод и достаю из него деревья…` : null };
  draw();
  if (!file) return;
  const r = await window.api.decor.modTrees(file).catch((e: unknown) => ({ error: String((e as Error)?.message || e) }));
  if (m.modTree !== file) return;
  m = { ...m, modTreeModels: r && 'models' in r ? r.models ?? [] : [], modTreeNote: r?.error ?? (r ? null : L`Не удалось прочитать мод`) };
  draw();
}

/** The free cosmetics' terrain and weather picks: the map built now does what they did, so they go off. */
const slotPicks = () => records().filter((x) => ['terrain', 'weather'].includes(String((x as { slot?: string }).slot)) && on(x));
// the window is as wide as the hero builder's, a class of its own on the overlay's panel
const panel = () => document.getElementById('modalContent');
sharesOverlay(() => { open = false; void flushLineStyleSave(); panel()?.classList.remove('opt-modal'); });

const generated = (key: 'decor' | 'map') => records().some((r) => Array.isArray((r.generated as Record<string, unknown> | undefined)?.[key]));

/** The card first in Optimization, and the map's first among the terrains. */
export function decorLead(category: string): DecorCardModel | null {
  if (category === 'optimization') return { kind: 'optimize', installed: generated('decor') };
  if (category === 'terrains') return { kind: 'map', installed: generated('map') };
  return null;
}

const NONE: Sides = { radiant: null, dire: null };

/** The game's own tree sets, and the ones on now; none when the game's table cannot be read. */
async function looks(): Promise<DecorModalModel['looks']> {
  const r = await window.api.map.state().catch(() => null);
  if (!r || r.error || !('trees' in r)) return null;
  const was = (k: MapKind): Sides => (r.installed[k] ? { radiant: r.installed[k]!.radiant, dire: r.installed[k]!.dire } : NONE);
  const installedLooks = { trees: was('trees'), towers: was('towers') };
  return { options: { trees: r.trees, towers: r.towers }, chosen: installedLooks, installed: installedLooks };
}

/** A name of the record's (base:game:winter, weather:snow), after its key. */
const named = (names: string[], k: string) => names.find((g) => g.startsWith(`${k}:`))?.slice(k.length + 1) ?? null;

/** One of the two windows, on what is on now. */
export async function openDecor(from: Element | null, kind: 'map' | 'optimize' = 'optimize'): Promise<void> {
  // Optimization draws the sets on as well: its map stood the side's plain tower, whose file the set's
  // pak had put its own model under, and the window showed a white shape the game never draws
  const [r, l] = await Promise.all([window.api.decor.state(), looks()]);
  if (r.error || !('counts' in r)) { toast(r.error || L`Не удалось прочитать карту`, 'error'); return; }
  const terrains = catalogMods('terrains').map((x) => ({ name: x.name, file: x.file, preview: x.preview }));
  const mapNames = r.map?.names ?? [];
  const mapOn = !!r.map && r.map.enabled;
  // the map in force: the map record's base, else a catalog terrain put on from the catalog
  const loose = catalogTerrainRecord();
  const base = kind === 'map' ? named(mapNames, 'base') : (mapOn ? named(mapNames, 'base') : (loose?.fileRef ? `catalog:${loose.fileRef}` : null));
  const weather = kind === 'map' || mapOn ? named(mapNames, 'weather') : null;
  // a look of the ground this app does not know (a record another build made) counts as the game's
  const facetsName = named(mapNames, 'facets');
  const facets = facetsName === 'small' || facetsName === 'large' ? facetsName : null;
  const optWas = r.installed ? fromRecord(r.installed.groups).filter((g) => !LOOK_GROUPS.includes(g)) : null;
  const mapGroups: DecorGroup[] = lookOfRecord(mapNames);
  const baseName = base?.startsWith('catalog:') ? terrains.find((t) => `catalog:${t.file}` === base)?.name ?? null : null;
  const lineStyle = normalizeLineStyle(r.lineStyle ?? store.settings?.mapLineStyle);
  const installedLineStyle = normalizeLineStyle(r.map?.lineStyle);
  m = { kind, groups: kind === 'map' ? mapGroups : optWas ?? groupsOf('medium'), installed: kind === 'map' ? (r.map ? mapGroups : null) : optWas,
    counts: r.counts, samples: r.samples ?? null, looks: l, installedDark: mapOn ? mapGroups : [], installedAny: !!r.map,
    groundFacets: facets, installedGroundFacets: facets, terrains: r.terrains ?? [], catalogTerrains: terrains, terrainLook: null,
    terrain: base, installedTerrain: base, weathers: r.weathers ?? [], weather, installedWeather: weather,
    catalogTrees: kind === 'map' ? catalogMods('trees').map((x) => ({ name: x.name, file: x.file, preview: x.preview })) : [],
    modTree: modTreeRecord()?.fileRef ?? null, installedModTree: modTreeRecord()?.fileRef ?? null,
    oneSize: mapNames.includes(ONE_SIZE), installedOneSize: mapNames.includes(ONE_SIZE),
    treesBySide: mapNames.includes(BY_SIDE), installedTreesBySide: mapNames.includes(BY_SIDE), highgroundLine: mapNames.includes(HIGHGROUND_LINE), installedHighgroundLine: mapNames.includes(HIGHGROUND_LINE),
    campBorders: mapNames.includes(CAMP_BORDERS), installedCampBorders: mapNames.includes(CAMP_BORDERS),
    wardSpots: mapNames.includes(WARD_SPOTS), installedWardSpots: mapNames.includes(WARD_SPOTS),
    noWardZones: mapNames.includes(NO_WARD_ZONES), installedNoWardZones: mapNames.includes(NO_WARD_ZONES),
    runeSpots: mapNames.includes(RUNE_SPOTS), installedRuneSpots: mapNames.includes(RUNE_SPOTS),
    wardVision: mapNames.includes(WARD_VISION), installedWardVision: mapNames.includes(WARD_VISION),
    roshanPit: mapNames.includes(ROSHAN_PIT), installedRoshanPit: mapNames.includes(ROSHAN_PIT),
    tormentorArea: mapNames.includes(TORMENTOR_AREA), installedTormentorArea: mapNames.includes(TORMENTOR_AREA),
    lineStyle, installedLineStyle, modTreeModels: null, modTreeNote: null,
    weatherLight: r.weatherLight ?? null, video: r.video ?? null, mapName: baseName ?? (mapOn ? L`своя карта` : null), busy: false };
  takeOverlay();
  open = true;
  openOverlay(draw, from);
  if (kind === 'map' && m.modTree) void pickModTree(m.modTree);
  if (m.terrain) void pickTerrain(m.terrain);
}

function draw(): void {
  if (!open) return;
  panel()?.classList.add('opt-modal');
  showDecorModal(m, {
    close: closeOverlay,
    step: (id, n) => { m = { ...m, groups: withStep(m.groups, id, n) }; draw(); },
    level: (id) => { m = { ...m, groups: withLevel(id, m.groups) }; draw(); },
    look: (kind, side, id) => {
      if (!m.looks) return;
      m = { ...m, looks: { ...m.looks, chosen: { ...m.looks.chosen, [kind]: { ...m.looks.chosen[kind], [side]: id } } } };
      draw();
    },
    groundFacets: (f) => { m = { ...m, groundFacets: f }; draw(); },
    terrain: (id) => void pickTerrain(id),
    weather: (id) => { m = { ...m, weather: id }; draw(); },
    modTree: (file) => void pickModTree(file),
    oneSize: (on) => { m = { ...m, oneSize: on }; draw(); },
    treesBySide: (on) => { m = { ...m, treesBySide: on }; draw(); },
    highgroundLine: (on) => { m = { ...m, highgroundLine: on }; draw(); },
    campBorders: (on) => { m = { ...m, campBorders: on }; draw(); },
    wardSpots: (on) => { m = { ...m, wardSpots: on }; draw(); },
    noWardZones: (on) => { m = { ...m, noWardZones: on }; draw(); },
    runeSpots: (on) => { m = { ...m, runeSpots: on }; draw(); },
    wardVision: (on) => { m = { ...m, wardVision: on }; draw(); },
    roshanPit: (on) => { m = { ...m, roshanPit: on }; draw(); },
    tormentorArea: (on) => { m = { ...m, tormentorArea: on }; draw(); },
    lineStyle: (next, commit) => {
      const clean = normalizeLineStyle(next);
      m = { ...m, lineStyle: clean };
      if (commit) scheduleLineStyleSave(clean);
      draw();
    },
    commitLineStyle: () => { scheduleLineStyleSave(m.lineStyle); },
    resetLineStyle: () => {
      const clean = { ...DEFAULT_LINE_STYLE, colors: {} };
      m = { ...m, lineStyle: clean };
      scheduleLineStyleSave(clean);
      draw();
    },
    install: () => void install(),
  });
}

/** The map's name for every tree at its model's own size (crates/mm-core/src/looks/map_make.rs ONE_SIZE). */
const ONE_SIZE = 'trees:one-size';
/** The map's name for every tree on its side's model (crates/mm-core/src/looks/map_make.rs BY_SIDE). */
const BY_SIDE = 'trees:by-side';
/** The map's name for the high-ground ramp boundary line (crates/mm-core/src/looks/map_make.rs HIGHGROUND_LINE). */
const HIGHGROUND_LINE = 'terrain:highground-line';
/** The map's name for neutral camp spawn-box borders (crates/mm-core/src/looks/map_make.rs CAMP_BORDERS). */
const CAMP_BORDERS = 'terrain:camp-borders';
/** The map's name for cliff ward-spot circles (crates/mm-core/src/looks/map_make.rs WARD_SPOTS). */
const WARD_SPOTS = 'terrain:ward-spots';
/** The map's name for no-ward trigger zone outlines (crates/mm-core/src/looks/map_make.rs NO_WARD_ZONES). */
const NO_WARD_ZONES = 'terrain:no-ward-zones';
/** The map's name for rune spawn circles (crates/mm-core/src/looks/map_make.rs RUNE_SPOTS). */
const RUNE_SPOTS = 'terrain:rune-spots';
/** The map's name for the vision a ward on each cliff would have (map_make.rs WARD_VISION). */
const WARD_VISION = 'terrain:ward-vision';
/** The map's name for Roshan pit border outlines (crates/mm-core/src/looks/map_make.rs ROSHAN_PIT). */
const ROSHAN_PIT = 'terrain:roshan-pit';
/** The map's name for Tormentor area circles (crates/mm-core/src/looks/map_make.rs TORMENTOR_AREA). */
const TORMENTOR_AREA = 'terrain:tormentor-area';
const sameSides = (a: Sides, b: Sides) => a.radiant === b.radiant && a.dire === b.dire;
const fail = (err: unknown) => ({ error: String((err as Error)?.message || err) });
const sameGroups = () => m.installed !== null && m.installed.length === m.groups.length && m.groups.every((g) => m.installed?.includes(g));

/** The map's own: its file and pak, then the trees and towers that changed, each a mod of its own. */
async function installMap(): Promise<string | null> {
  const anyMark = m.highgroundLine || m.campBorders || m.wardSpots || m.noWardZones || m.runeSpots || m.wardVision || m.roshanPit || m.tormentorArea;
  const lineStyleChanged = anyMark && !sameLineStyle(m.lineStyle, m.installedLineStyle);
  const changed = !sameGroups() || m.groundFacets !== m.installedGroundFacets || m.terrain !== m.installedTerrain || m.weather !== m.installedWeather
    || m.oneSize !== m.installedOneSize || m.treesBySide !== m.installedTreesBySide || m.highgroundLine !== m.installedHighgroundLine
    || m.campBorders !== m.installedCampBorders || m.wardSpots !== m.installedWardSpots || m.noWardZones !== m.installedNoWardZones
    || m.runeSpots !== m.installedRuneSpots || m.wardVision !== m.installedWardVision || m.roshanPit !== m.installedRoshanPit || m.tormentorArea !== m.installedTormentorArea
    || lineStyleChanged;
  const names = [
    ...m.groups,
    ...(m.terrain ? [`base:${m.terrain}`] : []),
    ...(m.weather ? [`weather:${m.weather}`] : []),
    ...(m.oneSize ? [ONE_SIZE] : []),
    ...(m.treesBySide ? [BY_SIDE] : []),
    ...(m.highgroundLine ? [HIGHGROUND_LINE] : []),
    ...(m.campBorders ? [CAMP_BORDERS] : []),
    ...(m.wardSpots ? [WARD_SPOTS] : []),
    ...(m.noWardZones ? [NO_WARD_ZONES] : []),
    ...(m.runeSpots ? [RUNE_SPOTS] : []),
    ...(m.wardVision ? [WARD_VISION] : []),
    ...(m.roshanPit ? [ROSHAN_PIT] : []),
    ...(m.tormentorArea ? [TORMENTOR_AREA] : []),
  ];
  if (changed && (names.length || m.groundFacets)) {
    // ensure any unsaved slider/hex edit lands in settings.json before MapMake reads it
    pendingLineStyle = normalizeLineStyle(m.lineStyle);
    await flushLineStyleSave();
    const r = await window.api.decor.install(names, '', m.groundFacets ?? '', 'map').catch(fail);
    if (r.error) return r.error;
    m = { ...m, installed: m.groups, installedAny: true, installedGroundFacets: m.groundFacets, installedTerrain: m.terrain, installedWeather: m.weather, installedOneSize: m.oneSize, installedTreesBySide: m.treesBySide, installedHighgroundLine: m.highgroundLine, installedCampBorders: m.campBorders, installedWardSpots: m.wardSpots, installedNoWardZones: m.noWardZones, installedRuneSpots: m.runeSpots, installedWardVision: m.wardVision, installedRoshanPit: m.roshanPit, installedTormentorArea: m.tormentorArea, installedLineStyle: m.lineStyle };
    for (const p of slotPicks()) await window.api.mods.setEnabled(p.id, false).catch(fail);
  }
  // a catalog Trees mod: put on as from the catalog, the one it replaces switched off
  if (m.modTree !== m.installedModTree) {
    const was = modTreeRecord();
    const mod = catalogMods('trees').find((x) => x.file === m.modTree);
    if (mod) {
      const r = await window.api.mods.install({ categoryId: 'trees', name: mod.name, styleLabel: null, fileRef: mod.file, preview: mod.preview }).catch(fail);
      if (r.error && !('already' in r && r.already)) return r.error;
    }
    if (was && was.fileRef !== m.modTree) await window.api.mods.setEnabled(was.id, false).catch(fail);
    m = { ...m, installedModTree: m.modTree };
  }
  // the game's tree and tower sets: each kind a mod of its own, its sides in one build
  for (const kind of ['trees', 'towers'] as const) {
    const l = m.looks;
    if (!l || sameSides(l.chosen[kind], l.installed[kind])) continue;
    const r = await window.api.map.install(kind, l.chosen[kind].radiant, l.chosen[kind].dire).catch(fail);
    if (r.error) return r.error;
    m = { ...m, looks: { ...l, installed: { ...l.installed, [kind]: l.chosen[kind] } } };
  }
  return null;
}

async function install(): Promise<void> {
  if (m.busy) return;
  m = { ...m, busy: true };
  draw();
  let error: string | null = null;
  if (m.kind === 'map') error = await installMap();
  else if (m.groups.length && !sameGroups()) {
    const r = await window.api.decor.install(m.groups, '', '').catch(fail);
    if (r.error) error = r.error;
    else m = { ...m, installed: m.groups };
  }
  m = { ...m, busy: false };
  if (error) { toast(error, 'error', 8000); draw(); return; }
  toast(L`Собрано и стоит в «Моих модах»`);
  await refreshInstalledIndex();
  await screen.redraw();
  draw();
}
