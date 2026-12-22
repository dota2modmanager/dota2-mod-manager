/* The upload rules, shown once when the author's window first opens. Laid out as the terms of
 * service (Consent.tsx) so it reads as another note from the catalog rather than a new kind of
 * window: a short text, the rules link below it, and one button to carry on. */
import { createPortal } from 'react-dom';

const RU = 'https://h6rd.github.io/Dota2PornFxWiki/ru/upload.html';
const EN = 'https://h6rd.github.io/Dota2PornFxWiki/en/upload.html';
const SEEN_KEY = 'd2mm.creator.rulesSeen';

/** The wiki page for the window's language: Russian, and English for anything else. */
const rulesUrl = (lang: string): string => (lang === 'ru' ? RU : EN);

/** Whether the notice has been dismissed on this computer. */
export function rulesSeen(): boolean {
  try { return localStorage.getItem(SEEN_KEY) === '1'; } catch { return false; }
}

/** Remember the dismissal: a lost flag only means the notice comes back once. */
export function markRulesSeen(): void {
  try { localStorage.setItem(SEEN_KEY, '1'); } catch { /* the notice comes back, nothing else */ }
}

export function RulesNotice({ onDismiss }: { onDismiss: () => void }) {
  const url = rulesUrl(window.I18N_LANG);
  return createPortal(
    <div className="creator-consent-scrim">
      <div className="creator-consent creator-rules" role="dialog" aria-modal="true" aria-labelledby="creatorRulesTitle">
        <div className="modal-title" id="creatorRulesTitle"><span className="ms">policy</span>{L`Правила загрузки`}</div>
        <p>{L`Перед загрузкой мода прочитай правила каталога: что можно загружать и что модерация не примет. Это займёт пару минут.`}</p>
        <a className="creator-rules-link" id="creatorRulesLink" href={url}
          onClick={(e) => { e.preventDefault(); void window.api.misc.openExternal(url); }}>
          {L`Открыть правила загрузки`}<span className="ms" aria-hidden="true">open_in_new</span>
        </a>
        <div className="modal-actions">
          <button className="btn btn-primary" id="creatorRulesBtn" onClick={onDismiss}>{L`Понятно`}</button>
        </div>
      </div>
    </div>,
    document.body,
  );
}
