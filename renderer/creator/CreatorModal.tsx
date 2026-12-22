/* The author's window (issue #236): drafts of mods for the catalog, kept on this computer, and a
 * finished one either saved as PreMod's archive or sent to the catalog's upload API. The terms are
 * shown once, as the site shows them, and are accepted through the app's API.
 *
 * Laid out as the catalog site's upload page: a head with who is signed in and how many drafts are
 * ready, the drafts as picture tiles, and a draft as the site's five-step wizard (DraftWizard.tsx).
 * Only the look changed: every field and button calls the same action as before.
 *
 * The list has two tabs: the author's mods already in the catalog, each with a way to send it a new
 * version (MyMods.tsx), and the drafts. A draft that updates a published mod opens as the short
 * UpdatePanel.tsx instead of the wizard, and Back returns to the tab it was opened from. */
import { useState } from 'react';
import { HistoryPanel } from './HistoryPanel.tsx';
import { Consent } from './Consent.tsx';
import { markRulesSeen, RulesNotice, rulesSeen } from './RulesNotice.tsx';
import { DraftWizard } from './DraftWizard.tsx';
import { MyMods } from './MyMods.tsx';
import { Header } from './Header.tsx';
import { Picture } from '../ui/Picture.tsx';
import { UpdatePanel } from './UpdatePanel.tsx';
import type { CreatorDraft, CreatorFields, CreatorConsent, CreatorHistoryItem } from '../api/creator.ts';
import type { PublishedFilter } from './published.ts';

/** One of the author's mods as the catalog lists it now. */
export interface PublishedMod {
  /** how the actions name it: category and name */
  key: string;
  name: string;
  category: string;
  categoryLabel: string;
  /** the catalog's preview of it, as its cards resolve one */
  preview: string | null;
  /** when the catalog says it was uploaded, formatted, or '' */
  date: string;
  /** the same date as the catalog stores it, for sorting; 0 when it has none */
  at: number;
  styles: number;
}

export type CreatorTab = 'mods' | 'drafts';

/** What the window draws: the drafts, the one open, and the choices its form offers. */
export interface CreatorModel {
  drafts: CreatorDraft[];
  /** the draft open in the form, or null for the list */
  open: string | null;
  categories: { value: string; label: string }[];
  /** categories whose mods belong to one hero */
  heroCats: string[];
  /** the catalog's heroes, when it has been loaded */
  heroes: string[];
  /** subcategories of the categories that have them, keyed by category */
  subcats: Record<string, { value: string; label: string }[]>;
  /** the catalog's tags, keyed by category */
  tags: Record<string, Record<string, string>>;
  /** the tag keys that are a slot in the categories where one slot must be picked */
  slotTags: Record<string, string[]>;
  /** categories that take a YouTube preview */
  videoCats: string[];
  /** the catalog's known authors and sources, for the credits pickers */
  authors: string[];
  sources: string[];
  consent: CreatorConsent;
  /** the build carries an upload token, so sending to the catalog can work */
  uploader: boolean;
  /** a long operation is running: attaching a file, exporting, uploading */
  busy: boolean;
  /** the upload history panel, and what its last fetch brought back */
  historyOpen: boolean;
  historyItems: CreatorHistoryItem[];
  historyLoading: boolean;
  historyError: string;
  /** the list's tab, and the one Back from a draft returns to */
  tab: CreatorTab;
  /** the catalog author the user said they are, or '' */
  author: string;
  /** the signed-in Discord account (state.settings.account), or null */
  account: { username: string; avatar: string | null; frame: string | null; label: string | null } | null;
  /** the build can sign in through Discord at all */
  discord: boolean;
  /** the account has an author name confirmed on the profile: the upload history is found by it */
  hasAuthors: boolean;
  /** a sign-in is waiting for the browser */
  signingIn: boolean;
  /** the toolbar over the author's mods: search, category, order */
  filter: PublishedFilter;
  /** that author's mods in the catalog, or null while the catalog is not loaded */
  published: PublishedMod[] | null;
  /** each update draft's mod as the catalog pictures it now, by draft id, for the tiles */
  replacedPreviews: Record<string, string | null>;
  /** the mod the open update draft replaces, as the catalog lists it, when it does */
  target: PublishedMod | null;
}

/** What the window's buttons and fields ask views/creator.ts to do. */
export interface CreatorActions {
  close: () => void;
  create: () => void;
  open: (id: string | null) => void;
  change: (id: string, fields: CreatorFields) => void;
  attach: (id: string, style: number, kind: 'vpk' | 'picture') => void;
  remove: (id: string) => void;
  export: (id: string) => void;
  upload: (id: string) => void;
  acceptTerms: () => void;
  showHistory: () => void;
  hideHistory: () => void;
  /** ask the catalog again what became of the submissions */
  history: () => void;
  tab: (tab: CreatorTab) => void;
  setAuthor: (name: string) => void;
  setFilter: (patch: Partial<PublishedFilter>) => void;
  /** sign in through Discord, as the title bar's button does */
  signIn: () => void;
  /** open the draft that updates this mod, or start one */
  startUpdate: (key: string) => void;
  openInCatalog: (key: string) => void;
  /** the profile page, from the signed-in account's name in the head */
  profile: () => void;
}

