/* A mod's window: what it shows (catalog/modal/ModModal.tsx draws it) and what its buttons do. It
 * opens on the look the card was showing, which is the one the user was just looking at. */
import { catalogName } from '../../ui/catalog-name.ts';
import { state } from '../../core/store.ts';
import { keyOf, refreshInstalledIndex } from '../../core/installed.ts';
import { catName, catIcon } from '../../core/categories.ts';
import { modCredits, isCreditRole } from '../../core/credits.ts';
import { creditChipsHtml, bindCreditChips } from '../../ui/credit-chips.ts';
import { fmtDate } from '../../ui/format.ts';
import { toast } from '../../ui/toast.ts';
import { confirmDialog } from '../../ui/dialog.ts';
import { previewUrl, isMedia, resolveUrl } from '../../ui/media.ts';
import { openPlayer } from '../../ui/player.ts';
import { modGuidesHtml, bindGuides } from '../../ui/guide.ts';
import { isFav, toggleFavorite } from '../../catalog/favorites.ts';
import { styleIndex, pickStyle, isInstalled } from '../../catalog/looks.ts';
import { playablePreview } from '../../catalog/preview.ts';
import { redrawScreen } from '../../catalog/screen/root.tsx';
import { showModModal } from '../../catalog/modal/root.tsx';
import type { ModModalModel } from '../../catalog/modal/model.ts';
import type { MenuPanelItem } from '../../api/content.ts';
import type { Mod } from '../../catalog/types.ts';
import { categoryMods, customPacks, saveCustomPacks } from './lists.ts';
import { modStage } from '../../catalog/modal/stage.ts';
import { creatorOf } from '../../catalog/modal/creator-of.ts';
import { doInstall, installPack, onInstalling, packMemberName } from './install.ts';
import { closeOverlay, openOverlay, sharesOverlay, takeOverlay } from './overlay.ts';
import { installing, remember, screen, view } from './state.ts';
import { modIssue } from '../../ui/notice.ts';
import { catalogOnShow, switchView } from '../../core/router.ts';
import { openPerson } from '../person.ts';
import { modStates } from '../../catalog/modal/status.ts';
import { onPatchImpact, patchMarkOf } from '../../core/patch-impact.ts';
import { patchNote, reportText } from '../../catalog/patch-mark.ts';
import { discordUrl } from '../../ui/help.ts';
import { modSounds } from '../../catalog/modal/sounds.ts';

interface ModWindow {
  categoryId: string;
  mod: Mod;
  styleIdx: number;
  /** a pack's members dropped for this install */
  packExcluded: Set<string>;
  /** the main menu's event panels: the game's list and the pick not yet applied. Lives here, on
   * the window, so a redraw (a look picked, an install behind) never loses the pick. */
  panels: { items: MenuPanelItem[]; hidden: Set<string>; busy: boolean; fresh: boolean } | null;
  /** a menu background's movie from its archive, for the file it was asked for: undefined while
   * it comes, null when there is none */
  movie: { file: string; url: string | null | undefined } | null;
}

let open: ModWindow | null = null;
sharesOverlay(() => { dropMovie(open); open = null; });

function dropMovie(st: ModWindow | null): void {
  if (st?.movie?.url) URL.revokeObjectURL(st.movie.url);
  if (st) st.movie = null;
}

/** The background's own movie: the catalog's picture of it carries a watermark on older mods. */
async function loadMovie(st: ModWindow, file: string): Promise<void> {
  const r = await window.api.catalog.modMovie(file).catch(() => null);
  if (open !== st || st.movie?.file !== file) return;
  st.movie.url = r?.bytes ? URL.createObjectURL(new Blob([r.bytes as Uint8Array<ArrayBuffer>], { type: 'video/webm' })) : null;
  drawModal();
}
onInstalling(() => { if (open) drawModal(); });
// no card asks for the patch marks, so the first window opened can come before the answer
onPatchImpact(() => { if (open) drawModal(); });

