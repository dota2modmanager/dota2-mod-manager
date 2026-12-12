/* The item builder's front: every hero whose items the game's own table lets it build, laid out as
 * the game's hero grid: four columns side by side (strength, agility, intelligence, universal, each
 * alphabetical) of upright portraits without names, so a hero is found where a player already looks
 * for it. The name shows on hover and in the tooltip with what the hero wears; a tick marks a hero
 * wearing something. A hero opens its window (builder/HeroModal.tsx), except while the player picks
 * the hero they will play (match mode's "Plan to play as", views/item-hub.ts): then the grid is lit
 * in a frame with the prompt at its top, and a click on a hero chooses it. */
import { useEffect, type CSSProperties } from 'react';
import { heroName } from '../../ui/hero-name.ts';
import { cosmeticName } from '../../ui/cosmetic-name.ts';
import { gameChosen } from '../preview3d/game-choice.ts';
import type { ScreenActions, ScreenModel } from './model.ts';

type Model = Extract<ScreenModel, { kind: 'builder' }>;

export function BuilderHub({ m, actions }: { m: Model; actions: ScreenActions }) {
  // the first hero then opens without a wait for the game's shaders
  useEffect(() => { if (!m.choosing && gameChosen()) void window.api.render3d.prepare(); }, [m.choosing]);
  let i = 0;
  const grid = (
    <div id="itemHub" className={`hub-columns${m.choosing ? ' choosing' : ''}`}>
      {m.groups.length ? m.groups.map((g) => (
        <section key={g.attr} className="hub-group" data-attr={g.attr}>
          <h2 className="hub-group-title"><span className="hub-attr" aria-hidden="true" />{g.name}<span className="hub-group-count">{g.heroes.length}</span></h2>
          <div className="hub-grid">
            {g.heroes.map((h) => {
              const name = heroName(h.hero);
              // match mode keeps the hero's looks out of the game: a pause where the tick is, and the title says why
              const held = h.held ? `\n${L`Приостановлено матч-режимом`}` : '';
              return (
                <button key={h.hero} className={`hero-tile hub-tile ${h.installed ? 'installed' : ''} ${h.held ? 'held' : ''}`} data-item-hero={h.hero} aria-label={name}
                  style={{ '--i': Math.min(i++, 40) } as CSSProperties} title={`${name}\n${cosmeticName(h.meta)}${held}`}
                  onClick={(e) => { if (!m.choosing) actions.openHero(h.hero, e.currentTarget); else if (h.id) actions.chooseHero?.(h.id); }}>
                  <span className="hero-art">{h.icon ? <img src={h.icon} alt="" loading="lazy" /> : <span className="ms">person</span>}</span>
                  {h.installed && <span className="hero-installed ms" aria-hidden="true">{h.held ? 'pause_circle' : 'check_circle'}</span>}
                  <span className="hero-name">{name}</span>
                </button>
              );
            })}
          </div>
        </section>
      )) : <div className="empty-note">{L`Ничего не найдено — сбрось фильтры`}</div>}
    </div>
  );
  return (
    <>
      <div className="view-header"><h1 className="view-title">{m.title}</h1></div>
      <div className="toolbar">
        <div className="tb-line">
          <div className="tb-search cat-search">
            <span className="ms">search</span>
            <input type="text" id="cosSearch" placeholder={L`Поиск…`} value={m.search} autoComplete="off"
              onChange={(e) => actions.cosmeticFilter({ search: e.target.value })} />
          </div>
          <div className="sep" />
          {/* the player's own "worn" chip waits while they choose: every hero is shown, one with nothing on too */}
          {!m.choosing && (
            <button className={`fchip ${m.installedOnly ? 'active' : ''}`} id="cosInstalledChip"
              onClick={() => actions.cosmeticFilter({ installedOnly: !m.installedOnly })}>
              <span className="ms">check_circle</span>{L`Надетые`}
            </button>
          )}
          <span className="count" id="cosCount">{m.count}</span>
          {!m.choosing && actions.dressAll && (
            <button className="btn" id="dressAllBtn" disabled={m.dressing} title={L`Каждому герою без надетого - лучший набор, арканы и имморталки`}
              onClick={() => actions.dressAll?.()}>
              <span className="ms">{m.dressing ? 'hourglass_top' : 'auto_awesome'}</span>{m.dressing ? L`Одеваю…` : L`Одеть всех`}
            </button>
          )}
          {!m.choosing && actions.undressAll && m.dressed && !m.dressing && (
            <button className="btn" id="undressAllBtn" title={L`Снять то, что надела «Одеть всех»; выбранное тобой останется`}
              onClick={() => actions.undressAll?.()}>
              <span className="ms">undo</span>{L`Снять одетое`}
            </button>
          )}
        </div>
      </div>
      {m.choosing ? (
        <div className="hub-choose-frame" id="hubChooseFrame">
          <div className="hub-choosing" id="hubChoosing" role="status">
            <span className="ms" aria-hidden="true">ads_click</span>
            <span className="hub-choosing-text">{L`Выбери героя, за которого будешь играть`}</span>
            <button className="btn btn-ghost btn-sm" id="hubChoosingCancel" onClick={() => actions.cancelChoosing?.()}>{L`Отмена`}</button>
          </div>
          {grid}
        </div>
      ) : grid}
    </>
  );
}
