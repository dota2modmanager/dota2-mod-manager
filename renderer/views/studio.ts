/* The Workshop (3.0): everything the app makes out of the user's own game, on one screen.
 *
 * Each of these used to be the first card of some catalog category: the HUD scale first among the
 * HUDs, the rank first among the ranks, the sound of your own first among the hero sounds, the
 * arcanas first among the tools. Somebody who never opened that category never met the feature,
 * and the release notes were the only place that said it existed. Here they stand together,
 * grouped by what in the game they change, each with one line on what it does and what is on now.
 *
 * The windows are the same ones the catalog opens (views/catalog/*.ts). A tile the user has not
 * opened yet says "New", and the tab says so too until every new one has been opened once. */
import { registerView, switchView, pane } from '../core/router.ts';
import { state } from '../core/store.ts';
import { paint } from '../ui/transitions.ts';
import { spotlight, waitFor } from '../ui/spotlight.ts';
import { openItemHeroModal } from './item-hero.ts';
import { firstHubHero } from './item-hub.ts';
import { openBuilderGems } from './item-hero.ts';
import { arcanaLeads, openArcanaWindow } from './catalog/arcana.ts';
import { soundLead, openSounds } from './catalog/sounds.ts';
import { iconsPicked, openAbilityIcons } from './catalog/ability-icons.ts';
import { backgroundLead, openBackground } from './catalog/background.ts';
import { openPortraits, portraitsOn, readPortraits } from './catalog/portraits.ts';
import { musicOn, openMusic, readMusic } from './catalog/music.ts';
import { hudLead, openHud } from './catalog/hud.ts';
import { cursorOn, openCursor } from './catalog/cursor.ts';
import { openEffects } from './catalog/effects.ts';
import { rankLead, openRank } from './catalog/rank.ts';
import { decorLead, openDecor } from './catalog/decor.ts';
import { openCreator } from './creator.ts';
import { ITEMS_HOME } from './catalog/sections.ts';
import { showStudio } from '../studio/root.tsx';
import type { StudioGroup, StudioTile } from '../studio/StudioScreen.tsx';
import { matchLooksOn, matchPlusOn, matchWardsOn } from '../studio/match-options.ts';
import { isNew, markSeen, paintStudioDot } from './studio-seen.ts';
import { openGrids, openMatchOptions } from './studio-options.ts';

registerView('studio', () => renderStudio());

/** The site's guide to making a mod with an AI assistant, in the window's language. */
const aiGuide = () => (window.I18N_LANG === 'ru' ? 'https://dota2modmanager.com/ru/docs/ai-mods/' : 'https://dota2modmanager.com/docs/ai-mods/');

async function goItems(): Promise<void> {
  state.activeCategory = ITEMS_HOME;
  await switchView('items');
}

/** The first hero's window in Items, its "Recolour" button ringed: the recolour lives there, per hero. */
async function goPaint(): Promise<void> {
  await goItems();
  const hero = await waitFor(firstHubHero, 8000);
  if (!hero) return;
  openItemHeroModal(hero, null);
  await spotlight('#heroPaintBtn');
}

async function importVpk(): Promise<void> {
  await switchView('library');
  document.getElementById('importVpkBtn')?.click();
}

const on = (text: string) => ({ text, on: true });

