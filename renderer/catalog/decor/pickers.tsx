/* The pickers of the window "Своя карта" (MapSide.tsx), of whole looks rather than of how much to
 * take out: the catalog's terrain, the game's weather, the ground in polygons, and the trees (the
 * game's own sets and the catalog's Trees mods). Each is put on with the map, or as a mod of its own. */
import type { DecorModalActions, DecorModalModel } from './DecorModal.tsx';
import { previewUrl } from '../../ui/media.ts';
import { LookTiles } from './LookTiles.tsx';
import { LineStyleGroup, MarkColorButton } from './LineStyleControls.tsx';
import { type MapMarkKey, withMarkColor } from './line-style.ts';

/** The map the window loads: a catalog terrain that is a whole map ("catalog:Winter.zip"); a pak of
 * materials and the default map are the default map, the pak put on it in place. */
export const mapOf = (m: DecorModalModel): string | null => (m.terrainLook?.kind === 'map' ? m.terrain : null);

export function TerrainPicker({ m, actions }: { m: DecorModalModel; actions: DecorModalActions }) {
  const anyMark = m.highgroundLine || m.campBorders || m.wardSpots || m.noWardZones || m.runeSpots || m.wardVision || m.roshanPit || m.tormentorArea;
  const markRow = (
    key: MapMarkKey,
    checked: boolean,
    toggle: (on: boolean) => void,
    label: string,
    desc: string,
  ) => (
    <div key={key}>
      <div className="opt-mark-row">
        <label className="opt-check">
          <input type="checkbox" className="lib-check" checked={checked} onChange={(e) => toggle(e.currentTarget.checked)} />
          <span>{label}</span>
        </label>
        {checked && (
          <MarkColorButton
            mark={key}
            style={m.lineStyle}
            onPick={(hex) => actions.lineStyle(withMarkColor(m.lineStyle, key, hex), true)}
          />
        )}
      </div>
      {checked && <span className="opt-slider-step">{desc}</span>}
    </div>
  );
  return (
    <div className={`opt-slider ${m.terrain || anyMark ? 'active' : ''}`}>
      <div className="opt-slider-head"><b>{L`Ландшафт`}</b></div>
      {m.catalogTerrains.length > 0 && (
        <LookTiles label={L`Ландшафт`} value={m.terrain} onPick={actions.terrain} wide
          tiles={[
            ...m.catalogTerrains.map((t) => ({ id: `catalog:${t.file}`, name: t.name, picture: previewUrl('terrains', t.preview) })),
          ]} />
      )}
      {markRow('terrain:highground-line', m.highgroundLine, actions.highgroundLine, L`Линия границы возвышенности`, L`Рисует на земле полосу на границе хайграунда, где меняется обзор и промах снизу вверх. Удобно на ландшафтах без ступенек`)}
      {markRow('terrain:camp-borders', m.campBorders, actions.campBorders, L`Границы нейтральных кемпов`, L`Рисует на земле рамки спавна нейтральных кемпов: видно, где блокируется и стакается лагерь`)}
      {markRow('terrain:ward-spots', m.wardSpots, actions.wardSpots, L`Места для вардов на клифах`, L`Обводит зелёными кругами возвышенности-столбы, на которые можно поставить вард`)}
      {markRow('terrain:ward-vision', m.wardVision, actions.wardVision, L`Обзор варда с клифа`, L`Бледный пунктирный круг вокруг каждой возвышенности: сколько увидел бы вард, поставленный туда. Это подсказка, а не настоящий вард`)}
      {markRow('terrain:no-ward-zones', m.noWardZones, actions.noWardZones, L`Зоны, где нельзя ставить варды`, L`Обводит красным области, где игра не даёт поставить вард: фонтаны, логова Рошана и другие запретные зоны`)}
      {markRow('terrain:rune-spots', m.runeSpots, actions.runeSpots, L`Места рун`, L`Обводит бирюзовыми кругами точки появления рун в реке и лесу`)}
      {markRow('terrain:roshan-pit', m.roshanPit, actions.roshanPit, L`Границы ямы Рошана`, L`Обводит оранжевым границы обеих ям Рошана: видно, откуда его можно бить и видеть`)}
      {markRow('terrain:tormentor-area', m.tormentorArea, actions.tormentorArea, L`Зона Tormentor`, L`Обводит пурпурными кругами зону отражения урона вокруг обоих Tormentor (1200)`)}
      {anyMark && (
        <LineStyleGroup
          style={m.lineStyle}
          onChange={(next) => actions.lineStyle(next, false)}
          onCommit={actions.commitLineStyle}
          onReset={actions.resetLineStyle}
        />
      )}
      {m.catalogTerrains.length > 0 && <span className="opt-slider-step">{L`Целая карта берётся основой; ландшафт из материалов ложится на стандартную. Погода и всё остальное строятся на ней`}</span>}
    </div>
  );
}

/** The ground in polygons, the "low poly" look: each picture as flat triangles of its own colours. */
export function GroundStylePicker({ m, actions }: { m: DecorModalModel; actions: DecorModalActions }) {
  return (
    <div className={`opt-slider ${m.groundFacets ? 'active' : ''}`}>
      <div className="opt-slider-head"><b>{L`Лоу-поли земля`}</b></div>
      <div className="opt-levels opt-levels-3" role="radiogroup" aria-label={L`Лоу-поли земля`}>
        {([[null, L`Как в игре`], ['large', L`Крупные`], ['small', L`Мелкие`]] as const).map(([id, name]) => (
          <button key={id ?? ''} role="radio" aria-checked={m.groundFacets === id} className={`opt-level ${m.groundFacets === id ? 'active' : ''}`}
            onClick={() => actions.groundFacets(id)}>{name}</button>
        ))}
      </div>
      <span className="opt-slider-step">{L`Земля плоскими треугольниками своих же цветов. Нужны Workshop Tools: картинки собирает компилятор Valve`}</span>
    </div>
  );
}

/** The game's weather, written into the map the build makes (map_build.rs). */
export function WeatherPicker({ m, actions }: { m: DecorModalModel; actions: DecorModalActions }) {
  return (
    <div className={`opt-slider ${m.weather ? 'active' : ''}`}>
      <div className="opt-slider-head"><b>{L`Погода`}</b></div>
      <LookTiles label={L`Погода`} value={m.weather} onPick={actions.weather}
        tiles={m.weathers.map((w) => ({ id: w.key, name: w.name.replace(/^Weather[:\s-]*/i, ''), item: w.name }))} />
      <span className="opt-slider-step">{L`Погода записывается в саму карту, со своим светом и туманом`}</span>
      {/* the 3D map plays the game's systems, but not as the game draws them: no fog of war, no soft edges, no wind */}
      <span className="opt-note"><span className="ms">info</span>{L`В 3D погода показана примерно. Как она выглядит на самом деле, смотрите в игре.`}</span>
    </div>
  );
}
