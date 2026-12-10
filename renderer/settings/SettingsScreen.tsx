/* Settings: everything the app itself remembers, drawn from what views/settings.ts reads. The
 * page is mostly other modules' knobs (the scale is ui/chrome.ts's, the language ui/language.ts's),
 * because a setting is a thing the whole window obeys, not a thing this screen owns.
 *
 * Somebody comes here to change one thing and leave, so the page is laid out for finding it:
 * eight sections, listed down the left and lit as they scroll past, and one row per setting with
 * its switch or button in the same right-hand column (parts.tsx). Until 2026-11-14 it was fourteen
 * blocks in one column 3484 px tall, with switches wherever their label ended and twenty-two
 * paragraphs of explanation open at once; the explanations are all still here, folded. */
import { useEffect, useLayoutEffect, useMemo, useRef } from 'react';
import { createRoot } from 'react-dom/client';
import { flushSync } from 'react-dom';
import { MotionConfig } from 'motion/react';
import { pane } from '../core/router.ts';
import { Reveal } from '../motion/Reveal.tsx';
import { Swap } from '../motion/Swap.tsx';
import { Dropdown } from '../ui/Dropdown.tsx';
import { ProxyControl } from './ProxyControl.ts';
import type { RepairRun } from './RepairSteps.tsx';
import { Diagnostics } from './Diagnostics.tsx';
import { CompilerRows, type CompilerActions } from './CompilerBlock.tsx';
import { PreviewCacheRow } from './PreviewCacheBlock.tsx';
import { GridRows } from './GridBlock.tsx';
import { GameFilesRows, type EveryoneModel, type StockLookModel } from './GameFilesBlock.tsx';
import { BackgroundRow } from './BackgroundBlock.tsx';
import { ThemesRows } from './ThemesBlock.tsx';
import { Toggle } from './Toggle.tsx';
import { Row, Section, SectionNav, type SectionDef } from './parts.tsx';
import { PrivacyRows } from './PrivacyBlock.tsx';
import type { CompilerState } from '../api/content.ts';

export interface SettingsModel {
  key: number;
  uiLang: string;
  scalePct: number;
  presence: boolean;
  /** installs of catalog mods are counted by the catalog's download counter */
  countDownloads: boolean;
  autoPack: boolean;
  preview3d: boolean;
  /** hero pictures as Valve drew them, whatever the hero wears */
  stockPortraits: boolean;
  /** the item builder's look on everybody playing the hero */
  everyone: EveryoneModel;
  /** default game items on every hero except the excluded ones */
  stockLook: StockLookModel;
  /** default game ward on everyone */
  stockWards: boolean;
  /** default game courier on everyone */
  stockCouriers: boolean;
  /** ground vision / true-sight rings around placed wards */
  wardRings: boolean;
  /** Dota Plus convars in gameinfo.gi */
  forceDotaPlus: boolean;
  /** every chat emoticon, through gameinfo.gi */
  allEmoticons: boolean;
  beta: { eligible: boolean; on: boolean };
  dotaPath: string;
  dotaValid: boolean;
  cache: string;
  /** each archive in the download cache, largest first, so one can go without the rest */
  cacheFiles: Array<{ key: string; name: string; category: string; size: string }>;
  proxy: string;
  /** the Source 2 toolchain: a size and a button, never downloaded on its own */
  vrf: { ready: boolean; size: string } | null;
  /** resourcecompiler.exe, and the Wine it runs under on Linux */
  compiler: CompilerState | null;
  catalogUpdated: string;
  adult: boolean;
  adultHint: string;
  version: string;
  /** the last run of "Repair the app": running, or its lines */
  repair: RepairRun | null;
}

export interface SettingsActions extends CompilerActions {
  language: (lang: string) => void;
  scale: (pct: number, live: boolean) => void;
  scaleStep: (delta: number | null) => void;
  presence: () => void;
  countDownloads: () => void;
  autoPack: () => void;
  preview3d: () => void;
  stockPortraits: () => void;
  everyone: () => void;
  /** a hero excluded from the look on everybody, or let back in */
  everyoneHero: (id: string) => void;
  stockLook: () => void;
  /** a hero left with its paid cosmetics when default cosmetics on everyone is on */
  stockLookHero: (id: string) => void;
  stockWards: () => void;
  stockCouriers: () => void;
  wardRings: () => void;
  forceDotaPlus: () => void;
  allEmoticons: () => void;
  beta: () => void;
  detect: () => void;
  browse: () => void;
  clearCache: () => void; openCache: () => void;
  removeCached: (key: string) => void;
  proxySave: (value: string) => Promise<void>;
  proxyTest: (value: string) => Promise<void>;
  proxyClear: () => Promise<void>;
  tool: (install: boolean) => Promise<void>;
  refreshCatalog: () => void;
  adult: () => void;
  reportProblem: () => void;
  exportReport: () => void;
  repair: () => void;
  removeEverything: () => void;
  whatsNew: () => void;
  /** the window asking for support (ui/support.ts) */
  support: () => void;
  open: (url: string) => void;
}

