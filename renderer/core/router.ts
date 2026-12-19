/* Which screen is showing, and how to get to another one.
 *
 * Screens have to be able to send the user elsewhere - a mod card jumps to the library, an
 * empty library points at the catalog - but if each screen imported the others, the graph
 * would be a knot and nothing could be extracted from app.js without dragging the rest
 * along. So screens do not know each other: each registers its render under a name, and
 * this is the only module that holds the map. Screens import the router, never the reverse.
 *
 * A screen is also built once and kept. Every switch used to rebuild the one being opened
 * from nothing: coming back to Heroes meant 513 cards and 6645 nodes again, and around 90ms
 * of frozen window each time, for a screen the user had been looking at a second earlier.
 * Each screen now owns an element that stays in the page, and switching shows it.
 *
 * What keeps a kept screen honest is the stale list. Anything that moves what screens read -
 * a mod installed or switched off, safe mode flipped, the whole window redrawn - says so
 * through invalidateViews(), and a switch to a screen on that list rebuilds it exactly as
 * before. Showing what is already built is only ever the answer when nothing has happened.
 *
 * Redrawing the screen you are already on never goes through the list: changing the sort or
 * opening a category concerns the catalog and nobody else, and those call their own render
 * directly, as they always did.
 *
 * A switch never waits for data. A stale screen is shown at once as it was last drawn and
 * redrawn in place when its fetch is back (`background`: no entrance played twice), and a
 * screen drawn for the first time shows a spinner over its empty pane until it paints. Waiting
 * for the fetch before the swap kept the old screen up for as long as main took to answer,
 * which read as the tab not having heard the click.
 */
import { state } from './store.ts';
import { $ } from './dom.ts';
import { screenChanging, paint } from '../ui/transitions.ts';
import { createViewHistory, type ViewHistory } from './view-history.ts';

/** What a screen does to draw itself; some fetch first. `background`: the screen is already on
 *  show as it was last drawn, so this is a refresh in place rather than a visit. */
export interface DrawOpts { background?: boolean }
type Draw = (opts?: DrawOpts) => unknown;

const screens = new Map<string, Draw>();
const panes = new Map<string, HTMLElement>();

/* Items (the builder and the game's own looks) is the catalog's screen showing another part of
 * what it holds: one pane, one rail, two sections. What a shared pane last drew is remembered, so
 * coming back to one section never shows the other's picture. */
const PANE_OF: Record<string, string> = { items: 'catalog' };
const paneOf = (view: string): string => PANE_OF[view] || view;
const drawnAs = new Map<string, string>();

/** Whether the catalog's pane (Catalog or Items) is the one on show. */
export const catalogOnShow = (): boolean => paneOf(state.view) === 'catalog';

// screens whose picture no longer matches the data; rebuilt when they are next opened
const stale = new Set<string>();
// where each screen was left. #main is the scroller and it is shared, so without this a
// screen opens at whatever offset the previous one happened to be at.
const scrolls = new Map<string, number>();

// screens whose numbers change behind them (the profile's counts): shown at once as they were left,
// then redrawn in place on every visit, never only when another screen marked them stale
const fresh = new Set<string>();

/** Give a name a way to draw itself. Called once per screen, as it is loaded. `everyVisit`: the
 *  screen catches up in place each time it is opened. */
export function registerView(name: string, render: Draw, { everyVisit = false }: { everyVisit?: boolean } = {}): void {
  screens.set(name, render);
  if (everyVisit) fresh.add(name);
}

/** The element a screen owns and draws into. Created on first ask, then kept. */
export function pane(name: string): HTMLElement {
  name = paneOf(name);
  let el = panes.get(name);
  if (!el) {
    el = document.createElement('div');
    el.className = 'view-pane';
    el.dataset.pane = name;
    el.hidden = name !== paneOf(state.view);
    $('#view-root').appendChild(el);
    panes.set(name, el);
  }
  return el;
}

/**
 * Something changed that the screens nobody is looking at have not seen. Call it from
 * whatever did the changing, not from the screen that noticed - the screen on show is
 * redrawing itself anyway, and marking it would only make it draw twice.
 */
export function invalidateViews(): void {
  for (const name of screens.keys()) if (name !== state.view) stale.add(name);
}

/**
 * Like invalidateViews, for the one screen that reads what changed: its picture is rebuilt when it
 * is next opened, and no other screen is touched.
 */
export function invalidateView(name: string): void {
  if (name !== state.view) stale.add(name);
}

function showPane(view: string): void {
  for (const [name, el] of panes) el.hidden = name !== paneOf(view);
}

/** Redraw whatever is showing, because something under it changed. A name with nothing
 *  registered draws nothing rather than throwing: a half-extracted screen should leave a
 *  blank area, not a broken window. */
