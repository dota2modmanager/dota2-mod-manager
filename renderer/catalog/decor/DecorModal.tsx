/* Two windows over one 3D map, laid out as the hero builder is: the game's whole map on the left
 * (map-view.ts), lit as the game lights it, and on the right what the window changes.
 * "Своя карта" (kind 'map', MapSide.tsx) makes the map: its terrain, weather, dark look, ground in
 * polygons and trees, built into maps/dota.vpk and a pak of its own (crates/mm-core/src/looks/map_make.rs).
 * "Оптимизация" (kind 'optimize', OptSide.tsx) takes things off whatever map is on: its level of
 * detail and sliders (crates/mm-core/src/looks/map_decor.rs, map_optimize.rs). Each is a record of its own. */
import { useEffect, useRef, useState } from 'react';
import type { MapLineStyle } from '../../api/app.ts';
import type { DecorGroup, DecorSample, MapKind, MapOption } from '../../api/content.ts';
import type { TerrainPaint, VideoSettings, ZoneLight } from '../../api/decor.ts';
import type { GroundLook, MapLooks } from './map-view.ts';
import { sameLineStyle } from './line-style.ts';
import { mapOf } from './pickers.tsx';
import { stemOf } from './map-names.ts';
import { LOOK_GROUPS, type LevelId, type SliderId } from './levels.ts';
import { OptSide } from './OptSide.tsx';
import { MapSide } from './MapSide.tsx';

export interface DecorModalModel {
  /** which of the two windows: the map of one's own, or Optimization */
  kind: 'map' | 'optimize';
  /** Optimization's groups; in the map's window its dark look, "dusk" or "dark" */
  groups: DecorGroup[];
  /** the groups taken out now, or null when nothing is */
  installed: DecorGroup[] | null;
  /** how many of the game's files each group takes on this map, or null before the map is read */
  counts: Partial<Record<DecorGroup, number>> | null;
  /** what each group takes on this map: its materials (for the 3D map), the trees it swaps, effects */
  samples: Partial<Record<DecorGroup, DecorSample>> | null;
  /** the game's own tree and tower sets (Trees and Towers from the game): what there is, what is picked per side, what is on */
  looks: { options: Record<MapKind, MapOption[]>; chosen: Record<MapKind, Sides>; installed: Record<MapKind, Sides> } | null;
  /** the dark look of the map on now ("dusk", "dark"), which Optimization's 3D map draws */
  installedDark: DecorGroup[];
  /** whether the map of one's own is on (its window says "Обновить") */
  installedAny: boolean;
  /** the ground in polygons, picked and on now */
  groundFacets: 'small' | 'large' | null;
  installedGroundFacets: 'small' | 'large' | null;
  /** the game's terrain items (Winter Terrain...), each with the map it brings, and the catalog's terrains */
  terrains: { id: string; name: string; map: string }[];
  catalogTerrains: { name: string; file: string; preview?: string }[];
  /** what the picked catalog terrain is, once read: a whole map, or a pak whose materials go on the default one */
  terrainLook: { kind: 'map'; light?: Record<string, ZoneLight> | null } | TerrainPaint | null;
  /** the terrain item picked (null: the default map), and the one on now */
  terrain: string | null;
  installedTerrain: string | null;
  /** the game's weather items (Weather Rain...), each with its key ("snow"); the key picked and on now */
  weathers: { id: string; name: string; key: string }[];
  weather: string | null;
  installedWeather: string | null;
  /** the catalog's Trees mods, the one picked (its file) and the one on now */
  catalogTrees: { name: string; file: string; preview?: string }[];
  modTree: string | null;
  installedModTree: string | null;
  /** every tree at its model's own size (the map's name trees:one-size) */
  oneSize: boolean;
  installedOneSize: boolean;
  /** every tree on its side's model (the map's name trees:by-side) */
  treesBySide: boolean;
  installedTreesBySide: boolean;
  /** line on the ground along high-ground ramp edges (the map's name terrain:highground-line) */
  highgroundLine: boolean;
  installedHighgroundLine: boolean;
  /** neutral camp spawn-box borders on the ground (the map's name terrain:camp-borders) */
  campBorders: boolean;
  installedCampBorders: boolean;
  /** cliff ward-spot circles on the ground (the map's name terrain:ward-spots) */
  wardSpots: boolean;
  installedWardSpots: boolean;
  /** no-ward trigger zone outlines on the ground (the map's name terrain:no-ward-zones) */
  noWardZones: boolean;
  installedNoWardZones: boolean;
  /** rune spawn circles on the ground (the map's name terrain:rune-spots) */
  runeSpots: boolean;
  installedRuneSpots: boolean;
  /** the vision a ward on each cliff would have (the map's name terrain:ward-vision) */
  wardVision: boolean;
  installedWardVision: boolean;
  /** Roshan pit border outlines on the ground (the map's name terrain:roshan-pit) */
  roshanPit: boolean;
  installedRoshanPit: boolean;
  /** Tormentor area circles on the ground (the map's name terrain:tormentor-area) */
  tormentorArea: boolean;
  installedTormentorArea: boolean;
  /** custom colour, brightness and width scale for map ground lines (`mapLineStyle` setting) */
  lineStyle: MapLineStyle;
  /** line style baked into the currently installed map record */
  installedLineStyle: MapLineStyle;
  /** the tree models the picked mod brings, null until they are read; a note while they are fetched */
  modTreeModels: string[] | null;
  modTreeNote: string | null;
  /** the light of the everyday zone and of each weather, as the game's zones have it */
  weatherLight: Record<string, ZoneLight> | null;
  /** the player's Dota video settings, for the 3D map to draw what their game draws */
  video: VideoSettings | null;
  /** the map that is on, for Optimization to say what it builds on: its name, null for the default one */
  mapName: string | null;
  busy: boolean;
}

