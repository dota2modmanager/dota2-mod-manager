/* Dota 2 Mod Manager — renderer i18n.
 * Russian is the source language. English strings are keyed by the exact Russian text,
 * using {0},{1}... placeholders for interpolated values. A missing key falls back to the
 * Russian source, so a not-yet-translated string stays readable instead of breaking.
 *
 * Usage:
 *   L`Настройки`                          -> tagged template, static text
 *   L`Пак «${name}» сохранён`             -> tagged template with values
 *   tr(CAT_RU[id])                        -> plain lookup for data-driven labels
 */
'use strict';
// current UI language. Seeded synchronously from localStorage so a returning user sees the
// right language with no flash; boot() reconciles it against settings.json (the source of truth).
window.I18N_LANG = (() => {
  try { const lang = localStorage.getItem('uiLang'); return lang === 'ru' || lang === 'zh-CN' ? lang : 'en'; } catch { return 'en'; }
})();

// locale used for date/number formatting
window.i18nLocale = () => window.I18N_LANG;

// English plural forms keyed by the Russian "many" form passed to plural(n, one, few, many)
window.EN_PLURAL = {
  'модов': ['mod', 'mods'],
  'результатов': ['result', 'results'],
  'файлов': ['file', 'files'],
  'слотов': ['slot', 'slots'],
  'файлов опознаны': ['file recognized', 'files recognized'],
  'модов из каталога': ['mod from the catalog', 'mods from the catalog'],
  'своих модов': ['mod of your own', 'mods of your own'],
  'модов не получится передать': ['mod cannot be shared', 'mods cannot be shared'],
  'файлов склеены': ['file merged', 'files merged'],
  'косметик': ['cosmetic', 'cosmetics'],
  'из них — копии уже установленных модов': ['of them is a copy of a mod you already have', 'of them are copies of mods you already have'],
  'вариантов': ['option', 'options'],
  'героев': ['hero', 'heroes'],
  'наборов': ['set', 'sets'],
  'деталей': ['piece', 'pieces'],
  'видов': ['look', 'looks'],
  'предметов': ['item', 'items'],
  'образов': ['look', 'looks'],
};

