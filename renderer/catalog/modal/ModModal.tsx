/* The window a mod card opens, laid out as the mod's page: the name, where it belongs and what can
 * be done with it across the top; the picture or the hero in 3D with the list of its looks beside
 * it; what the catalog wrote about it below, with who made it and the facts at the side. The ids
 * the simulation and the screenshot harness press are the ones they always pressed. */
import type { CSSProperties, ReactNode } from 'react';
import type { ModModalActions, ModModalModel } from './model.ts';
import { Media } from '../card/Media.tsx';
import { LegacyHtml } from '../screen/LegacyHtml.tsx';
import { flatColor } from '../colors.ts';
import { ModActions } from './ModActions.tsx';
import { PackList } from './PackList.tsx';
import { catalogName, catalogLabel } from '../../ui/catalog-name.ts';
import { ModStage } from './ModStage.tsx';
import { Creator } from './Creator.tsx';
import { Thumb } from './Thumb.tsx';
import { SoundList } from './SoundList.tsx';
import { MenuStage, MenuSwitches } from './MenuPanels.tsx';
import { LikeButton } from '../social/Social.tsx';
import { likeKey } from '../../core/social.ts';
import { useDownloads } from '../card/hooks.ts';
import { formatCount } from '../../core/download-counts.ts';

export function ModModal({ m, actions }: { m: ModModalModel; actions: ModModalActions }) {
  const picture = <Media key={m.mediaUrl || ''} url={m.mediaUrl} autoplay fallbackIcon={m.fallbackIcon} />;
  const play = m.playable && (
    <button className="preview-toggle" id="previewPlayBtn" onClick={actions.playPreview}>
      <span className="ms">play_circle</span>{L`Смотреть превью`}
    </button>
  );
  // a hero's mod: the hero in 3D; its picture is the stage's until the hero comes
  const view = m.stage
    ? (
      <div className="modal-stage">
        <ModStage key={`${m.stage.category}|${m.stage.file}`} stage={m.stage} picture={<div className="modal-stage-picture">{picture}</div>} />
        {play}
      </div>
    )
    // a menu background: the front page over its picture, here in the main view
    : m.menuPanels
      ? <div className="modal-media menu-media"><MenuStage p={m.menuPanels} picture={picture} />{play}</div>
      : <div className="modal-media">{picture}{play}</div>;
  const side = m.menuPanels && (
    <MenuSwitches p={m.menuPanels} onToggle={actions.toggleMenuPanel} onApply={actions.applyMenuPanels} />
  );
  return (
    <div className={`mod-page${m.stage ? ' staged' : ''}`}>
      <button className="modal-close" id="modalCloseBtn" aria-label={L`Закрыть`} onClick={actions.close}>
        <span className="ms">close</span>
      </button>
      <Head m={m} actions={actions} />
      <div className={`mod-main${m.styles || side ? ' has-styles' : ''}${side ? ' has-menu' : ''}`}>
        <div className="mod-view">{view}</div>
        {m.styles ? <Styles m={m} actions={actions}>{side}</Styles> : side && <aside className="mod-styles">{side}</aside>}
      </div>
      <div className="mod-lower">
        <div className="mod-lower-main">
          <About m={m} actions={actions} />
          {m.creator && <Creator c={m.creator} onAll={() => actions.showAuthor(m.creator!.name)}
            onPerson={actions.openPerson} />}
        </div>
        <Facts m={m} />
      </div>
    </div>
  );
}

/** The name, where it sits in the catalog and who is credited, and the buttons that act on it. */
function Head({ m, actions }: { m: ModModalModel; actions: ModModalActions }) {
  const favLabel = m.fav ? L`Убрать из избранного` : L`В избранное`;
  return (
    <header className="mod-head">
      <span className="mod-head-icon" aria-hidden="true"><span className="ms">{m.fallbackIcon}</span></span>
      <div className="mod-head-text">
        <div className="modal-title" title={m.mod.name}>{catalogName(m.mod.name)}</div>
        <div className="modal-sub">
          <span className="mod-chip">{m.catName}</span>
          {m.mod._group && <span className="mod-chip">{catalogLabel(m.mod._group)}</span>}
          {m.mod._custom && <span className="mod-chip">{L`свой пак`}</span>}
          {m.styles && <span className="mod-chip"><span className="ms">palette</span>{L`Стилей: ${m.styles.length}`}</span>}
          <LegacyHtml tag="span" className="modal-layer" html={m.creditsHtml} bind={actions.bindCredits} />
        </div>
      </div>
      <div className="mod-head-actions">
        <div className="modal-title-row">
          <button className={`fav-btn ${m.fav ? 'on' : ''}`} data-fav={`${m.categoryId}|${m.mod.name}`} data-owned="react"
            aria-pressed={m.fav} title={favLabel} aria-label={favLabel} onClick={actions.toggleFav}>
            <span className="ms">{m.fav ? 'favorite' : 'favorite_border'}</span>
          </button>
          {m.kind !== 'pack' && !m.mod._custom && <LikeButton k={likeKey(m.categoryId, m.mod)} />}
        </div>
        <div className="modal-actions"><ModActions m={m} actions={actions} /></div>
      </div>
    </header>
  );
}

