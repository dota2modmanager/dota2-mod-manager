/* The status bar's match mode pill (crates/mm-core/src/owner/owner_match.rs): what it is doing, the
 * button to press when there is one, and the switch to the right of them. It sits left of "Mods
 * folder | Mods: on" in a pill of the same shape; what it says is decided in match-pill.ts.
 *
 * Off, and never turned on, the first click on the switch opens the dialog (shell/MatchDialog.tsx) and
 * the next one turns match mode on and leaves the dialog open, so the launch option it then has to
 * say is in front of the player (match-pill.ts switchClick); after that a click turns it on and a
 * click turns it off. The words, while it is on, open the same dialog. While "Plan to play as" is new
 * to the player an off pill does as it does the first time ever, and a dot on it says why: the first
 * click opens the dialog and the next turns it on (shell/match-new.ts). Restart & play asks first,
 * since the game closes and the player has to reconnect: it never runs on its own. */
import { useEffect, useState } from 'react';
import { createRoot } from 'react-dom/client';
import type { MatchState } from '../api/app.ts';
import { state as app } from '../core/store.ts';
import { render as redraw, switchView } from '../core/router.ts';
import { ITEMS_HOME } from '../views/catalog/sections.ts';
import { closeOverlay } from '../views/catalog/overlay.ts';
import { confirmDialog } from '../ui/dialog.ts';
import { toast } from '../ui/toast.ts';
import { LAUNCH_FLAG, MatchDialog } from './MatchDialog.tsx';
import { removePlannedHero } from '../catalog/builder/choose.ts';
import { onPlanSeen, planIsNew } from './match-new.ts';
import { builtWords, pillModel, switchClick } from './match-pill.ts';
import { useHeroPortrait } from './match-portrait.ts';
import { appliedIds, matchNow, onMatch, refreshMatch, setChoosing, watchMatch } from './match-state.ts';

/** How often Steam's launch options are read again while the dialog is open with match mode on. */
const FLAG_EVERY_MS = 3000;

const ICONS = { restart: 'restart_alt', force: 'cancel' } as const;

