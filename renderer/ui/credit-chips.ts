/* The people a mod credits, as chips in the mod window. core/credits.ts decides who they are;
 * this draws them. A person's name opens them in the app (the signed-in author's own profile, or
 * an author's page in the catalog) when the caller says how; the page the catalog links them to
 * (a Telegram, a site) is the small button beside the name, so it is never the only way in.
 *
 * The icons are the catalog's own (LINK_ICONS in its constants), so a person reads the same here
 * as on the site. An author is the default and needs no word; a modder or a sender says what
 * they did, quieter than their name, so the author still leads.
 */
import { esc } from './format.ts';
import type { Credit, CreditRole } from '../core/credits.ts';

const ICON: Record<CreditRole, string> = { author: 'person', modded: 'construction', sender: 'send' };

/** Whom a name opens in the app: authors and modders have a page there, a sender does not. */
export const opensInApp = (c: Credit): boolean => c.role !== 'sender';

/** `inApp`: the caller can open people in the app, so their names are buttons to that. */
export function creditChipsHtml(credits: Credit[], inApp = false): string {
  return credits.map((c, i) => {
    const role = c.role === 'modded' ? L`моддер` : c.role === 'sender' ? L`отправитель` : '';
    const title = c.role === 'modded' ? L`Моддер: ${c.name}` : c.role === 'sender' ? L`Отправитель: ${c.name}` : L`Автор: ${c.name}`;
    const here = inApp && opensInApp(c);
    // the name: in the app when it can be, else the person's page as before
    const nameClick = here || !!c.href;
    const chip = `<button class="author-chip ${nameClick ? 'clickable' : ''}" data-credit="${i}" ${nameClick ? '' : 'disabled'} title="${esc(here ? L`Открыть в приложении: ${c.name}` : title)}" aria-label="${esc(title)}">`
      + `<span class="ms">${ICON[c.role] || 'person'}</span>`
      + (role ? `<span class="credit-role">${esc(role)}</span>` : '')
      + `${esc(c.name)}${!here && c.href ? '<span class="ms ms-xs">open_in_new</span>' : ''}</button>`;
    const link = here && c.href
      ? `<button class="author-chip-link" data-credit-link="${i}" title="${esc(L`Ссылка автора: ${c.href}`)}" aria-label="${esc(L`Ссылка автора: ${c.name}`)}"><span class="ms">open_in_new</span></button>`
      : '';
    return link ? `<span class="author-chip-pair">${chip}${link}</span>` : chip;
  }).join('');
}

/** `person`: how the app opens somebody by name; without it a name opens their page. */
export function bindCreditChips(root: ParentNode, credits: Credit[], open: (url: string) => void, person?: (c: Credit) => void): void {
  credits.forEach((c, i) => {
    const chip = root.querySelector(`[data-credit="${i}"]`);
    const href = c.href;
    if (chip && person && opensInApp(c)) chip.addEventListener('click', () => person(c));
    else if (chip && href) chip.addEventListener('click', () => open(href));
    const link = root.querySelector(`[data-credit-link="${i}"]`);
    if (link && href) link.addEventListener('click', () => open(href));
  });
}
