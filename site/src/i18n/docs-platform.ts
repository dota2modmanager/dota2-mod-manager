/**
 * The two guides for the platform side, in both languages: custom skins (where to get one, how to
 * make one) and uploading your own to the catalog.
 *
 * People type "skins" where this site said "mods": before 2026-12-25 no page here carried the
 * words "custom skin" or "upload your skin", in either language. Both pages say early that a skin
 * from here is seen by its owner alone, because somebody searching for skins may expect an item in
 * their Steam inventory, and that is not what this is.
 *
 * The steps are read off the app: gpui/app/src/pages/creator.rs and creator_*.rs (the Author's
 * desk), profile_*.rs, and crates/mm-core/src/tools/own_work.rs (what counts as your own work).
 */
import type { Doc } from './docs.ts';

type Slug = 'skins' | 'publish';

const en: Record<Slug, Doc> = {
  skins: {
    slug: 'skins',
    title: 'Dota 2 custom skins: install, create and upload your own',
    h1: 'Custom skins for Dota 2',
    description:
      'Free custom skins for Dota 2 heroes: where to find them, how to install one in a click, how to create your own skin and how to upload it for other players.',
    lead: 'Pick a skin somebody made, build one from the game\'s own items, or create a new one and upload it. You can do all three in one free app.',
    card: 'Where to get custom skins, how to install one, and how to create and upload your own.',
    updated: '2026-12-25',
    blocks: [
      { k: 'h2', t: 'What a custom skin is', id: 'what' },
      {
        k: 'p',
        t: 'A custom skin changes how a hero, an item or a spell looks on your screen. It is a mod: a file the game reads next to its own. You alone see it. Your teammates and opponents see your real items, and nothing is added to your Steam inventory, so you cannot trade or sell it.',
      },
      {
        k: 'p',
        t: 'Skins here are free. The catalog holds {mods} {modsWord}: hero skins, and also couriers, wards, terrains, cursors, effects and sounds.',
      },

      { k: 'h2', t: 'How to install a skin', id: 'install' },
      {
        k: 'steps',
        items: [
          ['Get the app', '<a href="~/#download">Download Dota 2 Mod Manager</a> for Windows, Linux or macOS. It finds the game by itself.'],
          ['Find a skin', 'Open the Catalog and choose a hero, or browse <a href="~/heroes/">skins by hero</a> on this site.'],
          ['Press Install', 'Start Dota and the skin is on. To take it off, switch it off or delete it in My mods.'],
        ],
      },

      { k: 'h2', t: 'Wear any item from the game', id: 'items' },
      {
        k: 'p',
        t: 'The <a href="~/docs/builder/">item builder</a> dresses a hero in sets, arcanas and single items that already exist in Dota 2, including ones you do not own. You see the hero in 3D before you put anything on. As with any skin here, the look stays on your screen.',
      },

      { k: 'h2', t: 'How to create your own skin', id: 'create' },
      {
        k: 'list',
        items: [
          '<b>Recolour a hero.</b> Open a hero in Items, press Recolour, and set colours for the body, the weapon, the items and the spells. <a href="~/docs/features/#paint">How recolouring works</a>.',
          '<b>Mix parts and effects.</b> Combine pieces of different sets, then change the size, speed and colour of spell effects in the <a href="~/docs/workshop/#effects">effects editor</a>.',
          '<b>Describe it to an AI assistant.</b> It can build new models, animations and textures and hand you a finished file. <a href="~/docs/ai-mods/">Making skins with AI</a>.',
          '<b>Bring your own file.</b> A skin made in Blender and Valve\'s Workshop Tools goes in as a .vpk. <a href="~/docs/own-mods/">Installing your own mod</a>.',
        ],
      },

      { k: 'h2', t: 'How to upload your skin', id: 'upload' },
      {
        k: 'p',
        t: 'Sign in with Discord, open the Author\'s desk, fill in a draft and send it. Once the catalog\'s moderators accept the skin, other players can install it, like it and follow you. <a href="~/docs/publish/">The upload guide</a> covers each step.',
      },

      { k: 'h2', t: 'Questions', id: 'faq' },
      {
        k: 'faq',
        items: [
          ['Do other players see my skin?', 'No. They see the items your account owns.'],
          ['Can I get banned for custom skins?', 'We know of no ban for cosmetic mods in the eight years people have used them. Valve does not endorse them, though, and can change its rules. <a href="~/docs/safe/#ban">The longer answer</a>.'],
          ['Is this the same as the Steam Workshop?', 'No. In the Steam Workshop, Valve chooses which sets to sell in the game. Skins here go to a community catalog, are free, and work on the screen of whoever installs them.'],
          ['Can I sell these skins?', 'No. They are files on your computer and never become Steam items.'],
        ],
      },
    ],
  },

  publish: {
    slug: 'publish',
    title: 'How to upload your own Dota 2 skin or mod',
    h1: 'How to upload your own skin or mod',
    description:
      'Upload your own Dota 2 skin to the catalog step by step: the draft, pictures and styles, moderation, updates, your author profile and followers.',
    lead: 'You send a mod from the app, moderators check it, and then any player can install it. Here is the whole way, from a file on your disk to a page with your name.',
    card: 'From a file on your disk to the catalog: the draft, moderation, updates and your author profile.',
    updated: '2026-12-25',
    blocks: [
      { k: 'h2', t: 'Before you start', id: 'before' },
      {
        k: 'list',
        items: [
          '<b>A finished mod.</b> A .vpk file, or a mod you built with the app\'s tools.',
          '<b>A picture of it.</b> PNG, JPG, WebP or GIF. A screenshot from the game shows a skin best.',
          '<b>A Discord account.</b> You sign in on discord.com. The app never asks for your Steam login.',
          '<b>Your own work.</b> Upload what you made or have permission to share. The rules are on the <a href="https://h6rd.github.io/Dota2PornFxWiki/en/upload.html" rel="noopener">catalog\'s wiki</a>, and the app shows them the first time.',
        ],
      },

      { k: 'h2', t: 'Upload it', id: 'upload' },
      {
        k: 'steps',
        items: [
          ['Open the Author\'s desk', 'Sign in with Discord, click your name at the top and pick Author\'s desk. For a mod you built in the app, right-click it in My mods and choose Publish to the catalog: the draft comes filled in.'],
          ['Say what it is', 'Choose the category and type a name in Latin letters. The name of a hero skin starts with the hero.'],
          ['Add the files', 'Each style needs its own .vpk and picture. A mod can have up to three styles on one card.'],
          ['Add the details', 'Write a short description, pick the tags and name the authors. The draft saves itself while you type.'],
          ['Review and send', 'The app lists anything that is missing. Then press Send to the catalog.'],
        ],
      },

      { k: 'h2', t: 'What moderators check', id: 'review' },
      {
        k: 'p',
        t: 'Moderators of the D2PFX catalog look at each upload. History in the Author\'s desk shows whether yours is in moderation, accepted or rejected, and gives the reason if they turned it down.',
      },
      {
        k: 'p',
        t: 'The app will not send a mod with too little of your own work in it. Recolouring a hero with one button does not count. Painting the parts, sounds or effects yourself does.',
      },
      {
        k: 'note',
        t: 'You keep all rights to your mod and can ask to change or remove it. The catalog may store and share it for free under its content licence. Your nickname, the date and a technical fingerprint of the upload are recorded in a public pull request.',
      },

      { k: 'h2', t: 'Update a mod you published', id: 'update' },
      {
        k: 'p',
        t: 'Open My mods in the catalog in the Author\'s desk and press Update next to the mod. The form comes filled in from the catalog. Add the new .vpk and a new picture, and send it. An update goes through moderation too.',
      },

      { k: 'h2', t: 'Your author profile', id: 'profile' },
      {
        k: 'list',
        items: [
          '<b>Link your name.</b> In your profile, choose Link to a catalog author. A moderator confirms that the name is yours, and your mods appear on the page.',
          '<b>Pin your best work.</b> Pinned mods come first.',
          '<b>Add links.</b> GitHub, Telegram, Steam and others show under your name.',
          '<b>Choose what people see.</b> Close the whole profile, or show only the sections you want: works, badges, presets, likes, follows, statistics.',
          '<b>Get followers.</b> When you release a mod, the app tells the people who follow you.',
        ],
      },
      {
        k: 'p',
        t: 'Authors with three or more mods also get a page on this site. <a href="~/authors/">See the authors</a>.',
      },

      { k: 'h2', t: 'Publish a preset', id: 'preset' },
      {
        k: 'p',
        t: 'A preset is a whole setup: your mods and looks together. Right-click its card on the Presets screen and choose Publish to the community. Other players can look inside, vote and install it. Files of your own that are not in the catalog stay out of a published preset.',
      },

      { k: 'h2', t: 'Questions', id: 'faq' },
      {
        k: 'faq',
        items: [
          ['Does it cost anything to upload?', 'No. Uploading and installing are free.'],
          ['Can I earn money from my skins here?', 'The catalog is free and has no shop. You can put links to your other pages in your profile.'],
          ['Can I upload somebody else\'s skin?', 'Only with permission. You confirm that when you send it, and the draft has fields for co-authors and the source.'],
          ['Uploading does not work for me.', 'Some providers block the upload server. Try the download proxy in Settings or a VPN, or save the archive and pass it to the maintainer on <a href="https://discord.gg/PBvG8D9MxT" rel="noopener">Discord</a>.'],
        ],
      },
    ],
  },
};

