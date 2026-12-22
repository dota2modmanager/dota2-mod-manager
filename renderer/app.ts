/* Dota 2 Mod Manager: the window itself.
 *
 * Everything that is not a screen lives in shell/, one module per piece, each wiring itself as it
 * loads: the title bar (titlebar.ts), the status bar's switches (switches.ts), the search
 * (search.ts), files dropped on the window (drop.ts), the progress bar (progress.ts) and news of an
 * update or a Dota patch (updates.ts). The screens register themselves with the router the same
 * way. What is left here is the order: the translations first, then the pieces, then boot().
 */
// first, before any module that calls L or tr: i18n.js puts them on window
import './locales/zh-CN-catalog.js';
import './locales/zh-CN-library.js';
import './locales/zh-CN-app.js';
import './locales/zh-CN-more.js';
import './locales/zh-CN-event.js';
import './locales/en-more.js';
import './locales/en-decor.js';
import './locales/en-profile.js';
import './locales/en-event.js';
import './i18n.js';
import './ui/gfx.ts';
import './ui/ambient.ts';
import './shell/errors.ts';
import './ui/scroll-idle.ts';
import './ui/smooth-scroll.ts';
import { paintAccount, paintMaximized } from './shell/titlebar.ts';
import './shell/switches.ts';
import { mountMatchPill } from './shell/MatchPill.tsx';
import { mountReshuffle } from './shell/ReshuffleButton.tsx';
import './shell/search.ts';
import './shell/drop.ts';
import './shell/progress.ts';
import './shell/updates.ts';
import './views/settings.ts';
import './views/studio.ts';
import './views/home.ts';
import './views/profile.ts';
import './views/event.ts';
import { state } from './core/store.ts';
import { render, invalidateViews, catalogOnShow, switchView } from './core/router.ts';
import { refreshInstalledIndex, firstCosmeticSlots } from './core/installed.ts';
import { switchOffStaleTerrains } from './core/terrain-age.ts';
import { askAdultOnce } from './core/adult.ts';
import { toast } from './ui/toast.ts';
import { showWhatsNew, toolchainDialog } from './ui/dialog.ts';
import { offerSupport } from './ui/support.ts';
import { offerTelemetryNotice } from './ui/telemetry.ts';
import { offerCrashReport } from './ui/crash.ts';
import { watchMedia } from './ui/media.ts';
import { refreshPatchState, refreshMasterSwitch, refreshSidebarStatus } from './ui/statusbar.ts';
import { applyContentZoom, readPanels, bindPanels } from './ui/chrome.ts';
import { applyStaticI18n, showLanguagePicker } from './ui/language.ts';
import { initTheme } from './ui/theme.ts';
import { initPumpkin } from './ui/pumpkin.ts';
import { initEventTab } from './views/event.ts';
import { initReveal } from './event/reveal.ts';
import { initBrood } from './ui/brood.ts';
import { initQueue } from './ui/queue.ts';
import { loadCatalog, watchCatalog } from './views/catalog.ts';

/* Fetching it is a download of somebody else's program, so it happens on a yes and never
 * otherwise. Either answer is remembered: the question is asked once and Settings carries it from
 * there, and a failed download does not re-ask on the next launch either - the row in Settings
 * says what happened and offers the retry. */
async function offerToolchain(): Promise<void> {
  // a machine with no build of it (a Mac, an ARM board) is not offered a download that cannot run
  let available = true;
  try { available = (await window.api.tools.state()).tools.find((x) => x.name === 'vrf')?.available !== false; } catch { /* older main */ }
  if (!available) return;
  let wanted = false;
  try { wanted = await toolchainDialog(); } catch { /* nothing shown, nothing fetched */ }
  await window.api.settings.set('toolsPromptSeen', true);
  if (!wanted) return;
  const r = await window.api.tools.install('vrf');
  if (r?.error) toast(L`Не удалось скачать: ${r.error}. Попробовать снова можно в настройках.`, 'error', 8000);
  else toast(L`Source 2 Viewer установлен — превью модов заработают`);
}