/** The mod's looks as a list to pick from: each one's own picture, or its colour where it has none. */
function Styles({ m, actions, children }: { m: ModModalModel; actions: ModModalActions; children?: ReactNode }) {
  const styles = m.styles!;
  return (
    <aside className="mod-styles">
      <div className="mod-styles-head">
        <span>{L`Выберите стиль`}</span>
        <span className="mod-styles-count">{L`Стилей: ${styles.length}`}</span>
      </div>
      <div className="style-list" role="radiogroup" aria-label={L`Выберите стиль`}>
        {styles.map((s, i) => {
          const thumb = m.styleThumbs?.[i] ?? null;
          const on = i === m.styleIdx;
          return (
            <button key={i} className={`style-btn${on ? ' active' : ''}`} data-style={i} role="radio" aria-checked={on}
              style={{ '--c': flatColor(s.color) } as CSSProperties} onClick={() => actions.pickStyle(i)}>
              {thumb ? <Thumb url={thumb} cls="style-thumb" /> : <span className="style-thumb style-swatch" />}
              <span className="style-name">{s.label ? catalogLabel(s.label) : tr('Обычный')}</span>
              {i === 0 && <span className="style-default">{L`Основной`}</span>}
              <span className="ms style-check">{on ? 'radio_button_checked' : 'radio_button_unchecked'}</span>
            </button>
          );
        })}
      </div>
      {children}
    </aside>
  );
}

/** What the catalog wrote about the mod, what stands in its way, and where else to read about it. */
function About({ m, actions }: { m: ModModalModel; actions: ModModalActions }) {
  return (
    <div className="modal-body mod-about">
      {m.kind === 'pack' && <PackList m={m} actions={actions} />}
      {m.sounds && <SoundList category={m.sounds.category} file={m.sounds.file} />}
      {m.states.map((s) => (
        <div key={s.key} className="modal-note warn mod-state" data-state={s.key} role="note">
          <span className="ms">{s.icon}</span>
          <span>{s.text}</span>
          {s.act === 'enable' && <button className="btn btn-sm" id="modEnableBtn" onClick={actions.enable}>{L`Включить`}</button>}
          {s.act === 'library' && <button className="btn btn-sm" data-to="library" onClick={actions.showInLibrary}>{L`Открыть «Мои моды»`}</button>}
        </div>
      ))}
      {m.patch && (
        <div className="modal-note mod-state" data-state="patch" role="note">
          <span className="ms">history</span>
          <span>{m.patch}</span>
          <button className="btn btn-sm" id="modPatchReportBtn" title={L`Скопировать текст для автора и открыть Discord каталога`} onClick={actions.reportPatch}>{L`Сообщить автору`}</button>
        </div>
      )}
      <LegacyHtml className="modal-layer" html={m.guidesHtml} bind={actions.bindGuides} />
      {m.links.length > 0 && (
        <div className="modal-links">
          {m.links.map((l) => (
            <button key={l.index} className="btn btn-sm" data-link={l.index} onClick={() => actions.openExtraLink(l.index)}>
              <span className="ms">open_in_new</span>{l.label}
            </button>
          ))}
        </div>
      )}
      {m.issue && <div className="modal-note warn" role="note"><b>{L`Известная проблема`}:</b> {m.issue}</div>}
      {m.note && <div className="modal-note">{m.note}</div>}
    </div>
  );
}

/** The few numbers the catalog already knows about the mod, as a card beside the text. */
function Facts({ m }: { m: ModModalModel }) {
  const downloads = useDownloads(m.categoryId, m.mod);
  return (
    <div className="mod-facts">
      {downloads > 0 && (
        <div className="mod-fact"><span className="ms">download</span><span>{L`Загрузки`}</span><b>{formatCount(downloads)}</b></div>
      )}
      {m.date && <div className="mod-fact"><span className="ms">event</span><span>{L`Обновлён`}</span><b>{m.date}</b></div>}
      <div className="mod-fact"><span className="ms">category</span><span>{L`Категория`}</span><b>{m.catName}</b></div>
      {m.mod._group && <div className="mod-fact"><span className="ms">folder</span><span>{L`Группа`}</span><b>{catalogLabel(m.mod._group)}</b></div>}
      {m.styles && <div className="mod-fact"><span className="ms">palette</span><span>{L`Стили`}</span><b>{m.styles.length}</b></div>}
    </div>
  );
}
