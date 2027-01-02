/**
 * The landing's own words, in both languages.
 *
 * Most of this is carried over from the site the project already had rather than written
 * fresh: that copy has been in front of users for months, and rewriting working text to make
 * it new is how a page loses the phrasing that earned its trust. What changed is what became
 * untrue - the old footer promised a code-signing certificate from an application that was
 * turned down, and the line that replaced it went stale when SignPath accepted a later one. On 2026-12-25 the page
 * stopped introducing a mod manager and began introducing a platform: uploads, profiles, follows,
 * likes and community presets had shipped between 4.1 and 4.8, and none of them was on it.
 *
 * No numbers live here any more. They were typed in on 2026-08-07 and had all drifted three
 * days later, so the build counts them instead: see src/lib/stats.ts. What stays here is the
 * words around them, including the plural forms, because Russian needs the noun to agree with
 * a number nobody knows in advance.
 *
 * Stars and forks are deliberately absent - there are ten of them, and a number that small
 * argues against the thing it is meant to support.
 */
export interface Landing {
  heroTitle: string;
  heroTitleAccent: string;
  /** What the product is, in one line under its name. */
  heroTag: string;
  /** Carries {mods} and {word}: the count and the noun that has to agree with it. */
  heroLead: string;
  download: string;
  /** The download button and the three files behind it. */
  dlInstaller: { title: string; note: string };
  dlPortable: { title: string; note: string };
  dlLinux: { title: string };
  dlDeb: { title: string; note: string };
  dlRpm: { title: string; note: string };
  dlAppImage: { title: string; note: string };
  dlAll: string;
  dlMirror: string;
  /** Under each number. {word} is filled from statWords so the noun matches the count. */
  statLabels: [string, string, string, string];
  /** Singular / few / many, for the first three tiles. English repeats itself, Russian does not. */
  statWords: [[string, string, string], [string, string, string], [string, string, string]];
  latest: string;
  /** Three short facts under the hero's buttons. They were one line joined with middle dots. */
  heroTicks: [string, string, string];
  /** The hero's second button, to the catalog. */
  browse: string;
  /** The fourth number: heroes with sets of their own. Carries {word}, agreeing with the count. */
  statHeroes: string;
  statHeroWords: [string, string, string];
  /** Authors with a page of their own (src/lib/authors.ts). */
  statAuthors: string;
  statAuthorWords: [string, string, string];

  /** What makes it a platform: what people do for each other here. The template draws each tile by its place. */
  platformTitle: string;
  platformLead: string;
  platform: [[string, string], [string, string], [string, string], [string, string], [string, string]];
  /** The three stages of an upload, as the publish tile shows them. */
  publishSteps: [string, string, string];
  /** The words on the author's card: mods, follow, and the sections of a profile. */
  authorCard: { mods: [string, string, string]; follow: string; tabs: [string, string, string, string] };
  presetsAlt: string;
  like: string;
  downloadsWord: string;

  /** Search the catalog from the landing. finderLead carries {mods} and {word}. */
  finderTitle: string;
  finderLead: string;
  finderPlaceholder: string;
  finderAll: string;
  finderEmpty: string;

  /** The screenshots and the clip, as one set of tabs. */
  showTitle: string;
  showVideo: string;

  /** The heroes with the most mods. heroesAll carries {count}. */
  heroesTitle: string;
  heroesLead: string;
  heroesAll: string;

  /** Each step, done by hand and done by the app: [step, by hand, with the app]. */
  compareTitle: string;
  compareLead: string;
  compareCols: [string, string];
  compare: Array<[string, string, string]>;

  /** Under the download, on a phone only: the app is for a computer, and a way to send the link. */
  phoneNote: string;
  phoneShare: string;
  phoneShared: string;

  /** The hunt's reward, said once and then out of the way. */
  huntClose: string;
  huntHint: string;

  filmCaption: string;
  filmPlay: string;

  /** The walkthrough somebody else filmed, and the credit that goes with it. */
  creatorTitle: string;
  creatorKicker: string;
  creatorName: string;
  creatorLead: string;
  creatorWatch: string;
  creatorChannel: string;
  creatorAlt: string;

  shotCatalog: string;
  shotBuilder: string;
  shotWorkshop: string;
  shotEffects: string;
  shotHud: string;
  shotLibrary: string;
  shotHome: string;
  shotLabels: [string, string, string, string, string, string];
  /** Accessible name for the tab list that switches between the screenshots. */
  shotsTablist: string;

  huntComplete: string;
  /** Shown to somebody who arrived on a link from a person who found all eight. */
  huntShared: string;

  /** The tools that make mods, as one section. makeLead may carry a link. */
  makeTitle: string;
  makeLead: string;
  make: Array<[string, string, string]>;
  /** The link under the tools, to the guide with all of them. */
  makeAll: string;
  /** What sets the app apart. edgeLead may carry a link. */
  edgeTitle: string;
  edgeLead: string;
  edges: Array<[string, string]>;

  whatTitle: string;
  cards: Array<[string, string]>;

