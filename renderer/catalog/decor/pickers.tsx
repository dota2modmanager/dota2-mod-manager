/* The pickers of the window "Своя карта" (MapSide.tsx), of whole looks rather than of how much to
 * take out: the catalog's terrain, the game's weather, the ground in polygons, and the trees (the
 * game's own sets and the catalog's Trees mods). Each is put on with the map, or as a mod of its own. */
import type { DecorModalActions, DecorModalModel } from './DecorModal.tsx';
import { previewUrl } from '../../ui/media.ts';
import { LookTiles } from './LookTiles.tsx';

/** The map the window loads: a catalog terrain that is a whole map ("catalog:Winter.zip"); a pak of
 * materials and the default map are the default map, the pak put on it in place. */
export const mapOf = (m: DecorModalModel): string | null => (m.terrainLook?.kind === 'map' ? m.terrain : null);

export function TerrainPicker({ m, actions }: { m: DecorModalModel; actions: DecorModalActions }) {
  const anyMark = m.highgroundLine || m.campBorders || m.wardSpots || m.noWardZones || m.runeSpots || m.wardVision || m.roshanPit || m.tormentorArea;
  return (
    <div className={`opt-slider ${m.terrain || anyMark ? 'active' : ''}`}>
      <div className="opt-slider-head"><b>{L`Ландшафт`}</b></div>
      {m.catalogTerrains.length > 0 && (
        <LookTiles label={L`Ландшафт`} value={m.terrain} onPick={actions.terrain} wide
          tiles={[
            ...m.catalogTerrains.map((t) => ({ id: `catalog:${t.file}`, name: t.name, picture: previewUrl('terrains', t.preview) })),
          ]} />
      )}
      <label className="opt-check">
        <input type="checkbox" className="lib-check" checked={m.highgroundLine} onChange={(e) => actions.highgroundLine(e.currentTarget.checked)} />
        <span>{L`Линия границы возвышенности`}</span>
      </label>
      {m.highgroundLine && <span className="opt-slider-step">{L`Рисует на земле полосу на границе хайграунда, где меняется обзор и промах снизу вверх. Удобно на ландшафтах без ступенек`}</span>}
      <label className="opt-check">
        <input type="checkbox" className="lib-check" checked={m.campBorders} onChange={(e) => actions.campBorders(e.currentTarget.checked)} />
        <span>{L`Границы нейтральных кемпов`}</span>
      </label>
      {m.campBorders && <span className="opt-slider-step">{L`Рисует на земле рамки спавна нейтральных кемпов: видно, где блокируется и стакается лагерь`}</span>}
      <label className="opt-check">
        <input type="checkbox" className="lib-check" checked={m.wardSpots} onChange={(e) => actions.wardSpots(e.currentTarget.checked)} />
        <span>{L`Места для вардов на клифах`}</span>
      </label>
      {m.wardSpots && <span className="opt-slider-step">{L`Обводит зелёными кругами возвышенности-столбы, на которые можно поставить вард`}</span>}
      <label className="opt-check">
        <input type="checkbox" className="lib-check" checked={m.wardVision} onChange={(e) => actions.wardVision(e.currentTarget.checked)} />
        <span>{L`Обзор варда с клифа`}</span>
      </label>
      {m.wardVision && <span className="opt-slider-step">{L`Бледный пунктирный круг вокруг каждой возвышенности: сколько увидел бы вард, поставленный туда. Это подсказка, а не настоящий вард`}</span>}
      <label className="opt-check">
        <input type="checkbox" className="lib-check" checked={m.noWardZones} onChange={(e) => actions.noWardZones(e.currentTarget.checked)} />
        <span>{L`Зоны, где нельзя ставить варды`}</span>
      </label>
      {m.noWardZones && <span className="opt-slider-step">{L`Обводит красным области, где игра не даёт поставить вард: фонтаны, логова Рошана и другие запретные зоны`}</span>}
      <label className="opt-check">
        <input type="checkbox" className="lib-check" checked={m.runeSpots} onChange={(e) => actions.runeSpots(e.currentTarget.checked)} />
        <span>{L`Места рун`}</span>
      </label>
      {m.runeSpots && <span className="opt-slider-step">{L`Обводит бирюзовыми кругами точки появления рун в реке и лесу`}</span>}
      <label className="opt-check">
        <input type="checkbox" className="lib-check" checked={m.roshanPit} onChange={(e) => actions.roshanPit(e.currentTarget.checked)} />
        <span>{L`Границы ямы Рошана`}</span>
      </label>
      {m.roshanPit && <span className="opt-slider-step">{L`Обводит оранжевым границы обеих ям Рошана: видно, откуда его можно бить и видеть`}</span>}
      <label className="opt-check">
        <input type="checkbox" className="lib-check" checked={m.tormentorArea} onChange={(e) => actions.tormentorArea(e.currentTarget.checked)} />
        <span>{L`Зона Tormentor`}</span>
      </label>
      {m.tormentorArea && <span className="opt-slider-step">{L`Обводит пурпурными кругами зону отражения урона вокруг обоих Tormentor (1200)`}</span>}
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
