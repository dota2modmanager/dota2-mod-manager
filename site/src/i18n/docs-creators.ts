/**
 * The page for people filming a video about the app, in both languages.
 *
 * The videos in MENTIONS.md reached more people than anything else that points here, and
 * each creator had to work out the same things alone: what the app is in a sentence, what to
 * show, and what to answer when the comments ask about bans and SmartScreen. This page hands
 * them that, and every answer links to the page that holds the details, so a fact changes in
 * one place.
 *
 * The screenshots are linked as a reference for what the main screens look like, not offered as
 * footage: they lag behind the app, and a video cut from them would show screens the app no longer
 * has for years. Their links are absolute (/screenshots/) rather than "~/": the files are shared
 * by both languages and do not live under /ru/.
 */
import type { Doc } from './docs.ts';

type Slug = 'creators';

const SHOTS = ['catalog', 'my-mods', 'builder', 'workshop', 'effects', 'hud', 'home'] as const;
const shot = (name: string, lang: 'en' | 'ru') => `/screenshots/dota-2-mod-manager-${name}-${lang}.webp`;
const shotNames: Record<'en' | 'ru', Record<(typeof SHOTS)[number], string>> = {
  en: { catalog: 'Catalog', 'my-mods': 'My mods', builder: 'Builder', workshop: 'Workshop', effects: 'Effects', hud: 'HUD', home: 'Home' },
  ru: { catalog: 'Каталог', 'my-mods': 'Мои моды', builder: 'Конструктор', workshop: 'Мастерская', effects: 'Эффекты', hud: 'Интерфейс', home: 'Главная' },
};
const shotLinks = (lang: 'en' | 'ru') =>
  SHOTS.map((s) => `<a href="${shot(s, 'en')}">${shotNames[lang][s]}</a> (<a href="${shot(s, 'ru')}">ru</a>)`).join(', ');

const en: Record<Slug, Doc> = {
  creators: {
    slug: 'creators',
    title: 'Making a video about Dota 2 Mod Manager: footage, script, answers',
    h1: 'Making a video about the app',
    description:
      'For a review or a how-to video about Dota 2 Mod Manager: the app in five lines, what to record, a two-minute walkthrough, answers to the questions viewers ask, and links for the description.',
    lead: 'Everything for a review or a how-to: what the app is in five lines, what to record, a two-minute walkthrough, and the answers to the questions your comments will ask.',
    card: 'What to record, a two-minute walkthrough and the answers to the comments, for anybody filming a review.',
    updated: '2026-12-04',
    blocks: [
      { k: 'h2', t: 'The app in five lines', id: 'short' },
      {
        k: 'list',
        items: [
          'A free modding platform for Dota 2 on Windows, Linux and macOS. Terrains, announcers, effects, HUDs and item looks from a catalog of {mods} mods go on in a click and come off the same way.',
          'Open source under GPL-3.0, every release built in public on GitHub. No account needed to install a mod, no paid edition, nothing to unlock.',
          'You can make your own skins in the Workshop, upload them to the catalog, publish presets and follow authors.',
          'It puts mod files where the game reads them and runs nothing inside the game.',
          'The interface is in English, Russian and Simplified Chinese. The current version is {version}.',
        ],
      },
      { k: 'h2', t: 'What to record', id: 'footage' },
      {
        k: 'p',
        t: 'Record the current version of the app yourself. The tour videos and screenshots on this site lag behind the app, and a video cut from them would go on showing screens the app no longer has. As a reference for what the main screens look like, in English with the Russian twin beside each: ' + shotLinks('en') + '.',
      },
      {
        k: 'note',
        t: 'The name, the icon and the logo may be shown in a video about this app, thumbnail included. They stay on this app, never on another program or a fork, and the video should not present itself as made by the project. <a href="https://github.com/dota2modmanager/dota2-mod-manager/blob/main/TRADEMARK.md#videos-reviews-and-guides" rel="noopener">Videos, reviews and guides</a> in TRADEMARK.md.',
      },
      { k: 'h2', t: 'A two-minute walkthrough', id: 'walkthrough' },
      {
        k: 'steps',
        items: [
          ['Download, 0:00 to 0:15', 'The site, the download button, the installer from GitHub. If Windows shows SmartScreen, say why in one line: the Windows installer is not signed yet, signing through SignPath is on the way, and <a href="~/docs/safe/#smartscreen">here is what that means</a>.'],
          ['Find the game, 0:15 to 0:25', 'On first start the app usually finds Dota through Steam by itself. If it does not, the status bar says so, and the game folder is set in Settings.'],
          ['The catalog, 0:25 to 0:55', 'Search for a hero or a kind of mod, open one, show its pictures and put it on.'],
          ['My mods, 0:55 to 1:15', 'Everything installed is in one list. Switch a mod off, take it off, and show that the game folder is back the way it was.'],
          ['In the game, 1:15 to 1:45', 'Start Dota and show the mod on screen. This is the shot people stay for.'],
          ['After a patch, 1:45 to 2:00', 'A Dota update can drop mods from the game folder. The app checks on every start and puts back what went missing. A mod whose layout file the patch changed is switched off instead and named in the banner, until it is updated. Say both, it is the next question in the comments.'],
        ],
      },
      { k: 'h2', t: 'What your comments will ask', id: 'questions' },
      {
        k: 'faq',
        items: [
          ['Will I get banned?', 'Nobody has reported a ban for cosmetic mods in the years these mods have existed. The details are on <a href="~/docs/safe/">Is it safe</a>.'],
          ['Windows says it is a virus.', 'SmartScreen warns about an installer that is not signed, and the Windows installer is not signed yet. Signing through SignPath is on the way. <a href="~/docs/safe/#smartscreen">Why, and what it means for you</a>.'],
          ['Is it really free?', 'Every feature, with no paid edition. Somebody selling it, or a renamed copy of it, is <a href="~/docs/copies/">this case</a>.'],
          ['My mods stopped working after an update.', '<a href="~/docs/troubleshooting/">Mods stopped working</a>, symptom by symptom.'],
          ['How many people use it?', '<a href="~/facts/">Facts</a> has the current counts, filled from the catalog and GitHub when the site is built.'],
        ],
      },
      { k: 'h2', t: 'Links for the description', id: 'links' },
      {
        k: 'code',
        t: 'Dota 2 Mod Manager, free and open source: https://dota2modmanager.com/\nSource code: https://github.com/dota2modmanager/dota2-mod-manager\nIs it safe: https://dota2modmanager.com/docs/safe/',
      },
      { k: 'h2', t: 'Credit and the name', id: 'credit' },
      {
        k: 'list',
        items: [
          'Call it Dota 2 Mod Manager. It was created by TheFleece and is developed by the contributors in the <a href="https://github.com/dota2modmanager" rel="noopener">dota2modmanager</a> organisation.',
          'Link the site or GitHub rather than a copy of the installer on a file host. A re-upload cannot be checked against the release, and it is out of date with the next version.',
          'Reviewing a fork or a renamed copy? Say which one it is, so viewers do not mix the two up.',
        ],
      },
      { k: 'h2', t: 'Tell us', id: 'tell' },
      {
        k: 'p',
        t: 'Made a video? Post it on the <a href="https://discord.gg/PBvG8D9MxT" rel="noopener">Discord</a> or in an <a href="https://github.com/dota2modmanager/dota2-mod-manager/issues" rel="noopener">issue</a>, and it goes on the <a href="https://github.com/dota2modmanager/dota2-mod-manager/blob/main/MENTIONS.md" rel="noopener">list of mentions</a> with the others. Questions before filming go to the same places.',
      },
    ],
  },
};

