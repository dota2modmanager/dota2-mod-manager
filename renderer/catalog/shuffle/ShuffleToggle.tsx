/* The shuffle button on a look's card: the look into its group's list or out. */
import type { MouseEvent } from 'react';
import { inList } from './rules.ts';
import { setFlagged, useShuffleOf } from './store.ts';

export function ShuffleToggle({ group, id, className = 'shuffle-btn' }: { group: string; id: string; className?: string }) {
  const on = useShuffleOf((s) => inList(s.groups, group, id));
  const label = on ? L`Убрать из случайной смены` : L`Добавить в случайную смену`;
  const flip = (e: MouseEvent) => {
    e.stopPropagation();
    void setFlagged(group, id, !on);
  };
  return (
    <button type="button" className={`${className}${on ? ' on' : ''}`} aria-pressed={on} title={label} aria-label={label} onClick={flip}>
      <span className="ms" aria-hidden="true">shuffle</span>
    </button>
  );
}
