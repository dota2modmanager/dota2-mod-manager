/* The profile's moderation tab, for the service's moderators only: the author claims waiting for an
 * answer, giving and taking badges back (any award or event, and levels on the counted badges), and the
 * awards and events themselves (the list, a form to make or change one).
 * Every call goes to the account service; a refusal comes back as words and a code (profile/server.ts). */
import { useCallback, useEffect, useState, type ReactNode } from 'react';
import { toast } from '../ui/toast.ts';
import { EventBadge } from './EventBadge.tsx';
import { accountErrorText, stampDate, validEventId } from './server.ts';
import { giveCall, giveOptions, giveTargets, giveTier, hasTargets, notFound, parseTiers, revokeTargets, type GiveKind } from './give.ts';
import { ROMAN } from './badges.ts';
import type { BadgeEvent, PendingClaim } from '../api/app.ts';
import type { ProfileActions } from '../views/profile.ts';

/** A field with its name written above it: a placeholder is gone once something is typed, and it is cut off at the field's edge. */
function Field({ label, hint, children }: { label: string; hint?: string; children: ReactNode }) {
  return (
    <label className="profile-field">
      <span className="profile-field-label">{label}</span>
      {children}
      {hint && <span className="profile-field-hint">{hint}</span>}
    </label>
  );
}

const failed = (r: { error?: string; code?: string | null }): boolean => {
  if (!r.error) return false;
  toast(accountErrorText(r.code, r.error), 'error', 6000);
  return true;
};

function Claims({ a }: { a: ProfileActions }) {
  const [list, setList] = useState<PendingClaim[] | null>(null);
  const [reasons, setReasons] = useState<Record<string, string>>({});
  const [busy, setBusy] = useState('');
  const load = useCallback(async () => {
    const r = await window.api.authors.pending().catch((e) => ({ error: String(e), code: null as string | null }));
    if ('claims' in r && !r.error) setList(r.claims); else { setList([]); failed(r); }
  }, []);
  useEffect(() => { void load(); }, [load]);
  const decide = async (c: PendingClaim, approve: boolean) => {
    const key = `${c.discordId}/${c.author}`;
    setBusy(key);
    const r = await window.api.authors.decide(c.author, approve, reasons[key] || undefined).catch((e) => ({ error: String(e), code: null as string | null }));
    setBusy('');
    if (failed(r)) return;
    toast(approve ? L`Подтверждено: ${c.author}` : L`Отклонено: ${c.author}`);
    await load();
    a.refresh();
  };
  return (
    <section className="home-panel profile-panel" aria-labelledby="profileClaimsH">
      <h2 className="home-panel-title" id="profileClaimsH">{L`Заявки авторов`}</h2>
      {list === null ? <p className="home-quiet">{L`Загружаю…`}</p> : list.length === 0
        ? <p className="home-quiet">{L`Новых заявок нет.`}</p>
        : (
          <ul className="profile-mod-list">
            {list.map((c) => {
              const key = `${c.discordId}/${c.author}`;
              return (
                <li key={key} className="profile-mod-claim">
                  <div className="profile-mod-line">
                    <b>{c.author}</b>
                    <span>{L`Discord: ${c.discordName}`} · <code>{c.discordId}</code></span>
                    <span className="text-meta">{stampDate(c.created)}</span>
                  </div>
                  <div className="profile-mod-claim-actions">
                    <Field label={L`Причина отказа (необязательно)`}>
                      <input className="input" value={reasons[key] || ''} maxLength={300}
                        onChange={(e) => setReasons({ ...reasons, [key]: e.currentTarget.value })} />
                    </Field>
                    <div className="profile-mod-actions">
<button type="button" className="btn btn-sm" disabled={busy === key} onClick={() => void decide(c, true)}>
                      <span className="ms">check</span>{L`Подтвердить`}
                    </button>
                    <button type="button" className="btn btn-ghost btn-sm" disabled={busy === key} onClick={() => void decide(c, false)}>
                      <span className="ms">close</span>{L`Отклонить`}
                    </button>
                    </div>
                  </div>
                </li>
              );
            })}
          </ul>
        )}
    </section>
  );
}