/* The number moves while the slider is dragged and the window resizes on release: scaling on every
 * input event fights the drag, since the slider moves under the pointer. ui/chrome.ts paints the
 * slider and its number, so React leaves both to it. */
function Scale({ pct, actions }: { pct: number; actions: SettingsActions }) {
  const range = useRef<HTMLInputElement>(null);
  const val = useRef<HTMLSpanElement>(null);
  useLayoutEffect(() => {
    if (range.current) range.current.value = String(pct);
    if (val.current) val.current.textContent = `${pct}%`;
  }, [pct]);
  // the native pair: React's onChange on a range fires on every step, and this waits for release
  useEffect(() => {
    const el = range.current;
    if (!el) return;
    const live = () => actions.scale(Number(el.value), true);
    const done = () => actions.scale(Number(el.value), false);
    el.addEventListener('input', live);
    el.addEventListener('change', done);
    return () => { el.removeEventListener('input', live); el.removeEventListener('change', done); };
  }, [actions]);
  return (
    <div className="scale-ctl">
      <button className="btn btn-sm scale-step" id="masterDown" aria-label={L`Мельче`} onClick={() => actions.scaleStep(-5)}><span className="ms">remove</span></button>
      <input type="range" className="scale-range" id="masterRange" min="70" max="250" step="5" ref={range} aria-label={L`Масштаб`} />
      <span className="scale-val" id="masterRangeVal" ref={val} />
      <button className="btn btn-sm scale-step" id="masterUp" aria-label={L`Крупнее`} onClick={() => actions.scaleStep(5)}><span className="ms">add</span></button>
      <button className="btn btn-sm" id="masterReset" onClick={() => actions.scaleStep(null)}>{L`Сбросить`}</button>
    </div>
  );
}

const SECTIONS = (): SectionDef[] => [
  { id: 'general', icon: 'tune', title: L`Основное` },
  { id: 'themes', icon: 'palette', title: L`Темы` },
  { id: 'game', icon: 'sports_esports', title: L`Игра` },
  { id: 'catalog', icon: 'grid_view', title: L`Каталог` },
  { id: 'downloads', icon: 'download', title: L`Загрузки` },
  { id: 'tools', icon: 'construction', title: L`Инструменты` },
  { id: 'privacy', icon: 'shield', title: L`Приватность` },
  { id: 'diagnostics', icon: 'troubleshoot', title: L`Диагностика` },
  { id: 'about', icon: 'info', title: L`О программе` },
];

