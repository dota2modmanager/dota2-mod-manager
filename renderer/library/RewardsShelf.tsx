/* The event's rewards over the mods list: one card per mark of the road (event/rewards.ts).
 * An open mark is downloaded and deleted right here, and the card stays after the delete with
 * its download button - the prize is kept for good, not lost with the row it came in as.
 * The two secret prizes (the site's gift, the login prize) keep their origin to themselves while
 * locked: a question mark and "???", nothing more. A gift code can be typed right here. */
import { useState, type FormEvent } from 'react';
import type { LibraryActions, RewardCardModel, RewardsShelfModel } from './model.ts';

const fmt = (n: number) => n.toLocaleString(window.I18N_LANG === 'ru' ? 'ru-RU' : 'en-US');

/** The archive's size, small print: whole megabytes, kilobytes under one. */
function fmtSize(bytes: number): string {
  return bytes >= 1024 * 1024
    ? `${Math.round(bytes / (1024 * 1024))} ${L`МБ`}`
    : `${Math.max(1, Math.round(bytes / 1024))} ${L`КБ`}`;
}

/* The manifest's webp instead of the icon when it loads; a picture that fails leaves the icon.
 * A locked card has no preview at all (the model keeps it null), so nothing is asked for or shown;
 * a locked secret prize shows only a question mark. */
function RewardPic({ c }: { c: RewardCardModel }) {
  const [broken, setBroken] = useState(false);
  const secret = c.secret && c.state === 'locked';
  if (c.preview && !broken && c.state !== 'locked') {
    return (
      <span className="lib-reward-gift pic">
        <img src={c.preview} alt="" loading="lazy" onError={() => setBroken(true)} />
      </span>
    );
  }
  return <span className={`lib-reward-gift${secret ? ' secret' : ''}`}><span className="ms">{secret ? 'help' : c.icon || 'help'}</span></span>;
}

function RewardCard({ c, actions }: { c: RewardCardModel; actions: LibraryActions }) {
  const id = c.recordId;
  const secret = c.secret && c.state === 'locked';
  return (
    <div className={`lib-reward ${c.state}${secret ? ' secret' : ''}`}>
      <RewardPic c={c} />
      <b className="lib-reward-name">{c.label}</b>
      {c.size !== null && !secret && <small className="lib-reward-size num">{fmtSize(c.size)}</small>}
      {c.state === 'locked' && !secret && <small>{L`Откроется на ${fmt(c.at)} скачиваний`}</small>}
      {c.state === 'soon' && <small>{L`Готовится`}</small>}
      {c.state === 'installing' && (
        <button className="btn btn-xs" disabled><span className="ms">download</span>{c.percent !== null ? L`Скачиваю ${c.percent}%` : L`Ставлю…`}</button>
      )}
      {c.state === 'ready' && (
        <button className="btn btn-xs btn-primary" onClick={() => actions.rewardInstall(c.at)}>
          <span className="ms">download</span>{L`Скачать`}
        </button>
      )}
      {c.state === 'installed' && (
        <>
          <small className="lib-reward-installed"><span className="ms">check_circle</span>{L`Установлено`}</small>
          {id && (
            <button className="btn btn-xs" onClick={() => actions.remove(id)}>
              <span className="ms">delete</span>{L`Удалить`}
            </button>
          )}
        </>
      )}
    </div>
  );
}

/* The gift code field: a compact input and "Получить", the same redeem the event tab's button
 * uses. A refusal is said in words by the action; a success plays the handing-over. */
function GiftCode({ actions }: { actions: LibraryActions }) {
  const [code, setCode] = useState('');
  const [busy, setBusy] = useState(false);
  const submit = async (e: FormEvent) => {
    e.preventDefault();
    if (busy || !code.trim()) return;
    setBusy(true);
    const ok = await actions.giftRedeem(code.trim());
    setBusy(false);
    if (ok) setCode('');
  };
  return (
    <form className="lib-gift-code" onSubmit={submit}>
      <span className="ms" aria-hidden="true">redeem</span>
      <input
        value={code}
        onChange={(e) => setCode(e.target.value)}
        placeholder="XXXX-XXXX-XXXX-XXXX"
        aria-label={L`Код подарка`}
        spellCheck={false}
        autoComplete="off"
        disabled={busy}
      />
      <button className="btn btn-xs btn-primary" type="submit" disabled={busy || !code.trim()}>
        {busy ? L`Ставлю…` : L`Получить`}
      </button>
    </form>
  );
}

export function RewardsShelf({ shelf, actions }: { shelf: RewardsShelfModel; actions: LibraryActions }) {
  return (
    <section className="lib-rewards">
      <div className="section-h"><span className="ms">emoji_events</span>{L`Награды ивента`}</div>
      <div className="view-intro">
        {shelf.offline ? L`Награды недоступны без сети` : L`Награды за общую дорогу. Удалил — можно скачать снова`}
      </div>
      <div className="lib-reward-row">
        {shelf.cards.map((c) => <RewardCard key={c.at} c={c} actions={actions} />)}
      </div>
      {shelf.showGiftCode && <GiftCode actions={actions} />}
    </section>
  );
}
