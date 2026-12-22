/* ReShuffle, in the status bar: another look now on everything that is shuffling, without waiting
 * for Dota to close. It is there only while something is shuffling, and out of reach while the app
 * could not write the game: a build under way, Dota open, Restart & play (src/shuffle.ts refusal). */
import { useEffect, useState } from 'react';
import { createRoot } from 'react-dom/client';
import { invalidateViews, render as redraw } from '../core/router.ts';
import { afterCosmeticPick } from '../views/catalog/cosmetics.ts';
import { anyShuffling } from '../catalog/shuffle/rules.ts';
import { followApp, refreshShuffle, reshuffle, useShuffle } from '../catalog/shuffle/store.ts';

/** A roll changed what is on: drawn as a pick by hand is, a look's or a hero's open window included. */
async function looksChanged(): Promise<void> {
  await afterCosmeticPick();
  invalidateViews();
  void redraw();
}

function ReshuffleButton() {
  const { groups, refusal } = useShuffle();
  const [busy, setBusy] = useState(false);
  // the words are drawn in the window's language, and a switch in Settings draws them again
  const [, setLang] = useState<string>(window.I18N_LANG);
  useEffect(() => {
    followApp(() => { void looksChanged(); });
    // the reason it is greyed out comes from the app, in the app's language
    const again = (e: Event) => { setLang(String((e as CustomEvent<string>).detail)); void refreshShuffle(); };
    document.addEventListener('mm:language', again);
    return () => document.removeEventListener('mm:language', again);
  }, []);

  if (!anyShuffling(groups)) return null;
  const press = async () => {
    setBusy(true);
    try { await reshuffle(); } finally { setBusy(false); }
  };
  // the title is on the wrapper: a disabled button says nothing on hover
  return (
    <span className="sb-shuffle-wrap" title={refusal ?? L`Надеть другие образы везде, где включена случайная смена`}>
      <button type="button" className="sb-btn sb-shuffle-btn" id="reshuffleBtn" disabled={busy || !!refusal} onClick={() => { void press(); }}>
        <span className="ms" aria-hidden="true">shuffle</span><span>{L`Перемешать`}</span>
      </button>
    </span>
  );
}

let mounted = false;

/** Drawn once the window knows its language (app.ts), as match mode's pill is. */
export function mountReshuffle(): void {
  const el = document.getElementById('reshuffle');
  if (!el || mounted) return;
  mounted = true;
  createRoot(el).render(<ReshuffleButton />);
}
