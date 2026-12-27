/**
 * What this project costs, what it earns, and who pays for it.
 *
 * The page exists because two questions keep arriving in different words: "what is the catch"
 * and "how long will this be free". Both have the same answer, and the answer is more
 * believable as arithmetic than as a promise. Deadlock Mod Manager publishes the same page and
 * it is the most convincing thing on their site.
 *
 * Every number here is a number somebody could check: the domain price is public, the free
 * tiers are published, and the rest is two subscriptions. Nothing is rounded up to look
 * impressive and nothing is left out to look cheap.
 */
export const transparency = {
  en: {
    title: 'Transparency',
    description: 'What Dota 2 Mod Manager costs to run, what it earns, and who pays for it.',
    heading: 'What this costs and who pays',
    intro: 'Two questions arrive in different words: what is the catch, and how long will this stay free. '
      + 'Both are easier to answer with arithmetic than with a promise, so here is the arithmetic.',

    valuesHeading: 'What is fixed',
    values: [
      ['Free, with nothing held back', 'There is no paid version and no plan for one. Likes, a profile and publishing need a Discord sign-in, which is free too. The program is GPL-3.0 and the whole of it is on GitHub.'],
      ['Nothing that names you is sent', 'No account needed to install a mod. The app sends anonymous usage statistics once a day and a short report when it crashes, and counts catalog downloads by mod; each switches off in Settings → Privacy, and the exact JSON is one click away there. Every address the app can contact is listed, and the list is short.'],
      ['No advertising, and nothing sold', 'No ads in the app, the installer or on the site. A sponsor gets a named line on the site and in the repository, marked as a sponsor. The catalog belongs to its own authors and is not ours to sell.'],
    ],

    costHeading: 'What TheFleece pays',
    costNote: 'Per month, in euros. These are the bills of TheFleece, the developer, and nobody else\'s: what other people in the team spend on it is not counted here. The free tiers are the published ones, not a favour.',
    costs: [
      ['Domain', '€0.80', 'dota2modmanager.com, about $10.50 a year at Cloudflare Registrar, billed in dollars'],
      ['Site and CDN', '€0.00', 'Cloudflare Pages and Workers, free plan'],
      ['Mod and update mirror', '€0.00', 'Cloudflare R2, free up to 10 GB; about 1 GB used'],
      ['Build machines', '€0.00', 'GitHub Actions, free for a public repository'],
      ['Code assistant', '€22.50', 'Claude Pro, after tax. The subscription this project is written with, said out loud because the README says so too'],
      ['Second code assistant', '€22.65', 'Google AI Pro, which is Gemini, at its list price. It takes the tasks the first one hands over'],
    ],
    costPlanned: 'Planned next: Cloudflare Workers Paid, from $5 a month, about €5. It is the server behind profiles, likes and presets, and the free plan stops answering after 100,000 requests a day.',
    costTotal: 'Total',

    incomeHeading: 'What it earns',
    income: 'There is no paid version and no affiliate link anywhere on this site or in the app, and there are no sponsors yet. TheFleece, the developer, has personal donation pages on Ko-fi, Boosty and GitHub Sponsors. That money goes to TheFleece, not to the whole team or the mod authors, and it unlocks nothing. '
      + 'What donations do not cover comes out of the same pocket, and has since July 2026.',

    helpHeading: 'What actually helps',
    help: [
      ['Report what broke, with the diagnostic file', 'Settings, Diagnostics, Export. It is a zip of what the app sees, and it turns a day of guessing into an afternoon of fixing.'],
      ['Star the repository', 'It costs nothing and it is the number every programme that gives things to open source looks at first.'],
      ['Translate it', 'The app speaks English, Russian and Chinese. A fourth language is a pull request away.'],
      ['Tell somebody', 'A guide, a post, a comment under a video. That is how people found it so far.'],
    ],

    sponsorHeading: 'Sponsorship',
    sponsor: 'Sponsors are welcome, companies and people alike. Write to hello@dota2modmanager.com and we agree on the amount and on where you are named: on this site, in the README, or both, always marked as a sponsor. '
      + 'Help in kind counts too: build machines, storage, a translation platform. '
      + 'A sponsor does not get a paid feature, anybody\'s data, or a better place for a mod in the catalog.',

    checkHeading: 'Checking any of this',
    check: 'The numbers about the program itself, the version, the mod count, the releases and the downloads, are on the facts page and are read from the catalog and the GitHub API at build time. '
      + 'Whether any of it is answering right now is on the status page at dota2modmanager.betteruptime.com, which checks the update feed, the mirror, the catalog and this site every three minutes. '
      + 'What the app does on a machine is in its security policy, and what it promises is in the assurance case.',
  },

  ru: {
    title: 'Прозрачность',
    description: 'Сколько стоит содержать Dota 2 Mod Manager, сколько он приносит и кто за это платит.',
    heading: 'Сколько это стоит и кто платит',
    intro: 'Два вопроса приходят разными словами: в чём подвох и надолго ли это бесплатно. '
      + 'На оба проще ответить арифметикой, чем обещанием, поэтому вот арифметика.',

    valuesHeading: 'Что не поменяется',
    values: [
      ['Бесплатно, без придержанного', 'Платной версии нет, и в планах её нет. Для лайков, профиля и публикации нужен вход через Discord, он тоже бесплатный. Программа под GPL-3.0, целиком на GitHub.'],
      ['Ничего, что тебя называет, не уходит', 'Аккаунт ради установки мода не нужен. Приложение раз в день отправляет анонимную статистику, а при падении короткий отчёт, и считает скачивания модов из каталога; каждое выключается в Настройки → Приватность, и там же одним нажатием виден точный JSON. Все адреса, куда приложение вообще может пойти, перечислены, и список короткий.'],
      ['Ни рекламы, ни продаж', 'Рекламы нет ни в приложении, ни в установщике, ни на сайте. Спонсора называем строкой на сайте и в репозитории, с пометкой, что это спонсор. Каталог принадлежит своим авторам, и продавать его мы не вправе.'],
    ],

    costHeading: 'Сколько платит TheFleece',
    costNote: 'В месяц, в евро. Это траты только разработчика TheFleece: сколько тратят на проект другие люди из команды, здесь не посчитано. Бесплатные тарифы здесь обычные опубликованные, а не одолжение.',
    costs: [
      ['Домен', '€0.80', 'dota2modmanager.com, около 10,5 долларов в год в Cloudflare Registrar, счёт в долларах'],
      ['Сайт и CDN', '€0.00', 'Cloudflare Pages и Workers, бесплатный тариф'],
      ['Зеркало модов и обновлений', '€0.00', 'Cloudflare R2, бесплатно до 10 ГБ; занято около 1 ГБ'],
      ['Сборочные машины', '€0.00', 'GitHub Actions, бесплатно для открытого репозитория'],
      ['Помощник для кода', '€22.50', 'Claude Pro, с налогами. Подписка, с которой пишется этот проект. Сказано вслух, потому что в README про это тоже сказано'],
      ['Второй помощник для кода', '€22.65', 'Google AI Pro, то есть Gemini, цена по прайсу. Ему уходят задачи, которые раздаёт первый'],
    ],
    costPlanned: 'Дальше в планах: Cloudflare Workers Paid, от 5 долларов в месяц, это около 5 евро. Это сервер, на котором живут профили, лайки и пресеты, а бесплатный тариф перестаёт отвечать после 100 тысяч запросов в сутки.',
    costTotal: 'Итого',

    incomeHeading: 'Сколько приносит',
    income: 'Платной версии и партнёрских ссылок нет ни на сайте, ни в приложении, спонсоров пока тоже нет. У разработчика TheFleece есть личные страницы для донатов на Boosty, Ko-fi и GitHub Sponsors. Эти деньги идут лично TheFleece, а не всей команде и не авторам модов, и ничего не открывают. '
      + 'Что донаты не покрывают, TheFleece платит из своего кармана, и так с июля 2026 года.',

    helpHeading: 'Что реально помогает',
    help: [
      ['Сообщать о поломке вместе с файлом диагностики', 'Настройки, Диагностика, Экспорт. Это архив с тем, что видит приложение, и он превращает день догадок в вечер починки.'],
      ['Поставить звезду репозиторию', 'Ничего не стоит, а это первое число, на которое смотрит любая программа, раздающая что-то открытым проектам.'],
      ['Перевести', 'Приложение говорит по-английски, по-русски и по-китайски. Четвёртый язык это один pull request.'],
      ['Рассказать', 'Гайд, пост, комментарий под видео. Именно так о нём и узнавали до сих пор.'],
    ],

    sponsorHeading: 'Спонсорство',
    sponsor: 'Спонсорам рады, и компаниям, и людям. Напишите на hello@dota2modmanager.com, договоримся о сумме и о том, где вас назвать: на этом сайте, в README или и там и там, всегда с пометкой, что это спонсор. '
      + 'Помочь можно и не деньгами: сборочными машинами, хранилищем, площадкой для переводов. '
      + 'Спонсор не получает платных функций, чужих данных и места повыше для своего мода в каталоге.',

    checkHeading: 'Как это проверить',
    check: 'Числа про саму программу, версия, количество модов, релизы и загрузки, лежат на странице фактов и подставляются из каталога и GitHub API при сборке. '
      + 'Отвечает ли всё это прямо сейчас, видно на странице статуса dota2modmanager.betteruptime.com: она раз в три минуты проверяет фид обновлений, зеркало, каталог и этот сайт. '
      + 'Что приложение делает с машиной, написано в политике безопасности, а что оно обещает, в assurance case.',
  },
} as const;