function SettingsScreen({ m, actions }: { m: SettingsModel; actions: SettingsActions }) {
  const busy = useRef(false);
  const sections = useMemo(SECTIONS, []);
  const [general, themes, game, catalog, downloads, tools, privacy, diagnostics, about] = sections;
  const presenceLabel = L`Показывать в Discord, что ты в Mod Manager`;
  return (
    <>
      <div className="view-header"><h1 className="view-title">{L`Настройки`}</h1></div>
      <div className="set-layout">
        <SectionNav sections={sections} />
        <div className="set-body">

          <Section def={general} i={0}>
            <Row label={L`Язык`}>
              <Dropdown
                id="uiLangSelect"
                icon="translate"
                label={L`Язык`}
                value={m.uiLang}
                options={window.UI_LANGS.map((l) => ({ value: l.code, label: l.name }))}
                onPick={(lang) => actions.language(lang)}
              />
            </Row>
            <Row label={L`Масштаб`}><Scale pct={m.scalePct} actions={actions} /></Row>
            <BackgroundRow />
            <Row label={presenceLabel} hint={L`В самом Discord для этого включено «Отображать текущую активность как статус».`}>
              <Toggle id="presenceToggle" on={m.presence} label={presenceLabel} onClick={actions.presence} />
            </Row>
            {/* offered only to an account the signed list names: a switch you cannot use is noise */}
            <Reveal show={m.beta.eligible}>
              <Row label={L`Бета-версии`}
                more={L`Твой аккаунт в списке тестеров: приложение будет обновляться до сборок, которых ещё нет у остальных. Выйдешь из Discord, и оно вернётся на обычные.`}>
                <Toggle id="betaToggle" on={m.beta.on} label={L`Бета-версии`} onClick={actions.beta} />
              </Row>
            </Reveal>
          </Section>

          <Section def={themes} i={1}>
            <ThemesRows />
          </Section>

          <Section def={game} i={2}>
            <Row wide label={L`Путь к Dota 2`}>
              <div className="settings-row">
                <Swap className="mono grow" value={m.dotaPath || L`не найден`} />
                <span className={`dot ${m.dotaValid ? 'ok' : 'bad'}`} />
              </div>
              <div className="settings-row">
                <button className="btn btn-sm" id="detectBtn" onClick={actions.detect}>{L`Найти автоматически`}</button>
                <button className="btn btn-sm" id="browseBtn" onClick={actions.browse}>{L`Указать вручную`}</button>
              </div>
            </Row>
            <Row label={L`Общий пак, когда кончаются слоты`}
              hint={L`Dota читает не больше 99 паков, и примерно на шестидесятом моде место кончается. Тогда приложение само сложит выключенные и самые новые моды в «Общий пак»: он занимает один слот, а каждый мод в нём включается и выключается по отдельности в «Моих модах». Выключи, если следишь за слотами сам.`}>
              <Toggle id="autoPackToggle" on={m.autoPack} label={L`Общий пак, когда кончаются слоты`} onClick={actions.autoPack} />
            </Row>
            <GameFilesRows
              everyone={m.everyone} onEveryone={actions.everyone} onHero={actions.everyoneHero}
              stockLook={m.stockLook} onStockLook={actions.stockLook} onStockLookHero={actions.stockLookHero}
              stockWards={m.stockWards} onStockWards={actions.stockWards}
              stockCouriers={m.stockCouriers} onStockCouriers={actions.stockCouriers}
              wardRings={m.wardRings} onWardRings={actions.wardRings}
              forceDotaPlus={m.forceDotaPlus} onForceDotaPlus={actions.forceDotaPlus}
              allEmoticons={m.allEmoticons} onAllEmoticons={actions.allEmoticons}
              stock={m.stockPortraits} onStock={actions.stockPortraits}
            />
            <GridRows />
          </Section>

          <Section def={catalog} i={3}>
            <Row label={L`Обновлён`} hint={<Swap value={m.catalogUpdated} />}>
              <button className="btn btn-sm" id="refreshCatBtn2" onClick={actions.refreshCatalog}>{L`Обновить сейчас`}</button>
            </Row>
            <Row label={L`Источник`}>
              <a className="settings-link" id="srcLink" onClick={() => actions.open('https://github.com/h6rd/Dota2PornFxWeb')}>github.com/h6rd/Dota2PornFxWeb</a>
            </Row>
            <Row label={L`Моды 18+`} hint={m.adultHint}>
              <Toggle id="adultToggle" on={m.adult} label={L`Моды 18+`} onClick={actions.adult} />
            </Row>
          </Section>

          <Section def={downloads} i={4}>
            <Row label={L`Кэш загрузок`}
              hint={<><Swap className="num" value={m.cache} />{' · '}{L`Скачанные архивы, чтобы не качать повторно. Удаление ничего не сломает.`}</>}>
              <button className="btn btn-sm" id="openCacheBtn" onClick={actions.openCache}>{L`Показать в папке`}</button>
              <button className="btn btn-sm" id="clearCacheBtn" onClick={actions.clearCache}>{L`Очистить`}</button>
            </Row>
            {m.cacheFiles.length > 0 && (
              <details className="settings-adv cache-files" id="cacheFiles">
                <summary>{L`Архивы по одному`} ({m.cacheFiles.length})</summary>
                {m.cacheFiles.map((f) => (
                  <div className="settings-row cache-file" key={f.key}>
                    <span className="grow cache-file-name" title={f.key}>{f.name}<span className="cache-file-cat">{f.category}</span></span>
                    <span className="num">{f.size}</span>
                    <button className="btn btn-sm" aria-label={L`Удалить ${f.name}`} onClick={() => actions.removeCached(f.key)}>{L`Удалить`}</button>
                  </div>
                ))}
              </details>
            )}
            <Row wide label={L`Прокси загрузок`}>
              <ProxyControl value={m.proxy} onSave={actions.proxySave} onTest={actions.proxyTest} onClear={actions.proxyClear} />
            </Row>
          </Section>

          <Section def={tools} i={5}>
            {m.vrf && (
              <Row label={L`Картинки из игры и модов`}
                hint={<><Swap value={m.vrf.ready}>{m.vrf.ready ? L`Инструмент установлен` : L`Инструмент не скачан`}</Swap>{' · '}<Swap className="num" value={m.vrf.size} /></>}
                more={L`Картинки предметов приложение берёт из самой игры: точные, без интернета и без ожидания. А моду, который приехал без превью, находит картинку в его же файлах. Без инструмента предметы грузятся из вики (медленнее и есть не для всего), а моды остаются с заглушкой. Удалить можно в любой момент.`}>
                {m.vrf.ready
                  ? <button className="btn btn-sm" id="toolRemoveBtn" onClick={() => actions.tool(false)}>{L`Удалить`}</button>
                  // 48 MB is a real download, so it says so and waits for the press
                  : <button className="btn btn-sm btn-primary" id="toolInstallBtn" onClick={(e) => {
                    if (busy.current) return;
                    busy.current = true;
                    e.currentTarget.disabled = true;
                    actions.tool(true).finally(() => { busy.current = false; });
                  }}><span className="ms">download</span>{L`Скачать`}</button>}
              </Row>
            )}
            <Row label={L`3D-превью в окне мода`}
              hint={L`Мод героя или предмета показывается на герое в 3D. Выключено — в окне мода картинка, как раньше.`}>
              <Toggle id="preview3dToggle" on={m.preview3d} label={L`3D-превью в окне мода`} onClick={actions.preview3d} />
            </Row>
            <PreviewCacheRow ready={!!m.vrf?.ready} game={m.dotaValid} />
            {m.compiler && <CompilerRows c={m.compiler} actions={actions} />}
          </Section>

          <Section def={privacy} i={6}>
            <PrivacyRows countDownloads={m.countDownloads} onCountDownloads={actions.countDownloads} />
          </Section>

          <Section def={diagnostics} i={7}>
            <Diagnostics repair={m.repair} actions={actions} />
          </Section>

          {/* Four kinds of thing, in the order somebody looks for them: what they can do for the
              project, which build this is, who made it, and the licence. The support strip is the one
              tinted thing on the page, because it is the only row here that asks something. */}
          <Section def={about} i={8}>
            <div className="about-support">
              <span className="ms">favorite</span>
              <div className="about-support-text">
                <div className="about-support-title">{L`Поддержи проект`}</div>
                <div className="settings-hint">{L`Звезда на GitHub и пара слов о нас в интернете. Бесплатно и занимает минуту.`}</div>
              </div>
              <button className="btn btn-primary" id="supportBtn" onClick={actions.support}>{L`Как поддержать проект`}</button>
            </div>
            <div className="about-app">
              <span className="about-name">{L`Менеджер модов`}</span>
              <span className="about-ver num">{`v${m.version}`}</span>
              <span className="about-gap" />
              <button className="btn btn-sm" id="whatsNewBtn" onClick={actions.whatsNew}><span className="ms">auto_awesome</span>{L`Что нового`}</button>
              <button className="btn btn-sm" id="repoLink" onClick={() => actions.open('https://github.com/dota2modmanager/dota2-mod-manager')}><span className="ms">code</span>{L`Исходный код`}</button>
            </div>
            {/* The people the app owes something to. Credit NOTICE requires for the item builder
                (section 7(b)): both names, here. The catalog is credited in its own section above. */}
            <div className="about-sub">{L`Авторы и благодарности`}</div>
            <div className="about-credits">
              <span className="about-role">{L`Конструктор предметов`}</span>
              <span>h6rd, TheFleece</span>
              <a className="settings-link" id="builderLink" onClick={() => actions.open('https://github.com/h6rd')}>github.com/h6rd</a>
              <span className="about-role">{L`Арканы в конструкторе`}</span>
              <span>J0nathan550</span>
              <a className="settings-link" id="arcanaCreditLink" onClick={() => actions.open('https://github.com/J0nathan550')}>github.com/J0nathan550</a>
              <span className="about-role">{L`Идеи 3D-просмотра и сборки файлами`}</span>
              <span>Harlord</span>
              <a className="settings-link" id="harlordLink" onClick={() => actions.open('https://dota-studio.lol/')}>dota-studio.lol</a>
              <span className="about-role">{L`Видео о менеджере`}</span>
              <span>hanta</span>
              <a className="settings-link" id="thanksLink" onClick={() => actions.open('https://www.youtube.com/@hqnta')}>youtube.com/@hqnta</a>
            </div>
            <div className="about-legal">
              {`© 2026 TheFleece · ${L`конструктор предметов`} © 2026 h6rd, TheFleece · GPL-3.0 · ${L`свободная программа без каких-либо гарантий`}`}
            </div>
          </Section>
        </div>
      </div>
    </>
  );
}

const root = createRoot(pane('settings'));

/** Drawn synchronously, inside the caller's paint(); a new key draws it fresh, entrances and all. */
export function showSettings(model: SettingsModel, actions: SettingsActions): void {
  flushSync(() => root.render(<MotionConfig reducedMotion="user"><SettingsScreen key={model.key} m={model} actions={actions} /></MotionConfig>));
}
