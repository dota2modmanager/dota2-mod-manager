/* Overlay windows for the Workshop's match toggles and hero grids: same overlay lifecycle as the
 * other Workshop windows (views/catalog/overlay.ts), refreshing the Workshop tiles as switches flip. */
import type { GridState, StoredSettings } from '../api/app.ts';
import { switchView } from '../core/router.ts';
import { state } from '../core/store.ts';
import { spotlight } from '../ui/spotlight.ts';
import { showGridsModal, showMatchOptionsModal } from '../catalog/modal/root.tsx';
import { matchModel, toggleExcluded, type MatchOptionKind, type MatchOptionsModel } from '../studio/match-options.ts';
import type { MatchOptionsActions } from '../studio/MatchOptionsModal.tsx';
import { closeOverlay, openOverlay, sharesOverlay, takeOverlay } from './catalog/overlay.ts';

let open: MatchOptionKind | 'grids' | null = null;
let m: MatchOptionsModel | null = null;
let gridState: GridState | null = null;
let gridKey = 0;
let req = 0;
sharesOverlay(() => { open = null; });

function refreshTiles(): void {
  void import('./studio.ts').then((st) => st.refreshStudio());
}

function draw(): void {
  if (!open) return;
  if (open === 'grids') {
    showGridsModal(gridKey, gridState, closeOverlay, (next) => {
      gridState = next;
      refreshTiles();
    });
    return;
  }
  if (m) showMatchOptionsModal(m, actions);
}

async function save<K extends keyof StoredSettings>(key: K, value: StoredSettings[K]): Promise<void> {
  const kind = open;
  const my = ++req;
  const next = await window.api.settings.set(key, value);
  state.settings = next;
  // re-sync computed fields (stockLookHeroes, leftOut) only if no newer click superseded this one
  if (open === kind && kind && kind !== 'grids' && my === req) {
    m = matchModel(kind, next);
    draw();
  }
  refreshTiles();
}

function flip(field: 'stockPortraits' | 'stockWards' | 'stockCouriers' | 'wardRings' | 'forceDotaPlus' | 'allEmoticons'): boolean {
  if (!m) return false;
  m = { ...m, [field]: !m[field] };
  draw();
  return m[field];
}

const actions: MatchOptionsActions = {
  close: closeOverlay,
  openSettings: () => {
    closeOverlay();
    void switchView('settings').then(() => spotlight('#itemTableSwitch'));
  },
  everyone: () => {
    if (!m) return;
    m = { ...m, everyone: { ...m.everyone, on: !m.everyone.on } };
    draw();
    void save('everyoneWearsMine', m.everyone.on);
  },
  everyoneHero: (id) => {
    if (!m) return;
    const excluded = toggleExcluded(m.everyone.excluded, id);
    m = { ...m, everyone: { ...m.everyone, excluded } };
    draw();
    void save('everyoneExcluded', excluded);
  },
  stockLook: () => {
    if (!m) return;
    m = { ...m, stockLook: { ...m.stockLook, on: !m.stockLook.on } };
    draw();
    void save('stockLookOn', m.stockLook.on);
  },
  stockLookHero: (id) => {
    if (!m) return;
    const excluded = toggleExcluded(m.stockLook.excluded, id);
    m = { ...m, stockLook: { ...m.stockLook, excluded } };
    draw();
    void save('stockLookExcluded', excluded);
  },
  stockPortraits: () => { void save('heroPortraitsStock', flip('stockPortraits')); },
  stockWards: () => { void save('stockWards', flip('stockWards')); },
  stockCouriers: () => { void save('stockCouriers', flip('stockCouriers')); },
  wardRings: () => { void save('wardRings', flip('wardRings')); },
  forceDotaPlus: () => { void save('forceDotaPlus', flip('forceDotaPlus')); },
  allEmoticons: () => { void save('allEmoticons', flip('allEmoticons')); },
};

/** Open one of the three Workshop match option windows. */
export async function openMatchOptions(kind: MatchOptionKind, from: Element | null): Promise<void> {
  const s = await window.api.settings.get().catch(() => state.settings);
  if (s) state.settings = s;
  m = matchModel(kind, state.settings);
  takeOverlay();
  open = kind;
  openOverlay(draw, from);
}

/** Open the hero grids window from the Workshop's "Сетки героев" tile. */
export async function openGrids(from: Element | null): Promise<void> {
  const st = await window.api.grids.state().catch(() => null);
  gridState = st ?? { account: false, kinds: [], statsAt: null, all: false, accounts: 0 };
  gridKey++;
  takeOverlay();
  open = 'grids';
  openOverlay(draw, from);
}