/** A set picked per side by its id, null for the game's own. */
export type Sides = Record<'radiant' | 'dire', string | null>;

export interface DecorModalActions {
  close: () => void;
  step: (id: SliderId, step: number) => void;
  level: (id: LevelId) => void;
  look: (kind: MapKind, side: 'radiant' | 'dire', id: string | null) => void;
  groundFacets: (f: 'small' | 'large' | null) => void;
  terrain: (id: string | null) => void;
  weather: (id: string | null) => void;
  modTree: (file: string | null) => void;
  oneSize: (on: boolean) => void;
  treesBySide: (on: boolean) => void;
  highgroundLine: (on: boolean) => void;
  campBorders: (on: boolean) => void;
  wardSpots: (on: boolean) => void;
  noWardZones: (on: boolean) => void;
  runeSpots: (on: boolean) => void;
  wardVision: (on: boolean) => void;
  roshanPit: (on: boolean) => void;
  tormentorArea: (on: boolean) => void;
  lineStyle: (next: MapLineStyle, commit?: boolean) => void;
  commitLineStyle: () => void;
  resetLineStyle: () => void;
  install: () => void;
}

function MapStage({ samples, groups, looks, ground, map, paint, weather, particles, lights, video }: { samples: Partial<Record<DecorGroup, DecorSample>>; groups: DecorGroup[]; looks: MapLooks; ground: GroundLook; map: string | null; paint: TerrainPaint | null; weather: string | null; particles: boolean; lights: Record<string, ZoneLight> | null; video: VideoSettings | null }) {
  const host = useRef<HTMLDivElement>(null);
  const view = useRef<import('./map-view.ts').MapView | null>(null);
  // a failure is not still working: it shows without the spinner
  const [note, setNote] = useState<{ text: string; failed: boolean } | null>(null);
  // how many of the map's trees the trees picked stand in for (map-trees.ts show), null with none picked
  const [stoodIn, setStoodIn] = useState<number | null>(null);
  useEffect(() => {
    let gone = false;
    void import('./map-view.ts').then(async ({ mountMapView }) => {
      if (gone || !host.current) return;
      const v = await mountMapView(host.current, samples, map, (t, failed) => { if (!gone) setNote(t ? { text: t, failed: !!failed } : null); }, video,
        (n) => { if (!gone) setStoodIn(n); });
      if (gone) { v.dispose(); return; }
      view.current = v;
      v.show(new Set(groups), looks, ground);
      v.paint(paint);
      v.weather(weather, lights, particles);
    });
    return () => { gone = true; view.current?.dispose(); view.current = null; };
    // the map loads once per window; the groups only switch what shows
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [samples, map]);
  useEffect(() => { view.current?.show(new Set(groups), looks, ground); }, [groups, looks, ground.map, ground.facets]);
  useEffect(() => { view.current?.paint(paint); }, [paint]);
  useEffect(() => { view.current?.weather(weather, lights, particles); }, [weather, lights, particles]);
  return (
    <div className="opt-map" ref={host}>
      {note && <div className="opt-map-note"><span className="ms">{note.failed ? 'error' : 'progress_activity'}</span>{note.text}</div>}
      {stoodIn === 0 && !note && (
        <div className="opt-map-tell" id="mapTreesOwn"><span className="ms">park</span>{L`На этой карте свои деревья. Выбранные встают только вместо деревьев обычной карты Доты, в игре тоже`}</div>
      )}
      <span className="opt-map-hint">{L`Колесо приближает и отдаляет, мышь или WASD двигают`}</span>
    </div>
  );
}

/** The model every tower of a side wears (tower_looks.rs default_tower). */
const TOWER = { radiant: 'models/props_structures/radiant_tower002.vmdl', dire: 'models/props_structures/dire_tower002.vmdl' } as const;

/** The models the 3D map stands for the sets picked, per side. */
function looksOf(m: DecorModalModel): MapLooks {
  // each side's default trees become the set's models as the pak does it (tree_sets.rs tree_plan):
  // a tree of another model, or one the map merged into one draw, stays as it is in the game too
  const trees: MapLooks['trees'] = {};
  for (const side of ['radiant', 'dire'] as const) {
    const id = m.looks?.chosen.trees[side];
    const set = id ? m.looks?.options.trees.find((o) => o.id === id) : undefined;
    for (const [from, to] of set?.swaps?.[side] ?? []) trees[stemOf(from)] = to;
  }
  // and a tower set's model in place of the side's one tower model, as its pak puts it under that
  // name (tower_looks.rs tower_plan): the window showed the default towers whatever was picked
  for (const side of ['radiant', 'dire'] as const) {
    const id = m.looks?.chosen.towers[side];
    const to = id ? m.looks?.options.towers.find((o) => o.id === id)?.models[side] : undefined;
    if (to) trees[stemOf(TOWER[side])] = to;
  }
  // a catalog mod's trees stand where the game's tree of the same name stood
  const mod: Record<string, string> = {};
  if (m.modTree) for (const model of m.modTreeModels ?? []) mod[stemOf(model)] = `mod:${m.modTree}|${model}`;
  return { trees, mod, oneSize: m.oneSize, treesBySide: m.treesBySide };
}

export function DecorModal({ m, actions }: { m: DecorModalModel; actions: DecorModalActions }) {
  const same = m.installed !== null && m.installed.length === m.groups.length && m.groups.every((g) => m.installed?.includes(g));
  const anyMark = m.highgroundLine || m.campBorders || m.wardSpots || m.noWardZones || m.runeSpots || m.wardVision || m.roshanPit || m.tormentorArea;
  const lineStyleSame = !anyMark || sameLineStyle(m.lineStyle, m.installedLineStyle);
  // the sets picked are mods of their own: a changed one is something to put on as well
  const groundSame = m.terrain === m.installedTerrain && m.weather === m.installedWeather && m.groundFacets === m.installedGroundFacets
    && m.oneSize === m.installedOneSize && m.treesBySide === m.installedTreesBySide && m.highgroundLine === m.installedHighgroundLine
    && m.campBorders === m.installedCampBorders && m.wardSpots === m.installedWardSpots && m.noWardZones === m.installedNoWardZones
    && m.runeSpots === m.installedRuneSpots && m.wardVision === m.installedWardVision && m.roshanPit === m.installedRoshanPit && m.tormentorArea === m.installedTormentorArea
    && lineStyleSame;
  const setsSame = groundSame && m.modTree === m.installedModTree
    && (!m.looks || (['trees', 'towers'] as MapKind[]).every((k) => m.looks!.chosen[k].radiant === m.looks!.installed[k].radiant && m.looks!.chosen[k].dire === m.looks!.installed[k].dire));
  const isMap = m.kind === 'map';
  // Optimization's terrain is the one on (decor.ts), the map's window's the one being made
  const map = mapOf(m);
  const paint = m.terrainLook?.kind === 'pak' ? m.terrainLook : null;
  // a whole map lights itself, as the game lights it; a weather it has no zones for keeps the default map's
  const lights = map && m.terrainLook?.kind === 'map' && m.terrainLook.light ? { ...m.weatherLight, ...m.terrainLook.light } : m.weatherLight;
  // Optimization's Weather takes the weather's particles out of the game and leaves its light: the
  // zone's light is the map's own, and the window went to the plain map's daylight under spring's lilac
  const weather = isMap ? m.weather : m.installedWeather;
  const particles = isMap || !m.groups.includes('weather');
  // the dark look is the map's: Optimization draws the one on, beside the groups it takes out
  const shown = isMap ? m.groups : [...m.groups.filter((g) => !LOOK_GROUPS.includes(g)), ...m.installedDark];
  const nothing = isMap ? !m.groups.length && !m.terrain && !m.weather && !m.groundFacets && !m.oneSize && !m.installedOneSize && !m.treesBySide && !m.installedTreesBySide && !m.highgroundLine && !m.installedHighgroundLine && !m.campBorders && !m.installedCampBorders && !m.wardSpots && !m.installedWardSpots && !m.noWardZones && !m.installedNoWardZones && !m.runeSpots && !m.installedRuneSpots && !m.wardVision && !m.installedWardVision && !m.roshanPit && !m.installedRoshanPit && !m.tormentorArea && !m.installedTormentorArea : !m.groups.length;
  const unchanged = isMap ? same && setsSame : same;
  return (
    <div className="modal-body wardrobe opt">
      <div className="ward-head">
        <div className="modal-title">{isMap ? L`Своя карта` : L`Оптимизация`}</div>
        <span className="ward-state">{L`Видно это только тебе`}</span>
        <button className="modal-close" id="modalCloseBtn" aria-label={L`Закрыть`} onClick={actions.close}><span className="ms">close</span></button>
      </div>
      <div className="opt-body">
        {m.samples ? <MapStage key={map ?? 'dota'} samples={m.samples} groups={shown} looks={looksOf(m)} ground={{ map: null, facets: m.groundFacets }} map={map} paint={paint} weather={weather} particles={particles} lights={lights} video={m.video} /> : <div className="opt-map" />}
        <aside className="opt-side">
          {isMap ? <MapSide m={m} actions={actions} /> : <OptSide m={m} actions={actions} />}
          <div className="opt-actions">
            {m.busy
              ? <button className="btn btn-primary" disabled><span className="ms">progress_activity</span>{L`Собираю…`}</button>
              : <button className="btn btn-primary" id="decorInstallBtn" disabled={(nothing && !(isMap && !setsSame)) || unchanged} onClick={actions.install}>
                <span className="ms">download</span>{(isMap ? m.installedAny : m.installed) ? L`Обновить` : L`Поставить`}
              </button>}
            <div className="modal-note">
              {isMap
                ? L`Карта собирается из файлов игры и ставится одним модом в «Моих модах». Оптимизация, если стоит, пересобирается на новой карте.`
                : L`Список берётся из карты, которая стоит, и файлов игры при каждой сборке, а после обновления Доты приложение соберёт его заново. Чтобы всё вернуть, выключи или удали мод в «Моих модах».`}
            </div>
          </div>
        </aside>
      </div>
    </div>
  );
}
