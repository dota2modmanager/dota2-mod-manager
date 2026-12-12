/* Who made a mod, under what the window says about it: the first author, how many mods of theirs
 * the catalog has, a way to their profile page (the name leads there too) and to the rest of theirs
 * in this category. */
import type { ModModalModel } from './model.ts';
import { FollowButton } from '../social/Social.tsx';
import { PersonButton } from '../../profile/PersonButton.tsx';
import { isMyAuthor } from '../../profile/identity.ts';
import { state } from '../../core/store.ts';

export function Creator({ c, onAll, onPerson }: { c: NonNullable<ModModalModel['creator']>; onAll: () => void; onPerson: (name: string) => void }) {
  return (
    <div className="mod-creator" id="modCreator">
      <button type="button" className="mod-creator-badge" aria-label={c.name} title={L`Открыть профиль`} onClick={() => onPerson(c.name)}>
        {c.name.slice(0, 1).toUpperCase()}
      </button>
      <span className="mod-creator-text">
        <span className="mod-creator-label">{L`Создатель`}</span>
        <button type="button" className="mod-creator-name" title={c.name} onClick={() => onPerson(c.name)}>{c.name}</button>
        <span className="mod-creator-count">{L`Модов в каталоге: ${c.mods}`}</span>
      </span>
      <FollowButton author={c.name} />
      <span className="mod-creator-actions">
      {isMyAuthor(state.settings?.account, c.name)
        ? <button className="btn btn-sm person-btn" id="authorProfile" onClick={() => onPerson(c.name)}><span className="ms">account_circle</span>{L`Мой профиль`}</button>
        : <PersonButton author={c.name} onOpen={onPerson} />}
      {c.here > 1 && (
        <button className="btn btn-sm" id="modCreatorAll" onClick={onAll}>
          <span className="ms">brush</span>{L`Ещё в этой категории: ${c.here - 1}`}
        </button>
      )}
      </span>
    </div>
  );
}
