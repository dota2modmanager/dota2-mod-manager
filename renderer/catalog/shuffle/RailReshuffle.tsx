/* The sign of a category that is shuffling, in the rail, which is also a button: another look now
 * for that category alone. At rest it is only the sign; the button shows under the pointer. */
import { useState } from 'react';
import { groupOf } from './rules.ts';
import { reshuffle, useShuffleOf } from './store.ts';

export function RailReshuffle({ slot }: { slot: string }) {
  const refusal = useShuffleOf((s) => s.refusal);
  const [busy, setBusy] = useState(false);
  const label = L`Перемешать только эту категорию`;
  const press = async () => {
    setBusy(true);
    try { await reshuffle(groupOf(slot)); } finally { setBusy(false); }
  };
  // the title is on the wrapper: a disabled button says nothing on hover
  return (
    <span className="rail-reshuffle-wrap" title={refusal ?? label}>
      <button type="button" className="rail-reshuffle" aria-label={label} disabled={busy || !!refusal} onClick={() => { void press(); }}>
        <span className="ms" aria-hidden="true">shuffle</span>
      </button>
    </span>
  );
}