export function openModWindow(categoryId: string, mod: Mod, from: Element | null): void {
  takeOverlay();
  const st: ModWindow = { categoryId, mod, styleIdx: styleIndex(categoryId, mod), packExcluded: new Set(), panels: null, movie: null };
  open = st;
  openOverlay(drawModal, from);
  // the menu's panels are the game's own list, asked once per window; an error or an empty list
  // leaves the block out
  if (categoryId === 'backgrounds') void loadMenuPanels(st);
}

/** The game's front page list, into the window it was asked for; a later window drops the answer. */
async function loadMenuPanels(st: ModWindow): Promise<void> {
  const r = await window.api.menuPanels.state().catch(() => null);
  if (open !== st || !r || r.error || !r.items?.length) return;
  st.panels = { items: r.items, hidden: new Set(r.items.filter((i) => !i.shown).map((i) => i.key)), busy: false, fresh: !r.installed };
  drawModal();
}

/** Apply the pick: the keys switched off go to the game, the pick stays either way. */
async function applyMenuPanels(st: ModWindow): Promise<void> {
  const p = st.panels;
  if (!p || p.busy) return;
  p.busy = true;
  drawModal();
  const r = await window.api.menuPanels.apply([...p.hidden]).catch((err) => ({ error: String(err?.message || err) }));
  p.busy = false;
  if (open !== st) return;
  if (r.error) { toast(r.error, 'error'); drawModal(); return; }
  toast(L`Настройки главного меню применены`);
  await refreshInstalledIndex();
  redrawScreen();
  drawModal();
}

const LINK_LABEL: Record<string, string> = {
  preview: 'Превью', source: 'Источник', author: 'Автор', bug: 'Баг', guide: 'Гайд',
  'source-code': 'Исходники',
};

function packMembers(mod: Mod): { name: string; hit: { categoryId: string; mod: Mod } | undefined }[] {
  return (mod.mods || [])
    .map(packMemberName)
    .filter(Boolean)
    .map((name) => ({ name, hit: state.modIndex.get(name.toLowerCase()) }));
}

const NOTE: Record<string, () => string> = {
  fonts: () => L`Шрифт ставится в файлы игры (game\\dota\\panorama\\fonts) — параметр запуска не нужен. Оригиналы сохраняются автоматически.`,
  emblems: () => L`Эмблема рисуется на кольце под выбранным героем. Пока она включена, приложение само держит в autoexec.cfg команду r_draw_selected_ring 1. Если стоит Minify, выключи в нём Misc Optimization: она прячет это кольцо.`,
  cursors: () => L`Курсор ставится в game\\dota\\resource\\cursor — параметр запуска не нужен. Оригиналы сохраняются автоматически. Включать и выключать его можно в «Моих модах», но активным может быть только один курсор: новый выключит предыдущий.`,
};