const EN = {
  // ---------- category names (CAT_RU) ----------
  'Герои': 'Heroes', 'Эффекты предметов': 'Item effects', 'Предметы героев': 'Hero items',
  'Фоны меню': 'Menu backgrounds', 'Курсоры': 'Cursors', 'Мега-килл': 'Mega-kill', 'Шейдеры': 'Shaders',
  'Курьеры': 'Couriers', 'Ландшафты': 'Terrains', 'Крипы': 'Creeps', 'Деревья': 'Trees', 'Река': 'River',
  'Паки эффектов': 'Effect packs', 'Эмблемы': 'Emblems', 'Денай крипов': 'Creep deny',
  'Музыка': 'Music', 'Звуки героев': 'Hero sounds', 'Звуки': 'Sounds', 'Дальние атаки': 'Ranged attacks',
  'Разное': 'Other', 'Ранги': 'Ranks', 'Иконки предметов': 'Item icons', 'Иконки героев': 'Hero icons', 'Нейтральные крипы': 'Neutral creeps', 'Экраны Versus': 'Versus screens',
  'Анонсеры': 'Announcers', 'Варды': 'Wards', 'Пьедесталы': 'Pedestals', 'Части': 'Parts',
  'Эффекты героев': 'Hero FX', 'Пинги': 'Pings', 'Паки': 'Packs', 'Оптимизация': 'Optimization',
  'Торментор': 'Tormentor', 'Древние': 'Ancients', 'Рошан': 'Roshan',
  'Башни': 'Towers', 'Шрифты': 'Fonts', 'Сайты': 'Sites', 'Гайды': 'Guides', 'Новости': 'News',
  'Импортированный': 'Imported',

  // ---------- rail sections ----------
  'Мир': 'World', 'Эффекты': 'Effects', 'Интерфейс': 'Interface', 'Звук': 'Audio', 'Прочее': 'Other',

  // ---------- sort labels ----------
  'По умолчанию': 'Default', 'Сначала новые': 'Newest first', 'Сначала популярные': 'Most downloaded first', 'Скачиваний: {0}': 'Downloads: {0}',
  'По имени А-Я': 'Name A-Z', 'По имени Я-А': 'Name Z-A',

  // ---------- group / link labels ----------
  'Все предметы': 'All items', 'Все крипы': 'All creeps',
  'Вид': 'View', 'Сеткой героев': 'Hero grid', 'Все моды списком': 'All mods as a list',
  'Все башни': 'All towers', 'Все типы': 'All types', 'Все группы': 'All groups',
  'Все категории': 'All categories', 'Все слоты': 'All slots', 'Все авторы': 'All authors',
  'Герой: {0}': 'Hero: {0}', 'Слот: {0}': 'Slot: {0}', 'Сбросить всё': 'Clear all', 'Убрать фильтр: {0}': 'Remove filter: {0}', 'Поиск': 'Search',

  // ---------- tags: what a mod changes, and which slot an item goes in ----------
  // The catalog ships these in English; these are our own words for them. 'Эффекты' and
  // 'Звуки' are already above as category names, with the same English.
  'Иконки': 'Icons', 'Аниме': 'Anime', '18+': '18+',
  // the 18+ question and its switch (core/adult.ts)
  'Моды 18+': '18+ mods',
  'Показывать моды 18+?': 'Show 18+ mods?',
  'Спрашиваем один раз, ответ можно поменять в настройках': 'Asked once. You can change the answer in Settings',
  'В каталоге {0} для взрослых: откровенные модели героев. Пока ты не ответишь, их не видно ни в каталоге, ни в поиске.': 'The catalog has {0} for adults: explicit hero models. Until you answer, they are hidden from the catalog and the search.',
  'Уже установленные моды это не трогает.': 'Mods you already installed stay as they are.',
  'Не показывать': 'Do not show',
  'Мне есть 18, показывать': 'I am 18 or older, show them',
  '{0} с откровенными моделями героев. Включая, ты подтверждаешь, что тебе есть 18 лет.': '{0} with explicit hero models. Turning this on, you confirm you are 18 or older.',
  'Включая, ты подтверждаешь, что тебе есть 18 лет.': 'Turning this on, you confirm you are 18 or older.',
  'Видео': 'Video', 'Картинка': 'Image', 'Плохое качество': 'Poor quality',
  'Мета': 'Meta', 'Статистика': 'Stats', 'Развлечения': 'Fun', 'Исходный код': 'Source code',
  'Оружие': 'Weapon', 'Наплечники': 'Shoulders', 'Голова': 'Head', 'Руки': 'Arms',
  'Броня': 'Armor', 'Спина': 'Back', 'Ездовое': 'Mount', 'Щит': 'Shield',
  'Тотем': 'Totem', 'Волосы': 'Hair',
  'Избранное': 'Favorites',
  'В избранное': 'Add to favorites',
  'Убрать из избранного': 'Remove from favorites',
  'Здесь пусто — жми на сердечко у мода в каталоге': 'Nothing here yet — tap the heart on a mod in the catalog',
  'Превью': 'Preview', 'Источник': 'Source', 'Автор': 'Author', 'Баг': 'Bug', 'Гайд': 'Guide',
  // who made a mod, in the mod window (core/credits.ts)
  'моддер': 'modder', 'отправитель': 'sender',
  'Автор: {0}': 'Author: {0}', 'Моддер: {0}': 'Modder: {0}', 'Отправитель: {0}': 'Sender: {0}',

  // ---------- nav / chrome (index.html static) ----------
  'Каталог': 'Catalog', 'Библиотека': 'Library', 'Пресеты': 'Presets',
  'Инструменты': 'Tools', 'Настройки': 'Settings', 'Основное': 'General', 'Игра': 'Game', 'Загрузки': 'Downloads', 'Разделы настроек': 'Settings sections',

  // ---------- safe mode (status bar switch) ----------
  'Безопасно:': 'Safe:',
  'Безопасный режим: моды из патча (эффекты, косметика) скрыты и не работают. Выключи, чтобы их включить — приложение впишет свою папку в файлы игры.':
    'Safe mode: patch-only mods (effects, cosmetics) are hidden and inactive. Turn it off to enable them — the app will register its folder in the game files.',
  // the dialog that asks before the app is let into the game's files (renderer/ui/dialog.ts)
  'Выключить безопасный режим': 'Turn safe mode off',
  'Оставить безопасный режим': 'Keep safe mode',
  'Сейчас': 'Now',
  'После': 'After',
  'Безопасный режим': 'Safe mode',
  'Приложение кладёт свои .vpk в папку, которую Dota и так читает. Файлы игры оно не открывает и не меняет.':
    'The app drops its .vpk files into a folder Dota already reads. It leaves the game\'s own files alone.',
  'Приложение начнёт менять файлы игры': 'The app starts changing game files',
  'Оно впишет свою папку с модами в два файла Dota:': 'It writes its mods folder into two of Dota\'s files:',
  '+ строка с папкой модов': '+ a line naming the mods folder',
  '+ подпись изменённого файла': '+ a signature for the file above',
  'Оригиналы приложение сохраняет до первой правки. Вернёшь безопасный режим, и они встанут на место байт в байт, без следов.':
    'The app saves a copy of each before the first edit. Switch safe mode back on and both return byte for byte, with nothing left behind.',
  'Дота стирает эту правку каждым обновлением. Приложение впишет её заново само, пока безопасный режим выключен.':
    'Dota wipes the edit with every update. The app writes it back on its own for as long as safe mode is off.',
  'Взамен заработают моды с эффектами, а в каталоге откроются виды для стандартных предметов: погода, ландшафт, курьеры, варды и ещё десяток слотов. Стандартный предмет начинает выглядеть как любой другой из игры, и видно это только тебе.':
    'In return, mods with effects start working, and the catalog opens looks for the default items every account has: weather, terrain, couriers, wards and a dozen more slots. Your default item is drawn as any other item in the game, and only you see it.',
  'Правку файлов игры в моддинге Dota считают небезопасной. За 8+ лет мы не знаем ни одного бана за это. Гарантий всё равно не даём.':
    'Dota modders count editing game files as unsafe. In 8+ years we know of no ban for it. We still give no guarantees.',
  'Безопасный режим выключен — эффекты и косметика доступны': 'Safe mode off — effects and cosmetics are available',
  'Безопасный режим включён, файлы игры восстановлены. Эффекты и косметика ждут, пока не выключишь его снова.':
    'Safe mode on, game files restored. Effects and cosmetics wait until you turn it off again.',

  // ---------- the beta channel (settings, for the accounts the signed list names) ----------
  'Бета-версии': 'Beta builds',
  'Твой аккаунт в списке тестеров: приложение будет обновляться до сборок, которых ещё нет у остальных. Выйдешь из Discord, и оно вернётся на обычные.':
    'Your account is on the testers list: the app will update to builds nobody else has yet. Sign out of Discord and it goes back to the ordinary ones.',
  'Бета-версии включены': 'Beta builds on',
  'Бета-версии выключены': 'Beta builds off',

  // ---------- the item builder's look on everybody (crates/mm-core/src/item_builder/item_builder_everyone.rs) ----------
  'Мой вид на всех, кто играет этим героем': 'My look on everyone playing that hero', 'По проценту побед': 'By win rate', 'По атрибутам, лучшие первыми': 'By attribute, best first', 'Чаще всего берут': 'Most picked', 'Сетки героев': 'Hero grids', 'Сетки появятся в выборе героя рядом с твоими, твои остаются как были. Цифры берутся с OpenDota по всем рангам за последние дни.': 'The grids show up in hero selection next to yours, and yours stay as they are. The numbers come from OpenDota, all ranks, the last few days.', 'Не нашёл аккаунт Steam, в который заходила Dota 2.': 'Found no Steam account that has played Dota 2.', 'Цифры от {0}.': 'Numbers from {0}.', 'Записать во все аккаунты': 'Write into all accounts', 'Для тех, кто переключает аккаунты Steam: сетки попадут в каждый аккаунт на этом компьютере, где запускали Dota 2 (сейчас таких {0}). Выключишь — останутся только в текущем.': 'For those who switch Steam accounts: the grids go into every account on this computer that has played Dota 2 ({0} right now). Turn it off and they stay only in the current one.',
  'Кто бы ни играл героем, которого ты собрал, союзник или враг, у тебя на экране он будет в твоих предметах, а не в своих. Видишь это только ты. Работает с выключенным безопасным режимом.':
    'Whoever plays a hero you built, ally or enemy, wears your items on your screen, not their own. Only you see this. Works with safe mode off.',

  // ---------- item schema: catalog cards, library tag, conflict banners ----------
  'Моды спорят за один предмет': 'Mods disagree about the same item',
  '. В таблицу попадёт правка того мода, что установлен последним — выключи лишний.':
    '. The table takes the change from whichever mod was installed last: turn the other one off.',
  'В gameinfo уже прописан другой патчер': 'gameinfo already lists another patcher',
  '. Два патчера в одном файле уживаются плохо — включай наш только если тем не пользуешься.':
    '. Two patchers in one file get along badly: turn ours on only if you no longer use that one.',
  'Читаем схему игры…': 'Reading the game schema…',
  'Схема игры не прочиталась — проверь путь к Dota 2 в настройках.':
    'Could not read the game schema: check the Dota 2 path in settings.',
  'Поиск…': 'Search…',
  'Ничего не найдено — сбрось фильтры': 'Nothing found — clear the filters',
  'Выбрано: {0}': 'Picked: {0}',
  'Вернули как в игре': 'Back to the game default',
  // ---- the arcana built out of the game's files (catalog/arcana/) ----
  'Аркана Террорблейда': "Terrorblade's arcana",
  'Собрать': 'Build',
  'Любой цвет': 'Any colour',
  'Как в игре': 'As in the game',
  'Розовый': 'Pink',
  'Фиолетовый': 'Purple',
  'Синий': 'Blue',
  'Бирюзовый': 'Teal',
  'Зелёный': 'Green',
  'Золотой': 'Gold',
  'Белый': 'White',
  'Террорблейд': 'Terrorblade',
  'Течис': 'Techies',
  'Аркана Течиса': "Techies' arcana", 'Крылья Террорблейда': "Terrorblade's wings", 'Косы Террорблейда': "Terrorblade's scythes", 'Гребень Разора': "Razor's crest", 'Разор': 'Razor', 'эффекты в цвете самоцвета': 'effects in a gem colour', 'Перекрашивает эффекты предмета, когда он надет: твой собственный или выбранный в конструкторе предметов. Сам предмет не даёт.': 'Recolours the item’s effects while the hero wears it, your own or one picked in the item builder. It does not give you the item.',
  'Призматические самоцветы': 'Prismatic gems',
  'Башни из игры': 'Towers from the game',
  'Деревья из игры': 'Trees from the game',
  'Своя для каждой стороны · из файлов игры': "One per side · from the game's files",
  'Radiant и Dire': 'Radiant and Dire',
  'Изменить вид': 'Change the look',
  'Собрано и стоит в «Моих модах»': 'Built and in My mods',
  'Убрано': 'Removed',
  'Модели башен и их обломков берутся из предметов игры. Эффекты, которые предмет создаёт сам, и его звуки в файл не входят.':
    "The tower and rubble models come from the game's items. Effects the item makes itself and its sounds do not go in the file.",
  'Меняются деревья, которые можно срубить. Деревья-декорации по краям карты встроены в саму карту и остаются как были.':
    'This changes the trees you can cut down. The decorative trees at the edges of the map are built into the map itself and stay as they were.',
  'Свой цвет': 'Own colour',
  'аркана из файлов игры': 'arcana from the game files',
  'стоит': 'installed',
  'стоит только цвет': 'colour only, installed',
  'Аркана уже куплена? Только цвет': 'Own the arcana? Colour only',
  'Поставить аркану целиком': 'Install the whole arcana',
  'Собирается из файлов твоей игры: модель, эффекты и иконки. Звуков и эффекта убийства арканы нет, их даёт сам предмет. После обновления Доты соберётся заново сам.':
    "Built from your game's files: the model, effects and icons. No arcana sounds or kill effect: those come with the item itself. Rebuilt on its own after a Dota update.",
  'Только цвет: перекрашивает аркану, которая у тебя уже есть. Модель и свечение даёт сама игра.':
    'Colour only: recolours the arcana you already own. The game brings the model and the glow.',
  'Аркана собрана и стоит в «Моих модах»': 'The arcana is built and in My mods',
  'Цвет арканы стоит в «Моих модах»': "The arcana's colour is in My mods",
  'Аркана убрана': 'Arcana removed',
  'Собираю…': 'Building…',
  'Установлено': 'Installed',
  'Перекрасить': 'Recolour',
  'На один слот — только один активный вид': 'One slot, one active look at a time',
  'эффекты': 'effects',
  'нужны правки': 'needs the patch',
  'Мод меняет схему предметов: его эффекты и иконки собраны в общую таблицу':
    'This mod changes the item schema: its effects and icons are built into the shared table',
  'Мод меняет схему предметов. Без правок схемы встанет только модель — эффекты и иконки работать не будут.':
    'This mod changes the item schema. Without the patch only the model installs: effects and icons will not work.',
  'перекрыт': 'overruled', 'файлов: {0}': 'files: {0}', 'Загружать раньше него': 'Load before it', 'Какие файлы': 'Which files', 'Кто перекрывает «{0}»': 'What overrules “{0}”', 'Игра берёт файл у мода, который загружается раньше. Остальные копии этого файла она не видит.': 'The game takes each file from the mod that loads earlier and ignores the other copies.',
  'Файлов перекрыто: {0} — {1}. Побеждает мод, который загружается раньше; порядок меняется правой кнопкой.':
    'Files overruled: {0} — {1}. The mod that loads earlier supplies them; right-click to change the order.',
  'Косметика': 'Cosmetics',
  'Моды': 'Mods',
  'Менеджер модов': 'Mod Manager',
  'вид для стандартного предмета': 'a look for a default item',
  'Предметы': 'Items',
  'Стандартный': 'Default',
  'Надето': 'Equipped',
  'Надетые': 'Equipped',
  'Надето: {0}': 'Equipped: {0}',
  'Надеть': 'Equip',
  'Надеваю…': 'Equipping…',
  'Сохранить эффекты': 'Save effects', 'Есть баги': 'Has bugs', 'Сломана': 'Broken', 'Не проверено': 'Not checked', 'Сохранить стиль': 'Save style', 'Стиль': 'Style', 'стиль {0}': 'style {0}',
  'Вернуть стандартный': 'Back to default',
  'Можно выбрать несколько. Иней и Снег держатся не на всех моделях.':
    'You can pick several. Frostbloom and Snow do not hold on every model.',
  'Наборы': 'Sets',
  '{0} из {1}': '{0} of {1}',
  '{0} из {1} {2}': '{0} of {1} {2}',
  'Надеть весь набор': 'Equip the whole set',
  'старая карта': 'old map',
  'до патча': 'pre-patch', '. Мод {0} перенесён на новый интерфейс игры: разметка теперь игровая, стили и картинки мода на месте': ". {0} was carried over to the game's new interface: the layout is now the game's, the mod's styles and pictures stay", '. Моды {0} перенесены на новый интерфейс игры: разметка теперь игровая, стили и картинки модов на месте': ". {0} were carried over to the game's new interface: the layout is now the game's, the mods' styles and pictures stay", 'Dota обновилась. HUD перенесён на новый интерфейс игры: {0}': "Dota updated. HUD carried over to the game's new interface: {0}",
  'новая версия': 'new version',
  'Автор выложил новую версию мода. Обнови его правой кнопкой: файл скачается заново, а место в порядке загрузки и включённость останутся.': 'The author has published a new version of this mod. Update it from the right-click menu: the file is downloaded again, and its place in the load order and its switch stay as they are.',
  'Обновить до новой версии': 'Update to the new version',
  '«{0}» обновлён': '«{0}» updated',
  'Обновить все': 'Update all',
  'Вышла новая версия мода': 'A new version of a mod is out',
  'Вышли новые версии модов': 'New versions of mods are out',
  '. Место в порядке загрузки и включённость останутся как есть.': '. The load order and the switches stay as they are.',
  'Убрать метку «до патча»': 'Remove the pre-patch mark',
  'Dota{0} поменяла файлы, которые подменяет этот мод: {1}. Мод возвращает их старые версии, и если в игре что-то выглядит не так, начни с него. Автору пора пересобрать мод.':
    'Dota{0} changed files this mod replaces: {1}. The mod puts their old versions back, so if something in the game looks off, start with it. Its author needs to rebuild it.',
  'Dota{0} убрала файлы, которые подменяет этот мод: {1}. Эта часть мода больше ни на что не действует.':
    'Dota{0} removed files this mod replaces: {1}. That part of the mod no longer does anything.',
  '. Патч поменял файлы, которые подменяет мод {0}. Он помечен «до патча»: если в игре что-то выглядит не так, начни с него.':
    '. The patch changed files that {0} replaces. It is marked pre-patch: if something in the game looks off, start with it.',
  '. Патч поменял файлы, которые подменяют моды {0}. Они помечены «до патча»: если в игре что-то выглядит не так, начни с них.':
    '. The patch changed files that {0} replace. They are marked pre-patch: if something in the game looks off, start with them.',
  'Ландшафт собран под карту старше той, что сейчас в игре. С ним могут пропасть деревья, упасть FPS и заблокироваться поиск матча, пока автор его не обновит.':
    'This terrain was built for an older map than the one in the game. Until its author updates it, it can remove trees, cost frames and get matchmaking refused.',
  'Выключено: {0}. Игра обновила карту, а этот ландшафт собран под прежнюю: с ним пропадают деревья и может не работать поиск матча.':
    'Switched off: {0}. The game updated its map, and this terrain was built for the old one: with it the trees go missing and matchmaking may refuse you.',
  'Ничего не найдено. Очисти поиск': 'Nothing found. Clear the search',
  'Изменено {0} из {1}': 'Changed {0} of {1}',
  'Надето {0} из {1} {2}': 'Equipped {0} of {1} {2}',
  'Набор надевается без эффектов и занимает только свои слоты. Чтобы добавить эффект или сменить стиль одной детали, открой её.':
    'A set goes on without effects and takes its own slots only. To add an effect or change the style of one piece, open it.',
  'Эффект добавляется к предмету: сначала выбери его выше.': 'An effect goes on an item: choose one above first.',
  'Конструктор предметов': 'Item builder', 'Арканы в конструкторе': 'Arcanas in the item builder', 'Идеи 3D-просмотра и сборки файлами': 'Ideas behind the 3D preview and file builds',
  'конструктор предметов': 'item builder',
  'Без эффектов': 'No effects',
  'Выбрать всю косметику': 'Select every look',
  'Вернуть все слоты к тому, что даёт игра': 'Put every slot back to what the game gives',
  'Косметика выключена — слоты снова как в игре': 'Cosmetics off — the slots are the game’s own again',

  'Вид подставляется в схему предметов игры — стандартный предмет просто рисуется как выбранный. Файлы модов это не трогает, и видно только тебе.':
    'A look is spliced into the game’s item schema — it touches no mod files, and only you can see it.',
  'Стандартный предмет героя сохранит свои id, name и prefab=default_item. Остальная часть блока берётся у выбранного предмета, а выбранный эффект добавляется в visuals.':
    'The hero’s stock item keeps its own id, name and prefab=default_item. The rest of the block comes from the chosen item, and the chosen effect is added to visuals.',
  '…и ещё {0} — уточни запрос': '…and {0} more — narrow the search',
  // cosmetic slot labels
  'Погода': 'Weather', 'Ландшафт': 'Terrain', 'Интерфейс игры': 'Game HUD',
  'Экран загрузки': 'Loading screen', 'Экран противостояния': 'Versus screen',
  'Курьер': 'Courier', 'Крипы Света': 'Radiant creeps',
  'Крипы Тьмы': 'Dire creeps', 'Осадные Света': 'Radiant siege creeps',
  'Осадные Тьмы': 'Dire siege creeps', 'Башни Света': 'Radiant towers',
  'Башни Тьмы': 'Dire towers', 'Комментатор': 'Announcer',
  'Серия убийств': 'Kill streak', 'Баннер мультикилла': 'Multikill banner', 'Известная проблема': 'Known issue',
  'Поиск модов…': 'Search mods…', 'Очистить': 'Clear', 'Показать в папке': 'Show in folder', 'Свернуть': 'Minimize',
  'Развернуть': 'Maximize', 'Закрыть': 'Close', 'Поиск Dota 2…': 'Looking for Dota 2…',
  'Папка модов': 'Mods folder', 'Играть': 'Play',
  'Сменить цвета': 'Change the colours',
  // ---------- install list ----------
  'Список установки': 'Install list',
  'Добавить в список': 'Add to the install list',
  'В списке установки': 'In the install list',
  'Установить всё ({0})': 'Install all ({0})',
  'Найти в списке…': 'Find in the list…',
  '«{0}» уже в списке установки. Поставить сейчас? Из списка он пропадёт.':
    '«{0}» is already in the install list. Install it now? It will leave the list.',
  'Пусто. Жми плюс на карточке мода, чтобы собрать список.':
    'Empty. Press the plus on a mod to start a list.',
  'Список: установлено {0}{1}{2}': 'List: {0} installed{1}{2}',
  ', пропущено {0}': ', {0} skipped',
  'Открыть папку, куда ставятся моды': 'Open the folder the mods are installed into',
  'Включить/выключить все моды сразу (для запуска ванильной игры)':
    'Turn all mods on/off at once (to launch the vanilla game)',
  'Запустить Dota 2 через Steam с твоими параметрами запуска':
    'Launch Dota 2 through Steam with your launch options',
  'Моды:': 'Mods:', 'вкл': 'on', 'выкл': 'off',

  // ---------- panel grips ----------
  'Потяни, чтобы изменить высоту · двойной клик сбрасывает': 'Drag to resize · double-click to reset',
  'Потяни, чтобы изменить ширину · двойной клик сбрасывает': 'Drag to resize · double-click to reset',
  'Свернуть верхнюю панель': 'Fold the top bar',
  'Развернуть верхнюю панель': 'Unfold the top bar',
  'Скрыть нижнюю панель': 'Hide the bottom bar',
  'Показать нижнюю панель': 'Show the bottom bar',
  'Скрыть категории': 'Hide the categories',
  'Показать категории': 'Show the categories',

  // ---------- dialogs / common ----------
  'Удалить': 'Delete', 'Отмена': 'Cancel', 'ОК': 'OK', 'Готово': 'Done',
  'Пауза': 'Pause', 'Громкость': 'Sound', 'На весь экран': 'Fullscreen',
  'мод': 'mod',

  // ---------- launch + master switch (app.js) ----------
  'Сначала укажи путь к Dota 2 в настройках': 'Set the Dota 2 path in Settings first',
  'Запуск Dota 2 без модов…': 'Launching Dota 2 without mods…',
  'Запуск Dota 2 с модами…': 'Launching Dota 2 with mods…', 'Загрузки Steam': 'Steam downloads',
  'Моды включены': 'Mods enabled',
  'Моды выключены — игра запустится ванильной': 'Mods disabled — the game will launch vanilla',

  // ---------- catalog ----------
  'Загрузка': 'Loading',
  'Загрузка каталога…': 'Loading catalog…',
  'Не удалось загрузить каталог: {0}': 'Could not load the catalog: {0}',
  'Повторить': 'Retry',
  'Недавно добавленные': 'Recently added', 'Показать все {0}': 'Show all {0}',
  'Категории': 'Categories',
  'Поиск:': 'Search:',
  'Ничего не найдено': 'Nothing found',
  'Установленные': 'Installed',
  'Смотреть превью': 'Watch preview',
  'Установлен': 'Installed',
  // the first look of a mod has no name of its own in the catalog
  'Обычный': 'Default',
  'Пак': 'Pack',
  'Свой': 'Custom',
  'Ссылка': 'Link',

  // ---------- mod modal ----------
  'Смотреть превью ': 'Watch preview ',
  '· свой пак': '· custom pack',
  'не найден в каталоге': 'not in the catalog',
  ' · установлен': ' · installed',
  'Вернуть': 'Restore', 'Убрать': 'Remove',
  'Название своего пака…': 'Custom pack name…',
  'Сохранить пак': 'Save pack',
  'Удалить пак': 'Delete pack',
  'Установить пак ({0})': 'Install pack ({0})',
  'Установка…': 'Installing…', 'Установить': 'Install',
  'Открыть ссылку': 'Open link',
  'Шрифт ставится в файлы игры (game\\dota\\panorama\\fonts) — параметр запуска не нужен. Оригиналы сохраняются автоматически.':
    'The font is installed into the game files (game\\dota\\panorama\\fonts) — no launch option needed. Originals are backed up automatically.',
  'Введи название пака': 'Enter a pack name',
  'В паке не осталось модов': 'No mods left in the pack',
  'Пак «{0}» сохранён — он появился в категории Паки': 'Pack «{0}» saved — it appears in the Packs category',
  'Удалить пак «{0}»?': 'Delete pack «{0}»?',
  'Удалить «{0}»?': 'Delete «{0}»?',
  '{0} удалён': '{0} removed', '{0} включён': '{0} is on', 'Открыть «Мои моды»': 'Open My mods', 'Мод установлен, но выключен в «Моих модах»: в игре его нет.': 'The mod is installed but switched off in My mods, so the game does not have it.', 'Часть его файлов игра берёт из другого мода: {0}. Побеждает тот, что выше в «Моих модах»: подними этот мод над ним.': 'The game takes some of its files from another mod: {0}. The one higher in My mods wins, so move this mod above it.', 'Эффекты и иконки этого мода появятся, когда включена таблица предметов: в игре сейчас стоит только модель.': 'This mod’s effects and icons appear once the item table is on. Right now the game has only its model.', 'Dota обновилась и поменяла файлы, которые подменяет этот мод. Если в игре он выглядит не так, автору пора его пересобрать.': 'A Dota update changed files this mod replaces. If it looks wrong in the game, its author needs to rebuild it.',

  // ---------- install ----------
  ' (и ещё {0})': ' (and {0} more)',
  '{0} установлен': '{0} installed',
  '{0} установлен — «{1}» выключен: курсор в игре может быть только один':
    '{0} installed — «{1}» switched off: the game can only show one cursor',
  'Пак «{0}»: установлено {1}, пропущено {2}{3}': 'Pack «{0}»: {1} installed, {2} skipped{3}',
  ', ошибок {0}': ', {0} failed',

  // ---------- library: pack rows ----------
  'Выбрать мод в паке': 'Select mod in pack',
  'Включить/выключить мод в паке': 'Enable/disable mod in pack',
  'Удалить из пака': 'Remove from pack',
  'Выбрать пак': 'Select pack',
  'Развернуть состав пака': 'Expand pack contents',
  'Пак · {0} {1}': 'Pack · {0} {1}',
  '{0} из {1} включено': '{0} of {1} enabled',
  'пусто': 'empty',
  'Включить/выключить пак целиком': 'Enable/disable whole pack',
  'Разобрать': 'Split',

  // ---------- library: normal rows ----------
  'Выбрать мод': 'Select mod',
  'всегда активен': 'always on', 'Выключено мастер-переключателем внизу справа: включится вместе с ним': 'Off by the master switch at the bottom right: it comes back on with it',
  'Включить/выключить': 'Enable/disable',
  'Курсор в игре может быть только один — этот выключит остальные':
    'The game can only show one cursor — this one switches the others off',
  'Курсор заменён — «{0}» выключен': 'Cursor replaced — «{0}» switched off',
  'Курсоры в пак не входят — они лежат не в паках, а в resource\\cursor':
    'Cursors cannot go into a pak — they live in resource\\cursor, not in a pak file',
  'Привязать к каталогу': 'Adopt into the catalog',
  'Привязать': 'Adopt',
  'Экспорт': 'Export',
  'Привязано: {0}': 'Adopted: {0}',

  // ---------- library: empty / search ----------
  'Пока ничего не установлено — загляни в Каталог': 'Nothing installed yet — check the Catalog',
  'Ничего не найдено по запросу': 'Nothing matches your search',
  'Выбери моды': 'Pick mods',
  'Нет отдельных модов для добавления': 'No standalone mods to add',
  'Выбери минимум 2 элемента': 'Pick at least 2 items',
  'Название объединённого пака:': 'Combined pack name:',
  'Название пака:': 'Pack name:',
  'напр. «Анимешный сет»': 'e.g. «Anime set»', 'Подписать': 'Label', 'Убрать подпись': 'Remove the label', 'Изменить подпись': 'Edit the label', 'Подписать: своё название видно только здесь': 'Label it: your own name shows only here', 'напр. «Пудж, красный»': 'e.g. «Pudge, the red one»', 'Своё название для «{0}». Его видно только здесь: файл в игре не переименовывается. Пустое поле вернёт прежнее.': 'Your own name for «{0}». Only the app shows it: the file in the game keeps its name. Leave the field empty to go back to the old one.',
  'Объединить': 'Combine',
  'Пак «{0}»: {1} {2}': 'Pack «{0}»: {1} {2}',
  'Пересечения файлов: {0} (победил тот, что раньше в паке)':
    'File overlaps: {0} (the earlier one in the pack wins)',

  // ---------- library: banners + toolbar ----------
  'Моды выключены': 'Mods are off',
  ' мастер-переключателем внизу справа — игра запустится ванильной. Включи, чтобы менять моды по отдельности.':
    ' with the master switch at the bottom right — the game will launch vanilla. Turn it on to manage mods individually.',
  ' как моды из каталога — привяжи, чтобы получить превью и управлять как обычными.':
    ' as catalog mods — adopt them to get previews and manage them like the rest.',
  'Привязать все': 'Adopt all',
  'Занято': 'Used',
  ' из {0} слотов. Игра не грузит больше ~99 отдельных паков — объедини моды в один, чтобы уместить больше.':
    ' of {0} slots. The game won’t load more than ~99 separate paks — combine mods into one to fit more.',
  'Поиск в библиотеке…': 'Search the library…',
  'Импорт VPK': 'Import VPK',
  'Выбрать всё': 'Select all',
  'Отметь моды галочками — объединить в пак или массово управлять':
    'Tick mods to combine them into a pack or manage in bulk',
  'Включить все': 'Enable all',
  'Выключить все': 'Disable all',
  'Внешние файлы в папке модов': 'External files in the mods folder',
  'Файлы, установленные не через менеджер': 'Files installed outside the manager',

  // ---------- bulk bar ----------
  'выбрано': 'selected',
  'Включить': 'Enable', 'Выключить': 'Disable',
  'Объединить в пак': 'Combine into pack',
  'Вытащить из пака': 'Extract from pack',
  'Сбросить выбор': 'Clear selection',
  'Удалить выбранное ({0})?': 'Delete selected ({0})?',
  'Удалено': 'Removed',
  'Выбери моды для объединения в пак': 'Pick mods to combine into a pack',
  'Далее': 'Next',
  'Вытащено из пака: {0}': 'Extracted from pack: {0}',

  // ---------- library actions (bindLibrary) ----------
  'Убрать «{0}» из пака?': 'Remove «{0}» from the pack?',
  'Пак удалён — в нём не осталось модов': 'Pack removed — it had no mods left',
  'Убрано из пака': 'Removed from the pack',
  'Добавлено в пак: {0}': 'Added to pack: {0}',
  'Разобрать пак «{0}» на отдельные моды? Каждый мод снова займёт свой слот.':
    'Disband pack «{0}» into separate mods? Each mod will take its own slot again.',
  'Разобрано на {0}: {1}': 'Split into {0}: {1}',
  'Разобрано на {0}: {1}{2}': 'Split into {0}: {1}{2}',
  'Удалить пак «{0}» со всеми модами внутри?': 'Delete pack «{0}» with all mods inside?',
  '{0} сохранён одним файлом ({1} MB)': '{0} saved as a single file ({1} MB)',
  'Привязан к каталогу: «{0}»': 'Adopted into the catalog: «{0}»',
  'Разбить «{0}» на отдельные моды по героям? Исходный файл заменится на отдельные, каждый можно будет включать и удалять по отдельности.':
    'Split «{0}» into separate mods by hero? The source file is replaced by separate ones you can toggle and remove individually.',

  // ---------- external files ----------
  'Курсор в игре': 'In-game cursor',
  'шрифт · panorama/fonts': 'font · panorama/fonts',
  'мод из каталога': 'catalog mod',
  'опознан по содержимому': 'recognized by content',
  'внешний файл': 'external file',
  'Привязать к каталогу и управлять как обычным модом': 'Adopt into the catalog and manage like a normal mod',
  'Взять файл в библиотеку — дальше как у обычного мода': 'Take the file into your library — from there it behaves like any mod',
  'Принять': 'Adopt',
  '«{0}» принят из каталога': '«{0}» adopted from the catalog',
  '«{0}» в библиотеке': '«{0}» is in your library',
  'Моды, положенные в папку мимо менеджера. «Принять» берёт файл в библиотеку — с превью, переключателем и всем остальным.':
    'Mods put in the folder without the manager. "Adopt" takes a file into your library — preview, switch and all.',
  'копия': 'copy',
  'копия «{0}»': 'copy of «{0}»',
  'Тот же файл уже стоит как «{0}» — эта копия лишняя': 'The same file is already installed as «{0}» — this copy is redundant',
  'Разбить «{0}» на отдельные моды по героям? Файл заменится на отдельные управляемые моды.':
    'Split «{0}» into separate mods by hero? The file is replaced by separate managed mods.',
  'Удалить файл {0}?': 'Delete file {0}?',

  // ---------- import ----------
  'Импортировано: {0} {1}': 'Imported: {0} {1}',
  '{0} {1} в {2} {3}': '{0} {1} into {2} {3}',
  'Импорт папки': 'Import folder',
  'Импортировать все .vpk из папки — например из распакованного пака Dota 2 Skinchanger':
    'Import every .vpk in a folder — an unpacked Dota 2 Skinchanger pack, for instance',
  'Импортировать можно .vpk файлы, .zip или папку с ними': 'You can import .vpk files, a .zip, or a folder with them',
  'Не удалось прочитать перетащенные файлы': 'Could not read the dropped files',
  'Не удалось прочитать перетащенную папку': 'Could not read the dropped folder',

  // ---------- load order ----------
  'Загружать позже': 'Load later',
  'Файл игры не совпадает с подписью Dota': "A game file does not match Dota's own signature",
  '. Пока так, клиент может не пускать в матчмейкинг — и моды тут ни при чём. Приложение не смогло восстановить оригинал само: проверь целостность файлов Dota 2 через Steam, это чинит за минуту.':
    ". While that is true the client can refuse to matchmake, and mods have nothing to do with it. The app could not restore the original itself: verify Dota 2's files through Steam, it takes a minute.",
  'и': 'and',
  'и ещё {0}': 'and {0} more', 'Обновить мод': 'Update the mod', 'В игре всё в порядке': 'It looks fine in the game', 'У автора есть новая версия: обнови мод, он встанет на то же место.': 'The author has a new version: update the mod and it keeps its place.', 'Новой версии в каталоге нет. Если в игре что-то сломалось, выключи мод и напиши автору, какие файлы поменялись.': 'The catalog has no newer version. If something broke in the game, switch the mod off and tell its author which files changed.', 'Что патч задел в «{0}»': 'What the patch changed under «{0}»', 'Dota{0} обновила файлы, которые подменяет этот мод. Мод возвращает их старые версии.': 'Dota{0} updated files this mod replaces. The mod brings back their old versions.', 'Изменены: {0}': 'Changed: {0}', 'Убраны из игры: {0}': 'Removed from the game: {0}',
  'Включено': 'Enabled', 'Выключено': 'Disabled',

  // ---------- presets ----------
  '{0} не установлено': '{0} not installed',
  'не установлен': 'not installed',
  'Пресет хранит моды и виды из игры. Применённый, он включает ровно их, а всё остальное выключает: ничего не удаляется.': 'A preset holds mods and looks from the game. Applied, it switches on exactly those and everything else off; nothing is deleted.',
  'Пресет запоминает, какие моды включены. Применение пресета включает его моды и выключает остальные. Готовым пресетом можно поделиться файлом — перетащи полученный .d2mm сюда.':
    'A preset remembers which mods are on. Applying a preset enables its mods and disables the rest. A finished preset can be shared as a file — drop a .d2mm you received here.',

  // ---------- sharing presets ----------
  'Поделиться': 'Share',
  'Сохранить пресет файлом, чтобы отправить другому': 'Save the preset as a file to send to someone',
  'Открыть .d2mm': 'Open .d2mm',
  'Поделиться пресетом «{0}»': 'Share the preset «{0}»',
  'уедут ссылками, почти не весят': 'travel as references, next to no weight',
  'нет в каталоге, поедут файлом целиком': 'not in the catalog, they travel as whole files',
  'Твой ник (необязательно)': 'Your nickname (optional)',
  'Пара слов о сборке (необязательно)': 'A few words about the build (optional)',
  'Размер файла:': 'File size:',
  'несколько КБ': 'a few KB',
  'МБ': 'MB',
  'Сохранить файл': 'Save file',
  'Пресет сохранён · {0} МБ': 'Preset saved · {0} MB',
  'В пресете нет модов': 'The preset has no mods',
  'получен': 'received',
  '{0} уже стоят': '{0} already installed',
  '{0} скачать из каталога': '{0} to download from the catalog',
  '{0} внутри файла': '{0} inside the file',
  'нечего устанавливать': 'nothing to install',
  'Не найдены ни у тебя, ни в файле:': 'Found neither here nor in the file:',
  'Пресет «{0}» добавлен — нажми «Установить»': 'Preset «{0}» added — press «Install»',
  'Установлено и применено: {0} {1}': 'Installed and applied: {0} {1}',
  'виды из игры: {0}': 'looks from the game: {0}',
  'Виды из игры в этом пресете заработают, когда выключишь безопасный режим': 'The looks from the game in this preset take effect once you turn safe mode off',
  'Не удалось прочитать файл пресета': 'Could not read the preset file',
  'Сюда можно бросить моды (.vpk, .zip, папку) или пресет .d2mm':
    'You can drop mods here (.vpk, .zip, a folder) or a .d2mm preset',
  'Обновить': 'Update',
  'Перезаписать пресет тем, что включено сейчас': 'Overwrite the preset with what is enabled right now',
  'Переименовать': 'Rename',
  'Новое название пресета': 'New preset name',
  'Пресет обновлён: {0} {1}': 'Preset updated: {0} {1}',

  // ---------- preset links ----------
  'Файл': 'File',
  'Сохранить пресет файлом — донесёт и свои моды тоже': 'Save the preset as a file — it carries your own mods too',
  'Скопировать короткую ссылку на пресет': 'Copy a short link to the preset',
  'В пресете только свои моды — ссылка их не донесёт, отправь файлом':
    'The preset holds only your own mods — a link cannot carry them, send the file',
  'Ссылка донесёт {0} из каталога; свои моды ({1}) в неё не влезут — для них нужен файл':
    'A link carries the {0} catalog mods; your own ({1}) will not fit in one — send the file for those',
  'Ссылкой не уедут: {0}{1} — их нет в каталоге. Отправь файлом, чтобы попали.':
    'A link leaves these behind: {0}{1} — they are not in the catalog. Send the file to include them.',
  'В ссылку вошли {0} {1} из каталога. Свои моды ({2}) она не несёт — отправь файлом.':
    'The link carries {0} catalog {1}. Your own mods ({2}) are not in it — send the file for those.',
  'Добавить': 'Add',

  // ---------- account ----------
  'Показывать в Discord, что ты в Mod Manager': 'Show in Discord that you are in Mod Manager', 'Считать мои скачивания': 'Count my downloads', 'Пусто': 'Empty', '3D-превью в окне мода': '3D preview in the mod window', 'Мод героя или предмета показывается на герое в 3D. Выключено — в окне мода картинка, как раньше.': 'A hero or item mod is shown on the hero in 3D. Off, the mod window shows its picture, as before.', 'Когда ставишь мод из каталога, приложение сообщает счётчику каталога его название, и больше ничего. Из этого счётчика и цифры скачиваний на карточках.': 'When you install a mod from the catalog, the app tells the catalog counter its name and nothing else. The download numbers on the cards come from that counter.',
  'Скопировано': 'Copied',
  'Войти': 'Sign in',
  'Вход нужен, чтобы подписывать свои сборки': 'Signing in puts your name on the builds you share',
  'Выйти': 'Sign out',
  'Выйти из аккаунта': 'Sign out',
  'Выйти из аккаунта «{0}»?': 'Sign out of «{0}»?',
  'Открыл Discord в браузере — подтверди вход там': 'Discord is open in your browser — confirm the sign-in there',
  'Привет, {0}': 'Hi, {0}',
  'Название пресета (напр. «Анимешный», «Минимал»)': 'Preset name (e.g. «Anime», «Minimal»)',
  'Сохранить текущее состояние': 'Save current state',
  'Пресетов пока нет': 'No presets yet',
  'Применить': 'Apply',
  'пусто (всё будет выключено)': 'empty (everything will be turned off)',
  'Введи название пресета': 'Enter a preset name',
  'Пресет «{0}» сохранён': 'Preset «{0}» saved',
  'Пресет применён': 'Preset applied',
  'Сейчас включено ровно то, что в этом пресете': 'What is on right now is exactly this preset',
  'Применён последним, но с тех пор что-то включили или выключили': 'Applied last, but something was switched on or off since',
  'Выбран': 'Selected',
  'Изменён': 'Changed',
  'Применён': 'Applied',
  'Пресет применён · доустановлено {0} {1}': 'Preset applied · installed {0} {1} it was missing',
  'Пресет применён · установлено {0} {1}': 'Preset applied · installed {0} {1}',
  'Готовые пресеты': 'Ready-made presets',
  'Аккаунт': 'Account',
  'Архив сохранён · {0} МБ': 'Archive saved · {0} MB',
  'Без названия': 'Untitled',
  'Выбери категорию': 'Pick a category',
  'Ещё стиль': 'Another style',
  'Кабинет автора': 'Author’s desk',
  'Как в каталоге': 'As the catalog shows it',
  'Категория': 'Category',
  'Название мода': 'Mod name',
  'Название стиля': 'Style name',
  'Название': 'Name',
  'Не хватает: {0}': 'Still missing: {0}',
  'Новый мод': 'New mod',
  'Описание': 'Description',
  'Для каталога нужно: {0}': 'The catalog needs: {0}', 'Латиницей, с именем героя для мода героя': 'Latin letters, with the hero’s name for a hero mod',
  'Стили': 'Styles',
  'Убрать стиль': 'Remove the style',
  'Удалить черновик «{0}»?': 'Delete the draft “{0}”?',
  'Удалить черновик': 'Delete the draft',
  'Файлы': 'Files',
  'Черновики': 'Drafts',
  'Черновиков пока нет': 'No drafts yet',
  'автор': 'author',
  'готов': 'ready',
  'не хватает: {0}': 'missing: {0}',
  'стилей: {0}': 'styles: {0}',
  'Своих модов нет на этом компьютере, из каталога их не вернуть: {0}': 'Your own mods are not on this computer, and the catalog cannot bring them back: {0}',
  'Удалить пресет «{0}»?': 'Delete preset «{0}»?',

  // ---------- tools ----------
  // the one-time offer on first run (renderer/ui/dialog.ts, toolchainDialog)
  'Скачать Source 2 Viewer?': 'Download Source 2 Viewer?',
  // the window asking for support (ui/support.ts)
  'Нравится Mod Manager?': 'Enjoying Mod Manager?',
  'Две просьбы. Обе бесплатные и занимают минуту.': 'Two requests. Both are free and take a minute.',
  'Поставь звезду на GitHub': 'Star us on GitHub',
  'Звёзды видят разработчики. По ним они находят проект и приходят добавлять функции, чинить ошибки и улучшать приложение.': 'Developers notice stars. That is how they find the project and come to add features, fix bugs and improve the app.',
  'Поставить звезду': 'Star on GitHub',
  'Расскажи о нас': 'Tell people about us',
  'Пост на Reddit, сообщение в Discord, комментарий под видео про моды: так приложение находят новые люди.': 'A Reddit post, a Discord message, a comment under a modding video: that is how new people find the app.',
  'Скопировать ссылку': 'Copy link',
  'Ссылка скопирована': 'Link copied',
  'Напомнить позже': 'Remind me later',
  'Уже сделано': 'Already done',
  'Как поддержать проект': 'How to support the project',
  'Открытая программа (MIT) от ValveResourceFormat, не наша': 'An open-source program (MIT) by ValveResourceFormat, not ours',
  'Дота хранит почти всё в сжатых форматах Source 2. Простую половину приложение читает само, а остальное разбирает эта программа.':
    'Dota keeps almost everything it draws in compiled Source 2 formats. The app reads the easy half itself; this program reads the rest.',
  'Превью твоих модов': 'Pictures of your own mods',
  ' — без неё их не видно вовсе': ' — without it there are none at all',
  'Иконки предметов, которые игра хранит сжатыми': 'The item icons the game stores compressed',
  ' — остальные приложение достаёт из игры само': ' — the app takes the rest out of the game on its own',
  '48 МБ, качается один раз в папку приложения. Удалить можно когда угодно в настройках, ничего сломано не будет.':
    '48 MB, downloaded once into the app\'s own folder. Remove it whenever you like in Settings; nothing breaks.',
  'Не сейчас': 'Not now',
  'Source 2 Viewer установлен — превью модов заработают': 'Source 2 Viewer installed — mod pictures will work now',
  'Не удалось скачать: {0}. Попробовать снова можно в настройках.':
    'Could not download it: {0}. Settings has the retry.',
  'Запустить': 'Run', 'Папка': 'Folder', 'Скачать': 'Download', 'Открыть сайт': 'Open site',
  'Скачивание…': 'Downloading…', '{0} готов': '{0} ready',
  'Открыть': 'Open', 'Исходники': 'Source code', 'Небезопасно': 'Not safe',

  // ---------- help ----------
  'Помощь': 'Help', 'Вики': 'Wiki',

  // ---------- my mods ----------
  'Мои моды': 'My mods',

  // ---------- no game found ----------
  'Dota 2 не найдена': 'Dota 2 not found',
  ' — моды ставить некуда. Проверь, что игра установлена, или укажи её папку вручную.':
    ' — there is nowhere to install mods. Check that the game is installed, or point at its folder yourself.',
  'Искать снова': 'Search again',
  'Указать папку': 'Choose the folder',
  'Dota 2 найдена — можно ставить моды': 'Dota 2 found — you can install mods now',
  'Не нашёл автоматически — укажи папку вручную': 'No luck automatically — point at the folder yourself',

  // ---------- presets: sharing ----------
  'Скопировать': 'Copy',
  'Сохранить файлом…': 'Save as a file…',
  'Скопировать картинку': 'Copy the picture',
  'Обложки модов и QR-код на ту же ссылку. Вставь в Discord или на стрим.': 'Covers of the mods and a QR code of the same link. Paste it into Discord or a stream.',
  'Не получилось скопировать картинку': 'Could not copy the picture',
  'Наведи камеру телефона': 'Point a phone camera here',
  'Обновить по текущему состоянию': 'Update from what is on now',
  'Открывается в менеджере и ставит моды из каталога.': 'Opens in the manager and installs the mods from the catalog.',
  'В пресете только свои моды — ссылка их не донесёт.': 'This preset holds only mods of your own, and a link cannot carry those.',
  'Донесёт {0} из каталога. Свои моды ({1}) в неё не влезут — для них файл.':
    'Carries {0} from the catalog. Mods of your own ({1}) do not fit in a link — use the file for those.',
  'Донесёт и те моды, которых нет в каталоге. Дальше выберешь, что положить внутрь.':
    'Carries the mods the catalog does not have. You pick what goes inside on the next step.',
  'Пресет запоминает, какие моды включены: применил — эти включились, остальные выключились. Готовым можно поделиться ссылкой или файлом, а полученный .d2mm достаточно перетащить сюда.':
    'A preset remembers which mods are on: apply it and those switch on while the rest switch off. Share a finished one as a link or a file, and drop a .d2mm you were sent anywhere in this window.',
  'Поиск среди своих модов…': 'Search your mods…',
  'Моды, положенные в папку мимо менеджера. «Принять» берёт файл к себе — с превью, переключателем и всем остальным.':
    'Mods dropped into the folder without the manager. “Take it” adopts the file — preview, switch and all.',
  'Взять файл к себе — дальше как у обычного мода': 'Adopt the file: from then on it behaves like any other mod',
  '«{0}» принят': '«{0}» adopted',
  'Сайт программы': 'Website',
  'Что внутри': 'What is in it',
  'Перетащи, чтобы изменить порядок загрузки': 'Drag to change the load order',
  'Файл в папке модов': 'The file in your mods folder',
  'Загружать раньше': 'Load earlier',
  'Сохранить одним файлом': 'Save as one file',
  'Распаковать в папку': 'Unpack into a folder',
  'Опубликовать в каталог': 'Publish to the catalog',
  'Открыть заявку на GitHub': 'Open the submission on GitHub',
  'Все моды автора': 'All mods by this author',
  'В каталоге нет модов этого автора': 'The catalog has no mods by this author',
  '«{0}»: распакован, файлов — {1} ({2} MB)': '“{0}” unpacked: {1} files ({2} MB)',
  'Сохранить курсор архивом': 'Save the cursor as an archive',
  'Разобрать по героям': 'Split by hero',
  'Разбить на отдельные моды по героям': 'Split into one mod per hero',
  'Разобрать на отдельные моды': 'Split into separate mods',
  'Добавить моды в пак': 'Add mods to the pack',
  'Собираю «{0}» в один файл…': 'Building «{0}» into one file…',
  'Курсор ставится в game\\dota\\resource\\cursor — параметр запуска не нужен. Оригиналы сохраняются автоматически. Включать и выключать его можно в «Моих модах», но активным может быть только один курсор: новый выключит предыдущий.':
    'The cursor is installed into game\\dota\\resource\\cursor — no launch option needed. Originals are backed up automatically. You can switch it on and off in My mods, but only one cursor can be active: a new one turns the previous one off.',
  'Этот вид сейчас стоит в слоте «{0}». Убрать — вернуть то, что даёт игра; включить обратно можно в «Моих модах».':
    'This look currently fills the «{0}» slot. Removing it puts back what the game gives; you can switch it on again in My mods.',
  'На один слот — только один вид: этот заменит «{0}». Прошлый выбор останется в «Моих модах» выключенным.':
    'One slot, one active look: this one replaces «{0}». The previous pick stays in My mods, switched off.',

  // ---------- settings ----------
  'В самом Discord для этого включено «Отображать текущую активность как статус».':
    'Discord itself needs “Display current activity as a status message” switched on.',
  'Скачанные архивы, чтобы не качать повторно. Удаление ничего не сломает.':
    'Downloaded archives, kept so nothing is fetched twice. Deleting them breaks nothing.',
  'Путь к игре, список модов и последние записи журнала в одном файле. Пришли его, если что-то не работает.':
    'The game path, the list of mods and the last log entries in one file. Send it when something is wrong.',

  // ---------- library: where the mods went ----------
  'Dota сейчас берёт файлы из папки dota_{0}': 'Dota is reading dota_{0} right now',
  ', а моды ставятся в dota_{0}. Закрой Dota и перезапусти менеджер — он переключит игру сам.':
    ', while mods are installed into dota_{0}. Close Dota and restart the manager: it switches the game over itself.',
  'В папке dota_{0} лежат {1} {2}': 'The dota_{0} folder holds {1} {2}',
  ', которые игра не видит.': ' the game cannot see.',
  // one map archive, so a terrain replaces whatever is already there
  'В папке карт лежит мод Minify. Ландшафт займёт тот же файл и заменит его — Dota читает только один. Продолжить?':
    'There is a Minify map mod in the maps folder. A terrain takes the same file and replaces it, because Dota reads only one. Continue?',
  'В папке карт уже лежит ландшафт, поставленный не через приложение. Он будет заменён — Dota читает только один файл карт. Продолжить?':
    'A terrain installed outside this app is already in the maps folder. It will be replaced, because Dota reads only one map archive. Continue?',
  'Заменить': 'Replace',
  // a launch option that overrules everything the app sets
  'Steam запускает Minify перед Dota': 'Steam runs Minify before Dota',
  ': в параметрах запуска стоит его команда prelaunch. Это его настройка «Run patches upon launch», включённая по умолчанию с версии 1.14rc7 — игра стартует после того, как патч отработает. Если Dota перестала запускаться, выключи эту галочку в настройках Minify.':
    ': its prelaunch command is in the launch options. That is Minify\'s own "Run patches upon launch", on by default since v1.14rc7 — the game starts once the patch has finished. If Dota has stopped starting, turn that checkbox off in Minify\'s settings.',
  'В параметрах запуска Dota стоит -language {0}': 'Dota has -language {0} in its launch options',
  ', поэтому игра читает папку dota_{0} — туда приложение моды и ставит. Уберёшь параметр, и они переедут обратно сами.':
    ', so the game reads dota_{0} and that is where the app installs. Remove the option and they move back on their own.',
  'В параметрах запуска Dota стоит -language english': "Dota's launch options have -language english",
  '. У английского нет своей папки, с ним Дота не увидит моды. Убери параметр: английские текст и голоса останутся. Steam → Dota 2 → Свойства → Параметры запуска.':
    '. English has no folder of its own, so with it Dota does not see the mods. Remove the option: the English text and voices stay. Steam → Dota 2 → Properties → Launch options.',
  'Голоса в игре будут русскими': 'The voices in the game will be Russian',
  ': у Dota скачана русская озвучка. Нужны английские - поставь в Steam английский язык игры: Dota 2 → Свойства → Язык. Моды останутся на месте.':
    ': Dota has the Russian voice downloaded. For English voices, set the game language to English in Steam: Dota 2 → Properties → Language. The mods stay where they are.',
  'В параметрах запуска стоит -language english, с ним Дота не видит моды': 'The launch options have -language english, and with it Dota does not see the mods',
  '. Такого языка у Доты нет, папку по нему она не смонтирует, а язык текста он всё равно заберёт. Убери его: Steam → Dota 2 → Свойства → Параметры запуска.':
    '. Dota has no such language, so it will mount no folder for it, and it takes the text language anyway. Remove it: Steam → Dota 2 → Properties → Launch options.',
  '. Пока он там, игра берёт язык из него и монтирует папку dota_{0}, что бы приложение ни настроило. Убери его: Steam → Dota 2 → Свойства → Параметры запуска.':
    '. While it is there the game takes its language from it and mounts dota_{0}, whatever this app sets. Remove it: Steam → Dota 2 → Properties → Launch Options.',
  // living next to Minify: which of the two the game is reading, and how to get both
  'Dota монтирует ровно одну языковую папку.': 'Dota mounts exactly one language folder.',
  'Игра читает моды Minify из dota_{0}': 'The game is reading the Minify mods in dota_{0}',
  ', а наши {0} лежат в dota_{1} и сейчас не грузятся. {2} Какую именно — решает параметр запуска Dota, и сейчас он указывает на папку Minify.':
    ', while our {0} sit in dota_{1} and are not loading. {2} Which one is decided by the Dota launch option, and right now it names the Minify folder.',
  '. Игра читает dota_{0}, куда ставятся наши моды. Minify собирает в dota_{1}, поэтому его моды сейчас не грузятся. {2}':
    '. The game reads dota_{0}, where our mods go. Minify builds into dota_{1}, so its mods are not loading. {2}',
  'Игра читает папку Minify dota_{0}, а она пуста': 'The game reads the Minify folder dota_{0}, and it is empty',
  '. Наши {0} лежат в dota_{1} и сейчас не грузятся. {2} Какую читать, решает параметр запуска Dota.':
    '. Our {0} sit in dota_{1} and are not loading. {2} Which one it reads is decided by the Dota launch option.',
  '. Наши моды ставятся в dota_{0}. {1} Какую читать, решает параметр запуска Dota.':
    '. Our mods go into dota_{0}. {1} Which one it reads is decided by the Dota launch option.',
  'Игра читает dota_{0}, а там нет ни наших модов, ни модов Minify': 'The game reads dota_{0}, and neither we nor Minify have mods there',
  '. Наши ставятся в dota_{0}, Minify собирает в dota_{1}. {2}':
    '. Ours go into dota_{0} and Minify builds into dota_{1}. {2}',
  '. Он собирает в dota_{0}, наши моды ставятся в dota_{1}. {2}':
    '. It builds into dota_{0} and our mods go into dota_{1}. {2}',
  'Рядом установлен Minify': 'Minify is installed alongside',
  '. Он собирает в dota_{0}, а {1} Папку с таким именем игра не читает — его моды сейчас не грузятся, и на наши это не влияет. В свежих версиях Minify это решено переходом на голландский.':
    '. It builds into dota_{0}, and {1} No folder by that name is read, so its mods are not loading and ours are unaffected. Newer Minify releases solved this by moving to Dutch.',
  'Minify рядом, и обе программы работают': 'Minify is here, and both are working',
  ': моды в одной папке dota_{0}, а слоты {1}, куда он пишет, мы не занимаем.':
    ': the mods share dota_{0}, and the slots it writes - {1} - are left to it.',
  'Проверка файлов Steam вернула оригиналы игры': 'Steam’s file check put the game’s own files back',
  ': {0}. Архива для установки уже нет — скачать заново?':
    ': {0}. The archive they were installed from is no longer cached — download it again?',
  'Поставить заново': 'Install again',
  '. Если он ставит моды в ту же папку, файлы будут перекрывать друг друга — ставь моды через что-то одно.':
    '. If it installs into the same folder, their files overwrite each other: install with one of the two, not both.',

  // ---------- notices from the network ----------
  'Подробнее': 'Read more',

  // ---------- pictures out of the game and out of the mods (the Source 2 toolchain) ----------
  'Картинки из игры и модов': 'Pictures from the game and from mods',
  'Инструмент установлен': 'Tool installed',
  'Инструмент не скачан': 'Tool not downloaded',
  'Картинки предметов приложение берёт из самой игры: точные, без интернета и без ожидания. А моду, который приехал без превью, находит картинку в его же файлах. Без инструмента предметы грузятся из вики (медленнее и есть не для всего), а моды остаются с заглушкой. Удалить можно в любой момент.':
    'Item pictures come out of the game itself: exact, offline, no waiting. For a mod that arrived without a preview, the app finds a picture inside the mod\'s own files. Without the tool, items load from a wiki (slower, and it does not cover everything) and mods keep their placeholder. You can delete it at any time.',
  'Скачиваю инструмент — это разово': 'Downloading the tool, once and for all',
  'Готово — картинки теперь берутся из игры': 'Done, pictures now come from the game',
  'Инструмент удалён — картинки снова из вики': 'Tool removed, pictures come from the wiki again',

  // ---------- resourcecompiler.exe, under Wine on Linux (settings/CompilerBlock.tsx) ----------
  'Компилятор ресурсов': 'Resource compiler',
  'Подготовить Wine': 'Set up Wine',
  'Компилятор выбран': 'Compiler picked',
  'Wine готов': 'Wine is ready',
  'Не проверен': 'Not checked',
  'Работает: пустая модель собрана за {0} с': 'Works: an empty model compiled in {0} s',
  'Не собирает: {0}': 'Does not compile: {0}',
  'Проверяю…': 'Checking…',
  'Проверка собирает пустую модель во временном аддоне и сразу его удаляет: игра не меняется.': 'The check compiles an empty model in a temporary addon and deletes it right after: the game is not changed.',
  'Компилятор работает': 'The compiler works',
  'Копия Workshop Tools: {0} MB': 'Copy of the Workshop Tools: {0} MB',
  'Копии Workshop Tools нет': 'No copy of the Workshop Tools',
  'Обновить копию': 'Update the copy',
  'Сохранить копию': 'Keep a copy',
  'Удалить копию': 'Delete the copy',
  'Копия Workshop Tools сохранена': 'The Workshop Tools copy is kept',
  'Копия Workshop Tools удалена': 'The Workshop Tools copy is deleted',
  'Steam удаляет Workshop Tools, когда Dota переключают обратно на Linux-версию, поэтому приложение хранит их копию вместе с Windows-файлами самой Dota и работает с ней. Остальная игра не копируется.': 'Steam deletes the Workshop Tools when Dota is switched back to the Linux build, so the app keeps a copy of them together with Dota\'s own Windows files and works with that. The rest of the game is not copied.',
  'Копию Workshop Tools нужно сделать заново: прежняя не взяла файлы Windows-версии самой Dota. Переключи Dota на Proton один раз, приложение скопирует всё само.': 'The Workshop Tools copy has to be made again: the old one did not take the Windows files of Dota itself. Switch Dota to Proton once and the app copies everything on its own.',
  'Компилятор из Dota 2 Workshop Tools собирает модели и эффекты аркан, для которых ещё нет готовой основы. Workshop Tools ставятся в Steam как бесплатное дополнение к Windows-версии игры: свойства Dota 2, вкладка «Доп. контент», галочка Dota 2 Workshop Tools.': 'The compiler from the Dota 2 Workshop Tools builds the models and effects of arcanas that have no ready-made base yet. The Workshop Tools are a free add-on to the Windows version of the game in Steam: the properties of Dota 2, the DLC tab, the Dota 2 Workshop Tools box.', 'Открыть в Steam': 'Open in Steam', 'Кинетические камни': 'Kinetic gems',
  'На Linux Workshop Tools ставятся, только когда Dota запущена через Proton (Свойства → Совместимость). Компилятор запускается через Wine в отдельном префиксе приложения, твой ~/.wine не трогается.': 'On Linux the Workshop Tools install only while Dota runs through Proton (Properties → Compatibility). The compiler runs under Wine in a prefix of the app\'s own, and your ~/.wine is left alone.',

  // ---------- Dota patched underneath the app ----------
  'Dota обновилась': 'Dota has updated',
  ', моды и настройки вернули на место': ', and your mods and settings are back in place',
  ', менять ничего не пришлось': ', and nothing needed changing',
  '. Можно играть.': '. You are good to play.',
  'Понятно': 'Got it',
  'Порядок загрузки обновлён: шейдеры, деревья, река, эффекты героев и ещё несколько категорий теперь грузятся раньше остальных модов.':
    'Load order updated: shaders, trees, river, hero effects and a few more categories now load before the other mods.',
  'Dota обновилась, пока игра запущена': 'Dota updated while the game was running',
  '. Моды в этой сессии не работают: файлы игры заняты. Закрой Dota — приложение вернёт всё само.':
    '. Mods are off for this session because the game holds its files open. Close Dota and the app puts everything back on its own.',
  'Я закрыл, повтори': 'I closed it, try again',
  'Dota обновилась, вернуть моды не вышло': 'Dota updated and the mods could not be put back',
  '. Закрой Dota и нажми «Повторить» — почти всегда дело в том, что игра держит файлы.':
    '. Close Dota and press Try again: it is almost always the game holding its files.',
  'Dota всё ещё запущена — закрой её полностью': 'Dota is still running, close it fully',
  'Dota обновилась — вернём моды, как только закроешь игру': 'Dota has updated, the mods go back as soon as you close the game',
  'Dota обновилась, вернуть моды не вышло — загляни в «Мои моды»': 'Dota has updated and the mods could not be put back, see My mods',
  'Dota обновилась — моды на месте': 'Dota has updated, your mods are in place',
  'Свернуть нижнюю панель': 'Hide the bottom bar',
  'Путь к Dota 2': 'Dota 2 path',
  'не найден': 'not found',
  'Найти автоматически': 'Auto-detect',
  'Указать вручную': 'Set manually',
  'Язык': 'Language',
  'Сортировка': 'Sort',
  'Герой': 'Hero',
  'Слот': 'Slot',
  'Масштаб': 'Scale',
  'Мельче': 'Smaller',
  'Крупнее': 'Bigger',
  'Сбросить': 'Reset',
  'Перенести сюда': 'Move here',
  'Кэш загрузок': 'Download cache', 'Прокси загрузок': 'Download proxy', 'Проверить': 'Test', 'Сохранить': 'Save', 'Прокси сохранён': 'Proxy saved', 'Прокси отключён': 'Proxy disabled', 'Прокси работает': 'Proxy works', 'Прямое подключение включено': 'Direct connection enabled', 'Не удалось сохранить прокси': 'Could not save the proxy', 'Прокси используется только для загрузок приложения. Оставь поле пустым для прямого подключения. Не указывай логин и пароль.': 'The proxy is used only for app downloads. Leave the field empty for a direct connection. Do not enter a username or password.', 'Возможно, нужно настроить прокси или включить VPN': 'You may need to configure a proxy or enable a VPN.',
  'Размер': 'Size',
  'Обновлён': 'Updated',
  'Обновить сейчас': 'Refresh now',
  'О программе': 'About',
  'Версия': 'Version',
  'Dota 2 найдена: {0}': 'Dota 2 found: {0}',
  'Не нашёл автоматически — укажи вручную': 'Not found automatically — set it manually',
  'Путь сохранён': 'Path saved',
  'Перенесено файлов: {0}': 'Moved {0} files',
  'Моды перенесены в dota_{0} — папку, которую монтирует твоя озвучка. Перезапусти игру.':
    'Mods moved into dota_{0}, the folder your audio language mounts. Restart the game.',
  'Скопировано в буфер': 'Copied to clipboard',
  'Кэш очищен': 'Cache cleared', 'Архивы по одному': 'Archives one by one', 'Удалить {0}': 'Delete {0}', 'Архив уже удалён': 'That archive is already gone', 'Что делать?': 'What do I do?',
  'Язык переключён на 简体中文': 'Language switched to Simplified Chinese',
  'Язык переключён на English': 'Language switched to English',
  'Язык переключён на Русский': 'Language switched to Russian',

  // ---------- status bar ----------
  'Dota 2 найдена': 'Dota 2 found', 'Dota 2 открыта: закрой её, чтобы ставить моды': 'Dota 2 is open: close it to install mods', 'Пока игра открыта, она держит свои файлы, и моды не ставятся и не переключаются. Каталог, избранное и пресеты работают.': 'While the game is open it holds its files, so mods cannot be installed or switched. The catalog, favourites and presets still work.',
  'Dota 2 не найдена — укажи путь в настройках': 'Dota 2 not found — set the path in Settings',

  // ---------- what's new ----------
  'Что нового': 'What\'s new',
  'свободная программа без каких-либо гарантий': 'free software with no warranty of any kind',
  'версия {0}': 'version {0}',
  'Для этой версии заметок нет': 'No notes for this version',

  // ---------- progress + updates ----------
  'Скачивание: {0}': 'Downloading: {0}',
  'Найдено обновление v{0} — скачиваю в фоне…': 'Update v{0} found — downloading in the background…',
  'Вышла версия ': 'Version ',
  'Вышла версия v{0}': 'Version v{0} is out',
  'Скачать рядом': 'Download it beside this one',
  'Новая версия лежит рядом: ': 'The new build is beside this one: ',
  '. Закрой это окно и запусти её.': '. Close this window and run it.',
  '. Скачай её со страницы релиза: эта сборка не обновляет себя сама.': '. Download it from the release page: this build does not update itself.',
  'Показать файл': 'Show the file',
  'Обновление ': 'Update ',
  ' готово к установке': ' is ready to install',
  'Перезапустить и обновить': 'Restart and update',
  'Позже': 'Later',
  'Обновляю каталог…': 'Refreshing the catalog…',
  'Каталог обновлён': 'Catalog updated',
  'Каталог не обновился, показан последний загруженный': 'Could not update the catalog, showing the last one downloaded',
  'Эта ссылка не ведёт на мод': 'This link does not lead to a mod',
  'Мода «{0}» нет в каталоге': 'The catalog has no mod called «{0}»',
  'Нет соединения с интернетом': 'No internet connection',
  'Каталог сейчас недоступен': 'The catalog is unavailable right now',
  'Моды, которые уже стоят, работают. Каталог появится, как только связь вернётся.': 'The mods you already have keep working. The catalog will be here as soon as you are back online.',
  'Моды, которые уже стоят, работают. Попробуй ещё раз через минуту.': 'The mods you already have keep working. Try again in a minute.',
  'Часть превью не загрузилась. Проверь интернет — каталог и моды работают': 'Some previews did not load. Check your connection - the catalog and the mods still work',

  // ---------- thanks ----------
  'Спасибо': 'Thanks',
  'Видео о менеджере': 'Video about the manager', 'Авторы и благодарности': 'Credits', 'Поддержи проект': 'Support the project',
  'Звезда на GitHub и пара слов о нас в интернете. Бесплатно и занимает минуту.': 'A star on GitHub and a few words about us online. Free, and it takes a minute.',

  // ---------- being uninstalled (renderer/uninstall.js) ----------
  'Удалить Dota 2 Mod Manager': 'Remove Dota 2 Mod Manager',
  'Программа будет удалена. Отметь, что забрать вместе с ней.':
    'The program is going. Tick what should go with it.',
  'Вернуть файлы игры как были': 'Put the game files back',
  'Безопасный режим сейчас выключен. gameinfo и подписи вернутся байт в байт, без следов.':
    'Safe mode is off right now. gameinfo and the signatures go back byte for byte, with nothing left behind.',
  'Удалить установленные моды': 'Remove the installed mods',
  '{0} шт. в папке игры. Иначе останутся лежать там, и управлять ими будет нечем.':
    '{0} of them inside the game folder. Left alone they stay there with nothing to manage them.',
  'Модов не установлено.': 'No mods are installed.',
  'Удалить данные приложения': 'Remove the app\'s own data',
  'Настройки, библиотека, кэш картинок и скачанные инструменты.': 'Settings, library, picture cache and downloaded tools.',
  'Освободится {0} МБ': 'Frees {0} MB',
  'Игра вернётся к своим файлам': 'The game gets its own files back',
  'Удалится только сама программа': 'Only the program itself goes',
  'Удаляю…': 'Removing…',
  'Не удалось убрать {0}: {1}': 'Could not remove {0}: {1}',
  'Продолжить': 'Carry on',

  // ---------- diagnostics ----------
  'Диагностика': 'Diagnostics',
  'Экспортировать отчёт': 'Export report', 'Чиню…': 'Repairing…', 'Починить приложение': 'Repair the app', 'Починка возвращает патч игры, ищет пропавшие файлы модов и очищает картинки. Моды и пресеты не трогает.': 'Repair puts the game patch back, looks for missing mod files and clears the pictures. Your mods and presets stay as they are.', 'Не вышло? Отправь отчёт: в нём видно, на каком шаге.': 'Still broken? Send the report: it shows which step failed.', 'Всё в порядке': 'All good', 'Починка нашла проблемы': 'Repair found problems',
  'Отчёт сохранён': 'Report saved', 'Отправить отчёт': 'Send a report', 'Отчёт сохранён и открыт в папке. Перетащи файл в канал поддержки в Discord': 'The report is saved and open in its folder. Drag the file into the support channel on Discord',
  // ---------- the in-game HUD smaller or larger (catalog/hud) ----------
  'Все герои': 'All heroes', 'Другие эффекты героя': 'The hero’s other effects', 'У этого героя не нашлось своих эффектов': 'This hero has no effects of their own', 'Герой, способность или файл': 'Hero, ability or file', 'Проиграть ещё раз': 'Play again', 'Этот эффект сделан из моделей или света, просмотр его не рисует. В игре он есть.': 'This effect is made of models or light, which the preview doesn’t draw. It’s there in the game.', 'Выбери героя и способность слева: эффект заиграет здесь': 'Pick a hero and an ability on the left and the effect plays here', 'Редактор эффектов': 'Effect editor', 'Размер, количество, скорость и цвет любого эффекта игры.': 'Size, count, speed and colour of any effect in the game.', 'Количество': 'Count', 'Время жизни': 'Lifetime', 'Скорость': 'Speed', 'Цвет': 'Colour', 'Цвет {0}': 'Colour {0}', 'Свой цвет эффекта': 'The effect’s own colour', 'Найти эффект': 'Find an effect', 'Уже изменённые': 'Already changed', 'К поиску': 'Back to search', 'Весь эффект': 'The whole effect', 'Вся способность': 'The whole ability', 'И на версиях от предметов: {0}': 'On item versions too: {0}', 'Просмотр примерный: форму спрайтов и следы точно показывает только игра. Эффект заменится везде, где игра его играет.': 'The preview is approximate: only the game shows sprite shapes and trails exactly. The effect is replaced everywhere the game plays it.', 'Не удалось прочитать эффект': 'Couldn’t read the effect',
  'Редактор интерфейса': 'HUD editor', 'Панелей изменено: {0}': '{0} panels changed', 'Панели на своих местах и своего размера': 'Panels where they stand, at their size', 'Двигай панели HUD, меняй их размер и оттенок, убирай лишнее.': 'Move HUD panels, change their size and tint, take away what you don’t need.', 'Нижняя панель': 'Bottom bar', 'Характеристики': 'Stats', 'Здоровье и мана': 'Health and mana', 'Верхняя панель': 'Top bar', 'Мини-карта': 'Minimap', 'Лавка и золото': 'Shop and gold', 'Лента событий': 'Event feed', 'Чат': 'Chat', 'Непрозрачность': 'Opacity', 'Оттенок': 'Tint', 'Оттенок {0}': 'Tint {0}', 'Без оттенка': 'No tint', 'Сдвиг {0}, {1}': 'Moved {0}, {1}', 'На своём месте': 'In its place', 'Изменено': 'Changed', 'Показать: {0}': 'Show: {0}', 'Скрыть: {0}': 'Hide: {0}', 'Поверх HUD-мода «{0}»: если его выключить, собери интерфейс заново.': 'On top of the HUD mod “{0}”: if you switch it off, build the HUD again.', 'Перетаскивай панели мышью, стрелки двигают точнее.': 'Drag panels with the mouse. Arrow keys move them more precisely.', 'Вернуть всё как в игре': 'Put everything back as in the game', 'Свой ранг и уровни героев': 'Your own rank and hero levels', 'Медаль и уровни Dota Plus, которые видишь только ты': 'A medal and Dota Plus levels only you see', 'Медаль': 'Medal', 'Моя': 'Mine', 'Топ {0}': 'Top {0}', 'Уровни героев': 'Hero levels', 'Всем героям': 'Every hero', 'как в игре': 'as in the game', 'Найти героя': 'Find a hero', 'Уровень: {0}': 'Level: {0}', 'Другие игроки видят твою настоящую медаль и уровни. Выбранная медаль у тебя на экране стоит у всех игроков. После обновления Доты приложение соберёт всё заново само.': 'Other players see your real medal and levels. On your screen the chosen medal shows for every player. After a Dota update the app builds it all again by itself.', 'Не удалось прочитать файлы игры': 'Could not read the game files', 'Изменить ранг и уровни': 'Change rank and levels', 'Карта без декора': 'Map without decor', 'Трава, цветы, камни и мусор прочь с карты': 'Grass, flowers, stones and debris off the map', 'Растения': 'Plants', 'Трава, цветы, папоротники, звери и птицы': 'Grass, flowers, ferns, animals and birds', 'Камни и мусор': 'Stones and debris', 'Камни, кости, обломки, пятна крови и лепестки': 'Stones, bones, debris, blood stains and petals', 'Убирает с карты то, вокруг чего не играют. Деревья, постройки, вода и земля остаются': 'Takes off the map what nobody plays around. Trees, buildings, water and ground stay', 'Материалов: {0}': 'Materials: {0}', 'Список берётся из самой карты при каждой сборке, а после обновления Доты приложение соберёт его заново. Чтобы вернуть декор, выключи или удали мод в «Моих модах».': 'The list comes from the map itself on every build, and the app builds it again after a Dota update. To bring the decor back, switch off or remove the mod in My mods.', 'Не удалось прочитать карту': 'Could not read the map',
  'Скачать ValveResourceFormat': 'Download ValveResourceFormat',
  'После обновления Доты приложение соберёт стиль интерфейса заново само.': 'After a Dota update the app builds the HUD style again by itself.', 'Показать картинки медалей': 'Show the medal pictures', 'Не удалось прочитать интерфейс игры': 'Couldn’t read the game’s HUD',
  'Изменить размер': 'Change the size',
  // ---------- a hero recoloured part by part (catalog/paint) ----------
  'Иконки и тело почти все сжаты: их читает ValveResourceFormat, его нужно один раз скачать. Собирает их компилятор Valve из Dota 2 Workshop Tools. Без него они останутся как в игре.': 'Nearly all icons and the body are compressed. ValveResourceFormat reads them, so download it once. Valve’s compiler from Dota 2 Workshop Tools builds them again. Without it they stay as the game has them.', 'Тело': 'Body', 'тело': 'body', 'Цветные части берут цвет, серые и металл остаются': 'Coloured parts take the colour; greys and metal stay', 'Сохранить детали': 'Keep details', 'Общая текстура с: {0}. В игре у них один цвет, поэтому они красятся вместе.': 'Shares a texture with: {0}. The game gives them one colour, so they are painted together.', '{0}: частицы перекрашены, но текстур осталось как в игре: {1}. Их собирает компилятор из Dota 2 Workshop Tools, подробности в журнале.': '{0}: the particles took the colour, but {1} textures stayed as in the game. Valve’s compiler from the Dota 2 Workshop Tools builds them; the log says why it could not.', 'Меняется только тон: яркость и насыщенность каждой детали остаются свои': 'Only the hue changes: every detail keeps its own brightness and saturation', 'Целиком': 'Whole', 'Красится всё, серое и металл тоже': 'Everything is painted, greys and metal too', 'Радуга': 'Rainbow', 'Тон бежит по кругу цветов вдоль текстуры': 'The hue runs round the colour wheel across the texture', 'Цвет и режим для всех включённых. Нажми на часть героя, чтобы покрасить её отдельно.': 'Colour and mode for every layer on. Click a part of the hero to paint it on its own.', 'Цвет этой части; режим говорит, как текстура его берёт.': 'The colour of this part; the mode says how its texture takes it.', 'Эффект берёт только цвет: его частицы окрашиваются в выбранный тон.': 'An effect takes the colour alone: its particles turn the chosen hue.', 'Включён': 'On', 'Выключен': 'Off', 'Для всех': 'For all', 'Готовые цвета': 'Ready colours', 'Как красить': 'How to paint', 'Иконки, тело и предметы почти все сжаты: их читает ValveResourceFormat, его нужно один раз скачать. Собирает их компилятор Valve из Dota 2 Workshop Tools. Без него они останутся как в игре.': 'Icons, the body and items are nearly all compressed: ValveResourceFormat reads them, and it needs downloading once. Valve’s compiler from the Dota 2 Workshop Tools builds them. Without it they stay as in the game.', 'Цвет берут частицы, где он записан числом. Часть эффектов красит текстура: они останутся как в игре. Предмет и тело красятся по своей текстуре цвета, в выбранном режиме.': 'Particles take the colour where it is written as a number. Some effects get their colour from a texture: those stay as in the game. An item and the body are painted through their colour texture, in the chosen mode.', 'цвет {0}': 'colour {0}', 'эффект {0}': 'effect {0}', 'Все включённые': 'All layers on', 'цвет': 'colour', 'иконка': 'icon', 'эффект': 'effect',
  'Металл': 'Metal', 'Отражение мира вместо своего цвета: серебро и хром. Для цветного блеска — Глянец и Блеск': 'The world reflected in place of its own colour: silver and chrome. For a coloured shine use Gloss and Shine', 'Глянец': 'Gloss', 'Насколько резкий блик': 'How sharp the highlight is', 'Блеск': 'Shine', 'Насколько яркий блик': 'How bright the highlight is', 'Обводка': 'Rim light', 'Свет по краям силуэта': 'Light along the edges of the silhouette', 'Градиент': 'Gradient', 'Тёмное — в первый цвет, светлое и блики — во второй: рисунок текстуры остаётся': 'Dark to the first colour, light and highlights to the second: the texture keeps its drawing', 'Цвет светлого': 'Colour of the light', 'Порог': 'Threshold', 'Где тёмный цвет переходит в светлый: правее — больше первого цвета': 'Where the dark colour turns into the light one: further right, more of the first colour', 'Узор': 'Pattern', 'Детальная текстура поверх цвета: светящийся узор арканы, бегущий огонь. 0 — только свой цвет': 'The detail texture over the colour: an arcana’s glowing pattern, a scrolling fire. 0 leaves only the colour', 'Матовый': 'Matte', 'Хром': 'Chrome', 'Часть модели': 'Part of the model', 'Часть': 'Part', 'Вся модель': 'Whole model', 'Цвета текстуры': 'Colours of the texture', 'Цвета': 'Colours', 'Все': 'All', 'Читаю текстуры': 'Reading the textures', 'Материал': 'Material', 'У материала этой части нет масок: в игре изменится только цвет, металл и блеск останутся как были.': 'This part\'s material has no masks: in the game only its colour changes, metal and shine stay as they were.', 'Красится только эта часть или эти цвета текстуры; остальное — как у всего слоя.': 'Only this part or these colours of the texture are painted; the rest follows the whole layer.', 'Оставить цвет из игры и менять только материал': 'Keep the game\'s colour and change only the material', 'Цвет игры': 'Game colour', 'Тёмное': 'Dark', 'Серое и металл': 'Grey and metal', 'Красное': 'Red', 'Оранжевое и кожа': 'Orange and skin', 'Жёлтое и золото': 'Yellow and gold', 'Зелёное': 'Green', 'Бирюзовое': 'Teal', 'Синее': 'Blue', 'Фиолетовое': 'Purple',
  // ---------- a hero recoloured part by part (catalog/paint) ----------
  'Свой цвет для способностей, иконок и предметов': 'Your own colour for abilities, icons and items', 'Перекраска': 'Recolor',
  'слоёв включено: {0} из {1}': 'layers on: {0} of {1}', 'свой цвет для каждой части героя': 'a colour of your own for each part of the hero', 'Цвет для всех включённых': 'One colour for every layer on', 'Потом любой слой можно перекрасить отдельно.': 'Any layer can then take a colour of its own.',
  'Способности': 'Abilities', 'Эффект': 'Effect', 'Иконка': 'Icon',
  'Эффекта нет': 'No effect', 'Иконки нет': 'No icon', 
  'Атака и прочее': 'Attack and the rest', 'Иконка и портрет': 'Icon and portrait', 
  'Цвет берут частицы, где он записан числом. Часть эффектов красит текстура: они останутся как в игре. Тело красится целиком, кожа тоже.': 'Particles take the colour where it is written as a number. Some effects get theirs from a texture: those stay as the game has them. The body is recoloured whole, skin included.', 'Ни один слой не включён': 'No layer is on',
  'Не удалось прочитать файлы героя': 'Couldn\'t read the hero\'s files', 'Включи хотя бы один слой': 'Switch on at least one layer',
  'Стоит': 'Installed', 'атака и прочее': 'attack and the rest',
  'портрет': 'portrait', 'иконка {0}': 'icon {0}', 'Не удалось перекрасить героя': 'Couldn\'t recolor the hero',
  'Готово: {0} в новых цветах. Запусти игру, чтобы увидеть.': 'Done: {0} in the new colours. Start the game to see it.',
  // ---------- a main menu background of your own (catalog/background) ----------
  'Свой фон меню': 'Your own menu background', 'Картинка, GIF или видео': 'A picture, GIF or video', 'Твоя картинка или ролик за главным меню Доты': 'Your picture or clip behind Dota’s main menu',
  'Пока пусто': 'Nothing here yet', 'Затемнение': 'Dimming', 'Размытие': 'Blur',
  'Готовлю ролик… {0}%': 'Preparing the clip… {0}%', 'Картинка, GIF или видео до 30 секунд. Ролик повторяется по кругу. Видео готовится в реальном времени: ролик на 30 секунд займёт 30 секунд.': 'A picture, GIF or video up to 30 seconds. The clip loops. A video is prepared in real time: a 30-second clip takes 30 seconds.', 'Этот компьютер не умеет кодировать VP9': 'This computer can’t encode VP9',
  'Это видео окно открыть не смогло': 'The window couldn’t open this video', 'Нужна картинка, GIF или видео': 'Pick a picture, GIF or video', 'Получилось больше 20 МБ: возьми ролик короче': 'That came out over 20 MB: take a shorter clip',
  'Не удалось прочитать фон': 'Couldn’t read the background', 'Изменить фон': 'Change the background',
  // ---------- the game's own unusual effects (catalog/builder) ----------
  'Эффекты из игры, как у необычных курьеров. Свечение глаз не садится, поэтому его здесь нет.': 'The game’s own effects, as on unusual couriers. Eye glows don’t sit right, so they aren’t here.',
  // ---------- a theme of your own (ui/custom-theme, ui/theme-menu) ----------
  'Это не JSON': 'This is not JSON', 'В файле нет темы': 'There is no theme in the file', 'Лишние поля: {0}': 'Fields a theme does not have: {0}',
  'У темы нет имени': 'The theme has no name', 'У темы нет цветов': 'The theme has no colours', 'Таких цветов тема не задаёт: {0}': 'A theme does not set these colours: {0}',
  'Не хватает цветов: {0}': 'Colours missing: {0}', 'Не цвет вида #a1b2c3: {0}': 'Not a colour like #a1b2c3: {0}', 'Текст не читается: {0} на {1}, контраст {2} из нужных {3}': 'Text would not read: {0} on {1}, contrast {2} where {3} is needed',
  'Фон должен быть картинкой PNG, JPEG или WebP внутри файла': 'The background has to be a PNG, JPEG or WebP picture inside the file', 'Фон больше 3 МБ': 'The background is over 3 MB', 'Файл больше 5 МБ: это не тема': 'The file is over 5 MB: that is not a theme',
  'Тема не подходит: {0}': 'This theme will not do: {0}', 'Тема «{0}» надета': 'Theme “{0}” is on', 'Моя тема': 'My theme',
  'Загрузить тему из файла…': 'Load a theme from a file…', 'Сохранить тему в файл…': 'Save the theme to a file…', 'Сохранить эти цвета как тему…': 'Save these colours as a theme…',
  'Убрать свою тему': 'Remove your theme',
  // ---------- 3D preview ----------
  'Посмотреть героя в 3D в том, что надето': 'See the hero in 3D wearing what you picked', 'Не найдена папка игры': 'Game folder not found', 'Не удалось достать модель героя из игры': 'Couldn’t get the hero’s model out of the game',
  'Достаю модели из игры…': 'Getting the models out of the game…', 'Модели из игры достаёт ValveResourceFormat, его нужно один раз скачать.': 'ValveResourceFormat gets the models out of the game. Download it once.', 'Без модели: {0}': 'No model: {0}', 'Герой в 3D': 'The hero in 3D', 'Анимация': 'Animation', 'Вернуть вид': 'Reset the view', 'Способность {0}': 'Ability {0}', 'Стойка': 'Stance', 'Редкая стойка': 'Rare stance', 'Появление': 'Spawn', 'Покой': 'Idle', 'Редкий покой': 'Rare idle', 'Бег': 'Run', 'Атака': 'Attack', 'Насмешка': 'Taunt', 'Победа': 'Victory', 'Поражение': 'Defeat', 'Смерть': 'Death', 'В воздухе': 'Airborne', 'Оглушение': 'Stunned', 'Телепорт': 'Teleport', 'Конец телепорта': 'Teleport end', 'Каст с удержанием': 'Channeling', 'Портрет': 'Portrait', 'Перед боем': 'Before a fight', 'Не удалось достать анимации': 'Could not get the animations', 'Левая кнопка': 'Left button', 'вращать': 'turn', 'Правая': 'Right', 'двигать': 'move', 'Колесо': 'Wheel', 'ближе': 'closer', 'лететь': 'fly', 'быстрее': 'faster',
  // ---------- another item's effect (catalog/builder) ----------
  'эффект: {0}': 'effect: {0}', 'Эффект другого предмета': 'Another item’s effect', 'Частицы этого предмета на выбранном. Эффект, который держится на точке своей модели, может сесть иначе.': 'That item’s particles on the one you chose. An effect held on a point of its own model can sit differently.',
  'Сначала выбери предмет выше.': 'Pick an item above first.', 'Свой эффект': 'Its own effect',
  // ---------- Cancel on the item table's bar (shell/progress) ----------
  'Эту сборку нельзя отменить: приложение не знает, что было в игре до неё': 'This build cannot be cancelled: the app does not know what the game had before it', 'Сборка отменена. Не вернулись: {0}': 'Build cancelled. Could not put back: {0}', 'Сборка отменена, моды как были': 'Build cancelled, your mods are as they were',
  // ---------- a sound of your own (catalog/sounds) ----------
  'Свой звук на способность': 'Your own sound on an ability', 'Героев со своими звуками: {0}': 'Heroes with your sounds: {0}', 'MP3, WAV или OGG': 'MP3, WAV or OGG', 'Твой файл вместо звука игры или поверх него': 'Your file in place of the game sound or over it',
  'Выбери героя': 'Pick a hero', 'Найти: Attack, Death, название способности…': 'Find: Attack, Death, an ability name…', 'Ничего не нашлось': 'Nothing found', 'Другой файл…': 'Another file…',
  'Выбрать файл…': 'Choose a file…', 'с': 's', 'Вместо звука игры': 'Instead of the game sound', 'Поверх звука игры': 'Over the game sound',
  'Поставить': 'Put it on', 'Уже стоят': 'Already on', 'поверх': 'over', 'вместо': 'instead',
  'Звук собирает компилятор Valve из Dota 2 Workshop Tools, бесплатного DLC в Steam. Один файл до 30 секунд, громкий приводится к уровню звуков игры.': 'Valve’s compiler from the Dota 2 Workshop Tools, a free DLC in Steam, builds the sound. One file up to 30 seconds; a loud one is brought down to the level of the game sounds.', 'Не удалось прочитать звуки игры': 'Could not read the game sounds', 'Этот файл не читается как звук': 'This file does not read as a sound', 'Изменить звуки': 'Change the sounds',
};

const english = (key) => EN[key] ?? window.EN_MORE?.[key]; // locales/en-more.js: the 3.0 screens
const translation = (key) => window.I18N_LANG === 'zh-CN' ? (window.ZH_CN?.[key] ?? english(key)) : english(key);
function canonKey(strings) {
  let k = strings[0];
  for (let i = 1; i < strings.length; i++) k += '{' + (i - 1) + '}' + strings[i];
  return k;
}

function fillValues(tmpl, values) {
  return tmpl.replace(/\{(\d+)\}/g, (_, i) => (values[+i] != null ? String(values[+i]) : ''));
}

function L(strings, ...values) {
  if (typeof strings === 'string') return tr(strings);
  const key = canonKey(strings);
  const translated = translation(key);
  if (window.I18N_LANG !== 'ru' && translated != null) return fillValues(translated, values);
  if (window.I18N_LANG !== 'ru') console.warn('[i18n miss]', JSON.stringify(key));
  let out = strings[0];
  for (let i = 0; i < values.length; i++) out += String(values[i]) + strings[i + 1];
  return out;
}

function tr(s) {
  if (s == null) return s;
  return window.I18N_LANG !== 'ru' ? (translation(s) ?? s) : s;
}

window.L = L;
window.tr = tr;