const when = (ms: number) => new Date(ms).toLocaleDateString(window.I18N_LANG === 'en' ? 'en-GB' : window.i18nLocale(), { day: 'numeric', month: 'short' });

/** The author's window: the drafts, or the form of the one open. */
export function CreatorModal({ m, actions }: { m: CreatorModel; actions: CreatorActions }) {
  const d = m.drafts.find((x) => x.id === m.open) || null;
  const [seen, setSeen] = useState(rulesSeen);
  return (
    <div className="modal-body creator">
      <div className="modal-title-row creator-top">
        {d && <button className="btn btn-ghost btn-sm" id="creatorBackBtn" onClick={() => actions.open(null)}><span className="ms">arrow_back</span>{m.tab === 'mods' ? L`Мои моды` : L`Черновики`}</button>}
        <div className="modal-title">{d ? (d.replaces ? L`Обновление: ${d.replaces.name}` : d.name || L`Новый мод`) : L`Кабинет автора`}</div>
        <button className="btn btn-ghost btn-sm" id="creatorHistoryBtn" onClick={() => actions.showHistory()} disabled={m.busy}><span className="ms">history</span>{L`История`}</button>
        <button className="modal-close" id="modalCloseBtn" aria-label={L`Закрыть`} onClick={actions.close}><span className="ms">close</span></button>
      </div>
      {d
        ? d.replaces ? <UpdatePanel key={d.id} d={d} m={m} target={m.target} actions={actions} /> : <DraftWizard key={d.id} d={d} m={m} actions={actions} />
        : (
          <>
            <Header m={m} actions={actions} />
            <Tabs m={m} actions={actions} />
            {m.tab === 'mods' ? <MyMods m={m} actions={actions} /> : <DraftList m={m} actions={actions} />}
          </>
        )}
      {m.historyOpen && <HistoryPanel m={m} actions={actions} />}
      {!seen
        ? <RulesNotice onDismiss={() => { markRulesSeen(); setSeen(true); }} />
        : !m.consent.accepted && <Consent busy={m.busy} onAccept={actions.acceptTerms} />}
    </div>
  );
}

/** The list's two tabs: the author's mods in the catalog, and the drafts with how many there are. */
function Tabs({ m, actions }: { m: CreatorModel; actions: CreatorActions }) {
  const tabs: { id: CreatorTab; icon: string; label: string; count?: number }[] = [
    { id: 'mods', icon: 'storefront', label: L`Мои моды в каталоге` },
    { id: 'drafts', icon: 'edit_note', label: L`Черновики`, count: m.drafts.length },
  ];
  return (
    <div className="creator-tabs" role="tablist" aria-label={L`Кабинет автора`}>
      {tabs.map((t) => (
        <button key={t.id} type="button" role="tab" id={`creatorTab-${t.id}`} aria-selected={m.tab === t.id}
          className={`creator-tab${m.tab === t.id ? ' on' : ''}`} onClick={() => actions.tab(t.id)}>
          <span className="ms" aria-hidden="true">{t.icon}</span>{t.label}
          {t.count !== undefined && <span className="creator-tab-n">{t.count}</span>}
        </button>
      ))}
    </div>
  );
}

function DraftList({ m, actions }: { m: CreatorModel; actions: CreatorActions }) {
  return (
    <>
      <div className="creator-list">
        <button className="creator-tile creator-tile-new" id="creatorNewBtn" disabled={m.busy} onClick={actions.create}>
          <span className="ms" aria-hidden="true">add</span>
          <span className="creator-tile-name">{L`Новый мод`}</span>
          <span className="text-meta">{L`Черновик сохраняется сам, пока ты пишешь`}</span>
        </button>
        {m.drafts.map((d) => {
          const ready = !d.missing.length && !d.problems.length;
          return (
            <button key={d.id} className="creator-tile creator-row" onClick={() => actions.open(d.id)}>
              {d.pictures[0]
                ? <img src={d.pictures[0]} alt="" />
                // an update not given its new picture yet shows the mod as the catalog has it, dimmed
                : d.replaces && m.replacedPreviews[d.id]
                  ? <Picture url={m.replacedPreviews[d.id]!} cls="creator-row-pic creator-row-old" fallback="image" />
                  : <span className="creator-row-pic"><span className="ms">image</span></span>}
              {d.replaces && <span className="creator-tile-badge"><span className="ms" aria-hidden="true">sync_alt</span>{L`обновление`}</span>}
              <span className={`creator-tile-state${ready ? ' ok' : ''}`}>
                <span className="ms" aria-hidden="true">{ready ? 'check_circle' : 'pending'}</span>
                {ready ? L`готов` : L`не хватает: ${d.missing.length + d.problems.length}`}
              </span>
              <span className="creator-tile-body">
                <span className="creator-row-name">{d.replaces?.name || d.name || L`Без названия`}</span>
                <span className="text-meta">{d.category ? `${m.categories.find((c) => c.value === d.category)?.label || d.category} · ` : ''}{when(d.updatedAt)}</span>
              </span>
            </button>
          );
        })}
      </div>
      {!m.drafts.length && <div className="share-hint creator-empty">{L`Черновиков пока нет`}</div>}
    </>
  );
}
