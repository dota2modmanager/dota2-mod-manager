/* A menu background's window (views/catalog/mod-window.ts asks the game,
 * crates/mm-core/src/looks/menu_panels.rs answers): Dota's front page over the mod's own picture in
 * the window's main view, as a hero's mod has the hero there, and a switch per thing the game's
 * layout names beside it. The tiles, their titles and their order are the game's, so a tile Valve
 * removes is gone from both. The pick lives in the window's state until Apply takes it. */
import type { ReactNode } from 'react';
import type { ModModalModel } from './model.ts';

type Panels = NonNullable<ModModalModel['menuPanels']>;

/** What a switch is called: the two event things by their kind, a tile by the title the game gave. */
function labelOf(item: Panels['items'][number]): string {
  if (item.kind === 'art') return L`Арт и герои ивента`;
  if (item.kind === 'block') return L`Кнопки ивента внизу`;
  return item.title;
}

const shownIn = (p: Panels) => (key: string) => !p.hidden.includes(key);

/** The front page: the mod's picture, the event's art over it when on, and the menu's own parts. */
export function MenuStage({ p, picture }: { p: Panels; picture: ReactNode }) {
  const shown = shownIn(p);
  const art = p.items.some((i) => i.kind === 'art' && shown(i.key));
  const block = p.items.some((i) => i.kind === 'block' && shown(i.key));
  const tiles = p.items.filter((i) => i.kind === 'tile');
  return (
    <div className={art ? 'menu-stage covered' : 'menu-stage'}>
      {/* the mod's own movie; the catalog's picture only when the mod has none */}
      <div className="menu-stage-picture">
        {p.movie ? <video src={p.movie} autoPlay muted loop playsInline />
          : p.movie === undefined ? <span className="ms menu-stage-wait">progress_activity</span> : picture}
      </div>
      {art && <div className="menu-stage-art"><span>{L`Фон ивента закрывает мод`}</span></div>}
      <div className="menu-stage-chrome" aria-hidden="true">
        <div className="menu-stage-top"><i /><i /><i /><i /><i /></div>
        <div className="menu-stage-left">
          <div className="menu-stage-profile" />
          <div className="menu-stage-friends"><i /><i /><i /><i /><i /><i /></div>
        </div>
        {/* a hidden tile keeps its place, as the game's column does */}
        <div className="menu-stage-tiles">
          {tiles.map((t) => (
            <div key={t.key} className={`menu-stage-tile${shown(t.key) ? '' : ' off'}`}>{t.title}</div>
          ))}
        </div>
        {block && (
          <div className="menu-stage-block">
            <div className="menu-stage-widgets"><i /><i /><i /></div>
            <div className="menu-stage-open" />
          </div>
        )}
        <div className="menu-stage-play"><span className="ms">play_arrow</span></div>
      </div>
    </div>
  );
}

/** The switches beside the view, and the button that puts the pick in the game. */
export function MenuSwitches({ p, onToggle, onApply }: {
  p: Panels;
  onToggle: (key: string) => void;
  onApply: () => void;
}) {
  const shown = shownIn(p);
  return (
    <div className="menu-switches">
      <div className="mod-styles-head"><span>{L`Главное меню`}</span></div>
      <div className="menu-switch-list">
        {p.items.map((i) => (
          <label key={i.key} className={`menu-switch${shown(i.key) ? ' on' : ''}`}>
            <input type="checkbox" className="lib-check" checked={shown(i.key)} onChange={() => onToggle(i.key)} />
            <span>{labelOf(i)}</span>
          </label>
        ))}
      </div>
      <div className="menu-switch-note">{L`Настройка общая для всех фонов меню.`}</div>
      <button className="btn btn-primary" id="menuPanelsApplyBtn" disabled={p.busy} onClick={onApply}>
        <span className={`ms${p.busy ? ' spin' : ''}`}>{p.busy ? 'progress_activity' : 'check'}</span>{L`Применить`}
      </button>
    </div>
  );
}
