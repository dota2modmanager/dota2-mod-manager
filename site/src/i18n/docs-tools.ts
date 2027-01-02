/**
 * The two guides about what the app builds rather than installs: the item builder and the Workshop.
 * Merged into the rest in docs.ts. Their pictures are in doc-shots.ts.
 */
import type { Doc } from './docs.ts';

type Slug = 'builder' | 'workshop';

const en: Record<Slug, Doc> = {
  builder: {
    slug: 'builder',
    title: 'Dota 2 item builder: any item on any hero, with a 3D preview',
    h1: 'The item builder: any item on any hero',
    description:
      'Dress a Dota 2 hero in sets, arcanas and items from the game on your own screen, see it in a live 3D preview first, and save the look.',
    lead: 'Open a hero, pick an item for each slot and watch it on the hero in 3D before anything reaches the game. Everything you can pick comes from your own game files, so nothing is downloaded and a new item appears when Valve adds it.',
    card: 'Sets, arcanas and single items on any hero, a live 3D preview, and which picks need the item table.',
    updated: '2026-11-16',
    blocks: [
      { k: 'h2', t: 'What it does', id: 'what' },
      {
        k: 'p',
        t: 'The Items tab lists every hero. Choose one and you get a changing room: one row for each slot the hero has, with every item the game holds for that slot, styles included. Only your screen shows the result. Your account gets no item and the other players see the hero as usual.',
      },

      { k: 'h2', t: 'Building a look', id: 'build' },
      {
        k: 'steps',
        items: [
          ['Open the hero', 'Go to Items and click the hero.'],
          ['Pick the items', 'Click a slot, search by name, and pick an item. A set fills every slot it covers at once.'],
          ['Check it in 3D', 'Turn on the 3D preview and look from every side before you apply anything.'],
          ['Apply', 'The app builds the look and installs it. Dota picks it up the next time it starts.'],
        ],
      },

      { k: 'h2', t: 'The 3D preview', id: 'preview' },
      {
        k: 'list',
        items: [
          'Items follow the hero\'s bones, the way they do in a match.',
          'The hero stands in the mods you have on. Drag to turn him, as on Dota\'s own hero page, and double click to face him forward again.',
          'The list above the stage plays any animation of the hero, and the motions follow what the hero wears.',
          'Wearables play their own animations, second models show, and parts an item hides disappear.',
        ],
      },

      { k: 'h2', t: 'Files, and when the item table comes in', id: 'files' },
      {
        k: 'p',
        t: 'Hero items install as ordinary files. The app leaves <code>gameinfo</code> and the signature file alone and asks for nothing. Those files carry an item\'s effects, its material set, the hero\'s motions, the parts it hides and its second model.',
      },
      {
        k: 'p',
        t: 'A few picks need more than files: kill effects, HUD skins, emblems and a few others. The window names them before you apply. They use the item table, which asks once and can be reverted byte for byte. <a href="~/docs/safe/">What the app writes into the game</a>.',
      },

      { k: 'h2', t: 'An unusual effect on an item', id: 'unusual' },
      {
        k: 'p',
        t: 'The slot\'s Effects tab adds an unusual effect to any item you picked, next to the effects it has of its own. Kinetic gems go on any item too.',
      },
      {
        k: 'p',
        t: 'The effect spreads over the item itself, not around it. The item is sewn into the hero\'s body with its effect, and its own effects stay on the points of the item they were made for. Some items stay a separate model and carry the effect there: one that moves by itself (a mount that flaps its wings, a cape), an arcana, an item that changes the hero\'s animations, model or ability effects, and an item with facial morphs.',
      },
      {
        k: 'p',
        t: 'A courier\'s effect, such as Ethereal Flame, Trail of Burning Doom or Touch of Frost, goes on the hero\'s whole body and its mount, the way a courier wears it, and the item it was picked with stays as it is.',
      },
      {
        k: 'faq',
        items: [
          ['Do the other players see my items?', 'No. The look is drawn on your screen alone. Your account owns nothing new.'],
          ['What happens after a Dota patch?', 'The app checks its work after an update and rebuilds what the patch changed. <a href="~/docs/troubleshooting/">When something still looks wrong</a>.'],
          ['Can I take it all off?', 'Yes. Your looks sit in My mods with every other mod: switch one off or delete it.'],
        ],
      },
    ],
  },

  workshop: {
    slug: 'workshop',
    title: 'Dota 2 modding tools: effects editor, HUD editor, map, sounds',
    h1: 'The Workshop: edit the game without Source 2 tools',
    description:
      'Change any Dota 2 effect, move HUD panels, build your own map, set your own cursor, portraits, menu background, music and sounds, all built from your own game files.',
    lead: 'The Workshop builds mods out of your own game files. You move sliders and pick colours, the app does the decompiling and packing, and the result lands in My mods like any other mod.',
    card: 'The effects editor, the HUD editor, the map, portraits, icons, the cursor, sounds, music and the rest.',
    updated: '2026-12-24',
    blocks: [
      { k: 'h2', t: 'What is in it', id: 'what' },
      {
        k: 'p',
        t: 'One screen of fourteen cards, each a picture of what its tool changes: maps, portraits, icons, medals, cursors. Point at a card to read what the tool does and click to open it. A green dot on a card says that something of its is on right now.',
      },
      {
        k: 'p',
        t: 'To dress a hero, repaint one or colour an item, go to Items. <a href="~/docs/features/">Where each function lives</a>.',
      },

      { k: 'h2', t: 'Effects editor', id: 'effects' },
      {
        k: 'p',
        t: 'Open any of the game\'s 82,000 effects through a hero, an ability, an item or a search by name, then change its size, count, lifetime, speed and colour. An ability opens as one effect with all its files changing together, and a checkbox adds the versions from items, such as an arcana\'s. The picture plays the changed effect after each edit. Edited effects rebuild themselves after a Dota update.',
      },

      { k: 'h2', t: 'HUD editor', id: 'hud' },
      {
        k: 'p',
        t: 'A plan of your screen with fourteen of the game\'s panels on it. Drag a panel, nudge it by a pixel with the arrow keys, resize it, tint it, fade it or hide it. A moved minimap or bottom bar keeps its place when you mirror the HUD in the game\'s settings.',
      },

      { k: 'h2', t: 'Map', id: 'map' },
      {
        k: 'list',
        items: [
          '<b>Own map.</b> Terrain, weather, trees and towers put together in 3D, with a different set for Radiant and Dire.',
          '<b>Map optimization.</b> Plants, stones, lights and effects taken off the map you have on, for more FPS.',
        ],
      },

      { k: 'h2', t: 'Heroes and sound', id: 'hero' },
      {
        k: 'list',
        items: [
          '<b>Hero portraits.</b> Your picture and clip for a hero in the hero picker.',
          '<b>Ability icons.</b> Icons from a hero\'s arcanas, styles and sets.',
          '<b>Your own sounds.</b> Abilities, pings, runes and match found: your file instead of the game\'s sound, or on top of it.',
          '<b>Your own music.</b> Your songs in the menu and in a match, with some kept for fights and for Roshan.',
        ],
      },

      { k: 'h2', t: 'Interface', id: 'ui' },
      {
        k: 'list',
        items: [
          '<b>Main menu background.</b> A picture, a GIF or a video in place of the main menu\'s.',
          '<b>Own cursor.</b> A cursor set from the game, or your own pictures.',
          '<b>Rank and hero levels.</b> A medal and Dota Plus levels of your choice on your screen. Only you see them.',
          '<b>Hero grids.</b> Heroes by win rate, by attribute and by pick rate this patch.',
          '<b>What you see in a match.</b> Hero looks, wards and couriers, Dota Plus and the chat emoticons, in one window.',
        ],
      },

      { k: 'h2', t: 'For mod authors', id: 'own' },
      {
        k: 'list',
        items: [
          '<b>Author\'s desk.</b> Package your mod to the catalog\'s rules, with styles and a cover, and send it to the catalog.',
        ],
      },

      { k: 'h2', t: 'In Items and My mods', id: 'elsewhere' },
      {
        k: 'list',
        items: [
          '<b><a href="~/docs/builder/">Hero builder.</a></b> Items. Any item from the game on any hero, with a 3D preview.',
          '<b><a href="~/docs/features/#paint">Hero recolour.</a></b> Items: open a hero and press Recolour. The body, the weapon and the effects in your own colours, part by part.',
          '<b><a href="~/docs/features/#colors">Item colours.</a></b> Items: the Gems tab of an item that has one, such as Terrorblade\'s arcana.',
          '<b><a href="~/docs/own-mods/">Your own VPK.</a></b> My mods: Import VPK or Import folder.',
          '<b><a href="~/docs/ai-mods/">Mods with AI.</a></b> On this site: describe the mod and an AI assistant builds it from the game\'s files.',
        ],
      },
      {
        k: 'faq',
        items: [
          ['Do I need Valve\'s Workshop Tools?', 'For one thing: the low-poly ground in Own map. The app has a compiler of its own for sounds, effects and the HUD.'],
          ['Does any of this give an advantage?', 'No. The tools change how the game looks on your screen. <a href="~/docs/safe/">What the app does and does not touch</a>.'],
        ],
      },
    ],
  },
};

