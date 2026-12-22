/* The shuffle switch of a category or of a hero's saved looks. Off keeps the list. */
import { useState } from 'react';
import { allowItemTable } from '../../ui/game-files.ts';
import { ENOUGH, listed, shuffling } from './rules.ts';
import { setShuffling, useShuffle } from './store.ts';

interface Props {
  group: string;
  id: string;
  /** what the switch does, said on hover */
  hint: string;
  /** a look from the game goes in through the item table, so its shuffle asks for the table as a pick does */
  table?: boolean;
}

export function ShuffleSwitch({ group, id, hint, table = false }: Props) {
  const { groups } = useShuffle();
  const [busy, setBusy] = useState(false);
  const count = listed(groups, group);
  const on = shuffling(groups, group);
  const flip = async () => {
    setBusy(true);
    try {
      if (table && !on && !await allowItemTable()) return;
      await setShuffling(group, !on);
    } finally {
      setBusy(false);
    }
  };
  const why = count < ENOUGH ? L`Отметь два образа или больше, чтобы включить смену` : null;
  // the title is on the wrapper: a disabled button says nothing on hover
  return (
    <span className="shuffle-switch-wrap" title={why ?? hint}>
      <button type="button" className={`fchip shuffle-switch${on ? ' on' : ''}`} id={id}
        role="switch" aria-checked={on} disabled={busy || !!why} onClick={() => { void flip(); }}>
        <span className="ms" aria-hidden="true">shuffle</span>
        {L`Случайная смена`}
        {count > 0 && <span className="shuffle-count">{count}</span>}
        <span className="shuffle-track" aria-hidden="true"><span className="shuffle-thumb" /></span>
      </button>
    </span>
  );
}
