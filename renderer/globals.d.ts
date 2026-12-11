/* What a module finds on window before it runs: the bridge src-tauri/src/page/api.js exposes (typed in api/),
 * and the translation helpers i18n.js publishes (app.js imports it first). */
import type { Api } from './api/index.ts';

declare global {
  /** the window's language, as settings.json keeps it */
  type UiLang = 'en' | 'ru' | 'zh-CN';

  interface Window {
    api: Api;
    I18N_LANG: UiLang;
    i18nLocale: () => UiLang;
    /** every language the window can be in, with its name in itself (i18n.js) */
    UI_LANGS: { code: UiLang; name: string }[];
    /** a code the window knows, or 'en' */
    uiLang: (code: unknown) => UiLang;
    /** further languages, by code: strings keyed by the Russian, and plural words keyed by
     * the Russian "many" form, one per Intl.PluralRules category */
    L10N: Partial<Record<UiLang, { strings: Record<string, string | undefined>; plural: Record<string, Partial<Record<Intl.LDMLPluralRule, string>> | undefined> }>>;
    ZH_CN: Record<string, string | undefined>;
    ZH_CN_PLURAL: Record<string, string | undefined>;
    /** English singular and plural, keyed by the Russian "many" form plural() is given */
    EN_PLURAL: Record<string, [string, string] | undefined>;
    /** Linux: the GStreamer packages missing, when the shell turned WebKit's media off */
    __mmMediaOff?: string[];
    /** dev only (localStorage['mm-dev-reveal']==='1'): open the reward handing-over for any id */
    __mmReveal?: (id: string) => void;
  }

  /** L`Текст ${x}`: the English for a Russian source string, or the Russian when there is none. */
  function L(strings: TemplateStringsArray | string, ...values: unknown[]): string;
  /** A plain lookup for labels that come from data. */
  function tr<T extends string | null | undefined>(s: T): T;
}
