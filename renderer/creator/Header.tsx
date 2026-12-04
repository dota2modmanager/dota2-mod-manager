/* The author's window's head, above both tabs (CreatorModal.tsx): who is signed in through Discord,
 * with the role the catalog's service gives the account, and which author in the catalog they are.
 * The catalog credits a name and not an account, so the author is a name, the Discord one by
 * default, kept on this computer (views/creator.ts); it says "linked" only when the catalog knows
 * it and it is the signed-in name too, and "new author" when the catalog does not know it yet.
 * On the right, the numbers of the tab on screen. */
import { sameName } from '../catalog/filters.ts';
import { useState } from 'react';
import { AUTHOR_MAX, authorAsTyped, knownAuthor, publishedStats } from './published.ts';
import type { CSSProperties } from 'react';
import { rainTile, roleLook } from './roles.ts';
import type { CreatorActions, CreatorModel } from './CreatorModal.tsx';

/** Who the author is in the catalog, with no list to pick from: a name the catalog credits and
 *  the Discord account carries is shown as plain text, "linked", until the author asks to change
 *  it; anything else is a plain field. Whatever is typed is kept (authorAsTyped): a new author is
 *  not in the catalog until their first mod is accepted. */
function AuthorPicker({ m, actions }: { m: CreatorModel; actions: CreatorActions }) {
  const [editing, setEditing] = useState(false);
  const commit = (value: string) => {
    setEditing(false);
    const name = authorAsTyped(value, m.authors);
    if (name !== m.author) actions.setAuthor(name);
  };
  const known = !!m.author && !!knownAuthor(m.author, m.authors);
  const linked = known && !!m.account && sameName(m.author, m.account.username);
  // with no catalog loaded nothing can be said about a name being new
  const fresh = !!m.author && m.authors.length > 0 && !known;
  return (
    <div className="creator-whoami">
      <label htmlFor="creatorAuthorPick">{L`Автор в каталоге:`}</label>
      {linked && !editing
        ? (
          <>
            <b className="creator-author-name">{m.author}</b>
            <span className="creator-linked" title={L`Имя автора совпадает с аккаунтом Discord`}><span className="ms" aria-hidden="true">check_circle</span>{L`связан`}</span>
            <button type="button" className="btn btn-ghost btn-xs creator-author-edit" id="creatorAuthorEdit" onClick={() => setEditing(true)}>{L`изменить`}</button>
          </>
        )
        : (
          <>
            <input className="input" id="creatorAuthorPick" key={m.author} defaultValue={m.author} autoFocus={editing}
              placeholder={L`Имя автора`} maxLength={AUTHOR_MAX} autoComplete="off" spellCheck={false}
              onBlur={(e) => commit(e.currentTarget.value)}
              onKeyDown={(e) => {
                if (e.key === 'Enter') commit(e.currentTarget.value);
                if (e.key === 'Escape' && editing) { e.stopPropagation(); setEditing(false); }
              }} />
            {fresh && <span className="creator-new-author" title={L`Такого автора в каталоге ещё нет: он появится с первым принятым модом`}>{L`новый автор`}</span>}
            {!m.author && <span className="text-meta">{L`впиши имя автора`}</span>}
          </>
        )}
    </div>
  );
}

/** The signed-in Discord account's picture, in its role's frame, or a stand-in. */
function Avatar({ m }: { m: CreatorModel }) {
  const acc = m.account;
  // the frame is the role the catalog's service gives the account (catalog/social.rs); every
  // role gets the ring, and data-frame lets a role have a colour of its own
  return (
    <span className={`creator-avatar${acc?.frame ? ' framed' : ''}`} data-frame={acc?.frame || undefined}>
      {acc?.avatar ? <img src={acc.avatar} alt="" /> : <span className="ms" aria-hidden="true">person</span>}
    </span>
  );
}

/** Who is signed in, with the role's name, or the way to sign in. */
function Identity({ m, actions }: { m: CreatorModel; actions: CreatorActions }) {
  const acc = m.account;
  if (acc) {
    return <span className="creator-studio-name">{acc.username}{acc.label && <span className="creator-role">{acc.label}</span>}
      <button type="button" className="btn btn-sm" id="creatorProfile" onClick={actions.profile}>
        <span className="ms">account_circle</span>{L`Мой профиль`}</button>
    </span>;
  }
  return (
    <span className="creator-studio-name">
      {L`Не выполнен вход`}
      {m.discord && (
        <button type="button" className="btn btn-sm" id="creatorSignIn" disabled={m.signingIn} onClick={actions.signIn}>
          <span className="ms">login</span>{L`Войти через Discord`}</button>
      )}
    </span>
  );
}

/** The tab's numbers: the author's mods and their updates, or the drafts and how far along they are. */
function Stats({ m }: { m: CreatorModel }) {
  if (m.tab === 'mods') {
    const s = publishedStats((m.published || []).length, m.historyItems);
    return (
      <div className="creator-studio-stats">
        <span className="creator-stat"><b>{s.mods}</b>{L`модов в каталоге`}</span>
        <span className="creator-stat warn"><b>{s.moderation}</b>{L`обновлений на модерации`}</span>
        <span className="creator-stat bad"><b>{s.rejected}</b>{L`отклонено`}</span>
      </div>
    );
  }
  const ready = m.drafts.filter((d) => !d.missing.length && !d.problems.length).length;
  const updates = m.drafts.filter((d) => d.replaces).length;
  return (
    <div className="creator-studio-stats">
      <span className="creator-stat"><b>{m.drafts.length}</b>{L`черновиков`}</span>
      <span className="creator-stat ok"><b>{ready}</b>{L`готово к отправке`}</span>
      <span className="creator-stat"><b>{updates}</b>{L`из них обновлений`}</span>
    </div>
  );
}

/** The head in the account's role colour, as the catalog's site draws the card (roles.ts); a
 *  property left unset falls back to the window's accent in creator.css. */
function roleStyle(frame: string | null | undefined): CSSProperties {
  const look = roleLook(frame);
  const vars: Record<string, string> = {};
  if (look.card) vars['--role'] = look.card;
  if (look.chip) vars['--role-chip'] = look.chip;
  if (look.glow) vars['--role-glow'] = look.glow;
  if (look.rain) vars['--role-rain'] = rainTile(look.rain);
  return vars as CSSProperties;
}

export function Header({ m, actions }: { m: CreatorModel; actions: CreatorActions }) {
  const frame = m.account?.frame || null;
  const rain = !!roleLook(frame).rain;
  return (
    <div className={`creator-studio creator-head${rain ? ' rain' : ''}`} data-frame={frame || undefined} style={roleStyle(frame)}>
      <Avatar m={m} />
      <div className="creator-studio-who">
        <Identity m={m} actions={actions} />
        <AuthorPicker m={m} actions={actions} />
      </div>
      <Stats m={m} />
    </div>
  );
}
