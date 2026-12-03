/* Presets: a named set of "these mods on, everything else off", and the file or link that carries
 * it to somebody else. This reads the presets and the installed mods from main and hands the
 * screen to React (presets/); sharing's two windows are views/presets/share.ts.
 *
 * A card describes the build, not the part of it that happens to be installed today. Deleting mods
 * used to empty every preset on screen, because the card counted only the records it could
 * resolve; a build outliving its installations is the point of storing identities, so a member
 * that is not installed is drawn as absent instead of dropped. */
import { allowItemTable } from '../ui/game-files.ts';
import { state } from '../core/store.ts';
import { registerView, switchView } from '../core/router.ts';
import { refreshInstalledIndex } from '../core/installed.ts';
import { catName, catIcon } from '../core/categories.ts';
import { COSMETIC_PREFIX } from '../core/constants.ts';
import { cosmeticName } from '../ui/cosmetic-name.ts';
import { fmtMB, plural } from '../ui/format.ts';
import { toast } from '../ui/toast.ts';
import { confirmDialog, promptDialog } from '../ui/dialog.ts';
import { paint } from '../ui/transitions.ts';
import { recThumb } from '../library/thumbs.ts';
import type { LibRecord } from '../library/types.ts';
import type { Thumb } from '../library/model.ts';
import { showPresets } from '../presets/PresetsScreen.tsx';
import type { OwnPreset, PresetsActions, ReadyPreset, SharedPreset } from '../presets/model.ts';
import type { PresetRecord, ReadyPresetRecord } from '../api/content.ts';
import { shareDialog, shareSheet } from './presets/share.ts';
import { recPreviewUrl } from '../ui/thumb.ts';
import { isVideo } from '../ui/media.ts';
import { communityActions, communityModel, communityShare, loadCommunity, publishPreset, unpublishPreset } from './presets/community.ts';
import { insideModel, lookEntry } from './presets/inside.ts';
import { clarityActions } from './presets/clarity.ts';
import { clarityView } from '../presets/clarity.ts';
import type { ClarityState } from '../api/clarity.ts';

type Preset = PresetRecord;

let presets: Preset[] = [];
let ready: ReadyPresetRecord[] = [];
let clarity: ClarityState | null = null;
let byId = new Map<string, LibRecord>();
let key = 0;

registerView('presets', (o) => renderPresets(!o?.background));

const STRIP = 12;
const mods = (n: number) => `${n} ${plural(n, 'мод', 'мода', 'модов')}`;
/** A preset with looks only the item table can put on: a hero's items go in by files. */
const tableLooks = (p: { picks?: { slot: string }[] } | undefined) => !!p?.picks?.some((x) => !x.slot.startsWith('item:'));

