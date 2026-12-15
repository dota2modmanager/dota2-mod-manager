/* The whole of My mods as library/LibraryScreen.tsx draws it, worked out from what was last read
 * from main (state.ts) and the store's settings and patch state. */
import { state } from '../../core/store.ts';
import { isCosmeticRec } from '../../core/records.ts';
import { minifyNotice } from '../../core/minify-notice.ts';
import { plural } from '../../ui/format.ts';
import { noticeBannerHtml } from '../../ui/notice.ts';
import { listParts } from '../../library/order.ts';
import { bulkOffer, memberKey, selectableCosmetics, selectableMods, tristate } from '../../library/selection.ts';
import type { BannersModel, LibraryModel } from '../../library/model.ts';
import type { AppSettings } from '../../api/app.ts';
import { externalRow, modRow, packRow } from './rows.ts';
import { rewardsShelf } from './rewards.ts';
import { lib } from './state.ts';
import { configIssue, isDelisted } from './delisted.ts';

export function banners(): BannersModel {
  const s: Partial<AppSettings> = state.settings || {};
  const gl: Partial<AppSettings['gameLang']> = s.gameLang || {};
  const patch = (state.patchState || {}) as { conflicts?: { mods: string[] }[]; foreign?: string; vanillaOk?: boolean; mods?: number; cosmeticsPicked?: number };
  const conflicts = patch.conflicts || [];
  const ourMods = lib.records.length;
  const m = s.minify;
  const note = minifyNotice(m, ourMods);
  const lang = gl.launchLang;
  return {
    masterOff: state.masterOff,
    tableOff: s.schemaPatch || state.masterOff ? 0 : (patch.mods || 0) + (patch.cosmeticsPicked || 0),
    matched: lib.records.filter((r) => r.match).length + lib.external.filter((f) => f.match && !f.duplicateOf).length,
    nearLimit: lib.slots >= 90 ? { slots: lib.slots, ceil: lib.slotCeil } : null,
    conflicts: conflicts.length ? { lists: conflicts.slice(0, 3).map((c) => c.mods), more: Math.max(0, conflicts.length - 3) } : null,
    foreign: patch.foreign || null,
    vanillaBad: Boolean(state.patchState) && patch.vanillaOk === false,
    mounted: gl.mounted && gl.mounted !== gl.folder ? { mounted: gl.mounted, folder: gl.folder || '' } : null,
    stranded: gl.stranded || [],
    // followed: mods already go where the game reads, so this is news rather than trouble
    launchLang: lang ? { lang, followed: Boolean(gl.folder) && String(lang).toLowerCase() === String(gl.folder).toLowerCase() } : null,
    noMatchmaking: gl.noMatchmaking || [],
    russianVoice: !lang && gl.folder === 'russian' && gl.uiLanguage === 'english' && Boolean(gl.voice) && !s.russianVoiceSeen,
    minify: note && m ? {
      case: note.case, kind: note.kind, folder: m.folder || '', mounted: m.mounted ?? null,
      ourFolder: m.ourFolder || '', reservedLabel: m.reservedLabel || null, ourMods,
    } : null,
    prelaunch: Boolean(m?.prelaunch),
    stuck: lib.stuck.map((x) => x.name),
    updates: lib.records.filter((r) => r.updateAvailable).map((r) => r.name),
    // a revoked mod has its own, louder banner: one reason per mod is enough
    delisted: lib.records.filter((r) => isDelisted(r) && !configIssue(r)?.revoked).map((r) => r.name),
    revoked: lib.records.flatMap((r) => { const i = configIssue(r); return i?.revoked ? [{ id: r.id, name: r.name, text: i.text }] : []; }),
    repair: lib.repair,
  };
}

export function libraryModel(): LibraryModel {
  const all = lib.records;
  const { mods, cosmetics } = listParts(all, lib.search, lib.order);
  // the master switch off: nothing is on, whatever each one will come back as
  const enabled = state.masterOff ? 0 : all.filter((m) => m.enabled).length;
  const dupes = lib.external.filter((f) => f.duplicateOf).length;
  return {
    key: lib.key,
    motion: lib.motion,
    noticeHtml: noticeBannerHtml(),
    banners: banners(),
    rewards: rewardsShelf(),
    search: lib.search,
    stats: `${all.length} ${plural(all.length, 'мод', 'мода', 'модов')} · ${enabled} ${L`вкл`} · ${lib.slots}/${lib.slotCeil} ${plural(lib.slots, 'слот', 'слота', 'слотов')}`,
    listHead: all.some((r) => !isCosmeticRec(r)),
    masterOff: state.masterOff,
    empty: !all.length ? L`Пока ничего не установлено — загляни в Каталог`
      : !mods.length && !cosmetics.length ? L`Ничего не найдено по запросу` : null,
    rows: mods.map((rec, i) => (rec.kind === 'pack' ? packRow(rec, i) : modRow(rec, i))),
    cosmetics: cosmetics.length ? {
      rows: cosmetics.map((rec, i) => modRow(rec, i)),
      count: cosmetics.length,
      on: state.masterOff ? 0 : cosmetics.filter((r) => r.enabled !== false).length,
    } : null,
    selectAll: tristate(selectableMods(all, lib.search), lib.sel),
    selectAllCosmetics: tristate(selectableCosmetics(all, lib.search), lib.sel),
    external: lib.external.length ? { rows: lib.external.map(externalRow), dupes } : null,
    bulk: bulkOffer(lib.sel, all),
  };
}

/** Every tick box of My mods in the order the screen shows them, top to bottom, drawn or not: the
 *  mods, an open pack's members under it, then the cosmetics. The list draws only the rows near
 *  the screen (ui/windowed.ts), so a Shift-click range (row-select.ts) cannot read it off the page. */
export function tickOrder(): string[] {
  const { mods, cosmetics } = listParts(lib.records, lib.search, lib.order);
  const out: string[] = [];
  for (const rec of [...mods, ...cosmetics]) {
    out.push(rec.id);
    if (rec.kind === 'pack' && lib.open.has(rec.id)) for (const m of rec.members || []) out.push(memberKey(rec.id, m.id));
  }
  return out;
}
