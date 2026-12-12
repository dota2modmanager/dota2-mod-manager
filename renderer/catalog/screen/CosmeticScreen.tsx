/* One slot of free looks: its own search (a slot runs to thousands), the sort, and the two answers
 * about the user's own library, over a grid of the looks. The same rule as the mod grid for the
 * count: a number only once the list in front of you is a subset. */
import { SORTS } from '../../core/constants.ts';
import type { ScreenActions, ScreenModel } from './model.ts';
import { CosmeticGrid } from '../cosmetic/CosmeticCard.tsx';
import { Dropdown } from '../../ui/Dropdown.tsx';

type Model = Extract<ScreenModel, { kind: 'cosmetics' }>;

export function CosmeticScreen({ m, actions }: { m: Model; actions: ScreenActions }) {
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
          <span className="count" id="cosCount">{m.count}</span>
        </div>
      </div>
      <div className="grid" id="cosGrid">
        <CosmeticGrid items={m.items} emptyText={L`Ничего не найдено — сбрось фильтры`} onReset={actions.resetFilters}
          onOpen={actions.openCosmetic} onFavChanged={actions.cosmeticFavChanged} />
      </div>
    </>
  );
}