const ru: Record<Slug, Doc> = {
  skins: {
    slug: 'skins',
    title: 'Скины для Доты 2: поставить, создать и загрузить свой',
    h1: 'Кастомные скины для Доты 2',
    description:
      'Бесплатные кастомные скины на героев Dota 2: где найти, как поставить в один клик, как создать свой скин и как загрузить его для других игроков.',
    lead: 'Поставь скин, который кто-то уже сделал, собери образ из предметов игры или создай новый и загрузи его. Всё это в одном бесплатном приложении.',
    card: 'Где взять кастомные скины на Доту, как их поставить и как создать и загрузить свой.',
    updated: '2026-12-25',
    blocks: [
      { k: 'h2', t: 'Что такое кастомный скин', id: 'what' },
      {
        k: 'p',
        t: 'Кастомный скин меняет вид героя, предмета или способности на твоём экране. Это мод: файл, который игра читает рядом со своими. Видишь его только ты. Союзники и соперники видят твои настоящие вещи, а в инвентарь Steam ничего не добавляется, поэтому продать или обменять такой скин нельзя.',
      },
      {
        k: 'p',
        t: 'Скины здесь бесплатные. В каталоге {mods} {modsWord}: скины на героев, а ещё курьеры, варды, ландшафты, курсоры, эффекты и звуки.',
      },

      { k: 'h2', t: 'Как поставить скин на Доту 2', id: 'install' },
      {
        k: 'steps',
        items: [
          ['Скачай приложение', '<a href="~/#download">Dota 2 Mod Manager</a> есть для Windows, Linux и macOS. Игру он найдёт сам.'],
          ['Найди скин', 'Открой каталог и выбери героя или посмотри <a href="~/heroes/">скины по героям</a> прямо на сайте.'],
          ['Нажми «Установить»', 'Запусти Доту, и скин уже на герое. Чтобы снять его, выключи или удали мод в «Моих модах».'],
        ],
      },

      { k: 'h2', t: 'Надеть любой предмет из игры', id: 'items' },
      {
        k: 'p',
        t: '<a href="~/docs/builder/">Конструктор предметов</a> одевает героя в сеты, арканы и отдельные вещи, которые уже есть в Доте 2, даже если у тебя их нет. Перед установкой видно героя в 3D. Как и любой скин отсюда, образ останется только на твоём экране.',
      },

      { k: 'h2', t: 'Как создать свой скин', id: 'create' },
      {
        k: 'list',
        items: [
          '<b>Перекрась героя.</b> Открой героя в «Предметах», нажми «Перекрасить» и задай цвета тела, оружия, вещей и способностей. <a href="~/docs/features/#paint">Как работает перекраска</a>.',
          '<b>Смешай вещи и эффекты.</b> Собери образ из частей разных сетов, а размер, скорость и цвет способностей поменяй в <a href="~/docs/workshop/#effects">редакторе эффектов</a>.',
          '<b>Опиши скин ИИ-ассистенту.</b> Он может сделать новые модели, анимации и текстуры и отдать готовый файл. <a href="~/docs/ai-mods/">Скины с помощью ИИ</a>.',
          '<b>Принеси свой файл.</b> Скин из Blender и Workshop Tools ставится как .vpk. <a href="~/docs/own-mods/">Как поставить свой мод</a>.',
        ],
      },

      { k: 'h2', t: 'Как загрузить свой скин', id: 'upload' },
      {
        k: 'p',
        t: 'Войди через Discord, открой «Кабинет автора», заполни черновик и отправь. Когда модераторы каталога примут скин, другие игроки смогут ставить его, лайкать и подписываться на тебя. Все шаги есть в <a href="~/docs/publish/">гайде по загрузке</a>.',
      },

      { k: 'h2', t: 'Вопросы', id: 'faq' },
      {
        k: 'faq',
        items: [
          ['Другие игроки видят мой скин?', 'Нет. Они видят вещи, которые есть на твоём аккаунте.'],
          ['Забанят за кастомные скины?', 'За восемь лет, что ими пользуются, мы не знаем ни одного бана за косметические моды. При этом Valve их не одобряла и может поменять правила. <a href="~/docs/safe/#ban">Развёрнутый ответ</a>.'],
          ['Это то же самое, что Мастерская Steam?', 'Нет. Из Мастерской Steam Valve сама выбирает сеты, которые будет продавать в игре. Здесь скины попадают в каталог сообщества, они бесплатные и работают на экране того, кто их поставил.'],
          ['Можно продать такой скин?', 'Нет. Это файлы на твоём компьютере, предметами Steam они не становятся.'],
        ],
      },
    ],
  },

  publish: {
    slug: 'publish',
    title: 'Как загрузить свой скин или мод в Доту 2',
    h1: 'Как загрузить свой скин или мод',
    description:
      'Загрузка своего скина для Dota 2 в каталог по шагам: черновик, картинки и стили, модерация, обновления, профиль автора и подписчики.',
    lead: 'Ты отправляешь мод из приложения, модераторы его проверяют, и потом его может поставить любой игрок. Здесь весь путь: от файла на диске до страницы с твоим именем.',
    card: 'От файла на диске до каталога: черновик, модерация, обновления и профиль автора.',
    updated: '2026-12-25',
    blocks: [
      { k: 'h2', t: 'Что понадобится', id: 'before' },
      {
        k: 'list',
        items: [
          '<b>Готовый мод.</b> Файл .vpk или мод, собранный инструментами приложения.',
          '<b>Картинка.</b> PNG, JPG, WebP или GIF. Лучше всего скин показывает скриншот из игры.',
          '<b>Аккаунт Discord.</b> Вход идёт на discord.com. Логин Steam приложение не просит никогда.',
          '<b>Твоя работа.</b> Загружай то, что сделал сам или чем тебе разрешили делиться. Правила лежат на <a href="https://h6rd.github.io/Dota2PornFxWiki/ru/upload.html" rel="noopener">вики каталога</a>, в первый раз приложение покажет их само.',
        ],
      },

      { k: 'h2', t: 'Загрузка по шагам', id: 'upload' },
      {
        k: 'steps',
        items: [
          ['Открой «Кабинет автора»', 'Войди через Discord, нажми на своё имя наверху и выбери «Кабинет автора». Если мод собран в приложении, нажми на него правой кнопкой в «Моих модах» и выбери «Опубликовать в каталог»: черновик откроется уже заполненным.'],
          ['Расскажи, что это', 'Выбери категорию и впиши название латиницей. Название скина начинается с имени героя.'],
          ['Добавь файлы', 'У каждого стиля свой .vpk и своя картинка. В одной карточке помещается до трёх стилей.'],
          ['Добавь детали', 'Напиши короткое описание, отметь теги и укажи авторов. Черновик сохраняется сам, пока ты пишешь.'],
          ['Проверь и отправь', 'Приложение покажет, чего не хватает. Потом нажми «Отправить в каталог».'],
        ],
      },

      { k: 'h2', t: 'Что проверяют модераторы', id: 'review' },
      {
        k: 'p',
        t: 'Каждую загрузку смотрят модераторы каталога D2PFX. В «Кабинете автора» есть «История»: там видно, на модерации мод, принят или отклонён, а у отклонённого стоит причина.',
      },
      {
        k: 'p',
        t: 'Мод, в котором почти нет твоей работы, приложение не отправит. Перекраска героя одной кнопкой не считается, а части, звуки или эффекты, над которыми ты посидел сам, считаются.',
      },
      {
        k: 'note',
        t: 'Все права на мод остаются у тебя, и ты можешь попросить изменить или удалить его. Каталог может бесплатно хранить и раздавать мод по своей лицензии на контент. Ник, дата и технический отпечаток отправки записываются в публичном pull request.',
      },

      { k: 'h2', t: 'Как обновить свой мод', id: 'update' },
      {
        k: 'p',
        t: 'Открой в «Кабинете автора» раздел «Мои моды в каталоге» и нажми «Обновить» у нужного мода. Форма заполнится из каталога. Добавь новый .vpk и новую картинку и отправь. Обновление тоже проходит модерацию.',
      },

      { k: 'h2', t: 'Профиль автора', id: 'profile' },
      {
        k: 'list',
        items: [
          '<b>Привяжи своё имя.</b> Нажми в профиле «Связать с автором каталога». Модератор подтвердит, что имя твоё, и на странице появятся твои моды.',
          '<b>Закрепи лучшие работы.</b> Они встанут первыми.',
          '<b>Добавь ссылки.</b> GitHub, Telegram, Steam и другие появятся под ником.',
          '<b>Выбери, что видят другие.</b> Можно закрыть профиль целиком или оставить нужные разделы: работы, значки, пресеты, лайки, подписки, статистику.',
          '<b>Собирай подписчиков.</b> Когда у тебя выйдет новый мод, приложение скажет об этом всем, кто на тебя подписан.',
        ],
      },
      {
        k: 'p',
        t: 'Если у автора три мода и больше, у него есть страница и на этом сайте. <a href="~/authors/">Посмотреть авторов</a>.',
      },

      { k: 'h2', t: 'Как опубликовать пресет', id: 'preset' },
      {
        k: 'p',
        t: 'Пресет это готовая сборка: твои моды и образы вместе. Нажми правой кнопкой на его карточку на экране «Пресеты» и выбери «Опубликовать в сообществе». Другие игроки смогут посмотреть, что внутри, оценить и поставить. Твои файлы, которых нет в каталоге, в опубликованный пресет не попадут.',
      },

      { k: 'h2', t: 'Вопросы', id: 'faq' },
      {
        k: 'faq',
        items: [
          ['Загрузка платная?', 'Нет. Загружать и ставить моды можно бесплатно.'],
          ['Можно здесь зарабатывать на скинах?', 'Каталог бесплатный, магазина в нём нет. В профиль можно поставить ссылки на другие свои страницы.'],
          ['Можно загрузить чужой скин?', 'Только с разрешения автора. Ты подтверждаешь это при отправке, а в черновике есть поля для соавтора и источника.'],
          ['Не получается загрузить.', 'Некоторые провайдеры блокируют сервер загрузки. Попробуй прокси для скачивания в Настройках или VPN либо сохрани архив и передай его ведущему каталога в <a href="https://discord.gg/PBvG8D9MxT" rel="noopener">Discord</a>.'],
        ],
      },
    ],
  },
};

export const platformDocs = { en, ru };
