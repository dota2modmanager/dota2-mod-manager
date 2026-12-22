/* One slot of free looks: its own search (a slot runs to thousands), the sort, and the two answers
 * about the user's own library, over a grid of the looks. The same rule as the mod grid for the
 * count: a number only once the list in front of you is a subset. */
import { useEffect, useState } from 'react';
import { SORTS } from '../../core/constants.ts';
import { state } from '../../core/store.ts';
import { canShuffle, groupOf, listed } from '../shuffle/rules.ts';
import { ShuffleAll } from '../shuffle/ShuffleAll.tsx';
import { ShuffleSwitch } from '../shuffle/ShuffleSwitch.tsx';
import { useShuffleOf } from '../shuffle/store.ts';
import type { ScreenActions, ScreenModel } from './model.ts';
import { CosmeticGrid } from '../cosmetic/CosmeticCard.tsx';
import { Dropdown } from '../../ui/Dropdown.tsx';

type Model = Extract<ScreenModel, { kind: 'cosmetics' }>;

export function CosmeticScreen({ m, actions }: { m: Model; actions: ScreenActions }) {
  const slot = m.key.slice('cos:'.length);
  // kept with the category it was pressed in, so the next category opens with all its looks
  const [shuffledIn, setShuffledIn] = useState<string | null>(null);
  // the chip is there once a look is flagged, and a filter left on goes with the last one
  const anyListed = useShuffleOf((s) => listed(s.groups, groupOf(slot)) > 0);
  const shuffledOnly = shuffledIn === slot && anyListed;
  // the list is read only while the filter needs it: otherwise flagging one card would draw them all again
  const only = useShuffleOf((s) => (shuffledOnly ? s.groups[groupOf(slot)] : null));
  useEffect(() => { if (!anyListed) setShuffledIn(null); }, [anyListed]);
  const items = only ? m.items.filter((it) => only.ids.includes(it.id)) : m.items;
  // m.items is what the search and the filters leave; "Shuffle all" means the whole category
  const every = state.cosmeticSlots?.find((s) => s.slot === slot)?.options.map((o) => o.id) ?? [];
  return (
    <>
      <div className="view-header"><h1 className="view-title">{m.title}</h1></div>
      {/* One line, the catalog's own (Toolbar.tsx): the search first, because a slot runs to
          thousands of looks and a name is how one is found, then the order, then the two answers
          about the user's library. It used to be a line of text that wrapped into three rows. */}
      <div className="toolbar">
        <div className="tb-line">
          <div className="tb-search cat-search">
            <span className="ms">search</span>
            <input type="text" id="cosSearch" placeholder={L`Поиск…`} value={m.search} autoComplete="off"
              onChange={(e) => actions.cosmeticFilter({ search: e.target.value })} />
          </div>
          <Dropdown
            id="cosSort"
            icon="sort"
            label={L`Сортировка`}
            value={m.sort}
            options={SORTS.filter((s: { key: string }) => s.key !== 'date').map((s: { key: string; label: string }) => ({
              value: s.key,
              label: tr(s.label),
            }))}
            onPick={(sort) => actions.cosmeticFilter({ sort })}
          />
          <div className="sep" />
          <button className={`fchip ${m.installedOnly ? 'active' : ''}`} id="cosInstalledChip"
            onClick={() => actions.cosmeticFilter({ installedOnly: !m.installedOnly })}>
            <span className="ms">check_circle</span>{L`Установленные`}
          </button>
          <button className={`fchip ${m.favOnly ? 'active' : ''}`} id="cosFavChip" onClick={() => actions.cosmeticFilter({ favOnly: !m.favOnly })}>
            <span className="ms">favorite</span>{L`Избранное`}
          </button>
          {canShuffle(slot) && anyListed && (
            <button className={`fchip ${shuffledOnly ? 'active' : ''}`} id="cosShuffledChip" onClick={() => setShuffledIn(shuffledOnly ? null : slot)}>
              <span className="ms">shuffle</span>{L`В смене`}
            </button>
          )}
          <span className="count" id="cosCount">{m.count}</span>
          {canShuffle(slot) && <ShuffleAll group={groupOf(slot)} id="cosShuffleAll" ids={every} table />}
          {canShuffle(slot) && <ShuffleSwitch group={groupOf(slot)} id="cosShuffleSwitch" table hint={L`После каждого закрытия Dota здесь будет другой образ из списка`} />}
        </div>
      </div>
      <div className="grid" id="cosGrid">
        <CosmeticGrid items={items} emptyText={L`Ничего не найдено — сбрось фильтры`} onReset={() => { setShuffledIn(null); actions.resetFilters(); }}
          onOpen={actions.openCosmetic} onFavChanged={actions.cosmeticFavChanged} />
      </div>
    </>
  );
}