  trustTitle: string;
  trustLead: string;
  /** One of these carries {releases}/{downloads} and their agreeing nouns, filled from stats. */
  trustFacts: Array<[string, string]>;
  smartscreenTitle: string;
  smartscreen: string;
  /** The warning about renamed, closed or paid copies of the app, and its link to the guide. */
  copiesTitle: string;
  copies: string;
  copiesLink: string;

  faqTitle: string;
  faq: Array<[string, string]>;

  ctaTitle: string;
  ctaLead: string;
  ctaMeta: string;
  linkGithub: [string, string];
  linkDiscord: [string, string];
}

export const landing: Record<'en' | 'ru', Landing> = {
  en: {
    heroTitle: 'Dota 2',
    heroTitleAccent: 'Mod Manager',
    heroTag: 'The modding platform for Dota 2',
    heroLead: 'Find custom skins and mods for Dota 2, or make your own in the Workshop. Upload them to the catalog, share whole setups and follow the authors you like. {mods} {word} are waiting, all of them free.',
    download: 'Download',
    dlInstaller: { title: 'Windows installer', note: 'Installs, adds a shortcut, updates itself' },
    dlPortable: { title: 'Windows portable', note: 'One file, runs from anywhere, nothing installed' },
    dlLinux: { title: 'Linux' },
    dlDeb: { title: '.deb', note: 'Ubuntu, Debian' },
    dlRpm: { title: '.rpm', note: 'Fedora, openSUSE' },
    dlAppImage: { title: 'AppImage', note: 'any other' },
    dlAll: 'All files, checksums and release notes on GitHub',
    dlMirror: 'GitHub down? Our mirror:',
    statLabels: ['{word} in the catalog', '{word}', '{word}', 'free'],
    statWords: [
      ['mod', 'mods', 'mods'],
      ['download', 'downloads', 'downloads'],
      ['release', 'releases', 'releases'],
    ],
    latest: 'latest',
    heroTicks: ['Windows, Linux and macOS', 'Free and open source', 'No account needed to install'],
    browse: 'Browse the catalog',
    statHeroes: '{word} with sets of their own',
    statHeroWords: ['hero', 'heroes', 'heroes'],
    statAuthors: '{word} with a page here',
    statAuthorWords: ['author', 'authors', 'authors'],

    platformTitle: 'Players and authors in one place',
    platformLead: 'Somebody makes a skin, you install it, like it and follow them for the next one. Then you upload yours. <a href="~/docs/publish/">How to upload a skin</a>.',
    platform: [
      ['Upload your own skin', 'Fill in a draft, add pictures and up to three styles, and send it. Catalog moderators check it, and you see their answer in the app. Update it from the same window later. <a href="~/docs/publish/">The guide for authors</a>.'],
      ['Author profiles', 'Your mods, presets, badges and links on one page. Pin your best work, and choose which sections other people see. <a href="~/authors/">Meet the authors</a>.'],
      ['Community presets', 'Whole setups other players put together. Look inside, vote, and install one with a single press. Publish yours the same way. <a href="~/docs/features/#presets">How presets work</a>.'],
      ['Likes and download counts', 'Each mod shows how many people liked it and how many installed it, so you see what others play with.'],
      ['Follow an author', 'The app tells you when somebody you follow releases a new mod.'],
    ],
    publishSteps: ['Draft', 'Review', 'In the catalog'],
    authorCard: { mods: ['mod', 'mods', 'mods'], follow: 'Follow', tabs: ['Works', 'Badges', 'Links', 'Presets'] },
    presetsAlt: 'Community presets in Dota 2 Mod Manager: two setups with their mods, votes and an Install button',
    like: 'Like',
    downloadsWord: 'Downloads',

    finderTitle: 'Find a skin or a mod',
    finderLead: '{mods} {word} in the catalog. Search by name, hero or author, then pick a few and send them to the app as one set.',
    finderPlaceholder: 'Pudge, arcana, river, an author',
    finderAll: 'Open the whole catalog',
    finderEmpty: 'Nothing by that name. Try a hero, or one word from the title.',

    showTitle: 'See it work',
    showVideo: 'The whole app in one take',

    heroesTitle: 'Pick your hero',
    heroesLead: 'Each hero with a set made for them gets a page with all of it.',
    heroesAll: 'All {count} heroes',

    compareTitle: 'By hand, or with the app',
    compareLead: 'You can do all of it by hand. Each step, both ways:',
    compareCols: ['By hand', 'With the app'],
    compare: [
      ['Finding a mod', 'Forum threads, Discord pins and Drive links, many of them written before the July 2026 patch changed how mods load.', 'One catalog with a preview of every mod, by hero and by kind.'],
      ['Installing it', 'Find the folder Dota mounts for your voice language, rename the .vpk to a free pak number, check the launch options.', 'Press Install. The app picks the folder and the slot.'],
      ['Two mods with the same file', 'One covers the other, and nothing tells you until a match.', 'The app says which one the game loads and lets you swap them.'],
      ['Before a ranked match', 'Move the files out, and remember where to.', 'Switch it off, and back on after.'],
      ['After a Dota patch', 'Check every mod, and put back what the update wiped.', 'The app puts it back, and warns you when something needs you.'],
      ['Sharing your setup', 'A zip and a page of instructions.', 'One link. The other side opens it in the app.'],
      ['Taking it all off', 'Delete the right files and restore the fonts and cursors you backed up, if you did.', 'Remove in My mods. The game is back to how Valve shipped it.'],
    ],

    phoneNote: 'The app runs on Windows, Linux and macOS. Open this page on your computer, or send yourself the link.',
    phoneShare: 'Send the link',
    phoneShared: 'Link copied',

    huntClose: 'Close',
    huntHint: 'It stays on while you look around. The switch is at the foot of every page.',

    filmCaption: 'Install a mod, dress a hero in a set, make an effect bigger, turn a mod off and on. No cuts and no speed-up.',
    filmPlay: 'Play the clip',

    creatorTitle: 'Someone filmed a walkthrough',
    creatorKicker: 'YouTube · hanta',
    creatorName: 'Как ставить любые моды, шмотки и карты в Dota 2 еще легче? | Dota 2 Mod Manager',
    creatorLead: 'hanta goes through the whole thing on camera: where the mods come from, how to put cosmetics and terrains in, what to click when the game will not take them. The video is in Russian. Thanks to him for making it.',
    creatorWatch: 'Watch on YouTube',
    creatorChannel: "hanta's channel",
    creatorAlt: "Thumbnail of hanta's video about Dota 2 Mod Manager, with the app's mod catalog behind it",


    shotCatalog: 'The catalog: every mod in the community collection, sorted the way its authors sorted it.',
    shotLibrary: 'Your mods: switch one off before a match, back on after. The app says when one mod is covering another.',
    shotHome: 'Home: the way into each section, new mods and what changed in this version.',
    shotBuilder: 'The item builder: any item from the game on any hero, in a live 3D preview.',
    shotWorkshop: 'The Workshop: tools that build mods from your own game files.',
    shotEffects: 'The effect editor: change any ability or effect and watch it play.',
    shotHud: 'The HUD editor: move, resize, tint or hide panels on a plan of your screen.',
    shotLabels: ['Catalog', 'Item builder', 'Workshop', 'Effects', 'HUD', 'My mods', 'Home'],
    shotsTablist: 'Screens of the app',

    huntComplete: 'You found all of them. The site is wearing every palette at once.',
    huntShared: 'Somebody found all eight. Yours are still hidden.',

    makeTitle: 'The Workshop: make your own',
    makeLead: 'Make a custom skin, effect or map from your own game files. You pick, the app builds the mod, and there are no Source 2 tools to learn. <a href="~/docs/workshop/">Everything in the Workshop</a>.',
    make: [
      ['Any item on any hero', 'Sets, arcanas and single items from the game, with a live 3D preview. Hero items install as plain files. <a href="~/docs/builder/">The item builder</a>.', 'items'],
      ['Effects editor', 'Size, count, lifetime, speed and colour for any of the game\'s 82,000 effects, or a whole ability at once.', 'effects'],
      ['HUD editor', 'A plan of your screen with fourteen panels. Drag, resize, tint, fade or hide them.', 'hud'],
      ['Hero recolour', 'The body, the weapon and the effects in your own colours, part by part.', 'paint'],
      ['Item colours', 'Terrorblade\'s and Techies\' arcanas in any of the game\'s prismatic gems or a colour of your own.', 'colors'],
      ['The map', 'Your own terrain, weather, trees and towers, and a map with the extras taken off for FPS.', 'map'],
      ['Menu background', 'A picture, a GIF or a video in place of the main menu.', 'background'],
      ['Ability sounds', 'Your own file instead of the game\'s sound, or on top of it.', 'sounds'],
      ['Rank and hero grids', 'A medal and hero levels only you see, and grids built from this patch\'s win and pick rates.', 'rank'],
    ],
    makeAll: 'Every function and how to use it',
    edgeTitle: 'What makes it different',
    edgeLead: 'You get the catalog, the tools and the authors in one app, and it keeps your mods working after a patch. <a href="~/docs/compare/">How it compares</a>.',
    edges: [
      ['See it before it reaches the game', 'The changing room puts the hero on stage in 3D, in what you picked, with its real animations. Nothing touches the game until you press the button.'],
      ['Built from your own game', 'The tools read Dota on your disk, so a new item is there the day Valve adds it, with nothing to download and no pack going stale.'],
      ['No Source 2 tools to learn', 'Sliders, colours and a plan of your screen. The app decompiles the file, edits it, compiles it and packs it for you.'],
      ['It works behind a blocked GitHub', 'Pictures load from your disk, and mods come through mirrors of their own. With GitHub blocked, the catalog still opens in about a second.'],
    ],

    whatTitle: 'Install and play',
    cards: [
      ['One click in, one click out', 'The app downloads the mod, puts it in a free pak slot and cleans up after itself. No copying files, no renaming pak51_dir.vpk by hand.'],
      ['Switch off, do not delete', 'Turn a mod off before a match and back on after. Your library stays, the game folder stays clean.'],
      ['Cosmetics you already own', 'Weather, couriers, wards, loading screens, announcers, mega-kills. Read from the game\'s own item table, so anything Valve adds shows up by itself. Most of them go in as a VPK. A few need an edit to that table, the one thing here that changes a game file, so the app asks once before the first of them. <a href="~/docs/safe/">What it changes</a>.'],
      ['It tells you when mods collide', 'Two mods that carry the same file cannot both win. The app says which one the game is loading and lets you swap the order.'],
      ['Setups by link', 'Save the mods you run as a preset and send it in one message. The other side opens it and gets the same look.'],
      ['It survives Dota patches', 'After a game update the app puts back what the patch wiped, and it writes to the game folder as one transaction - if anything fails, everything goes back.'],
      ['It works with Dota2 Minify', 'Run both on the same game. This app installs into whichever folder Minify pointed the game at, keeps the pak slots Minify writes free, and never touches its files. <a href="~/docs/minify/">What Minify is, and running the two together</a>.'],
      ['Make your own with AI', 'Describe the skin to Claude Code or another AI assistant. It reads the game\'s files, builds the effects, models, animations and sounds, checks the result and hands you a VPK to drag in here. One line sets it up. <a href="~/docs/ai-mods/">How to start</a>.'],
    ],

    trustTitle: 'Why you can check this one',
    trustLead: 'It is a program that writes into your game folder, downloaded from the internet. That deserves suspicion. Here is what can be verified instead of trusted.',
    trustFacts: [
      ['Open source, GPL-3.0', 'Every line is in the repository. Not "source available on request" - readable right now.'],
      ['Built by GitHub Actions', 'Releases are built from that source by a public workflow, not uploaded from somebody\'s desktop.'],
      ['{releases} {relWord}, {downloads} {dlWord}', 'It has been in the open since long before you found it, and the whole history is there.'],
      ['No account needed to install', 'You install mods without signing in. A Discord sign-in is for likes, follows, a profile and publishing. Anonymous statistics and crash reports carry no name or paths and switch off in Settings → Privacy; catalog installs are counted by mod, and that switches off too.'],
    ],
    smartscreenTitle: 'Windows will warn you, and here is why',
    smartscreen: 'The installer is not signed with a paid certificate, so SmartScreen says "unknown publisher". Click <b>More info</b>, then <b>Run anyway</b>. A certificate costs a few hundred dollars a year, and this is free software, so signing goes through SignPath\'s free programme for open-source projects, which accepted it in November 2026. Releases are signed once the certificate is issued.',

    copiesTitle: 'Copies of this app are going around',
    copies: 'Renamed, closed, sometimes for money: launchers built on this app\'s code that hide where they came from. The real one is free, has no paid version and never asks for your Steam login. Do not trust a launcher that shows no source code, names nobody it is built on, wants a subscription or a payment, or makes you sign in.',
    copiesLink: 'How to tell the real one',

    faqTitle: 'Questions',
    faq: [
      ['Is there a way to get custom skins in Dota 2?', 'Yes. Install the app, pick a hero in the <a href="~/heroes/">list of skins</a> and press Install. Only you see the skin: it changes the picture on your screen and adds nothing to your Steam inventory. <a href="~/docs/skins/">All about custom skins</a>.'],
      ['Can I upload my own skin?', 'Yes. Sign in with Discord, open the Author\'s desk, fill in the draft and send it to the D2PFX catalog. After the moderators accept it, anybody can install it from the app. <a href="~/docs/publish/">How to upload a skin, step by step</a>.'],
      ['Do I need an account?', 'You can browse, install and build without one. Likes, follows, a profile and publishing need a Discord sign-in, which happens on discord.com.'],
      ['Can I make my own mods?', 'Yes, without Source 2 tools. The <a href="~/docs/builder/">item builder</a> dresses any hero in any item from the game, the <a href="~/docs/workshop/">Workshop</a> edits effects, the HUD and the map, and an <a href="~/docs/ai-mods/">AI assistant</a> can build the rest from a description.'],
      ['Is this a cheat?', 'No. The mods change how things look on your screen only. Nobody else in the match sees them.'],
      ['What kinds of mods are there?', 'Hero skins, terrains, announcers, music, cursors, fonts, item effects, trees, the river, Roshan, mega-kills. All of it lives in the D2PFX catalog, which the community keeps adding to. <a href="~/docs/catalog/">What that catalog is</a>.'],
      ['Will I get banned?', 'Bans are for cheats, and cosmetic mods are not cheats: a mod changes only how the game looks on your screen and gives no advantage. In eight years we know of no ban for one. The app never touches your account, and it never asks for a Steam login. <a href="~/docs/safe/#ban">The longer answer</a>.'],
      ['My antivirus said something.', 'It happens to unsigned installers with no reputation yet. Microsoft reviewed one such report about this app in August 2026 and removed the detection. If yours complains, the file you downloaded is built in the open by GitHub Actions and you can check the workflow that made it. <a href="~/docs/safe/#smartscreen">Why Windows warns you</a>.'],
      ['How do I remove a mod?', 'Delete it in My mods and the game goes back to how it was. Fonts and cursors are restored from the backup the app made before installing. <a href="~/docs/install/#remove">Doing it by hand</a>.'],
      ['Where do the mods come from?', 'The D2PFX catalog: the largest open collection of Dota 2 mods there is, run by h6rd with the community for over a year. The app reads it directly, so new mods appear without an app update. <a href="~/docs/catalog/">About the catalog and its author</a>.'],
      ['Does it work after a Dota update?', 'Yes. After a game patch the app puts back what the update wiped, and warns you when something needs attention. <a href="~/docs/troubleshooting/">What to do when something breaks</a>.'],
      ['Is there a paid version?', 'No. There is one version, it is free, and every feature is in it. Copies of this app go around under other names, some of them sold, closed or asking for a login, and none of them are ours. <a href="~/docs/copies/">How to tell the real one</a>.'],
    ],

    ctaTitle: 'Join the platform',
    ctaLead: 'Install your first mod in a minute, publish your own when you are ready.',
    ctaMeta: 'Free, GPL-3.0. Windows 10 and 11, Linux, macOS 12 and later.',
    linkGithub: ['Read the source', 'Every line, every release, every build log.'],
    linkDiscord: ['Come to Discord', 'Ask, report a bug, show the setup you made.'],
  },

  ru: {
    heroTitle: 'Dota 2',
    heroTitleAccent: 'Mod Manager',
    heroTag: 'Моддинг-платформа для Dota 2',
    heroLead: 'Кастомные скины и моды для Доты 2: ставь готовые или делай свои в Мастерской. Загружай их в каталог, делись пресетами и подписывайся на авторов. Сейчас здесь {mods} {word}, и все бесплатные.',
    download: 'Скачать',
    dlInstaller: { title: 'Windows, установщик', note: 'Поставит, сделает ярлык, обновляется сам' },
    dlPortable: { title: 'Windows, портативная', note: 'Один файл, запускается откуда угодно' },
    dlLinux: { title: 'Linux' },
    dlDeb: { title: '.deb', note: 'Ubuntu, Debian' },
    dlRpm: { title: '.rpm', note: 'Fedora, openSUSE' },
    dlAppImage: { title: 'AppImage', note: 'любой другой' },
    dlAll: 'Все файлы, хеши и список изменений на GitHub',
    dlMirror: 'GitHub лежит? Наше зеркало:',
    statLabels: ['{word} в каталоге', '{word}', '{word}', 'бесплатно'],
    statWords: [
      ['мод', 'мода', 'модов'],
      ['скачивание', 'скачивания', 'скачиваний'],
      ['релиз', 'релиза', 'релизов'],
    ],
    latest: 'последняя',
    heroTicks: ['Windows, Linux и macOS', 'Бесплатно, код открыт', 'Ставить можно без аккаунта'],
    browse: 'Открыть каталог',
    statHeroes: '{word} со своими сетами',
    statHeroWords: ['герой', 'героя', 'героев'],
    statAuthors: '{word} со своей страницей',
    statAuthorWords: ['автор', 'автора', 'авторов'],

    platformTitle: 'Игроки и авторы в одном месте',
    platformLead: 'Кто-то сделал скин, ты поставил его, лайкнул и подписался, чтобы не пропустить следующий. А потом загрузил свой. <a href="~/docs/publish/">Как загрузить свой скин</a>.',
    platform: [
      ['Загрузи свой скин', 'Заполни черновик, добавь картинки и до трёх стилей и отправь. Модераторы каталога проверят мод, а ответ придёт прямо в приложение. Обновить его потом можно из того же окна. <a href="~/docs/publish/">Гайд для авторов</a>.'],
      ['Профили авторов', 'Твои моды, пресеты, значки и ссылки на одной странице. Закрепи лучшие работы и выбери, что увидят другие. <a href="~/authors/">Все авторы</a>.'],
      ['Пресеты сообщества', 'Готовые сборки других игроков. Посмотри, что внутри, оцени и поставь одной кнопкой. Свою публикуешь там же. <a href="~/docs/features/#presets">Как работают пресеты</a>.'],
      ['Лайки и счётчик скачиваний', 'У каждого мода видно, сколько людей его лайкнули и сколько поставили. Сразу понятно, с чем играют другие.'],
      ['Подписки на авторов', 'Выйдет новый мод у того, на кого ты подписан, и приложение скажет.'],
    ],
    publishSteps: ['Черновик', 'Проверка', 'В каталоге'],
    authorCard: { mods: ['мод', 'мода', 'модов'], follow: 'Подписаться', tabs: ['Работы', 'Значки', 'Ссылки', 'Пресеты'] },
    presetsAlt: 'Пресеты сообщества в Dota 2 Mod Manager: две сборки с модами, оценками и кнопкой «Установить»',
    like: 'Нравится',
    downloadsWord: 'Скачивания',

    finderTitle: 'Найди скин или мод',
    finderLead: '{mods} {word} в каталоге. Ищи по названию, герою или автору, а потом отметь несколько и отправь их в приложение одним набором.',
    finderPlaceholder: 'Пудж, аркана, река, автор',
    finderAll: 'Весь каталог',
    finderEmpty: 'Ничего с таким названием. Попробуй героя или одно слово из названия.',

    showTitle: 'Как это выглядит',
    showVideo: 'Всё приложение одним дублем',

    heroesTitle: 'Выбери героя',
    heroesLead: 'У каждого героя, для которого кто-то сделал сет, своя страница со всеми его модами.',
    heroesAll: 'Все герои: {count}',

    compareTitle: 'Руками или через приложение',
    compareLead: 'Всё это можно сделать и руками. Каждый шаг, так и так:',
    compareCols: ['Руками', 'В приложении'],
    compare: [
      ['Найти мод', 'Темы на форумах, закрепы в Discord и ссылки на Диск, и многие написаны до июльского патча 2026, который поменял, как грузятся моды.', 'Один каталог с превью каждого мода, по героям и по видам.'],
      ['Поставить', 'Найти папку, которую Дота монтирует для языка озвучки, переименовать .vpk в свободный номер пака, проверить параметры запуска.', 'Нажать «Установить». Папку и слот приложение выберет само.'],
      ['Два мода с одним файлом', 'Один перекрывает другой, и узнаёшь ты об этом уже в катке.', 'Приложение показывает, чей файл грузит игра, и даёт поменять их местами.'],
      ['Перед рейтинговой каткой', 'Вынести файлы и запомнить, куда.', 'Выключить мод, а после катки включить обратно.'],
      ['После патча Доты', 'Проверить каждый мод и вернуть то, что стёрло обновление.', 'Возвращается само, а если нужна твоя помощь, приложение скажет.'],
      ['Поделиться сборкой', 'Архив и страница инструкций.', 'Одна ссылка. На той стороне она откроется в приложении.'],
      ['Убрать всё', 'Удалить нужные файлы и вернуть шрифты и курсоры из копии, если ты её сделал.', '«Удалить» в «Моих модах». Игра снова такая, какой её выпустила Valve.'],
    ],

    phoneNote: 'Приложение для Windows, Linux и macOS. Открой сайт на компьютере или скинь себе ссылку.',
    phoneShare: 'Скинуть ссылку',
    phoneShared: 'Ссылка скопирована',

    huntClose: 'Закрыть',
    huntHint: 'Радуга останется, пока ты ходишь по сайту. Выключатель внизу каждой страницы.',

    filmCaption: 'Ставим мод, одеваем героя в сет, увеличиваем эффект, выключаем и включаем мод. Без склеек и без ускорения.',
    filmPlay: 'Включить ролик',

    creatorTitle: 'Про менеджер сняли видео',
    creatorKicker: 'YouTube · hanta',
    creatorName: 'Как ставить любые моды, шмотки и карты в Dota 2 еще легче? | Dota 2 Mod Manager',
    creatorLead: 'hanta показал весь путь на камеру: откуда берутся моды, как поставить шмотки и ландшафты, куда нажимать, если игра их не берёт. Читать не обязательно, можно просто посмотреть. Спасибо ему за ролик.',
    creatorWatch: 'Смотреть на YouTube',
    creatorChannel: 'Канал hanta',
    creatorAlt: 'Превью ролика hanta про Dota 2 Mod Manager, за ним каталог модов в окне приложения',


    shotCatalog: 'Каталог: все моды и скины из коллекции D2PFX, в том порядке, в котором это разложили её авторы.',
    shotLibrary: 'Мои моды: выключил перед каткой, включил после. Приложение говорит, когда один мод перекрывает другой.',
    shotHome: 'Главная: входы в разделы, новые моды и что поменялось в версии.',
    shotBuilder: 'Конструктор предметов: любой предмет из игры на любого героя, в живом 3D-просмотре.',
    shotWorkshop: 'Мастерская: инструменты, которые собирают моды из файлов твоей игры.',
    shotEffects: 'Редактор эффектов: меняй любую способность или эффект и смотри, как они играют.',
    shotHud: 'Редактор HUD: двигай, меняй размер, подкрашивай и скрывай панели на плане экрана.',
    shotLabels: ['Каталог', 'Конструктор', 'Мастерская', 'Эффекты', 'HUD', 'Мои моды', 'Главная'],
    shotsTablist: 'Экраны приложения',

    huntComplete: 'Ты нашёл всех. Сайт надел все палитры разом.',
    huntShared: 'Кто-то нашёл всех восьмерых. У тебя они ещё спрятаны.',

    makeTitle: 'Мастерская: сделай свой скин',
    makeLead: 'Собери свой скин, эффект или карту из файлов своей игры. Ты выбираешь, приложение собирает мод, и учить инструменты Source 2 не нужно. <a href="~/docs/workshop/">Всё, что есть в Мастерской</a>.',
    make: [
      ['Любой предмет на любого героя', 'Сеты, арканы и отдельные предметы из игры с живым 3D-просмотром. Предметы героев ставятся обычными файлами. <a href="~/docs/builder/">Конструктор предметов</a>.', 'items'],
      ['Редактор эффектов', 'Размер, количество, время жизни, скорость и цвет любого из 82 000 эффектов игры или целой способности.', 'effects'],
      ['Редактор HUD', 'План твоего экрана с четырнадцатью панелями. Двигай, меняй размер, подкрашивай, делай прозрачнее или скрывай.', 'hud'],
      ['Перекраска героя', 'Тело, оружие и эффекты в свои цвета, по частям.', 'paint'],
      ['Цвета предметов', 'Арканы Террорблейда и Течиса в любом призматическом самоцвете игры или в своём цвете.', 'colors'],
      ['Карта', 'Свой ландшафт, погода, деревья и башни и карта без лишнего ради FPS.', 'map'],
      ['Фон меню', 'Картинка, GIF или видео вместо главного меню.', 'background'],
      ['Звуки способностей', 'Твой файл вместо звука игры или поверх него.', 'sounds'],
      ['Ранг и сетки героев', 'Медаль и уровни героев, которые видишь только ты, и сетки по винрейту и пикам этого патча.', 'rank'],
    ],
    makeAll: 'Все функции и как ими пользоваться',
    edgeTitle: 'Чем он отличается',
    edgeLead: 'Каталог, инструменты и авторы живут в одном приложении, и оно следит, чтобы моды работали после патча. <a href="~/docs/compare/">Сравнение с другими</a>.',
    edges: [
      ['Посмотри до того, как оно попадёт в игру', 'В примерочной герой стоит на сцене в 3D, в том, что ты выбрал, с настоящими анимациями. Игра ничего не получит, пока ты не нажмёшь кнопку.'],
      ['Собрано из твоей же игры', 'Инструменты читают Доту на твоём диске, поэтому новый предмет доступен в день выхода, качать ничего не надо, и паки не устаревают.'],
      ['Source 2 учить не надо', 'Ползунки, цвета и план экрана. Распаковку, правку, компиляцию и упаковку приложение делает само.'],
      ['Работает при заблокированном GitHub', 'Картинки грузятся с твоего диска, а моды идут через свои зеркала. Без GitHub каталог всё равно открывается примерно за секунду.'],
    ],

    whatTitle: 'Ставь моды и играй',
    cards: [
      ['Поставил и убрал в один клик', 'Приложение само качает мод, кладёт его в свободный слот и убирает за собой. Не надо копировать файлы и переименовывать pak51_dir.vpk руками.'],
      ['Выключить, а не удалять', 'Выключи мод перед каткой и включи обратно после. Библиотека остаётся, папка игры чистая.'],
      ['Косметика, которая уже твоя', 'Погода, курьеры, варды, экраны загрузки, комментаторы, мега-киллы. Читается из таблицы предметов самой игры, поэтому новое от Valve появляется само. Почти всё ставится обычным VPK. Некоторым видам нужна правка этой таблицы, единственное здесь, что меняет файл игры, поэтому приложение один раз спрашивает перед первым из них. <a href="~/docs/safe/">Что именно меняется</a>.'],
      ['Говорит, когда моды спорят', 'Два мода с одним и тем же файлом не могут выиграть оба. Приложение показывает, чей файл грузит игра, и даёт поменять порядок.'],
      ['Сборки ссылкой', 'Сохрани набор включённых модов пресетом и отправь одним сообщением. На той стороне откроется то же самое.'],
      ['Переживает патчи Доты', 'После обновления игры приложение возвращает на место то, что патч стёр, а в папку игры пишет одной транзакцией: если что-то сорвётся, всё вернётся как было.'],
      ['Работает с Dota2 Minify', 'Держи обе на одной игре. Приложение ставит моды в ту папку, на которую Minify направил игру, его слоты паков не занимает, его файлы не трогает. <a href="~/docs/minify/">Что такое Minify и как держать обе</a>.'],
      ['Свои моды с помощью ИИ', 'Опиши скин Claude Code или другому ИИ-ассистенту. Он прочитает файлы игры, соберёт эффекты, модели, анимации и звуки, проверит результат и отдаст VPK, который ты перетащишь сюда. Настраивается одной строкой. <a href="~/docs/ai-mods/">Как начать</a>.'],
    ],

    trustTitle: 'Почему это можно проверить',
    trustLead: 'Это программа, которая пишет в папку с игрой и скачана из интернета. Подозрение тут уместно. Вот что можно проверить вместо того, чтобы верить на слово.',
    trustFacts: [
      ['Открытый код, GPL-3.0', 'Каждая строчка лежит в репозитории. Не «исходники по запросу», а прямо сейчас.'],
      ['Собирает GitHub Actions', 'Релизы собираются из этого кода публичным workflow, а не заливаются с чьего-то компьютера.'],
      ['{releases} {relWord}, {downloads} {dlWord}', 'Программа лежит на виду задолго до того, как ты о ней узнал, и вся история там же.'],
      ['Без аккаунта и слежки', 'Моды ставятся без входа. Вход через Discord нужен для лайков, подписок, профиля и публикации. Анонимная статистика и отчёты о падениях без имени и путей, выключаются в Настройки → Приватность; установки из каталога считаются по названию мода, и это тоже выключается.'],
    ],
    smartscreenTitle: 'Windows будет ругаться, и вот почему',
    smartscreen: 'Установщик не подписан платным сертификатом, поэтому SmartScreen пишет «неизвестный издатель». Нажми <b>Подробнее</b>, затем <b>Выполнить в любом случае</b>. Сертификат стоит несколько сотен долларов в год, а программа бесплатная, поэтому подпись идёт через бесплатную программу SignPath для открытых проектов, которая приняла проект в ноябре 2026. Релизы начнут подписываться, как только выпустят сертификат.',

    copiesTitle: 'По сети ходят копии этого приложения',
    copies: 'Переименованные, с закрытым кодом, иногда платные: лаунчеры на коде этого приложения, которые прячут, откуда взялись. Настоящий бесплатный, платной версии у него нет, и логин Steam он никогда не просит. Не доверяй лаунчеру, который не показывает исходный код, молчит, на чём сделан, просит подписку или деньги или требует войти.',
    copiesLink: 'Как отличить настоящий',

    faqTitle: 'Вопросы про моды в Доте 2',
    faq: [
      ['Как поставить кастомные скины в Доту 2?', 'Скачай приложение, выбери героя в <a href="~/heroes/">списке скинов</a> и нажми «Установить». Скин видишь только ты: он меняет картинку на твоём экране, а в инвентарь Steam ничего не добавляет. <a href="~/docs/skins/">Всё про кастомные скины</a>.'],
      ['Можно загрузить свой скин?', 'Да. Войди через Discord, открой «Кабинет автора», заполни черновик и отправь его в каталог D2PFX. Когда модераторы примут мод, его сможет поставить любой. <a href="~/docs/publish/">Как загрузить свой скин, по шагам</a>.'],
      ['Нужен ли аккаунт?', 'Смотреть, ставить и собирать моды можно без него. Для лайков, подписок, профиля и публикации нужен вход через Discord, он проходит на discord.com.'],
      ['Можно делать свои моды?', 'Да, и без инструментов Source 2. <a href="~/docs/builder/">Конструктор предметов</a> одевает любого героя в любой предмет из игры, <a href="~/docs/workshop/">Мастерская</a> правит эффекты, HUD и карту, а остальное по описанию соберёт <a href="~/docs/ai-mods/">ИИ-ассистент</a>.'],
      ['Это чит?', 'Нет. Моды меняют только картинку у тебя на экране. Соперники и союзники ничего этого не видят.'],
      ['Какие моды бывают?', 'Скины на героев, ландшафты (в народе терраины), комментаторы, музыка, курсоры, шрифты, эффекты предметов, деревья, река, Рошан, мега-киллы. Всё это лежит в каталоге D2PFX, и его пополняет сообщество. <a href="~/docs/catalog/">Что это за каталог</a>.'],
      ['Забанят?', 'Банят за читы, а косметические моды не читы: мод меняет только то, как игра выглядит на твоём экране, и не даёт преимущества. За восемь лет мы не знаем ни одного бана за них. Приложение не трогает твой аккаунт, а логин Steam оно не просит никогда. <a href="~/docs/safe/#ban">Развёрнутый ответ</a>.'],
      ['Антивирус что-то сказал.', 'Так бывает с неподписанными установщиками без репутации. Microsoft разобрала одно такое обращение по этой программе в августе 2026 и сняла детект. Если ругается твой - файл собран на виду в GitHub Actions, и workflow, который его собрал, можно открыть и прочитать. <a href="~/docs/safe/#smartscreen">Почему ругается Windows</a>.'],
      ['Как убрать мод?', 'Кнопка «Удалить» в «Моих модах» возвращает игру к исходному виду. Шрифты и курсоры восстанавливаются из копии, которую приложение сделало до установки. <a href="~/docs/install/#remove">Как это делается руками</a>.'],
      ['Откуда моды?', 'Каталог D2PFX: самая большая открытая коллекция модов для Доты 2, её больше года ведёт h6rd вместе с сообществом. Приложение читает каталог напрямую, поэтому новые моды появляются без обновления программы. <a href="~/docs/catalog/">Про каталог и его автора</a>.'],
      ['А после патча доты работает?', 'Да. После обновления игры приложение возвращает на место то, что патч стёр, и предупреждает, если что-то требует внимания. <a href="~/docs/troubleshooting/">Что делать, если что-то сломалось</a>.'],
      ['Есть платная версия?', 'Нет. Версия одна, бесплатная, и в ней есть всё. Под чужими названиями ходят копии этого приложения, платные, с закрытым кодом или с обязательным входом, и ни одна из них не наша. <a href="~/docs/copies/">Как отличить настоящий</a>.'],
    ],

    ctaTitle: 'Скачать Dota 2 Mod Manager',
    ctaLead: 'Первый скин поставишь за минуту, а свой загрузишь, когда будет готов.',
    ctaMeta: 'Бесплатно, GPL-3.0. Windows 10 и 11, Linux, macOS 12 и новее.',
    linkGithub: ['Читать исходники', 'Каждая строчка, каждый релиз, каждый лог сборки.'],
    linkDiscord: ['Зайти в Discord', 'Спросить, сообщить о баге, показать свою сборку.'],
  },
};