export function render(): unknown {
  invalidateViews();
  stale.delete(state.view);
  drawnAs.set(paneOf(state.view), state.view);
  const draw = screens.get(state.view);
  return draw ? draw() : undefined;
}

let history: ViewHistory | null = null;

/** Back to the section before this one, as the mouse's back button does. */
export function goBack(): Promise<void> | null {
  const view = history?.back();
  return view && view !== state.view ? switchView(view, { fromHistory: true }) : null;
}

/** Forward again after going back. */
export function goForward(): Promise<void> | null {
  const view = history?.forward();
  return view && view !== state.view ? switchView(view, { fromHistory: true }) : null;
}

export function switchView(view: string, { fromHistory = false }: { fromHistory?: boolean } = {}): Promise<void> {
  if (!history) history = createViewHistory(state.view);
  if (!fromHistory) history.visit(view);
  const main = $('#main');
  scrolls.set(state.view, main.scrollTop);
  document.querySelectorAll<HTMLElement>('.tb-tab').forEach((b) => {
    const on = b.dataset.view === view;
    b.classList.toggle('active', on);
    // the underline says which section this is; aria-current says it to a screen reader
    if (on) b.setAttribute('aria-current', 'page'); else b.removeAttribute('aria-current');
  });
  // Home has no tab: the name in the title bar is its way in, and says so while it is showing
  const home = document.getElementById('tbHome');
  if (view === 'home') home?.setAttribute('aria-current', 'page'); else home?.removeAttribute('aria-current');
  state.view = view;
  // told to whatever waits on which tab is shown (shell/match-state.ts: choosing a hero ends on leaving)
  document.dispatchEvent(new CustomEvent('mm:view', { detail: view }));
  const railOff = paneOf(view) !== 'catalog';
  $('#catRail').classList.toggle('hidden', railOff);
  $('#gripRail').classList.toggle('hidden', railOff); // nothing to resize without the rail
  document.body.classList.toggle('rail-off', railOff || !!state.panels.railFolded);
  window.api.presence.view(view); // what Discord shows the user is doing

  const el = pane(view);
  const drawn = el.childElementCount > 0 && drawnAs.get(paneOf(view)) === view;
  const kept = !stale.has(view) && !fresh.has(view) && drawn;
  stale.delete(view);
  drawnAs.set(paneOf(view), view);
  // Both read layout, so they run together after the swap: one layout of the new screen, not
  // one of the old screen first. A scrolled-away tab must not stay out of sight once it is the
  // active one.
  const settled = () => {
    if (state.view !== view) return;
    main.scrollTop = scrolls.get(view) || 0;
    document.querySelector('.tb-tab.active')?.scrollIntoView({ inline: 'nearest', block: 'nearest' });
  };
  const draw = screens.get(view);
  if (kept || (drawn && draw)) {
    // the swap is the whole visible update and gets the transition to itself; a stale screen
    // then catches up in place, its fetch never holding the click
    screenChanging();
    const shown = paint(() => showPane(view)).then(settled);
    if (kept) return shown;
    return shown.then(() => draw!({ background: true })).then(() => undefined);
  }
  // Nothing to show yet. A screen that paints within a beat swaps in with its paint, animated
  // (screenChanging); one that takes longer has its empty pane put up with the spinner over it
  // (loadingFor). The swap happens anyway once the draw is done, so a tab click can never leave
  // the window on the old screen.
  screenChanging(() => showPane(view));
  const waiting = loadingFor(view);
  return Promise.resolve(draw ? draw() : undefined).then(() => undefined).finally(() => {
    waiting();
    if (state.view === view) { showPane(view); settled(); }
  });
}

/* The spinner over a screen that has nothing on show yet. It waits a beat before it appears, so a
 * screen that answers at once never flashes it; then the old screen goes and the spinner stands
 * in the new one's empty pane until it paints. One element for the whole window, outside every
 * pane: React owns each pane's children. */
const SPINNER_DELAY_MS = 90;
let spinner: HTMLElement | null = null;
let spinnerFor = '';

function loadingFor(view: string): () => void {
  const timer = setTimeout(() => {
    if (state.view !== view) return;
    // shown only while the pane is still empty: a screen that painted already needs none
    if ((panes.get(paneOf(view))?.childElementCount ?? 0) > 0) return;
    if (!spinner) {
      spinner = document.createElement('div');
      spinner.className = 'view-loading';
      spinner.setAttribute('role', 'status');
      spinner.setAttribute('aria-label', L`Загрузка`);
      spinner.innerHTML = '<span class="spinner"></span>';
      $('#view-root').appendChild(spinner);
    }
    spinnerFor = view;
    showPane(view);
    spinner.hidden = false;
  }, SPINNER_DELAY_MS);
  return () => {
    clearTimeout(timer);
    if (spinner && spinnerFor === view) spinner.hidden = true;
  };
}