const ru: Record<Slug, Doc> = {
  builder: {
    slug: 'builder',
    title: 'Конструктор предметов Dota 2: любой предмет на любого героя, 3D-просмотр',
    h1: 'Конструктор предметов: любой предмет на любого героя',
    description:
      'Одень героя Доты 2 в сеты, арканы и предметы из игры на своём экране, посмотри результат в живом 3D и сохрани образ.',
    lead: 'Открой героя, выбери предмет на каждый слот и посмотри его на герое в 3D ещё до того, как что-то попадёт в игру. Всё, что можно выбрать, берётся из файлов твоей игры: ничего не скачивается, а новый предмет появляется сам, когда его добавит Valve.',
    card: 'Сеты, арканы и отдельные предметы на любого героя, живой 3D-просмотр и какому выбору нужна таблица предметов.',
    updated: '2026-11-16',
    blocks: [
      { k: 'h2', t: 'Что он делает', id: 'what' },
      {
        k: 'p',
        t: 'На вкладке «Предметы» лежат все герои. Выбери героя, и откроется примерочная: строка на каждый его слот, в ней все предметы игры для этого слота вместе со стилями. Результат виден только на твоём экране. На аккаунт ничего не добавляется, другие игроки видят героя как обычно.',
      },

      { k: 'h2', t: 'Как собрать образ', id: 'build' },
      {
        k: 'steps',
        items: [
          ['Открой героя', 'Зайди в «Предметы» и нажми на героя.'],
          ['Выбери предметы', 'Нажми на слот, найди предмет по названию и выбери его. Сет заполняет сразу все свои слоты.'],
          ['Проверь в 3D', 'Включи 3D-просмотр и посмотри со всех сторон, прежде чем применять.'],
          ['Примени', 'Приложение соберёт образ и поставит его. Дота подхватит его при следующем запуске.'],
        ],
      },

      { k: 'h2', t: '3D-просмотр', id: 'preview' },
      {
        k: 'list',
        items: [
          'Предметы следуют за костями героя, как в матче.',
          'Герой стоит в тех модах, которые у тебя включены. Тяни, чтобы повернуть его, как на странице героя в Доте, двойной щелчок ставит его лицом.',
          'Список над сценой запускает любую анимацию героя, а движения зависят от того, что на нём надето.',
          'Предметы играют свои анимации, вторые модели видны, а части, которые предмет скрывает, исчезают.',
        ],
      },

      { k: 'h2', t: 'Файлы, и когда нужна таблица предметов', id: 'files' },
      {
        k: 'p',
        t: 'Предметы героев ставятся обычными файлами. Приложение не трогает <code>gameinfo</code> и файл подписей и ни о чём не спрашивает. В этих файлах лежат эффекты предмета, его набор материалов, движения героя, скрытые части и вторая модель.',
      },
      {
        k: 'p',
        t: 'Некоторым выборам файлов мало: эффектам убийства, интерфейсу игры, эмблемам и ещё нескольким. Окно называет их до применения. Они работают через таблицу предметов: она один раз спрашивает разрешение и откатывается байт в байт. <a href="~/docs/safe/">Что приложение пишет в игру</a>.',
      },

      { k: 'h2', t: 'Необычный эффект на предмете', id: 'unusual' },
      {
        k: 'p',
        t: 'Во вкладке «Эффекты» слота на любой выбранный предмет вешается необычный эффект (unusual), рядом с его собственными эффектами. Кинетические камни тоже ставятся на любой предмет.',
      },
      {
        k: 'p',
        t: 'Эффект растекается по самому предмету, а не висит рядом. Предмет вшивается в тело героя вместе с эффектом, а его собственные эффекты остаются на тех точках предмета, для которых сделаны. Некоторые предметы остаются отдельной моделью, и эффект строится на них: тот, что двигается сам (маунт с крыльями, плащ), аркана, предмет, который меняет анимации, модель или эффекты способностей героя, и предмет с лицевыми морфами.',
      },
      {
        k: 'p',
        t: 'Эффект курьера, например Ethereal Flame, Trail of Burning Doom или Touch of Frost, ложится на всё тело героя и его маунта, как его носит курьер, а предмет, с которым его выбрали, остаётся как есть.',
      },
      {
        k: 'faq',
        items: [
          ['Другие игроки видят мои предметы?', 'Нет. Образ рисуется только на твоём экране. На аккаунте ничего нового не появляется.'],
          ['Что будет после патча Доты?', 'После обновления приложение проверяет свою работу и пересобирает то, что изменил патч. <a href="~/docs/troubleshooting/">Если что-то всё равно выглядит не так</a>.'],
          ['Можно всё убрать?', 'Да. Образы лежат в «Моих модах» вместе с остальными модами: выключи или удали.'],
        ],
      },
    ],
  },

  workshop: {
    slug: 'workshop',
    title: 'Инструменты для модов Dota 2: редактор эффектов, HUD, карта, звуки',
    h1: 'Мастерская: правь игру без инструментов Source 2',
    description:
      'Меняй любой эффект Доты 2, двигай панели HUD, собери свою карту, поставь свой курсор, портреты, фон меню, музыку и звуки. Всё собирается из файлов твоей игры.',
    lead: 'Мастерская собирает моды из файлов твоей игры. Ты двигаешь ползунки и выбираешь цвета, приложение само декомпилирует и упаковывает, а результат попадает в «Мои моды», как любой другой мод.',
    card: 'Редактор эффектов, редактор интерфейса, карта, портреты, иконки, курсор, звуки, музыка и остальное.',
    updated: '2026-12-24',
    blocks: [
      { k: 'h2', t: 'Что внутри', id: 'what' },
      {
        k: 'p',
        t: 'Один экран, четырнадцать карточек, на каждой нарисовано, что меняет её инструмент: карты, портреты, иконки, медали, курсоры. Наведи мышь, чтобы прочитать, что он делает, и нажми, чтобы открыть. Зелёная точка на карточке значит, что сейчас что-то стоит.',
      },
      {
        k: 'p',
        t: 'Одеть героя, перекрасить его или покрасить предмет можно в «Предметах». <a href="~/docs/features/">Где лежит каждая функция</a>.',
      },

      { k: 'h2', t: 'Редактор эффектов', id: 'effects' },
      {
        k: 'p',
        t: 'Открой любой из 82 000 эффектов игры через героя, способность, предмет или поиск по названию и поменяй размер, количество, время жизни, скорость и цвет. Способность открывается как один эффект, все её файлы меняются вместе, а галочка добавляет версии из предметов, например из арканы. Картинка проигрывает изменённый эффект после каждой правки. После обновления Доты правленые эффекты пересобираются сами.',
      },

      { k: 'h2', t: 'Редактор интерфейса', id: 'hud' },
      {
        k: 'p',
        t: 'План твоего экрана с четырнадцатью панелями игры. Панель можно перетащить, сдвинуть стрелками на пиксель, изменить размер, подкрасить, сделать прозрачнее или скрыть. Сдвинутая миникарта или нижняя панель остаются на месте, если отзеркалить HUD в настройках игры.',
      },

      { k: 'h2', t: 'Карта', id: 'map' },
      {
        k: 'list',
        items: [
          '<b>Своя карта.</b> Ландшафт, погода, деревья и башни собираются в 3D, у Света и Тьмы наборы свои.',
          '<b>Оптимизация карты.</b> Убирает растения, камни, свет и эффекты с карты, которая стоит, ради FPS.',
        ],
      },

      { k: 'h2', t: 'Герои и звук', id: 'hero' },
      {
        k: 'list',
        items: [
          '<b>Портреты героев.</b> Своя картинка и свой ролик героя в выборе героя.',
          '<b>Иконки способностей.</b> Иконки от арканы, стиля или набора этого героя.',
          '<b>Свои звуки.</b> Способности, пинги, руны, найденный матч: твой файл вместо звука игры или поверх него.',
          '<b>Своя музыка.</b> Твои песни в меню и в матче, отдельные для драк и для Рошана.',
        ],
      },

      { k: 'h2', t: 'Интерфейс', id: 'ui' },
      {
        k: 'list',
        items: [
          '<b>Фон главного меню.</b> Картинка, GIF или видео вместо стандартного фона.',
          '<b>Свой курсор.</b> Набор курсоров из игры или свои картинки.',
          '<b>Ранг и уровни героев.</b> Своя медаль и уровни Dota Plus на твоём экране. Видишь только ты.',
          '<b>Сетки героев.</b> Герои по проценту побед, по атрибутам и по частоте пиков этого патча.',
          '<b>Что видно в матче.</b> Вид героев, варды и курьеры, Dota Plus и смайлики в одном окне.',
        ],
      },

      { k: 'h2', t: 'Авторам модов', id: 'own' },
      {
        k: 'list',
        items: [
          '<b>Кабинет автора.</b> Собери свой мод по правилам каталога, со стилями и обложкой, и отправь его в каталог.',
        ],
      },

      { k: 'h2', t: 'В «Предметах» и «Моих модах»', id: 'elsewhere' },
      {
        k: 'list',
        items: [
          '<b><a href="~/docs/builder/">Конструктор героев.</a></b> «Предметы». Любой предмет из игры на любого героя, с 3D-просмотром.',
          '<b><a href="~/docs/features/#paint">Перекраска героя.</a></b> «Предметы»: открой героя и нажми «Перекрасить». Тело, оружие и эффекты в свои цвета, по частям.',
          '<b><a href="~/docs/features/#colors">Свой цвет предмета.</a></b> «Предметы»: вкладка «Самоцветы» у предметов, где она есть, например у арканы Террорблейда.',
          '<b><a href="~/docs/own-mods/">Свой VPK.</a></b> «Мои моды»: «Импорт VPK» или «Импорт папки».',
          '<b><a href="~/docs/ai-mods/">Моды с помощью ИИ.</a></b> На этом сайте: опиши мод словами, и ИИ-ассистент соберёт его из файлов игры.',
        ],
      },
      {
        k: 'faq',
        items: [
          ['Нужны инструменты Valve?', 'Для одного: для лоу-поли земли в «Своей карте». Звуки, эффекты и интерфейс приложение собирает своим компилятором.'],
          ['Это даёт преимущество в игре?', 'Нет. Инструменты меняют только картинку на твоём экране. <a href="~/docs/safe/">Что приложение трогает, а что нет</a>.'],
        ],
      },
    ],
  },
};

export const toolDocs = { en, ru };