function drawModal(): void {
  const st = open;
  if (!st) return;
  const { categoryId, mod, styleIdx } = st;
  const styles = mod.styles || null;
  const style = styles ? styles[styleIdx] : null;
  const fileRef = style ? style.file : mod.file;
  const target = fileRef && /\.(vpk|zip)$/i.test(fileRef) ? fileRef : null;
  // with no pick of the player's yet, a movie mod keeps the event's parts away once installed
  // (looks/background_fit.rs), so the preview starts that way
  if (st.panels?.fresh && st.movie?.url) {
    st.panels.fresh = false;
    for (const i of st.panels.items) if (i.kind !== 'tile') st.panels.hidden.add(i.key);
  }
  if (categoryId === 'backgrounds' && target && st.movie?.file !== target) {
    dropMovie(st);
    st.movie = { file: target, url: undefined };
    void loadMovie(st, target);
  }
  const isPack = mod.type === 'pack';
  const styleLabel = style ? style.label : null;
  const preview = style?.preview || mod.preview;
  const installedRec = state.installedIndex.get(keyOf(categoryId, mod.name, styleLabel));
  const links = mod.links || [];
  // everybody the catalog credits, not only the first author (core/credits.ts says why)
  const credits = modCredits(mod, state.catalog?.constants);
  // people are credits above, not buttons: their "url" is a name, which opened as a 404
  const otherLinks = links.filter((l) => !(l.type === 'preview' && isMedia(l.url)) && !isCreditRole(l.type));
  const members = isPack ? packMembers(mod) : [];
  const excluded = st.packExcluded;
  const playable = playablePreview(mod);
  const redraw = () => drawModal();
  // an installed mod whose own files the update reached already says so, from the player's disk
  const patch = isPack || installedRec?.prePatch ? null : patchMarkOf(categoryId, mod);
  const patchText = patchNote(patch);

  const model: ModModalModel = {
    categoryId,
    catName: catName(categoryId),
    mod,
    styles,
    styleIdx,
    // a look with its own picture shows it in the look list; one without is shown by its colour
    styleThumbs: styles ? styles.map((x) => (x.preview ? previewUrl(categoryId, x.preview) : null)) : null,
    mediaUrl: previewUrl(categoryId, preview),
    fallbackIcon: catIcon(categoryId),
    playable,
    fav: isFav(categoryId, mod.name),
    date: mod.meta?.date ? fmtDate(mod.meta.date) : null,
    creditsHtml: creditChipsHtml(credits, true),
    kind: categoryId === 'tools' ? 'tool' : isPack ? 'pack' : 'mod',
    target,
    installedId: installedRec?.id ?? null,
    toolRelPath: installedRec?.files?.[0]?.relPath || '',
    busy: installing.has(keyOf(categoryId, mod.name, styleLabel)),
    pack: isPack ? {
      members: members.map((x) => ({
        name: x.name,
        thumb: x.hit ? previewUrl(x.hit.categoryId, x.hit.mod.preview || x.hit.mod.styles?.[0]?.preview) : null,
        catName: x.hit ? catName(x.hit.categoryId) : null,
        installed: Boolean(x.hit && isInstalled(x.hit.categoryId, x.hit.mod)),
        excluded: excluded.has(x.name),
      })),
      activeCount: members.filter((x) => !excluded.has(x.name)).length,
      custom: Boolean(mod._custom),
    } : null,
    guidesHtml: modGuidesHtml(mod),
    links: otherLinks.map((l) => ({ index: links.indexOf(l), label: tr(LINK_LABEL[l.type || ''] || l.type || 'Ссылка') })),
    note: NOTE[categoryId]?.() ?? null,
    issue: modIssue(categoryId, mod.name),
    states: categoryId === 'tools' ? [] : modStates(installedRec),
    patch: patchText,
    stage: modStage(categoryId, mod, target, state.settings?.modPreview3d !== false),
    sounds: isPack ? null : modSounds(categoryId, target),
    menuPanels: st.panels
      ? { items: st.panels.items, hidden: [...st.panels.hidden], busy: st.panels.busy, movie: st.movie ? st.movie.url : null }
      : null,
    creator: categoryId === 'tools' || isPack ? null : creatorOf(mod, [...state.modIndex.values()].map((x) => x.mod), categoryMods(categoryId)),
  };

  showModModal(model, {
    close: closeOverlay,
    toggleFav: async () => {
      await toggleFavorite(categoryId, mod.name);
      redraw();
      redrawScreen(); // the card behind the window wears the same heart
      screen.favChanged();
    },
    playPreview: () => { if (playable) openPlayer(playable, catalogName(mod.name)); },
    pickStyle: (i) => {
      st.styleIdx = i;
      // the card behind the window is showing a look too; they agree from here on
      pickStyle(categoryId, mod, i);
      redrawScreen();
      redraw();
    },
    togglePackMember: (name) => {
      if (excluded.has(name)) excluded.delete(name);
      else excluded.add(name);
      redraw();
    },
    toggleMenuPanel: (key) => {
      const p = st.panels;
      if (!p) return;
      p.fresh = false;
      if (p.hidden.has(key)) p.hidden.delete(key);
      else p.hidden.add(key);
      redraw();
    },
    applyMenuPanels: () => void applyMenuPanels(st),
    savePack: (name) => savePack(mod, name, members.filter((x) => !excluded.has(x.name)).map((x) => x.name)),
    deletePack: async () => {
      if (!await confirmDialog(L`Удалить пак «${catalogName(mod.name)}»?`)) return;
      saveCustomPacks(customPacks().filter((p) => p.name !== mod.name));
      closeOverlay();
      screen.redraw();
    },
    install: () => {
      if (!isPack) { doInstall(categoryId, mod, styleLabel, fileRef, preview); return; }
      closeOverlay();
      installPack(mod, excluded);
    },
    uninstall: async () => {
      if (!installedRec || !await confirmDialog(L`Удалить «${catalogName(mod.name)}»?`)) return;
      // a mod inside a pack leaves the pack, and the pack is rebuilt without it
      const r = installedRec.packId
        ? await window.api.packs.removeMember(installedRec.packId, installedRec.id)
        : await window.api.mods.remove(installedRec.id);
      if (r.error) toast(r.error, 'error');
      else toast(L`${catalogName(mod.name)} удалён`);
      await refreshInstalledIndex();
      redrawScreen();
      redraw();
    },
    enable: async () => {
      if (!installedRec) return;
      const r = installedRec.packId
        ? await window.api.packs.setMemberEnabled(installedRec.packId, installedRec.id, true)
        : await window.api.mods.setEnabled(installedRec.id, true);
      if (r.error) { toast(r.error, 'error'); return; }
      toast(L`${catalogName(mod.name)} включён`);
      await refreshInstalledIndex();
      redrawScreen();
      redraw();
    },
    showInLibrary: () => { closeOverlay(); void switchView('library'); },
    reportPatch: () => {
      if (!patch || !patchText) return;
      // no form and nothing sent from here: the player pastes it where the author reads, or not
      const text = reportText(categoryId, mod.name, styleLabel, patch);
      navigator.clipboard.writeText(text).then(
        () => toast(L`Текст для автора скопирован: вставь его в Discord каталога`),
        () => toast(text),
      );
      void window.api.misc.openExternal(discordUrl());
    },
    runTool: async () => {
      const r = await window.api.misc.runTool(model.toolRelPath);
      if (r.error) toast(r.error, 'error');
    },
    openToolFolder: () => window.api.misc.openToolsFolder(model.toolRelPath),
    openLink: () => window.api.misc.openExternal(mod.file),
    openExtraLink: (index) => {
      const u = resolveUrl(links[index].url);
      if (u) window.api.misc.openExternal(u);
    },
    // a name opens the person in the app: the signed-in author their own profile, anybody else
    // their profile page; the link the catalog gives them is the small button beside it
    bindCredits: (el) => bindCreditChips(el, credits, (url: string) => window.api.misc.openExternal(url), (c) => openPerson(c.name)),
    bindGuides: (el) => bindGuides(el),
    openPerson,
    showAuthor: (name) => {
      view.filters.author = name;
      remember({ author: name });
      closeOverlay();
      void screen.redraw();
    },
  });
}

/** Keep a pack as the user trimmed it: a new one under its name, or theirs rewritten. */
function savePack(mod: Mod, name: string, modNames: string[]): void {
  if (!name) { toast(L`Введи название пака`, 'warn'); return; }
  if (!modNames.length) { toast(L`В паке не осталось модов`, 'warn'); return; }
  const packs = customPacks().filter((p) => p.name !== name && p.name !== (mod._custom ? mod.name : null));
  packs.push({ name, mods: modNames });
  saveCustomPacks(packs);
  toast(L`Пак «${name}» сохранён — он появился в категории Паки`);
  if (catalogOnShow() && state.activeCategory === 'packs') { closeOverlay(); screen.redraw(); }
}