function ownCard(p: Preset, byId: Map<string, LibRecord>): OwnPreset {
  const recs = p.modIds.map((id) => byId.get(id)).filter((r): r is LibRecord => Boolean(r));
  const absent = p.absent || [];
  const link = p.link || { count: 0, skipped: [] };
  const groups = new Map<string, { name: string; absent: boolean }[]>();
  const add = (id: string | undefined, entry: { name: string; absent: boolean }) => {
    const k = id || 'other';
    groups.set(k, [...(groups.get(k) || []), entry]);
  };
  for (const r of recs) add(r.categoryId, { name: r.name, absent: false });
  for (const a of absent) add(a.categoryId, { name: a.name, absent: true });
  // the looks it puts on, under the catalog's own names for them: the item builder, the weather...
  const picks = p.picks || [];
  const lookOf = (slot: string) => COSMETIC_PREFIX + (slot.startsWith('item:') ? 'items' : slot);
  for (const pick of picks) add(lookOf(pick.slot), { name: cosmeticName(pick.name), absent: false });
  // biggest group first: it is what the preset is mostly made of
  const ordered = [...groups.entries()].sort((a, b) => b[1].length - a[1].length);
  // installed first in the strip, so the pictures still lead
  // a look's picture by the item's name, as My mods asks for it, the slot's glyph until it comes
  const looks = picks.map((pick) => ({ thumb: { key: pick.name, icon: catIcon(lookOf(pick.slot)) } }));
  const all = [...recs.map((rec) => ({ thumb: recThumb(rec) })), ...looks, ...absent.map((a) => ({
    icon: catIcon(a.categoryId || 'other'), title: `${a.name} — ${L`не установлен`}`,
  }))];
  const n = recs.length + absent.length;
  const cat = (id: string, n: number) => ({ id, icon: catIcon(id), name: catName(id), n });
  return {
    kind: 'own',
    id: p.id,
    name: p.name,
    count: [n || !picks.length ? mods(n) : '', picks.length ? L`виды из игры: ${picks.length}` : ''].filter(Boolean).join(' · '),
    on: p.on || null,
    absent: absent.length ? { text: L`${absent.length} не установлено`, title: absent.map((a) => a.name).join(', ') } : null,
    linkTitle: !link.count ? L`В пресете только свои моды — ссылка их не донесёт, отправь файлом`
      : link.skipped.length ? L`Ссылка донесёт ${link.count} из каталога; свои моды (${link.skipped.length}) в неё не влезут — для них нужен файл`
        : L`Скопировать короткую ссылку на пресет`,
    body: !n && !picks.length ? null : {
      strip: all.slice(0, STRIP),
      rest: all.length - Math.min(all.length, STRIP),
      cats: ordered.map(([id, list]) => cat(id, list.length)),
      inside: insideModel([
        ...recs.map((r) => ({ kind: 'mod' as const, categoryId: r.categoryId || 'other', data: { name: r.name, thumb: recThumb(r) } })),
        ...absent.map((a) => ({ kind: 'mod' as const, categoryId: a.categoryId || 'other', data: { name: a.name, thumb: { icon: catIcon(a.categoryId || 'other') } as Thumb, absent: true } })),
        ...picks.map((pick) => lookEntry(pick.slot, pick.name)),
      ]),
    },
  };
}

function sharedCard(p: Preset): SharedPreset {
  const s = p.status || { installed: 0, download: 0, embedded: 0, free: 0, unavailable: [] };
  const total = s.installed + s.download + s.embedded + (s.free || 0) + s.unavailable.length;
  const bits = [];
  if (s.installed) bits.push(L`${s.installed} уже стоят`);
  if (s.download) bits.push(L`${s.download} скачать из каталога`);
  if (s.embedded) bits.push(L`${s.embedded} внутри файла`);
  if (s.free) bits.push(L`виды из игры: ${s.free}`);
  return {
    kind: 'shared',
    id: p.id,
    name: p.name,
    tag: `${L`получен`}${p.source?.author ? ` · ${p.source.author}` : ''}`,
    total: mods(total),
    note: p.source?.note || null,
    mods: bits.join(' · ') || L`нечего устанавливать`,
    warn: s.unavailable.length
      ? `${L`Не найдены ни у тебя, ни в файле:`} ${s.unavailable.slice(0, 5).join(', ')}${s.unavailable.length > 5 ? '…' : ''}` : null,
  };
}

// A ready-made preset (config/presets.json): the catalog's covers for its mods, its categories
// counted, and whether it was taken already and is the one on now
function readyCard(p: ReadyPresetRecord): ReadyPreset {
  const thumbs = p.mods.map((m) => recThumb({ ...m, id: '', files: [] } as unknown as LibRecord));
  const counts = new Map<string, number>();
  for (const m of p.mods) counts.set(m.categoryId, (counts.get(m.categoryId) || 0) + 1);
  const own = p.taken ? presets.find((x) => x.id === p.taken) : null;
  return {
    id: p.id,
    name: p.name,
    about: p.about,
    count: mods(p.mods.length),
    strip: thumbs.slice(0, STRIP),
    rest: Math.max(0, thumbs.length - STRIP),
    cats: [...counts.entries()].sort((a, b) => b[1] - a[1]).map(([id, n]) => ({ id, icon: catIcon(id), name: catName(id), n })),
    taken: own && !own.wanted ? { on: own.on === 'active' } : null,
  };
}

