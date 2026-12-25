/**
 * Which picture of the app goes in which guide, and what it says, in both languages.
 *
 * The pictures are site/public/guides/<shot>-<lang>.webp, taken from the app's window in the
 * sandbox (gpui/tools/live/ui/ui.py): a Russian guide shows the Russian window. Each one
 * goes into the section `after` names, under that section's steps, or its first paragraph when it
 * has no steps, so it sits where the text says what to press. The guides' own text stays as it is.
 */
export type ShotName = 'home' | 'builder' | 'workshop' | 'effects' | 'hud' | 'mod-window' | 'my-mods' | 'game-files' | 'item-table-confirm' | 'terrains' | 'announcers' | 'tools' | 'cosmetics' | 'presets';

export interface DocShot {
  /** the h2 id of the section it belongs to */
  after: string;
  shot: ShotName;
  caption: { en: string; ru: string };
}

export const docShots: Record<string, DocShot[]> = {
  features: [
    {
      after: 'home', shot: 'home',
      caption: { en: 'Home: the sections, the new mods and the version.', ru: 'Главная: разделы, новые моды и версия.' },
    },
    {
      after: 'workshop', shot: 'workshop',
      caption: { en: 'Fourteen cards, one for each tool.', ru: 'Четырнадцать карточек, по одной на инструмент.' },
    },
    {
      after: 'presets', shot: 'presets',
      caption: { en: 'Community presets, best rated first.', ru: 'Пресеты сообщества, сначала лучшие по оценке.' },
    },
  ],
  builder: [
    {
      after: 'what', shot: 'builder',
      caption: { en: 'The changing room: the slots, the items for each, and the hero in 3D.', ru: 'Примерочная: слоты, предметы для каждого и герой в 3D.' },
    },
  ],
  workshop: [
    {
      after: 'what', shot: 'workshop',
      caption: { en: 'The Workshop: each card shows what its tool changes in the game.', ru: 'Мастерская: на каждой карточке видно, что инструмент меняет в игре.' },
    },
    {
      after: 'effects', shot: 'effects',
      caption: { en: 'An ability opened as one effect, with a preview that plays each edit.', ru: 'Способность открыта как один эффект, превью проигрывает каждую правку.' },
    },
    {
      after: 'hud', shot: 'hud',
      caption: { en: 'The HUD as a plan of your screen.', ru: 'HUD как план твоего экрана.' },
    },
  ],
  install: [
    {
      after: 'app', shot: 'mod-window',
      caption: { en: "A mod's window in the catalog. Install puts it in the game.", ru: 'Окно мода в каталоге. «Установить» ставит его в игру.' },
    },
    {
      after: 'remove', shot: 'my-mods',
      caption: { en: 'My mods: the switch turns a mod off, Delete takes it out.', ru: '«Мои моды»: переключатель выключает мод, «Удалить» убирает его совсем.' },
    },
  ],
  skins: [
    {
      after: 'install', shot: 'mod-window',
      caption: { en: "A skin's window in the catalog, with the Install button.", ru: 'Окно скина в каталоге и кнопка «Установить».' },
    },
    {
      after: 'items', shot: 'builder',
      caption: { en: 'The item builder: the slots, the items for each, and the hero in 3D.', ru: 'Конструктор предметов: слоты, вещи для каждого и герой в 3D.' },
    },
  ],
  publish: [
    {
      after: 'preset', shot: 'presets',
      caption: { en: 'Community presets: what is inside, the votes and the Install button.', ru: 'Пресеты сообщества: состав, оценки и кнопка «Установить».' },
    },
  ],
  uninstall: [
    {
      after: 'one', shot: 'my-mods',
      caption: { en: 'Every installed mod in My mods, with its switch and Delete.', ru: 'Каждый поставленный мод в «Моих модах», с переключателем и кнопкой «Удалить».' },
    },
    {
      after: 'reset', shot: 'game-files',
      caption: { en: 'Settings, Game. With the item table off, the game files are as Valve shipped them.', ru: 'Настройки, «Игра». С выключенной таблицей предметов файлы игры такие, какими их выпустила Valve.' },
    },
  ],
  safe: [
    {
      after: 'methods', shot: 'item-table-confirm',
      caption: { en: 'What the app asks before the first look from the game goes on: the two files it will change, and that it keeps the originals.', ru: 'Что приложение спрашивает перед первым видом из игры: какие два файла оно поменяет и что оригиналы сохранит.' },
    },
  ],
  cosmetics: [
    {
      after: 'what', shot: 'cosmetics',
      caption: { en: 'Items lists looks for your default items. Here, the weather.', ru: 'В разделе «Предметы» виды для стандартных предметов. Здесь погода.' },
    },
  ],
  terrain: [
    {
      after: 'app', shot: 'terrains',
      caption: { en: 'Terrains in the catalog, each with a preview of the map.', ru: 'Ландшафты в каталоге, у каждого превью карты.' },
    },
  ],
  announcer: [
    {
      after: 'mod', shot: 'announcers',
      caption: { en: 'Announcers in the catalog.', ru: 'Анонсеры в каталоге.' },
    },
  ],
  catalog: [
    {
      after: 'link', shot: 'tools',
      caption: { en: "The catalog's Tools section, inside the app.", ru: 'Раздел «Инструменты» каталога, прямо в приложении.' },
    },
  ],
  'own-mods': [
    {
      after: 'vpk', shot: 'my-mods',
      caption: { en: 'Import VPK and Import folder are at the top of My mods.', ru: '«Импорт VPK» и «Импорт папки» наверху «Моих модов».' },
    },
  ],
};
