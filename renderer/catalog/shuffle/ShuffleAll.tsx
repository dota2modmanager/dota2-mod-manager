/* "Shuffle all", beside the switch of a category or of a hero's saved looks: every look there is into
 * the list, whatever a search or a filter leaves on show, and the shuffle on. With every look in
 * already it is "Clear shuffle". */
import { useState } from 'react';
import { confirmDialog } from '../../ui/dialog.ts';
import { allowItemTable } from '../../ui/game-files.ts';
import { ENOUGH } from './rules.ts';
import { setFlagged, shuffleAll, useShuffle } from './store.ts';

interface Props {
  group: string;
  id: string;
  /** every look there is here, by id */
  ids: string[];
  /** a look from the game goes in through the item table, so its shuffle asks for the table as a pick does */
  table?: boolean;
}

export function ShuffleAll({ group, id, ids, table = false }: Props) {
  const { groups } = useShuffle();
  const [busy, setBusy] = useState(false);
  if (ids.length < ENOUGH) return null;
  const kept = groups[group]?.ids ?? [];
  const flagged = new Set(kept);
  const all = ids.every((x) => flagged.has(x));
  const press = async () => {
    setBusy(true);
    try {
      if (all) {
        if (await confirmDialog(L`Убрать все образы из случайной смены и выключить её? Текущий образ не изменится.`, { okLabel: L`Очистить смену` })) await setFlagged(group, kept, false);
      } else if (!table || await allowItemTable()) {
        await shuffleAll(group, ids);
      }
    } finally {
      setBusy(false);
    }
  };
  return (
    <span className="shuffle-switch-wrap">
      <button type="button" className="fchip shuffle-all" id={id} disabled={busy} onClick={() => { void press(); }}>
        <span className="ms" aria-hidden="true">{all ? 'close' : 'shuffle_on'}</span>
        {all ? L`Очистить смену` : L`Перемешивать все`}
      </button>
    </span>
  );
}