interface Form { id: string; kind: 'event' | 'award'; name: string; about: string; icon: string; roleId: string; tiers: string }
const EMPTY: Form = { id: '', kind: 'event', name: '', about: '', icon: '', roleId: '', tiers: '' };

/** The events and awards the service lists; a failed ask leaves the list empty and says why. */
function useBadgeEvents(): [BadgeEvent[] | null, () => Promise<void>] {
  const [events, setEvents] = useState<BadgeEvent[] | null>(null);
  const load = useCallback(async () => {
    const r = await window.api.badges.events().catch((e) => ({ error: String(e), code: null as string | null }));
    if ('events' in r && !r.error) setEvents(r.events); else { setEvents([]); failed(r); }
  }, []);
  useEffect(() => { void load(); }, [load]);
  return [events, load];
}

const failure = (e: unknown) => ({ error: String(e), code: null as string | null });

function Events({ events, load }: { events: BadgeEvent[] | null; load: () => Promise<void> }) {
  const [form, setForm] = useState<Form>(EMPTY);
  const set = (patch: Partial<Form>) => setForm({ ...form, ...patch });

  const save = async () => {
    const id = form.id.trim();
    if (!validEventId(id)) { toast(L`Код: латиница, цифры и дефис, от 2 знаков`, 'warn'); return; }
    if (!form.name.trim()) { toast(L`Впиши название`, 'warn'); return; }
    if (form.roleId.trim() && !/^\d{17,20}$/.test(form.roleId.trim())) { toast(L`Номер роли — число из 17–20 цифр`, 'warn'); return; }
    const tiers = form.kind === 'award' ? parseTiers(form.tiers) : undefined;
    const r = await window.api.badges.saveEvent({
      id, kind: form.kind, name: form.name.trim(),
      ...(form.about.trim() ? { about: form.about.trim() } : {}),
      ...(form.icon.trim() ? { icon: form.icon.trim() } : {}),
      ...(form.roleId.trim() ? { roleId: form.roleId.trim() } : {}),
      ...(tiers ? { tiers } : {}),
    }).catch(failure);
    if (failed(r)) return;
    toast(L`Значок «${form.name.trim()}» сохранён`);
    setForm(EMPTY);
    await load();
  };

  return (
    <section className="home-panel profile-panel" aria-labelledby="profileEventsH">
      <h2 className="home-panel-title" id="profileEventsH">{L`Награды и ивенты`}</h2>
      {events === null ? <p className="home-quiet">{L`Загружаю…`}</p> : events.length === 0
        ? <p className="home-quiet">{L`Значков пока нет: создай первый ниже.`}</p>
        : (
          <ul className="profile-mod-events">
            {events.map((e) => (
              <li key={e.id}>
                <EventBadge event={e} size="md" />
                <span className="profile-mod-event-body">
                  <b>{e.name}</b>
                  <span>{e.about}</span>
                  <span className="text-meta">
                    <code>{e.id}</code> · {e.kind === 'award' ? L`награда` : L`ивент`} · {L`у ${e.holders} человек`}
                    {e.tiers?.length ? ` · ${e.tiers.join(' / ')}` : ''}
                  </span>
                </span>
                <button type="button" className="btn btn-ghost btn-xs"
                  onClick={() => setForm({ id: e.id, kind: e.kind === 'award' ? 'award' : 'event', name: e.name, about: e.about, icon: e.icon, roleId: '', tiers: (e.tiers || []).join(', ') })}>
                  <span className="ms">edit</span>{L`Изменить`}
                </button>
              </li>
            ))}
          </ul>
        )}

      <h3 className="profile-privacy-h">{L`Создать или изменить значок`}</h3>
      <form className="profile-mod-form" onSubmit={(e) => { e.preventDefault(); void save(); }}>
        <Field label={L`Вид значка`}>
          <select className="input" value={form.kind} onChange={(e) => set({ kind: e.currentTarget.value === 'award' ? 'award' : 'event' })}>
            <option value="event">{L`Ивент`}</option>
            <option value="award">{L`Награда`}</option>
          </select>
        </Field>
        <Field label={L`Код значка`} hint={L`Латиница, цифры и дефис, например halloween-2026`}>
          <input className="input" value={form.id} maxLength={40} onChange={(e) => set({ id: e.currentTarget.value.toLowerCase() })} />
        </Field>
        <Field label={L`Название`}>
          <input className="input" value={form.name} maxLength={60} onChange={(e) => set({ name: e.currentTarget.value })} />
        </Field>
        <Field label={L`За что дают`}>
          <input className="input" value={form.about} maxLength={200} onChange={(e) => set({ about: e.currentTarget.value })} />
        </Field>
        <Field label={L`Иконка`} hint={L`Имя из Material Symbols, например celebration`}>
          <input className="input" value={form.icon} maxLength={40} onChange={(e) => set({ icon: e.currentTarget.value })} />
        </Field>
        {form.kind === 'award' && (
          <Field label={L`Названия уровней`} hint={L`Через запятую, до четырёх; необязательно`}>
            <input className="input" value={form.tiers} maxLength={140} onChange={(e) => set({ tiers: e.currentTarget.value })} />
          </Field>
        )}
        <Field label={L`Роль Discord`} hint={L`Номер роли, необязательно`}>
          <input className="input" value={form.roleId} maxLength={20} inputMode="numeric" onChange={(e) => set({ roleId: e.currentTarget.value })} />
        </Field>
        <div className="profile-mod-actions">
          <button type="submit" className="btn btn-sm"><span className="ms">save</span>{L`Сохранить`}</button>
          {(form.id || form.name) && <button type="button" className="btn btn-ghost btn-sm" onClick={() => setForm(EMPTY)}>{L`Очистить`}</button>}
        </div>
      </form>
    </section>
  );
}