async function groups(): Promise<StudioGroup[]> {
  // the game's towers and trees are picked in "Своя карта" now, a side each: no tiles, and no
  // reading of the game's looks each time the Workshop is drawn
  const [arcanas, s, grids] = await Promise.all([
    arcanaLeads().catch(() => []),
    window.api.settings.get().catch(() => state.settings),
    window.api.grids.state().catch(() => null),
  ]);
  if (s) state.settings = s;
  const sounds = soundLead('hero-sounds');
  const icons = iconsPicked();
  await readPortraits();
  const portraits = portraitsOn();
  const hud = hudLead('huds');
  await readMusic();
  const music = musicOn();
  const tile = (t: Omit<StudioTile, 'fresh'>): StudioTile => ({ ...t, fresh: isNew(t.id) });

  return [
    { id: 'hero', title: L`Герой`, tiles: [
      tile({ id: 'builder', icon: 'checkroom', title: L`Конструктор героев`, text: L`Любой предмет из игры на любого героя: наборы, арканы, персоны, стили и эффекты.`, open: () => goItems() }),
      tile({ id: 'paint', icon: 'format_paint', title: L`Перекраска героя`, text: L`Тело, оружие и эффекты в свои цвета, по частям. Открой героя в «Предметах» и нажми «Перекрасить».`, open: () => goPaint() }),
      tile({ id: 'sounds', icon: 'graphic_eq', title: L`Свои звуки`, text: L`Способности героев, найденный матч, пинги, руны: твой файл вместо звука игры или поверх него`,
        status: sounds?.installed ? on(L`Героев со своими звуками: ${sounds.installed}`) : undefined, open: (el) => openSounds(el) }),
      tile({ id: 'ability-icons', icon: 'imagesmode', title: L`Иконки способностей`, text: L`Любая иконка способности из предметов героя: аркана, стили, наборы.`,
        status: icons ? on(L`Героев со своими иконками: ${icons}`) : undefined, open: (el) => openAbilityIcons(el) }),
      tile({ id: 'portraits', icon: 'portrait', title: L`Портреты героев`, text: L`Своя картинка и свой ролик героя в выборе героя: было и стало рядом, ролик играет при наведении.`,
        status: portraits ? on(L`Героев со своими портретами: ${portraits}`) : undefined, open: (el) => openPortraits(el) }),
    ] },
    { id: 'match', title: L`Матч`, tiles: [
      tile({ id: 'match-looks', icon: 'groups', title: L`Вид героев у всех`, text: L`Твой вид на всех, кто играет твоим героем, стандартная косметика у всех и обычные портреты.`,
        status: matchLooksOn(s) ? on(L`Включено`) : undefined, open: (el) => openMatchOptions('match-looks', el) }),
      tile({ id: 'match-wards', icon: 'visibility', title: L`Варды и курьеры`, text: L`Обычные варды и курьер у всех, кольца обзора вардов.`,
        status: matchWardsOn(s) ? on(L`Включено`) : undefined, open: (el) => openMatchOptions('match-wards', el) }),
      tile({ id: 'match-plus', icon: 'workspace_premium', title: L`Dota Plus и чат`, text: L`Всё из Dota Plus без подписки и любые смайлики в чате.`,
        status: matchPlusOn(s) ? on(L`Включено`) : undefined, open: (el) => openMatchOptions('match-plus', el) }),
    ] },
    // arcanas and the immortals whose colour is baked into their effects, one tile each
    { id: 'colors', title: L`Свой цвет предмета`, tiles: arcanas.map((a) => tile({ id: `arcana:${a.set}`, icon: 'palette', picture: a.picture, title: a.name,
      text: L`Любой из призматических гемов игры или свой цвет, на модели и на эффектах.`,
      status: a.installed ? on(L`Свой цвет стоит`) : undefined, open: async (el) => { if (!await openBuilderGems(a.set, el).catch(() => false)) await openArcanaWindow(a.set, el); } })) },
    { id: 'effects', title: L`Эффекты`, tiles: [
      tile({ id: 'effects', icon: 'auto_awesome', title: L`Редактор эффектов`, text: L`Размер, количество, скорость и цвет любого эффекта игры.`, open: (el) => openEffects(el) }),
    ] },
    { id: 'map', title: L`Карта`, tiles: [
      tile({ id: 'map-make', icon: 'landscape', title: L`Своя карта`, text: L`Ландшафт, погода, тёмная карта, лоу-поли земля, деревья и башни для каждой стороны, в 3D до установки.`,
        status: decorLead('terrains')?.installed ? on(L`Стоит`) : undefined, open: (el) => openDecor(el, 'map') }),
      tile({ id: 'decor', icon: 'speed', title: L`Оптимизация`, text: L`Декор, вода, эффекты и свет: убери лишнее с карты, которая стоит, и посмотри в 3D, что пропадёт.`,
        status: decorLead('optimization')?.installed ? on(L`Стоит`) : undefined, open: (el) => openDecor(el, 'optimize') }),
    ] },
    { id: 'ui', title: L`Интерфейс`, tiles: [
      tile({ id: 'background', icon: 'wallpaper', title: L`Свой фон главного меню`, text: L`Картинка, GIF или видео вместо фона меню.`,
        status: backgroundLead('backgrounds')?.installed ? on(L`Стоит`) : undefined, open: (el) => openBackground(el) }),
      tile({ id: 'music', icon: 'library_music', title: L`Своя музыка`, text: L`Твои песни вместо музыки игры: в меню, в матче и отдельные для драк.`,
        status: music ? on(L`Песен: ${music}`) : undefined, open: (el) => openMusic(el) }),
      tile({ id: 'hud', icon: 'dashboard_customize', title: L`Редактор интерфейса`, text: L`Двигай панели HUD, меняй их размер и оттенок, убирай лишнее.`,
        status: hud?.changed != null ? on(L`Панелей изменено: ${hud.changed}`) : undefined, open: (el) => openHud(el) }),
      tile({ id: 'rank', icon: 'military_tech', title: L`Ранг и уровни героев`, text: L`Своя медаль и уровни героев на твоём экране. Видишь только ты.`,
        status: rankLead('ranks')?.installed ? on(L`Стоит`) : undefined, open: (el) => openRank(el) }),
      tile({ id: 'cursor', icon: 'arrow_selector_tool', title: L`Свой курсор`, text: L`Одна картинка — и все курсоры игры дорисуются сами: на враге, атака, прицел, магазин. Любой можно заменить.`,
        status: cursorOn() ? on(L`Стоит`) : undefined, open: (el) => openCursor(el) }),
      tile({ id: 'grids', icon: 'grid_view', title: L`Сетки героев`, text: L`Герои по проценту побед, по атрибутам и по частоте пиков этого патча, прямо в выборе героя.`,
        status: grids?.kinds.length ? on(L`Включено`) : undefined, open: (el) => openGrids(el) }),
    ] },
    { id: 'make', title: L`Своё`, tiles: [
      tile({ id: 'creator', icon: 'edit_note', title: L`Кабинет автора`, text: L`Собери свой мод в архив по правилам каталога: стили, обложка, описание.`, open: (el) => openCreator(el) }),
      tile({ id: 'import', icon: 'upload_file', title: L`Поставить свой VPK`, text: L`Мод из файла, архива или папки: приложение само узнает героя и предметы.`, open: () => importVpk() }),
      tile({ id: 'ai', icon: 'auto_awesome', title: L`Мод с помощью ИИ`, text: L`Опиши мод словами, ИИ-ассистент соберёт его из файлов игры. Пошаговый гайд на сайте.`, external: true,
        open: () => { void window.api.misc.openExternal(aiGuide()); } }),
    ] },
  ];
}

async function renderStudio(): Promise<void> {
  const list = await groups();
  paintStudioDot();
  await paint(() => showStudio(pane('studio'), list, (t, el) => {
    markSeen(t.id);
    paintStudioDot();
    void t.open(el);
    if (t.fresh) void renderStudio(); // the "New" comes off the tile just opened
  }));
}

/** Drawn again when what a tile says changed under it (a tool installed from its window). */
export function refreshStudio(): void {
  if (state.view === 'studio') void renderStudio();
}

paintStudioDot();