const ru: Record<Slug, Doc> = {
  creators: {
    slug: 'creators',
    title: 'Видео про Dota 2 Mod Manager: материалы, сценарий, ответы',
    h1: 'Снимаешь видео про приложение',
    description:
      'Для обзора или гайда про Dota 2 Mod Manager: приложение в пяти строках, что записать, сценарий на две минуты, ответы на вопросы зрителей и ссылки для описания.',
    lead: 'Всё для обзора или гайда: что это за приложение в пяти строках, что записать, сценарий на две минуты и ответы на вопросы, которые зададут в комментариях.',
    card: 'Что записать, сценарий на две минуты и ответы на комментарии для тех, кто снимает обзор.',
    updated: '2026-12-04',
    blocks: [
      { k: 'h2', t: 'Приложение в пяти строках', id: 'short' },
      {
        k: 'list',
        items: [
          'Бесплатная моддинг-платформа для Доты 2 на Windows, Linux и macOS. Террейны, аннонсеры, эффекты, интерфейсы и облики предметов из каталога на {mods} модов ставятся в один клик и так же снимаются.',
          'Открытый код под GPL-3.0, каждый релиз собирается публично на GitHub. Моды ставятся без аккаунта, без платной версии, ничего не надо разблокировать.',
          'В нём можно делать свои скины в Мастерской, загружать их в каталог, публиковать пресеты и подписываться на авторов.',
          'Оно кладёт файлы модов туда, откуда их читает игра, и ничего не запускает внутри игры.',
          'Интерфейс на русском, английском и упрощённом китайском. Текущая версия {version}.',
        ],
      },
      { k: 'h2', t: 'Что записать', id: 'footage' },
      {
        k: 'p',
        t: 'Запиши текущую версию приложения сам. Видео-тур и скриншоты на этом сайте отстают от приложения, и ролик, смонтированный из них, ещё долго показывал бы экраны, которых в приложении уже нет. Для ориентира, как выглядят главные экраны, английская версия и русская рядом: ' + shotLinks('ru') + '.',
      },
      {
        k: 'note',
        t: 'Название, иконку и логотип можно показывать в видео про это приложение, включая превью. Только на этом приложении, не на другой программе и не на форке, и видео не должно выдавать себя за сделанное проектом. <a href="https://github.com/dota2modmanager/dota2-mod-manager/blob/main/TRADEMARK.md#videos-reviews-and-guides" rel="noopener">Videos, reviews and guides</a> в TRADEMARK.md.',
      },
      { k: 'h2', t: 'Сценарий на две минуты', id: 'walkthrough' },
      {
        k: 'steps',
        items: [
          ['Скачать, 0:00-0:15', 'Сайт, кнопка загрузки, установщик с GitHub. Если Windows покажет SmartScreen, скажи одной фразой почему: установщик для Windows пока не подписан, подпись через SignPath на подходе, <a href="~/docs/safe/#smartscreen">вот что это значит</a>.'],
          ['Найти игру, 0:15-0:25', 'При первом запуске приложение обычно само находит Доту через Steam. Если не нашло, об этом скажет строка состояния, и папка игры указывается в настройках.'],
          ['Каталог, 0:25-0:55', 'Поиск по герою или виду мода, открыть мод, показать картинки и поставить.'],
          ['Мои моды, 0:55-1:15', 'Всё установленное в одном списке. Выключить мод, снять его и показать, что папка игры вернулась к прежнему виду.'],
          ['В игре, 1:15-1:45', 'Запустить Доту и показать мод на экране. Ради этого кадра видео и досматривают.'],
          ['После патча, 1:45-2:00', 'Обновление Доты может выкинуть моды из папки игры. Приложение проверяет это при каждом запуске и возвращает пропавшее. Мод, у которого патч изменил файл раскладки, вместо этого выключается и называется в баннере, пока его не обновят. Скажи и то и другое, это следующий вопрос в комментариях.'],
        ],
      },
      { k: 'h2', t: 'Что спросят в комментариях', id: 'questions' },
      {
        k: 'faq',
        items: [
          ['Забанят?', 'За все годы, что существуют эти моды, никто не сообщал о бане за косметические моды. Подробности на странице <a href="~/docs/safe/">Безопасно ли это</a>.'],
          ['Windows пишет, что это вирус.', 'SmartScreen предупреждает о неподписанном установщике, а установщик для Windows пока не подписан. Подпись через SignPath на подходе. <a href="~/docs/safe/#smartscreen">Почему, и что это значит для тебя</a>.'],
          ['Правда бесплатно?', 'Все функции, платной версии нет. Если это приложение или его переименованную копию продают, это <a href="~/docs/copies/">вот этот случай</a>.'],
          ['После обновления моды перестали работать.', '<a href="~/docs/troubleshooting/">Моды перестали работать</a>, по симптомам.'],
          ['Сколько людей им пользуется?', 'На странице <a href="~/facts/">Факты</a> текущие числа, они берутся из каталога и GitHub при сборке сайта.'],
        ],
      },
      { k: 'h2', t: 'Ссылки для описания', id: 'links' },
      {
        k: 'code',
        t: 'Dota 2 Mod Manager, бесплатно и с открытым кодом: https://dota2modmanager.com/ru/\nИсходный код: https://github.com/dota2modmanager/dota2-mod-manager\nБезопасно ли это: https://dota2modmanager.com/ru/docs/safe/',
      },
      { k: 'h2', t: 'Указание автора и название', id: 'credit' },
      {
        k: 'list',
        items: [
          'Называй его Dota 2 Mod Manager. Его создал TheFleece, а развивают участники организации <a href="https://github.com/dota2modmanager" rel="noopener">dota2modmanager</a>.',
          'Давай ссылку на сайт или GitHub, а не на копию установщика на файлообменнике. Перезалитый файл нельзя сверить с релизом, и со следующей версией он устареет.',
          'Делаешь обзор форка или переименованной копии? Скажи, какой именно, чтобы зрители их не путали.',
        ],
      },
      { k: 'h2', t: 'Расскажи нам', id: 'tell' },
      {
        k: 'p',
        t: 'Сняли видео? Кинь его в <a href="https://discord.gg/PBvG8D9MxT" rel="noopener">Discord</a> или в <a href="https://github.com/dota2modmanager/dota2-mod-manager/issues" rel="noopener">issue</a>, и оно попадёт в <a href="https://github.com/dota2modmanager/dota2-mod-manager/blob/main/MENTIONS.md" rel="noopener">список упоминаний</a> вместе с остальными. Вопросы до съёмки туда же.',
      },
    ],
  },
};

export const creatorDocs = { en, ru };