// The Clarity profile drawn as a ready-made preset is: its mods' covers from the catalog, and
// Optimization, which has no cover, as its category's glyph
function clarityCard(s: ClarityState): ReturnType<typeof clarityView> & { count: string; strip: Thumb[] } {
  const v = clarityView(s);
  const strip = s.mods.map((m) => recThumb({ ...m, id: '', files: [] } as unknown as LibRecord));
  strip.push({ icon: catIcon('optimization') });
  return { ...v, count: mods(v.rows.length), strip };
}

async function renderPresets(fresh = false): Promise<void> {
  let installed: unknown[];
  [presets, ready, { installed }, clarity] = await Promise.all([
    window.api.presets.list(), window.api.presets.ready().catch(() => []), window.api.mods.list(),
    window.api.clarity.state().catch(() => null),
  ]);
  byId = new Map<string, LibRecord>((installed as LibRecord[]).map((m) => [m.id, m]));
  if (fresh) key++;
  // the fresh community list lands later; it repaints only a screen still open
  await loadCommunity(() => { if (state.view === 'presets') void draw(); });
  await draw();
}

/** The screen again from what was read last: a vote or a sign-in changes nothing else on it. */
async function draw(): Promise<void> {
  // a ready preset taken is one of yours as well: renamed, shared or deleted from your list
  await paint(() => showPresets({
    key,
    presets: presets.map((p) => (p.wanted ? sharedCard(p) : ownCard(p, byId))),
    ready: ready.map(readyCard),
    clarity: clarity && clarityCard(clarity),
    community: communityModel(presets),
  }, actions));
}

async function share(id: string) {
  const preset = presets.find((p) => p.id === id);
  if (!preset) return;
  // the link is made up front: it is a local encode, and offering it already written beats a
  // button that might turn out to have nothing to copy
  const link = await window.api.presets.shareLink(id);
  // the picture: the covers the card leads with, still pictures only
  const covers = (preset.modIds || []).map((m) => byId.get(m)).map((r) => (r ? recPreviewUrl(r) : null))
    .filter((u): u is string => Boolean(u) && !isVideo(u!));
  const card = ownCard(preset, byId);
  const picture = link.web ? () => import('./presets/picture.ts').then((m) => m.presetPicture({ name: preset.name, count: card.count, covers, link: link.web! })) : undefined;
  const choice = await shareSheet(preset, link.error ? null : link, picture, communityShare(preset));
  if (choice?.action === 'publish') { await publishPreset(preset, renderPresets, choice.about); return; }
  if (choice?.action === 'unpublish') { await unpublishPreset(preset.source!.published!, renderPresets); return; }
  if (choice?.action !== 'file') return;
  const plan = await window.api.presets.exportPlan(id);
  if (plan.error) { toast(plan.error, 'error', 6000); return; }
  if (!plan.entries.length) { toast(L`В пресете нет модов`, 'warn'); return; }
  const opts = await shareDialog(plan);
  if (!opts) return;
  const r = await window.api.presets.exportFile(id, opts);
  if (r.cancelled) return;
  if (r.error) toast(r.error, 'error', 6000);
  else toast(L`Пресет сохранён · ${fmtMB(r.size)} МБ`);
}

async function remove(p: Preset | undefined) {
  if (!p || !await confirmDialog(L`Удалить пресет «${p.name || ''}»?`)) return;
  await window.api.presets.delete(p.id);
  await renderPresets();
}