/** Give a badge to somebody, or take it back: any award or event, or a level on a counted badge.
 *  `initial` is what the target box starts with (a person's handle, from their profile window). */
export function GiveBadge({ events, initial = '', onDone }: { events: BadgeEvent[] | null; initial?: string; onDone?: () => void }) {
  const [who, setWho] = useState(initial);
  const [value, setValue] = useState('');
  const [picked, setPicked] = useState(1);
  const [result, setResult] = useState<{ text: string; unknown: string[] } | null>(null);
  const [busy, setBusy] = useState(false);
  const options = giveOptions(events || []);
  const option = options.find((o) => o.value === value) || options[0];
  const names = option?.names || null;
  const tier = giveTier(option, picked);
  const groups: [GiveKind, string][] = [['level', L`Считаемые значки`], ['award', L`Награды`], ['event', L`Ивенты`]];

  const done = (text: string, count: number, unknown: string[] | undefined, both: string[]) => {
    setResult({ text, unknown: notFound(unknown, both, count) });
    onDone?.();
  };
  const give = async () => {
    const { targets, both } = giveTargets(who);
    const call = option && giveCall(option.value);
    if (!call) return;
    if (!hasTargets(targets)) { toast(L`Впиши автора, профиль или номер Discord`, 'warn'); return; }
    setBusy(true);
    try {
      if (call.kind === 'level') {
        const r = await window.api.badges.setLevel(call.badge, tier || 1, targets).catch(failure);
        if (failed(r) || !('changed' in r)) return;
        done(L`Уровень выдан: ${r.changed}`, r.changed, r.unknown, both);
      } else {
        const r = await window.api.badges.grant(call.event, targets, tier).catch(failure);
        if (failed(r) || !('granted' in r)) return;
        done(L`Выдано: ${r.granted}`, r.granted, r.unknown, both);
      }
    } finally { setBusy(false); }
  };
  const take = async () => {
    const call = option && giveCall(option.value);
    if (!call) return;
    if (/[,;\n]/.test(who)) { toast(L`Забрать можно у одного человека за раз`, 'warn'); return; }
    const { targets, both } = giveTargets(who);
    if (!hasTargets(targets)) { toast(L`Впиши автора, профиль или номер Discord`, 'warn'); return; }
    setBusy(true);
    try {
      if (call.kind === 'level') {
        const r = await window.api.badges.setLevel(call.badge, 0, targets).catch(failure);
        if (failed(r) || !('changed' in r)) return;
        done(L`Уровень снят: ${r.changed}`, r.changed, r.unknown, both);
        return;
      }
      const tries = revokeTargets(who);
      let last: { error?: string; code?: string | null } = {};
      for (const target of tries) {
        last = await window.api.badges.revoke(call.event, target).catch(failure);
        if (!last.error) break;
      }
      if (failed(last)) return;
      done(L`Значок отозван`, 1, [], both);
    } finally { setBusy(false); }
  };

  return (
    <section className="home-panel profile-panel" aria-labelledby="profileGiveH">
      <h2 className="home-panel-title" id="profileGiveH">{L`Выдать значок`}</h2>
      {events === null ? <p className="home-quiet">{L`Загружаю…`}</p> : (
        <form className="profile-mod-form" onSubmit={(e) => { e.preventDefault(); void give(); }}>
          <Field label={L`Кому`} hint={L`Имя автора, профиль или номер Discord; несколько через запятую`}>
            <input className="input" value={who} maxLength={300} onChange={(e) => { setWho(e.currentTarget.value); setResult(null); }} />
          </Field>
          <Field label={L`Значок`}>
            <select className="input" value={option?.value || ''} onChange={(e) => { setValue(e.currentTarget.value); setPicked(1); setResult(null); }}>
              {groups.map(([kind, label]) => {
                const list = options.filter((o) => o.kind === kind);
                return list.length ? <optgroup key={kind} label={label}>{list.map((o) => <option key={o.value} value={o.value}>{o.label}</option>)}</optgroup> : null;
              })}
            </select>
          </Field>
          {names && (
            <Field label={L`Уровень`}>
              <select className="input" value={tier || 1} onChange={(e) => setPicked(Number(e.currentTarget.value))}>
                {names.map((n, i) => <option key={n} value={i + 1}>{`${ROMAN[i + 1]} · ${n}`}</option>)}
              </select>
            </Field>
          )}
          <div className="profile-mod-actions">
            <button type="submit" className="btn btn-sm" disabled={busy}><span className="ms">military_tech</span>{L`Выдать`}</button>
            <button type="button" className="btn btn-ghost btn-sm" disabled={busy} onClick={() => void take()}><span className="ms">remove_circle</span>{L`Забрать`}</button>
          </div>
          {result && (
            <p className="profile-note" role="status">
              <span className="ms" aria-hidden="true">check_circle</span>
              {result.text}{result.unknown.length > 0 && ` · ${L`не нашёл: ${result.unknown.join(', ')}`}`}
            </p>
          )}
        </form>
      )}
    </section>
  );
}

export function ModerationTab({ a }: { a: ProfileActions }) {
  const [events, load] = useBadgeEvents();
  return (
    <div className="profile-cols profile-moderation">
      <Claims a={a} />
      <GiveBadge events={events} onDone={() => void load()} />
      <Events events={events} load={load} />
    </div>
  );
}

/** The grant form for a person's profile window, with its own list of badges. */
export function GiveBadgeBox({ handle }: { handle: string }) {
  const [events, load] = useBadgeEvents();
  return <GiveBadge events={events} initial={handle} onDone={() => void load()} />;
}