(async function boot() {
  /* Pictures come from the network and the network is the part that fails. Started before
     anything is drawn so the first grid is covered too: a preview that cannot be fetched is asked
     for again from the mirror, and if that fails the tile says so instead of leaving a grey
     rectangle with no explanation anywhere on the screen. */
  watchMedia(() => toast(L`Часть превью не загрузилась. Проверь интернет — каталог и моды работают`, 'warn', 7000));

  if (await window.api.win.isMaximized()) paintMaximized(true);

  // language: settings.json is the source of truth; reconcile the localStorage-seeded value
  const cfg = await window.api.settings.get();
  state.settings = cfg;
  state.favorites = new Set(Array.isArray(cfg.favorites) ? cfg.favorites : []);
  state.panels = readPanels(cfg.panels);
  applyContentZoom(Number(cfg.uiScale) || 1);
  window.I18N_LANG = cfg.uiLang === 'ru' || cfg.uiLang === 'zh-CN' ? cfg.uiLang : 'en';
  try { localStorage.setItem('uiLang', window.I18N_LANG); } catch { /* ignore */ }
  applyStaticI18n();
  mountMatchPill();
  mountReshuffle();
  initTheme();
  initPumpkin();
  initEventTab();
  initReveal();
  initBrood();
  initQueue();
  bindPanels();
  paintAccount();

  // the load order was laid out in its two parts on this start (installer.migrateSlotZones)
  if (cfg.slotMigration) {
    toast(L`Порядок загрузки обновлён: шейдеры, деревья, река, эффекты героев и ещё несколько категорий теперь грузятся раньше остальных модов.`, 'ok', 9000);
  }
  // startup put the mods where the game will look for them and pointed the game there: said once,
  // because the game has to be restarted before it reads the new folder
  if (cfg.langMigration) {
    toast(L`Моды перенесены в dota_${cfg.langMigration.to} — папку, которую монтирует твоя озвучка. Перезапусти игру.`, 'warn', 9000);
  }
  // Linux without GStreamer's plugins: the shell turned media off so WebKit does not crash
  // (crates/mm-core/src/app/media_plugins.rs, #797); said on every start until they are installed
  const mediaOff = window.__mmMediaOff;
  if (mediaOff?.length) {
    toast(L`Видео и звуки в окне выключены: в системе нет плагинов GStreamer, без них WebKit падает. Поставь ${mediaOff.join(' ')} и перезапусти приложение.`, 'warn', 15000);
  }

  await refreshSidebarStatus();
  await refreshMasterSwitch();
  await refreshPatchState();
  await switchOffStaleTerrains();
  await refreshInstalledIndex();
  // the window opens on Home (3.0): drawn now, and again once the catalog's newest mods are in
  if (state.view === 'home') await switchView('home');
  // the free looks are read out of the game's 50 MB table, most of a second on the first start:
  // the catalog is drawn without waiting for them, and drawn again with them once they are here
  const looks = firstCosmeticSlots().then(() => { if (catalogOnShow()) render(); });
  await loadCatalog();
  watchCatalog();
  await looks;

  // first launch, or first launch after this release: let the user pick a language
  if (!cfg.langPromptSeen) await showLanguagePicker();

  // mods the catalog tags adult stay hidden until the user says they are 18 and wants them: asked
  // once, in the language just chosen, and only when the catalog has any (core/adult.ts)
  if (await askAdultOnce()) {
    invalidateViews();
    render();
  }

  // the one thing the app cannot do for itself: the fifty megabytes that read Dota's compiled
  // formats. Asked once, on the same run as the language, because a mod with no picture is the
  // first thing somebody notices and the last thing they think to go fix in Settings
  if (!cfg.toolsPromptSeen) await offerToolchain();

  // the app updates itself in the background, so this is the only place a user finds out what
  // changed while they were away
  // the app crashed last time: say so and offer the report first (ui/crash.ts)
  const sawCrash = await offerCrashReport();

  const sawNotes = await showWhatsNew();

  // once, after the update that brought the usage statistics: what goes, what never does, the switch
  const sawTelemetry = await offerTelemetryNotice();

  // from the third start: a star, a word about us, and why (ui/support.ts, crates/mm-core/src/app/support_prompt.rs)
  await offerSupport({ quiet: sawNotes || sawTelemetry || sawCrash });
})();