const actions: PresetsActions = {
  save: async (name) => {
    if (!name) { toast(L`Введи название пресета`, 'warn'); return false; }
    await window.api.presets.save(name);
    toast(L`Пресет «${name}» сохранён`);
    await renderPresets();
    return true;
  },
  importFile: async () => handlePresetImport(await window.api.presets.importDialog()),
  apply: async (id) => {
    // a look is a line in the game's item table: a preset that carries looks asks for it first,
    // and a "not now" still applies the mods (ui/game-files.ts)
    if (tableLooks(presets.find((p) => p.id === id))) await allowItemTable();
    // a channel that rejects must not leave the button lying about it: that is the shape of the
    // bug that made Install look like a hang for two releases
    let r;
    try {
      r = await window.api.presets.apply(id);
    } catch (err) {
      r = { error: String((err as Error)?.message || err) };
    }
    if (r.error) toast(r.error, 'error', 6000);
    else {
      toast(r.installed ? L`Пресет применён · доустановлено ${r.installed} ${plural(r.installed, 'мод', 'мода', 'модов')}` : L`Пресет применён`);
      if (r.missing?.length) toast(L`Своих модов нет на этом компьютере, из каталога их не вернуть: ${r.missing.join(', ')}`, 'warn', 8000);
      for (const err of (r.errors || []).slice(0, 3)) toast(err, 'warn', 7000);
      if (tableLooks(presets.find((p) => p.id === id)) && !state.settings?.schemaPatch) {
        toast(L`Виды из игры в этом пресете ждут разрешения на таблицу предметов`, 'warn', 8000);
      }
    }
    await refreshInstalledIndex();
    await renderPresets();
  },
  clarity: clarityActions(() => renderPresets()),
  share: (id) => { share(id); },
  resolve: async (id) => {
    const r = await window.api.presets.resolve(id);
    if (r.error) toast(r.error, 'error', 7000);
    else {
      toast(L`Установлено и применено: ${r.installed} ${plural(r.installed, 'мод', 'мода', 'модов')}`);
      for (const err of (r.errors || []).slice(0, 3)) toast(err, 'warn', 7000);
    }
    await refreshInstalledIndex();
    await renderPresets();
  },
  takeReady: async (id) => {
    const r = await window.api.presets.takeReady(id);
    if (r.error) toast(r.error, 'error', 7000);
    else {
      toast(r.installed ? L`Пресет применён · установлено ${r.installed} ${plural(r.installed, 'мод', 'мода', 'модов')}` : L`Пресет применён`);
      for (const err of (r.errors || []).slice(0, 3)) toast(err, 'warn', 7000);
    }
    await refreshInstalledIndex();
    await renderPresets();
  },
  remove: (id) => { remove(presets.find((x) => x.id === id)); },
  community: communityActions(draw, async () => {
    await refreshInstalledIndex();
    await renderPresets();
  }),
  menu: (id) => {
    const p = presets.find((x) => x.id === id);
    if (!p) return null;
    return [
      { label: L`Обновить по текущему состоянию`, icon: 'save', onPick: async () => {
        const r = await window.api.presets.update(p.id);
        if (r.error) { toast(r.error, 'error', 6000); return; }
        toast(L`Пресет обновлён: ${r.count} ${plural(r.count, 'мод', 'мода', 'модов')}`, 'ok');
        await renderPresets();
      } },
      { label: L`Переименовать`, icon: 'edit', onPick: async () => {
        const name = await promptDialog(L`Новое название пресета`, { value: p.name || '', okLabel: L`Переименовать` });
        if (!name) return;
        const r = await window.api.presets.rename(p.id, name);
        if (r.error) { toast(r.error, 'error', 6000); return; }
        await renderPresets();
      } },
      ...(communityShare(p) === 'off' ? [] : [communityShare(p) === 'published'
        ? { label: L`Снять с публикации в сообществе`, icon: 'cloud_off', onPick: () => unpublishPreset(p.source!.published!, renderPresets) }
        : { label: L`Опубликовать в сообществе`, icon: 'public', onPick: () => publishPreset(p, renderPresets) }]),
      { separator: true },
      { label: L`Удалить`, icon: 'delete', danger: true, onPick: () => remove(p) },
    ];
  },
};

export async function handlePresetImport(r: { cancelled?: boolean; error?: string; preset?: { name: string } } | null): Promise<void> {
  if (!r || r.cancelled) return;
  if (r.error) { toast(r.error, 'error', 6000); return; }
  toast(L`Пресет «${r.preset?.name}» добавлен — нажми «Установить»`);
  if (state.view !== 'presets') switchView('presets');
  else await renderPresets();
}
