/* The catalog's front page: what arrived lately, then every category as a picture.
 * No heading over any of it: the window says Каталог in the tab strip, and a title repeating that
 * would push the first mods below the fold to say nothing. */
import { useEffect, useRef, type CSSProperties } from 'react';
import type { Mod } from '../types.ts';
import type { ScreenActions } from './model.ts';
import { ModGrid } from '../card/ModGrid.tsx';
import { Media } from '../card/Media.tsx';
import { decodeAhead } from '../../ui/decode-ahead.ts';

interface Props {
  recent: Mod[];
  /** the whole list's length when the strip shows only part of it, else 0 */
  recentTotal: number;
  tiles: { id: string; name: string; preview: string | null }[];
  actions: ScreenActions;
}

export function Home({ recent, recentTotal, tiles, actions }: Props) {
  // every category's picture, decoded while the wheel is still, so scrolling down to it costs
  // nothing (ui/decode-ahead.ts); the pictures are tile-sized copies (views/catalog/screens.ts)
  const grid = useRef<HTMLDivElement>(null);
  useEffect(() => {
    let alive = true;
    if (grid.current) void decodeAhead(grid.current, () => alive);
    return () => { alive = false; };
  }, [tiles]);
  return (
    <>
      {recent.length > 0 && (
        <>
          <div className="section-h">
            <span className="ms">new_releases</span>{L`Недавно добавленные`}
            {recentTotal > 0 && (
              <button className="btn btn-ghost btn-sm section-more" id="recentAll" onClick={actions.openRecent}>
                {L`Показать все ${recentTotal}`}
              </button>
            )}
          </div>
          <div className="recent-row" id="recentRow">
            <ModGrid mods={recent} withCat onOpen={actions.openMod} onFavChanged={actions.favChanged} />
          </div>
        </>
      )}
      <div className="section-h"><span className="ms">apps</span>{L`Категории`}</div>
      <div className="cat-tiles" ref={grid}>
        {tiles.map((c, i) => (
          <div key={c.id} className="cat-tile" data-cat={c.id} style={{ '--i': Math.min(i, 24) } as CSSProperties}
            onClick={() => actions.openCategory(c.id)}>
            {c.preview && <Media key={c.preview} url={c.preview} eager />}
            <div className="ct-shade" />
            <div className="ct-label">
              <span className="ct-name">{c.name}</span>
            </div>
          </div>
        ))}
      </div>
    </>
  );
}
