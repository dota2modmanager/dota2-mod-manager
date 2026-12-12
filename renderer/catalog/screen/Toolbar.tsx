/* Two parts, on purpose. The top row is how to look at the category, in the order a person
 * decides it: the order, then what to show (hero, group, author, slot), then the two answers
 * about your own library, and the view and the count at the far end. A dropdown with something
 * picked reads as the filter it is ("Автор: Harlord"), and every filter that is on gets a chip
 * of its own under the row, to take it off one by one or all together. Tags belong to this
 * category alone, so they sit last, quieter. */
import { catalogLabel } from '../../ui/catalog-name.ts';
import { SORTS } from '../../core/constants.ts';
import { plural } from '../../ui/format.ts';
import { heroName } from '../../ui/hero-name.ts';
import { Dropdown, SEARCH_FROM } from '../../ui/Dropdown.tsx';
import type { ScreenActions, ToolbarModel } from './model.ts';

interface Props { model: ToolbarModel; actions: ScreenActions }

/** A filter that is on, as the chip under the row names it. */
interface Active { key: string; label: string; off: () => void }

export function Toolbar({ model: t, actions }: Props) {
  const slotLabel = t.slots.find((s) => s.id === t.slot)?.label ?? t.slot;
  const active: Active[] = [];
  if (t.hero) active.push({ key: 'hero', label: L`Герой: ${heroName(t.hero)}`, off: () => actions.filter({ hero: '' }) });
  if (t.group) active.push({ key: 'group', label: catalogLabel(t.group), off: () => actions.filter({ group: '' }) });
  if (t.author) active.push({ key: 'author', label: L`Автор: ${t.author}`, off: () => actions.filter({ author: '' }) });
  if (t.slot) active.push({ key: 'slot', label: L`Слот: ${slotLabel}`, off: () => actions.filter({ slot: '' }) });
  if (t.installedOnly) active.push({ key: 'installed', label: L`Установленные`, off: () => actions.filter({ installedOnly: false }) });
  if (t.favOnly) active.push({ key: 'fav', label: L`Избранное`, off: () => actions.filter({ favOnly: false }) });
  // the tags show their own state on their line below; they only make the reset show
  const tagsOn = t.tags.some((tag) => tag.on);

  // sort and the view stay as they are: they are how to look, not what is left out
  const clearAll = () => {
    actions.filter({ hero: '', group: '', author: '', slot: '', installedOnly: false, favOnly: false });
    for (const tag of t.tags) if (tag.on) actions.toggleTag(tag.id);
  };

  const showWhat = t.heroes.length > 0 || t.groups.length > 0 || t.authors.length > 1 || !!t.author || t.slots.length > 0;
  const showMine = t.installable || t.fav;

  return (
    <div className="toolbar">
      <div className="tb-line tb-main">
        <div className="tb-group">
          <Dropdown icon="sort" id="sortSelect" label={L`Сортировка`} value={t.sort}
            options={SORTS.map((s: { key: string; label: string }) => ({ value: s.key, label: tr(s.label) }))}
            onPick={(sort) => actions.filter({ sort })} />
        </div>
        {showWhat && <div className="sep" />}
        {showWhat && (
          <div className="tb-group">
            {t.heroes.length > 0 && (
              <Dropdown icon="person" id="heroSelect" label={L`Герой`} value={t.hero} first={L`Все герои`}
                className={t.hero ? 'filter-on' : ''} display={t.hero ? L`Герой: ${heroName(t.hero)}` : undefined}
                options={t.heroes.map((h) => ({ value: h, label: heroName(h) }))} onPick={(hero) => actions.filter({ hero })} />
            )}
            {t.groups.length > 0 && (
              <Dropdown icon={t.groupIcon} id="groupSelect" label={t.groupLabel} value={t.group} first={t.groupLabel}
                className={t.group ? 'filter-on' : ''}
                options={t.groups.map((g) => ({ value: g, label: catalogLabel(g) }))} onPick={(group) => actions.filter({ group })} />
            )}
            {(t.authors.length > 1 || t.author) && (
              <Dropdown icon="brush" id="authorSelect" label={L`Автор`} value={t.author} first={L`Все авторы`}
                className={t.author ? 'filter-on' : ''} display={t.author ? L`Автор: ${t.author}` : undefined}
                searchable={t.authors.length > SEARCH_FROM}
                options={t.authors} onPick={(author) => actions.filter({ author })} />
            )}
            {t.slots.length > 0 && (
              <Dropdown icon="checkroom" id="slotSelect" label={L`Слот`} value={t.slot} first={L`Все слоты`}
                className={t.slot ? 'filter-on' : ''} display={t.slot ? L`Слот: ${slotLabel}` : undefined}
                options={t.slots.map((s) => ({ value: s.id, label: s.label }))} onPick={(slot) => actions.filter({ slot })} />
            )}
          </div>
        )}
        {showMine && <div className="sep" />}
        {showMine && (
          <div className="tb-group">
            {t.installable && (
              <button className={`fchip ${t.installedOnly ? 'active' : ''}`} id="installedChip"
                onClick={() => actions.filter({ installedOnly: !t.installedOnly })}>
                <span className="ms">check_circle</span>{L`Установленные`}
              </button>
            )}
            {t.fav && (
              <button className={`fchip ${t.favOnly ? 'active' : ''}`} id="favChip"
                onClick={() => actions.filter({ favOnly: !t.favOnly })}>
                <span className="ms">favorite</span>{L`Избранное`}
              </button>
            )}
          </div>
        )}
        {(t.layout || t.showCount) && (
          <div className="tb-end">
            {t.layout && (
              <div className="layout-toggle" role="group" aria-label={L`Вид`}>
                <button className={`seg-btn ${t.layout === 'grid' ? 'active' : ''}`} data-layout="grid"
                  onClick={() => actions.layout('grid')}>
                  <span className="ms">grid_view</span>{L`Сеткой героев`}
                </button>
                <button className={`seg-btn ${t.layout === 'list' ? 'active' : ''}`} data-layout="list"
                  onClick={() => actions.layout('list')}>
                  <span className="ms">view_agenda</span>{L`Все моды списком`}
                </button>
              </div>
            )}
            {t.showCount && (
              <span className="count">{`${t.resultCount} ${plural(t.resultCount, 'результат', 'результата', 'результатов')}`}</span>
            )}
          </div>
        )}
      </div>
      {(active.length > 0 || tagsOn) && (
        <div className="tb-line tb-active" id="activeFilters">
          {active.map((a) => (
            <button key={a.key} className="fchip active tb-off" aria-label={L`Убрать фильтр: ${a.label}`} onClick={a.off}>
              {a.label}<span className="ms" aria-hidden="true">close</span>
            </button>
          ))}
          <button className="btn btn-sm btn-ghost" id="clearFilters" onClick={clearAll}>
            <span className="ms">filter_alt_off</span>{L`Сбросить всё`}
          </button>
        </div>
      )}
      {t.tags.length > 0 && (
        <div className="tb-line tb-tags">
          {t.tags.map((tag) => (
            <button key={tag.id} className={`fchip ${tag.on ? 'active' : ''}`} data-tag={tag.id}
              onClick={() => actions.toggleTag(tag.id)}>
              {tag.label}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}