function MatchPill() {
  const [state, setState] = useState<MatchState | null>(matchNow());
  const [busy, setBusy] = useState(false);
  const [open, setOpen] = useState(false);
  // the words are drawn in the window's language, and a switch in Settings draws them again
  const [, setLang] = useState<string>(window.I18N_LANG);
  // "Plan to play as" is new until the dialog that holds it has been opened once: a dot says so, and
  // while it is new a click on the pill opens that dialog first (match-pill.ts)
  const [planNew, setPlanNew] = useState(planIsNew);
  useEffect(() => onPlanSeen(() => setPlanNew(false)), []);
  const m = pillModel(state, planNew);
  const picture = useHeroPortrait(m.heroId);
  // With Mods switched off in the status bar every mod pak in the game folder is renamed away, the Hero
  // builder's with them, so match mode has nothing to narrow: the pill is drawn idle and out of reach.
  // Only how it looks and answers changes; what match mode does underneath is left as it is.
  const [modsOff, setModsOff] = useState(app.masterOff);
  useEffect(() => {
    const follow = (e: Event) => setModsOff(!!(e as CustomEvent<boolean>).detail);
    document.addEventListener('mm:master', follow);
    return () => document.removeEventListener('mm:master', follow);
  }, []);
  // a dialog or a choosing under way when the mods go off is put away
  useEffect(() => {
    if (modsOff) { setOpen(false); setChoosing(false); }
  }, [modsOff]);

  useEffect(() => {
    onMatch(setState);
    watchMatch();
    // a build that failed says nothing: Dota starts all the same
    window.api.match.onBuilt((b) => { if (!b.error && b.heroName) toast(builtWords({ heroName: b.heroName, heroNames: b.heroNames, ms: b.ms }), 'ok', 5000); });
    // the notification was used: Restart & play, when it is offered, takes the focus and is marked until
    // it loses it (the window has only just come forward, hence the wait). Its button presses it too, as
    // the player would, so the same question is asked; not a second time over one already open
    window.api.match.onFocusRestart((press) => setTimeout(() => {
      const button = document.querySelector<HTMLButtonElement>('#matchPill .match-action.restart');
      if (!button) return;
      button.classList.add('called');
      button.addEventListener('blur', () => button.classList.remove('called'), { once: true });
      button.focus();
      if (press && !document.querySelector('.confirm-overlay')) button.click();
    }, 150));
    const again = (e: Event) => setLang(String((e as CustomEvent<string>).detail));
    document.addEventListener('mm:language', again);
    return () => document.removeEventListener('mm:language', again);
  }, []);

  // the dialog goes away with a click outside it and with Escape
  useEffect(() => {
    if (!open) return;
    const away = (e: MouseEvent) => {
      if (!document.getElementById('matchPill')?.contains(e.target as Node)) setOpen(false);
    };
    const esc = (e: KeyboardEvent) => { if (e.key === 'Escape') setOpen(false); };
    document.addEventListener('mousedown', away);
    document.addEventListener('keydown', esc);
    return () => { document.removeEventListener('mousedown', away); document.removeEventListener('keydown', esc); };
  }, [open]);

  // The dialog is open with match mode on: a player adding the flag in Steam saves it there first and
  // Steam writes its file a moment later, so the dialog reads that file again every few seconds and the
  // line turns to "detected" by itself, without a click or a change of window. It turns back the same
  // way if the flag is taken out.
  const watchingFlag = !!(open && state?.on);
  useEffect(() => {
    if (!watchingFlag) return;
    refreshMatch(true);
    const id = setInterval(() => refreshMatch(true), FLAG_EVERY_MS);
    return () => clearInterval(id);
  }, [watchingFlag]);

  const run = async (call: () => Promise<{ error?: string }>) => {
    setBusy(true);
    try {
      const r = await call();
      if (r.error) toast(r.error, 'error');
    } finally {
      setBusy(false);
    }
  };

  // "Plan to play as": the Hero builder's grid opens for the player to pick the hero in, and the
  // dialog gets out of its way
  const choose = () => {
    setOpen(false);
    // a hero's window left open would stay over the grid the player has to click in
    closeOverlay();
    const wasOnItems = app.view === 'items';
    setChoosing(true);
    app.activeCategory = ITEMS_HOME;
    // a tab already on show is not drawn again by switching to it, so another category of Items (the
    // weather, say) would stay as it is: it is drawn again, as the hub, once the switch is done
    void switchView('items').then(() => { if (wasOnItems) redraw(); });
  };

  // the launch option goes on the clipboard and Steam's page for it opens: pasted, not typed
  const toSteam = () => {
    navigator.clipboard.writeText(LAUNCH_FLAG)
      .then(() => toast(L`Скопировано: ${LAUNCH_FLAG}. Вставь в параметры запуска Dota 2.`), () => {});
    void window.api.game.steamProperties();
  };

  // Restart & play closes the game and the player has to reconnect, so it asks first; Force close is
  // the answer to a game that would not close and needs no second question
  const act = async (kind: 'restart' | 'force', title: string, label: string) => {
    if (kind === 'restart') {
      const ok = await confirmDialog(`${title} ${L`Перезапуск занимает время, можно потерять игровое время.`}`, { okLabel: label, danger: false });
      if (!ok) return;
    }
    await run(() => window.api.match.restart(kind === 'force'));
  };

  // the heads-up's own switch; the answer comes back as the state, so the switch follows it
  const toggleNotify = (on: boolean) => {
    void window.api.match.setNotify(on).then((r) => { if (r.error) toast(r.error, 'error'); }, () => {});
  };

  const action = m.action;
  return (
    <>
      <div className={`sb-group${modsOff ? ' idle' : ''}`} title={modsOff ? L`Моды выключены, поэтому матч-режим ничего не меняет. Включи моды, чтобы им пользоваться.` : undefined}>
        {(m.on || m.text) && (
          <button type="button" className={`match-status${m.pending || m.busy ? ' wait' : ''}`} title={m.warn ?? m.title} disabled={modsOff}
            aria-haspopup="dialog" aria-expanded={open} onClick={() => setOpen(!open)}>
            {picture && <img className={`match-hero${m.ended ? ' ended' : ''}`} src={picture} alt="" />}
            {m.done && <span className="ms match-done" aria-hidden="true">check_circle</span>}
            {m.paused && <span className="ms match-pause" aria-hidden="true">pause_circle</span>}
            <span className="match-text">{m.text}</span>
            {m.warn && <span className="ms match-warn" role="img" aria-label={m.warn}>warning</span>}
            <span className={`ms match-chev${open ? ' open' : ''}`} aria-hidden="true">expand_less</span>
          </button>
        )}
        {m.on && action && (
          <button type="button" className={`match-action ${action.kind}`} title={action.title} disabled={busy || modsOff}
            onClick={() => { void act(action.kind, action.title, action.label); }}>
            <span className="ms" aria-hidden="true">{ICONS[action.kind]}</span>{action.label}
          </button>
        )}
        <button type="button" className={`mods-switch match-switch${m.on ? ' on' : ''}`} role="switch"
          aria-checked={m.on} aria-haspopup={m.on || !m.explain ? undefined : 'dialog'} disabled={busy || m.busy || modsOff} title={m.switchTitle ?? m.title}
          onClick={() => {
            // the first time: one click explains, the next turns it on and leaves the dialog open
            const { turn, open: show } = switchClick(m, open);
            setOpen(show);
            if (turn !== null) void run(() => window.api.match.setEnabled(turn));
          }}>
          <span className="mods-switch-txt">{L`Матч-режим`}</span>
          <span className="mods-switch-track"><span className="mods-switch-thumb" /></span>
        </button>
      </div>
      {planNew && !modsOff && <span className="match-new-dot" aria-hidden="true" />}
      {open && (
        <MatchDialog state={state} busy={busy} onSteam={toSteam} onChoose={choose}
          onRemove={(id) => { void run(() => window.api.match.plan(removePlannedHero(appliedIds(state), id))); }}
          onClear={() => { void run(() => window.api.match.plan([])); }}
          onPlanStock={(on) => { void run(() => window.api.match.setPlanStock(on)); }}
          onNotify={toggleNotify} />
      )}
    </>
  );
}

let mounted = false;

/** Drawn once the window knows its language (app.ts): drawn on import, its first words would be
 * English in a Russian window. */
export function mountMatchPill(): void {
  const el = document.getElementById('matchPill');
  if (!el || mounted) return;
  mounted = true;
  createRoot(el).render(<MatchPill />);
}
