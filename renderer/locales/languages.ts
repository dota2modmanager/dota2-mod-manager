/* The window's languages after English, Russian and Chinese, one file each: every string keyed by
 * the Russian source, as i18n.js keys English, and the word plural() needs for each of the
 * language's plural categories. They were translated together on 2026-12-04 from the Russian and
 * English. A string added since shows in English until its language file has it, the same rule
 * Chinese follows (DECISIONS.md), and test/languages.test.ts holds every entry to its placeholders.
 *
 * Imported by app.ts before i18n.js is used, like the Chinese tables, so the first screen is
 * already in the right language and a label built when a module loads is never stuck in English. */
import uk from './uk.json' with { type: 'json' };
import es from './es.json' with { type: 'json' };
import ptBR from './pt-BR.json' with { type: 'json' };
import pl from './pl.json' with { type: 'json' };

Object.assign((window.L10N ||= {}), { uk, es, 'pt-BR': ptBR, pl });
