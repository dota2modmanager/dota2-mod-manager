/**
 * Everything in the app, screen by screen: where each function lives and how to use it. The
 * landing’s tiles link to the sections here, so an id that changes breaks a link (site/test).
 * Read off the windows themselves (gpui/app/src/pages/), and merged into the rest in docs.ts.
 */
import type { Doc } from './docs.ts';

export const featureDocs: Record<'en' | 'ru', { features: Doc }> = {
  en: {
    features: {
      slug: 'features',
      title: 'Dota 2 Mod Manager features: every function and how to use it',
      h1: 'Every function, and where to find it',
      description:
        'A guide to all of Dota 2 Mod Manager: the catalog, My mods, presets, the item builder and every Workshop tool, with where each one lives and how to use it.',
      lead: 'The app has five tabs, Catalog, Items, Workshop, My mods and Presets, plus Home and Settings. This page walks through them in order and says where each function lives and what to press.',
      card: 'All of the app on one page: what each function does, where it lives and how to use it.',
      updated: '2026-12-24',
      blocks: [
        { k: 'h2', t: 'Home', id: 'home' },
        {
          k: 'p',
          t: 'The app opens on Home, and the logo in the top left corner brings you back to it. All of it fits one screen: the way into each section, new mods in the catalog, what changed in this version, and whether your game and mods are in order. The version stands large at the top; click it for the full list of changes.',
        },

        { k: 'h2', t: 'Before the first tool', id: 'first' },
        {
          k: 'p',
          t: 'Mods from the catalog need nothing but the app, and so do most of the tools. Two extras come up now and then:',
        },
        {
          k: 'list',
          items: [
            '<b>ffmpeg.</b> Reads the pictures, videos and songs the app cannot open by itself. The window asks before it downloads it, once.',
            '<b>Dota 2 Workshop Tools.</b> Valve\'s free DLC in Steam, with Valve\'s compiler. The app builds sounds, effects and the HUD with a compiler of its own; the low-poly ground in Own map needs Valve\'s. <a href="~/docs/troubleshooting/#workshop-tools">How to install it</a>.',
          ],
        },

        { k: 'h2', t: 'Catalog', id: 'catalog' },
        {
          k: 'p',
          t: 'The catalog holds {mods} mods sorted the way their authors sorted them. The rail on the left lists the sections: heroes, item effects, terrains, sounds, cursors and the rest.',
        },
        {
          k: 'steps',
          items: [
            ['Find a mod', 'Type a name, a hero or an author into the search box, or open a section and filter it with the tags at the top.'],
            ['Look at it', 'Click the card. The mod\'s window shows its pictures or clip, its styles and who made it.'],
            ['Install it', 'Press Install. The app downloads the mod, picks a free pak slot and puts it in place. Dota picks it up on its next start.'],
          ],
        },
        {
          k: 'list',
          items: [
            '<b>Several at once.</b> The plus on a card puts the mod on your install list. Open the list at the top right and install all of it at once.',
            '<b>Favourites.</b> The heart on a card keeps the mod in the Favourites section.',
            '<b>Mods for adults.</b> Hidden until you switch them on in Settings.',
            '<b>Sets from the site.</b> Pick mods in the <a href="~/catalog/">web catalog</a> and send them to the app as one link.',
          ],
        },

        { k: 'h2', t: 'Items: the item builder', id: 'items' },
        {
          k: 'p',
          t: 'The Items tab lists every hero. Open one to get a row for each slot, with every item the game holds for that slot: sets, arcanas, personas, styles and effects. Pick a set to fill its slots at once, open a slot to choose its effect and style, and turn on the 3D preview to see the hero in what you picked. <b>My looks</b> keeps a look to come back to. The <a href="~/docs/builder/">item builder guide</a> covers it in full.',
        },

        { k: 'h2', t: 'Hero recolour', id: 'paint' },
        {
          k: 'p',
          t: '<b>Where:</b> open a hero in Items and press Recolour, the button beside the hero’s name. Pick a colour for all the parts, or for one layer each: body, weapon, abilities, attacks, items, icon and portrait.',
        },
        {
          k: 'note',
          t: 'A colour takes hold where the game stores it as a number. Part of the effects paint with textures, and the preview shows which parts took the colour.',
        },

        { k: 'h2', t: 'Item colours', id: 'colors' },
        {
          k: 'p',
          t: '<b>Where:</b> open the hero in Items, pick the item in its slot and go to the Gems tab. Choose one of the game\'s prismatic gems or a colour of your own, see it on the hero in 3D, then press Save color. It works for Terrorblade\'s Fractal Horns of Inner Abysm, Span of Sorrow and Scythes of Sorrow, Techies\' Swine of the Sunken Galley and Razor\'s Severing Crest. If you own the item in the game, Effects only colours its effects.',
        },

        { k: 'h2', t: 'Workshop', id: 'workshop' },
        {
          k: 'p',
          t: 'The Workshop tab is one screen of fourteen cards, and each card is a picture of what its tool changes. Point at a card to read what it does, click it to open the tool. A card with a green dot has something on right now. Most tools build a mod that lands in My mods, where you switch it off or delete it like any other.',
        },
        {
          k: 'note',
          t: 'The hero builder, hero recolour and item colours open from a hero in Items. Your own VPK goes in through My mods. The search in the catalog finds the tools as well: type "recolour" or "sounds" and the tool comes up above the mods.',
        },

        { k: 'h2', t: 'Own map', id: 'map' },
        {
          k: 'p',
          t: '<b>Where:</b> Workshop, Own map. You put a map together in 3D and it goes on as one mod.',
        },
        {
          k: 'list',
          items: [
            '<b>Terrain and weather.</b> The terrain is the base. The weather is written into the map, with its own light and fog.',
            '<b>Trees.</b> A set for each side: the game\'s own sets and tree mods from the catalog.',
            '<b>Towers.</b> From any of the game\'s events, one kind for Radiant and another for Dire.',
            '<b>The ground.</b> Make it darker, or lay it out in flat low-poly triangles.',
          ],
        },

        { k: 'h2', t: 'Map optimization', id: 'decor' },
        {
          k: 'p',
          t: '<b>Where:</b> Workshop, Map optimization. It takes things off the map you have on for more FPS. Pick a level of detail from Original to Minimum, or move the sliders yourself: plants, stones, water, lights, effects, weather and the edge of the fog. After a Dota update the app builds it again.',
        },

        { k: 'h2', t: 'Hero portraits', id: 'portraits' },
        {
          k: 'p',
          t: '<b>Where:</b> Workshop, Hero portraits. Put your own picture and clip on a hero in the hero picker. The app cuts the picture to the game\'s portrait from the middle. A clip runs up to 12 seconds, muted, on a loop.',
        },

        { k: 'h2', t: 'Ability icons', id: 'icons' },
        {
          k: 'p',
          t: '<b>Where:</b> Workshop, Ability icons. Pick a hero, then swap an ability\'s icon for one from that hero\'s arcanas, styles or sets. You see the icon even when the item is not on.',
        },

        { k: 'h2', t: 'Your own sounds', id: 'sounds' },
        {
          k: 'steps',
          items: [
            ['Open it', 'Workshop, Your own sounds.'],
            ['Pick the sound', 'Choose a hero and a sound of theirs. Match found, pings and the chat wheel are under Match, pings and chat at the top; runes and the courier under Runes, courier and other sounds.'],
            ['Pick your file', 'A WAV of up to 30 seconds. Choose whether it replaces the game\'s sound or plays on top, and set the volume.'],
            ['Put it on', 'The app\'s own compiler builds the sound, with no Workshop Tools to install.'],
          ],
        },

        { k: 'h2', t: 'Your own music', id: 'music' },
        {
          k: 'p',
          t: '<b>Where:</b> Workshop, Your own music. Add songs in MP3, WAV, FLAC or OGG and they play in place of Dota\'s music in the menu and in a match. Mark a song For fights or For Roshan and the game keeps it for that moment.',
        },

        { k: 'h2', t: 'Main menu background', id: 'background' },
        {
          k: 'p',
          t: '<b>Where:</b> Workshop, Main menu background. Choose a picture, a GIF or a video up to 30 seconds, then set the dimming and the blur. A clip plays on a loop.',
        },

        { k: 'h2', t: 'HUD editor', id: 'hud' },
        {
          k: 'steps',
          items: [
            ['Open it', 'Workshop, HUD editor.'],
            ['Move the panels', 'Fourteen panels sit on a plan of your screen. Drag one with the mouse, and use the arrow keys for a single pixel.'],
            ['Change a panel', 'Click it to set its size, tint and opacity, or hide it.'],
            ['Put it on', 'The app builds the style. With a HUD mod on, your layout goes on top of that mod.'],
          ],
        },

        { k: 'h2', t: 'Own cursor', id: 'cursor' },
        {
          k: 'p',
          t: '<b>Where:</b> Workshop, Own cursor. Put on a whole cursor set from the game with one click, or change cursors one by one, each to a cursor from another set or a picture of your own. The app draws all four sizes from Dota\'s settings.',
        },

        { k: 'h2', t: 'Rank and hero levels', id: 'rank' },
        {
          k: 'p',
          t: '<b>Where:</b> Workshop, Rank and hero levels. Choose a medal, up to the top one with Top 5000, Top 100 or Top 10 on it, and set Dota Plus levels for each hero or for all of them at once. This changes your screen alone: other players see your real rank and levels.',
        },

        { k: 'h2', t: 'Hero grids', id: 'grids' },
        {
          k: 'p',
          t: '<b>Where:</b> Workshop, Hero grids. Puts grids in the game\'s hero picker, next to yours: by win rate, by attribute and by pick rate in this patch. The same window switches each grid on and off.',
        },

        { k: 'h2', t: 'What you see in a match', id: 'match' },
        {
          k: 'p',
          t: '<b>Where:</b> Workshop, What you see in a match. One window of switches for your own screen:',
        },
        {
          k: 'list',
          items: [
            '<b>Heroes.</b> Your look on everyone who plays a hero you dressed, default cosmetics on everyone, or Valve\'s portraits in place of an arcana\'s.',
            '<b>Wards and couriers.</b> Default wards and couriers for all players, and vision rings around the wards you can see.',
            '<b>Dota Plus and chat.</b> What Dota Plus shows, without a subscription, and all the chat emoticons.',
          ],
        },
        {
          k: 'note',
          t: 'Hero looks, wards and couriers go in as ordinary files. Dota Plus and the emoticons are written into the game\'s <code>gameinfo.gi</code> and work after Dota restarts. <a href="~/docs/safe/">What the app writes into the game</a>.',
        },

        { k: 'h2', t: 'Effects editor', id: 'effects' },
        {
          k: 'steps',
          items: [
            ['Open it', 'Workshop, Effects editor.'],
            ['Find the effect', 'Pick a hero and an ability on the left, or search by file name. The game has about 82,000 of them.'],
            ['Change it', 'Move the sliders for size, count, lifetime and speed, and set a colour. The preview plays each edit.'],
            ['Put it on', 'Your edits build into one mod. Already changed shows what you edited.'],
          ],
        },
        {
          k: 'note',
          t: 'The preview is approximate. Only the game shows sprite shapes and trails as they are.',
        },

        { k: 'h2', t: 'Author\'s desk', id: 'creator' },
        {
          k: 'p',
          t: '<b>Where:</b> Workshop, Author\'s desk. Build your mod into an archive by the catalog\'s rules, with a name, category, styles, cover and description, and send it to the catalog. Drafts stay on your computer.',
        },

        { k: 'h2', t: 'Your own mods', id: 'own' },
        {
          k: 'list',
          items: [
            '<b>Install your own VPK.</b> My mods, Import VPK or Import folder at the top. Or drag the file into the window. The app works out the hero and the items by itself.',
            '<b>A mod with AI.</b> Describe the mod in words and an AI assistant builds it from the game files. <a href="~/docs/ai-mods/">Step by step</a>.',
          ],
        },

        { k: 'h2', t: 'My mods', id: 'my-mods' },
        {
          k: 'p',
          t: 'Everything you installed or built sits here, whichever tool it came from.',
        },
        {
          k: 'list',
          items: [
            '<b>Switch on and off.</b> The toggle on a row. The mod stays in your library, the game folder stays clean.',
            '<b>Load order.</b> Drag a row. When two mods carry the same file, the higher one wins, and the app shows who overrules whom.',
            '<b>Master switch.</b> Bottom right. Off, and the game starts with no mods at all. Handy before a tournament or to rule mods out.',
            '<b>Packs.</b> Tick several mods and press Combine into pack. The game loads about 99 separate paks at most, and a pack takes one slot.',
            '<b>Import.</b> Import VPK takes a file, Import folder takes every .vpk in a folder.',
            '<b>Link to the catalog.</b> A mod you installed by hand gets its picture and its updates once you link it.',
            '<b>Updates.</b> A banner on top says when a new version of a mod is out, and one press takes it.',
            '<b>Remove.</b> Tick and delete, or right-click a row for the rest of the actions.',
          ],
        },

        { k: 'h2', t: 'Presets', id: 'presets' },
        {
          k: 'steps',
          items: [
            ['Save', 'Name the preset and press Save current state. It remembers your mods and your looks.'],
            ['Apply', 'One press switches on exactly what is in the preset and everything else off.'],
            ['Share', 'Share gives you a link. Whoever opens it gets the same setup, with any missing mods downloaded. A .d2mm file does the same offline.'],
          ],
        },
        { k: 'p', t: 'Below your own presets are the community presets: whole setups other players published. Search them by name, author or a mod inside, see what each one holds, vote and install. To publish yours, right-click its card. <a href="~/docs/publish/#preset">Publishing a preset</a>.' },

        { k: 'h2', t: 'Profile, likes and follows', id: 'profile' },
        {
          k: 'p',
          t: 'Sign in with Discord and you get a profile with your mods, badges, links and presets. You can like mods, vote for presets and follow authors, and the app tells you when somebody you follow releases a mod. Installing and building work without signing in. <a href="~/docs/publish/#profile">Setting up an author profile</a>.',
        },

        { k: 'h2', t: 'Settings', id: 'settings' },
        {
          k: 'list',
          items: [
            '<b>Language and scale.</b> The interface language and the size of the window\'s contents.',
            '<b>Path to Dota 2.</b> Found automatically. Point to it by hand if you keep the game somewhere unusual.',
            '<b>Download cache.</b> Archives kept so you do not download them twice. Clearing it touches nothing installed.',
            '<b>Download proxy.</b> For networks that block the download addresses.',
            '<b>Game: the item table.</b> See what the app changed in the game\'s own files, and put them back to Valve\'s with one press.',
            '<b>Beta versions.</b> Test builds for accounts on the testers\' list.',
          ],
        },

        { k: 'h2', t: 'When something breaks', id: 'repair' },
        {
          k: 'list',
          items: [
            '<b>Repair the app.</b> In Settings. It restores the game patch, finds lost mod files and clears what got stuck.',
            '<b>After a Dota update.</b> The app notices the patch and puts its work back by itself. It waits until Dota closes.',
            '<b>Export report.</b> In Settings, under Diagnostics. A zip with the game path, the mod list and the recent log, for the <a href="~/docs/troubleshooting/">support channel</a>.',
          ],
        },
      ],
    },
  },
  ru: {
    features: {
      slug: 'features',
      title: 'Возможности Dota 2 Mod Manager: все функции и как ими пользоваться',
      h1: 'Все функции, и где их найти',
      description:
        'Гайд по всему Dota 2 Mod Manager: каталог, «Мои моды», пресеты, конструктор предметов и все инструменты Мастерской: где что лежит и как этим пользоваться.',
      lead: 'В приложении пять вкладок: Каталог, Предметы, Мастерская, Мои моды и Пресеты, а ещё Главная и Настройки. Здесь они идут по порядку: где лежит каждая функция и что нажимать.',
      card: 'Всё приложение на одной странице: что делает каждая функция, где она лежит и как ей пользоваться.',
      updated: '2026-12-24',
      blocks: [
        { k: 'h2', t: 'Главная', id: 'home' },
        {
          k: 'p',
          t: 'Приложение открывается на Главной, а вернуться на неё можно по логотипу в левом верхнем углу. Она умещается на одном экране: входы в разделы, новые моды каталога, что поменялось в этой версии и всё ли в порядке с игрой и модами. Наверху крупно стоит версия, нажми на неё, и откроется весь список изменений.',
        },

        { k: 'h2', t: 'Перед первым инструментом', id: 'first' },
        {
          k: 'p',
          t: 'Модам из каталога и большинству инструментов хватает самого приложения. Иногда нужны две вещи:',
        },
        {
          k: 'list',
          items: [
            '<b>ffmpeg.</b> Читает картинки, видео и песни, которые приложение само открыть не может. Окно спросит и скачает его один раз.',
            '<b>Dota 2 Workshop Tools.</b> Бесплатное DLC от Valve в Steam с компилятором Valve. Звуки, эффекты и интерфейс приложение собирает своим компилятором, а лоу-поли земле в «Своей карте» нужен компилятор Valve. <a href="~/docs/troubleshooting/#workshop-tools">Как поставить</a>.',
          ],
        },

        { k: 'h2', t: 'Каталог', id: 'catalog' },
        {
          k: 'p',
          t: 'В каталоге {mods} модов, разложенных так, как их разложили авторы. Слева список разделов: герои, эффекты предметов, ландшафты, звуки, курсоры и остальное.',
        },
        {
          k: 'steps',
          items: [
            ['Найди мод', 'Введи название, героя или автора в поиск, или открой раздел и отфильтруй его тегами сверху.'],
            ['Посмотри', 'Нажми на карточку. В окне мода его картинки или ролик, стили и автор.'],
            ['Поставь', 'Нажми «Установить». Приложение скачает мод, выберет свободный слот pak и положит его на место. Дота подхватит мод при следующем запуске.'],
          ],
        },
        {
          k: 'list',
          items: [
            '<b>Несколько сразу.</b> Плюс на карточке кладёт мод в список установки. Открой список справа вверху и поставь всё разом.',
            '<b>Избранное.</b> Сердечко на карточке сохраняет мод в раздел «Избранное».',
            '<b>Моды 18+.</b> Скрыты, пока не включишь их в настройках.',
            '<b>Наборы с сайта.</b> Отбери моды в <a href="~/catalog/">каталоге на сайте</a> и отправь их в приложение одной ссылкой.',
          ],
        },

        { k: 'h2', t: 'Предметы: конструктор', id: 'items' },
        {
          k: 'p',
          t: 'Во вкладке «Предметы» все герои. Открой героя: у каждого слота своя строка со всеми предметами игры для него, это наборы, арканы, персоны, стили и эффекты. Набор заполняет свои слоты сразу, а в самом слоте выбирается эффект и стиль. Включи 3D-просмотр, и герой встанет на сцене в том, что ты выбрал. <b>Мои образы</b> хранят образ, чтобы к нему вернуться. Подробно в <a href="~/docs/builder/">гайде по конструктору</a>.',
        },

        { k: 'h2', t: 'Перекраска героя', id: 'paint' },
        {
          k: 'p',
          t: '<b>Где:</b> открой героя в «Предметах» и нажми «Перекрасить» рядом с именем героя. Выбери цвет сразу для всех частей или для каждого слоя отдельно: тело, оружие, способности, атака, предметы, иконка и портрет.',
        },
        {
          k: 'note',
          t: 'Цвет ложится там, где игра хранит его числом. Часть эффектов красит текстуры, и просмотр показывает, какие части цвет взяли.',
        },

        { k: 'h2', t: 'Свой цвет предмета', id: 'colors' },
        {
          k: 'p',
          t: '<b>Где:</b> открой героя в «Предметах», выбери предмет в его слоте и перейди на вкладку «Самоцветы». Выбери призматический самоцвет игры или свой цвет, посмотри на герое в 3D и нажми «Сохранить цвет». Работает для Fractal Horns of Inner Abysm, Span of Sorrow и Scythes of Sorrow Террорблейда, Swine of the Sunken Galley Течиса и Severing Crest Разора. Если предмет уже есть у тебя в игре, «Только эффекты» покрасит одни его эффекты.',
        },

        { k: 'h2', t: 'Мастерская', id: 'workshop' },
        {
          k: 'p',
          t: 'Мастерская умещается на одном экране: четырнадцать карточек, и на каждой нарисовано, что меняет её инструмент. Наведи мышь, чтобы прочитать, что он делает, и нажми, чтобы открыть. Зелёная точка значит, что сейчас что-то стоит. Большинство инструментов собирают мод, он попадает в «Мои моды», там выключается и удаляется как любой другой.',
        },
        {
          k: 'note',
          t: 'Конструктор героев, перекраска и цвет предмета открываются у героя в «Предметах», свой VPK ставится в «Моих модах». Поиск в каталоге тоже находит инструменты: набери «перекраска» или «звуки», и инструмент встанет над модами.',
        },

        { k: 'h2', t: 'Своя карта', id: 'map' },
        {
          k: 'p',
          t: '<b>Где:</b> Мастерская, «Своя карта». Собираешь карту и сразу видишь её в 3D, ставится она одним модом.',
        },
        {
          k: 'list',
          items: [
            '<b>Ландшафт и погода.</b> Ландшафт берётся основой. Погода записывается в саму карту, со своим светом и туманом.',
            '<b>Деревья.</b> Свой набор на каждую сторону: наборы из игры и моды на деревья из каталога.',
            '<b>Башни.</b> Башни любого события игры, одни для Света и другие для Тьмы.',
            '<b>Земля.</b> Её можно затемнить или выложить плоскими лоу-поли треугольниками.',
          ],
        },

        { k: 'h2', t: 'Оптимизация карты', id: 'decor' },
        {
          k: 'p',
          t: '<b>Где:</b> Мастерская, «Оптимизация карты». Убирает лишнее с карты, которая стоит, ради FPS. Выбери детализацию от «Оригинал» до «Минимум» или двигай ползунки сам: растения, камни, вода, свет, эффекты, погода и граница тумана. После обновления Доты приложение соберёт её заново.',
        },

        { k: 'h2', t: 'Портреты героев', id: 'portraits' },
        {
          k: 'p',
          t: '<b>Где:</b> Мастерская, «Портреты героев». Поставь герою свою картинку и свой ролик в выборе героя. Картинка обрезается по центру под портрет игры. Ролик идёт до 12 секунд, без звука, по кругу.',
        },

        { k: 'h2', t: 'Иконки способностей', id: 'icons' },
        {
          k: 'p',
          t: '<b>Где:</b> Мастерская, «Иконки способностей». Выбери героя и замени иконку способности на иконку от его арканы, стиля или набора. Сам предмет надевать не нужно.',
        },

        { k: 'h2', t: 'Свои звуки', id: 'sounds' },
        {
          k: 'steps',
          items: [
            ['Открой', 'Мастерская, «Свои звуки».'],
            ['Выбери звук', 'Выбери героя и его звук. Найденный матч, пинги и колесо чата лежат в «Матч, пинги и чат» вверху списка, руны и курьер в «Руны, курьер и общие звуки».'],
            ['Выбери файл', 'WAV до 30 секунд. Реши, заменит он звук игры или ляжет поверх, и задай громкость.'],
            ['Поставь', 'Звук соберёт компилятор самого приложения, Workshop Tools не нужны.'],
          ],
        },

        { k: 'h2', t: 'Своя музыка', id: 'music' },
        {
          k: 'p',
          t: '<b>Где:</b> Мастерская, «Своя музыка». Добавь песни в MP3, WAV, FLAC или OGG, и они заиграют вместо музыки Доты в меню и в матче. Отметь песню «Для драк» или «Для Рошана», и игра включит её в этот момент.',
        },

        { k: 'h2', t: 'Фон главного меню', id: 'background' },
        {
          k: 'p',
          t: '<b>Где:</b> Мастерская, «Фон главного меню». Выбери картинку, GIF или видео до 30 секунд, потом задай затемнение и размытие. Ролик повторяется по кругу.',
        },

        { k: 'h2', t: 'Редактор интерфейса', id: 'hud' },
        {
          k: 'steps',
          items: [
            ['Открой', 'Мастерская, «Редактор интерфейса».'],
            ['Двигай панели', 'На плане экрана четырнадцать панелей. Тащи мышью, а стрелками сдвигай на пиксель.'],
            ['Настрой панель', 'Нажми на неё, чтобы задать размер, оттенок и непрозрачность или убрать совсем.'],
            ['Поставь', 'Стиль соберёт само приложение. Если включён мод на HUD, твоя раскладка ляжет поверх него.'],
          ],
        },

        { k: 'h2', t: 'Свой курсор', id: 'cursor' },
        {
          k: 'p',
          t: '<b>Где:</b> Мастерская, «Свой курсор». Поставь одним кликом целый набор курсоров из игры или меняй курсоры по одному: на курсор из другого набора или на свою картинку. Приложение нарисует все четыре размера из настроек Доты.',
        },

        { k: 'h2', t: 'Ранг и уровни героев', id: 'rank' },
        {
          k: 'p',
          t: '<b>Где:</b> Мастерская, «Ранг и уровни героев». Выбери медаль от Рекрута до Титана, а в конце Топ 5000, Топ 100 или Топ 10, и задай уровни Dota Plus каждому герою или всем сразу. Это меняет только твой экран: другие игроки видят настоящие ранг и уровни.',
        },

        { k: 'h2', t: 'Сетки героев', id: 'grids' },
        {
          k: 'p',
          t: '<b>Где:</b> Мастерская, «Сетки героев». Кладёт сетки в выбор героя в самой игре рядом с твоими: по проценту побед, по атрибутам и по частоте пиков этого патча. В этом же окне каждая сетка включается и выключается.',
        },

        { k: 'h2', t: 'Что видно в матче', id: 'match' },
        {
          k: 'p',
          t: '<b>Где:</b> Мастерская, «Что видно в матче». Одно окно с переключателями для твоего экрана:',
        },
        {
          k: 'list',
          items: [
            '<b>Герои.</b> Твой вид на всех, кто играет героем, которого ты собрал, стандартная косметика у всех или портреты Valve вместо портретов от арканы.',
            '<b>Варды и курьеры.</b> Стандартные варды и курьеры у всех игроков и кольца обзора у вардов, которые ты видишь.',
            '<b>Dota Plus и чат.</b> Всё, что показывает Dota Plus, без подписки, и все смайлики в чате.',
          ],
        },
        {
          k: 'note',
          t: 'Облик героев, варды и курьеры ставятся обычными файлами. Dota Plus и смайлики приложение прописывает в <code>gameinfo.gi</code> игры, они заработают после перезапуска Доты. <a href="~/docs/safe/">Что приложение пишет в игру</a>.',
        },

        { k: 'h2', t: 'Редактор эффектов', id: 'effects' },
        {
          k: 'steps',
          items: [
            ['Открой', 'Мастерская, «Редактор эффектов».'],
            ['Найди эффект', 'Выбери героя и способность слева или ищи по имени файла. В игре их около 82 000.'],
            ['Измени', 'Двигай ползунки размера, количества, времени жизни и скорости, задай цвет. Просмотр проигрывает каждую правку.'],
            ['Поставь', 'Правки соберутся в один мод. «Уже изменённые» покажут, что ты менял.'],
          ],
        },
        {
          k: 'note',
          t: 'Просмотр примерный. Форму спрайтов и следы точно показывает только игра.',
        },

        { k: 'h2', t: 'Кабинет автора', id: 'creator' },
        {
          k: 'p',
          t: '<b>Где:</b> Мастерская, «Кабинет автора». Собери мод в архив по правилам каталога, с названием, категорией, стилями, обложкой и описанием, и отправь его в каталог. Черновики остаются на твоём компьютере.',
        },

        { k: 'h2', t: 'Свои моды', id: 'own' },
        {
          k: 'list',
          items: [
            '<b>Поставить свой VPK.</b> «Мои моды», кнопки «Импорт VPK» и «Импорт папки» наверху. Или перетащи файл в окно. Приложение само узнает героя и предметы.',
            '<b>Мод с помощью ИИ.</b> Опиши мод словами, ИИ-ассистент соберёт его из файлов игры. <a href="~/docs/ai-mods/">Пошаговый гайд</a>.',
          ],
        },

        { k: 'h2', t: 'Мои моды', id: 'my-mods' },
        {
          k: 'p',
          t: 'Здесь лежит всё, что ты поставил или собрал, каким бы инструментом это ни было сделано.',
        },
        {
          k: 'list',
          items: [
            '<b>Вкл и выкл.</b> Переключатель в строке. Мод остаётся в библиотеке, папка игры остаётся чистой.',
            '<b>Порядок загрузки.</b> Перетащи строку. Если у двух модов один файл, побеждает тот, что выше, и приложение показывает, кто кого перекрывает.',
            '<b>Главный переключатель.</b> Внизу справа. Выключил, и игра запускается вообще без модов. Удобно перед турниром или чтобы исключить моды из проверки.',
            '<b>Паки.</b> Отметь несколько модов и нажми «Объединить в пак». Игра грузит примерно 99 отдельных паков, а пак занимает один слот.',
            '<b>Импорт.</b> «Импорт VPK» берёт файл, «Импорт папки» берёт все .vpk из папки.',
            '<b>Привязка к каталогу.</b> Мод, поставленный вручную, после привязки получает картинку и обновления.',
            '<b>Обновления.</b> Баннер сверху скажет, что вышла новая версия мода, а одна кнопка её поставит.',
            '<b>Удаление.</b> Отметь и удали, а остальные действия лежат в меню по правому клику на строке.',
          ],
        },

        { k: 'h2', t: 'Пресеты', id: 'presets' },
        {
          k: 'steps',
          items: [
            ['Сохрани', 'Назови пресет и нажми «Сохранить текущее состояние». Он запомнит моды и образы.'],
            ['Примени', 'Одна кнопка включает ровно то, что в пресете, а всё остальное выключает.'],
            ['Поделись', '«Поделиться» даёт ссылку. Кто её откроет, получит такую же сборку, недостающие моды скачаются. То же самое без интернета делает файл .d2mm.'],
          ],
        },
        { k: 'p', t: 'Ниже своих лежат пресеты сообщества: готовые сборки, которые опубликовали другие игроки. Ищи по названию, автору или моду внутри, смотри состав, оценивай и ставь. Чтобы опубликовать свой, нажми правой кнопкой на его карточку. <a href="~/docs/publish/#preset">Как опубликовать пресет</a>.' },

        { k: 'h2', t: 'Профиль, лайки и подписки', id: 'profile' },
        {
          k: 'p',
          t: 'Войди через Discord, и у тебя будет профиль с модами, значками, ссылками и пресетами. Можно лайкать моды, оценивать пресеты и подписываться на авторов: приложение скажет, когда у них выйдет новый мод. Ставить и собирать моды можно и без входа. <a href="~/docs/publish/#profile">Как настроить профиль автора</a>.',
        },

        { k: 'h2', t: 'Настройки', id: 'settings' },
        {
          k: 'list',
          items: [
            '<b>Язык и масштаб.</b> Язык интерфейса и размер всего в окне.',
            '<b>Путь к Dota 2.</b> Находится сам. Если игра лежит в необычном месте, укажи вручную.',
            '<b>Кэш загрузок.</b> Архивы, чтобы не качать дважды. Очистка не трогает установленное.',
            '<b>Прокси загрузок.</b> Для сетей, где адреса загрузки закрыты.',
            '<b>Игра: таблица предметов.</b> Видно, что приложение поменяло в файлах самой игры, и одной кнопкой можно вернуть всё как у Valve.',
            '<b>Бета-версии.</b> Тестовые сборки для аккаунтов из списка тестеров.',
          ],
        },

        { k: 'h2', t: 'Если что-то сломалось', id: 'repair' },
        {
          k: 'list',
          items: [
            '<b>Починить приложение.</b> В настройках. Возвращает патч игры, ищет пропавшие файлы модов и убирает застрявшее.',
            '<b>После обновления Доты.</b> Приложение само замечает патч и возвращает свою работу. Если Дота запущена, ждёт, пока она закроется.',
            '<b>Экспортировать отчёт.</b> В настройках, в блоке «Диагностика». Архив с путём к игре, списком модов и последними записями журнала для <a href="~/docs/troubleshooting/">поддержки</a>.',
          ],
        },
      ],
    },
  },
};
