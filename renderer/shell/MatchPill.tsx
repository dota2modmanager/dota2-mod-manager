/* The status bar's match mode pill (crates/mm-core/src/owner/owner_match.rs): what it is doing, and
 * the switch to the right of it. It sits left of "Mods folder | Mods: on" in a pill of the same shape;
 * what it says is decided in match-pill.ts.
 *
 * Off, and never turned on, the first click on the switch opens the dialog (shell/MatchDialog.tsx) and
 * the next one turns match mode on; after that a click turns it on and a click turns it off. The words,
 * while it is on, open the same dialog. */
import { useEffect, useState } from 'react';
import { createRoot } from 'react-dom/client';
import type { MatchState } from '../api/app.ts';
import { toast } from '../ui/toast.ts';
import { MatchDialog } from './MatchDialog.tsx';
import { pillModel } from './match-pill.ts';
import { matchNow, onMatch, watchMatch } from './match-state.ts';

function MatchPill() {
  const [state, setState] = useState<MatchState | null>(matchNow());
  const [busy, setBusy] = useState(false);
  const [open, setOpen] = useState(false);
  // the words are drawn in the window's language, and a switch in Settings draws them again
  const [, setLang] = useState<string>(window.I18N_LANG);
  const m = pillModel(state);

  useEffect(() => {
    onMatch(setState);
    watchMatch();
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

  const turn = async (on: boolean) => {
    setBusy(true);
    try {
      const r = await window.api.match.setEnabled(on);
      if (r.error) toast(r.error, 'error');
    } finally {
      setBusy(false);
    }
  };

  return (
    <>
      <div className="sb-group">
        {m.on && (
          <button type="button" className={`match-status${m.pending ? ' wait' : ''}`} title={m.title}
            aria-haspopup="dialog" aria-expanded={open} onClick={() => setOpen(!open)}>
            {m.paused && <span className="ms match-pause" aria-hidden="true">pause_circle</span>}
            <span className="match-text">{m.text}</span>
            <span className={`ms match-chev${open ? ' open' : ''}`} aria-hidden="true">expand_less</span>
          </button>
        )}
        <button type="button" className={`mods-switch match-switch${m.on ? ' on' : ''}`} role="switch"
          aria-checked={m.on} aria-haspopup={m.on || !m.explain ? undefined : 'dialog'} disabled={busy} title={m.title}
          onClick={() => {
            if (m.on || !m.explain) void turn(!m.on);
            // the first time: one click explains, the next turns it on
            else if (open) { setOpen(false); void turn(true); }
            else setOpen(true);
          }}>
          <span className="mods-switch-txt">{L`Матч-режим`}</span>
          <span className="mods-switch-track"><span className="mods-switch-thumb" /></span>
        </button>
      </div>
      {open && <MatchDialog />}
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
