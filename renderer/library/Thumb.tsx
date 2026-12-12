/* A My mods row's picture (ui/thumb.ts says where each comes from), and the pills after its name.
 * A picture fetched by name out of the game or the mod itself arrives when the row is near the
 * screen, through the same loader the catalog's cards use. */
import { Fragment, useEffect, useRef } from 'react';
import { watchIconFor } from '../ui/cosmetic-icons.ts';
import { useCosmeticIcon } from '../catalog/cosmetic/CosmeticCard.tsx';
import { gemOf, useArcanaPicture, useTinted } from '../catalog/arcana/tint.ts';
import { Picture } from '../ui/Picture.tsx';
import { thumbSized } from '../ui/media.ts';
import type { PackRowModel, Tag, Thumb as ThumbModel } from './model.ts';

export function Thumb({ thumb, cls }: { thumb: ThumbModel; cls: string }) {
  if ('url' in thumb) return <Picture url={thumbSized(thumb.url) ?? thumb.url} cls={cls} />;
  if ('key' in thumb) return <Fetched name={thumb.key} icon={thumb.icon} cls={cls} />;
  if ('arcana' in thumb) return <ArcanaThumb color={thumb.arcana} set={thumb.set} cls={cls} />;
  return <div className={cls}>{thumb.icon && <span className="ms thumb-glyph">{thumb.icon}</span>}</div>;
}

/** The arcana the app built, in its colour (catalog/arcana/). */
function ArcanaThumb({ color, set, cls }: { color: [number, number, number]; set: string; cls: string }) {
  const src = useTinted(useArcanaPicture(set), color, gemOf(set));
  return src ? <img decoding="async" className={cls} src={src} loading="lazy" alt="" data-owned="react" /> : <div className={cls}><span className="ms thumb-glyph">palette</span></div>;
}

/* Asked for once it scrolls near. A lookup that came back with nothing leaves the tile as it was
 * before it was asked: a mod with no picture must not turn into an empty box. */
function Fetched({ name, icon, cls }: { name: string; icon: string | null; cls: string }) {
  const ref = useRef<HTMLDivElement>(null);
  const src = useCosmeticIcon(name);
  useEffect(() => (src === undefined && ref.current ? watchIconFor(ref.current, name) : undefined), [name, src]);
  if (src) return <img decoding="async" className={cls} src={src} loading="lazy" alt="" data-owned="react" />;
  return (
    <div className={cls} ref={ref} data-name={src === undefined ? name : undefined} data-owned="react">
      {icon && <span className="ms thumb-glyph">{icon}</span>}
    </div>
  );
}

/** A cosmetic pick: its slot's glyph until the look's own picture arrives. */
export function CosmeticThumb({ name, icon }: { name: string; icon: string }) {
  const ref = useRef<HTMLDivElement>(null);
  const src = useCosmeticIcon(name);
  useEffect(() => (ref.current ? watchIconFor(ref.current, name) : undefined), [name]);
  return (
    <div className="lib-thumb" data-name={name} data-owned="react" ref={ref}>
      {src ? <img decoding="async" src={src} alt="" loading="lazy" data-owned="react" /> : <span className="ms thumb-glyph">{icon}</span>}
    </div>
  );
}

/* A pack's first four members in a 2x2 grid. When not one of them has a picture, four empty boxes
 * say nothing a single "several heroes in one" stand-in would not say better. */
export function PackThumb({ p }: { p: PackRowModel }) {
  if (!p.cells) return <Thumb thumb={p.standIn} cls="lib-thumb" />;
  return (
    <div className="lib-thumb pack-thumb-grid">
      {p.cells.map((c, i) => (
        !c ? <div key={i} className="pack-thumb-cell" />
          : 'icon' in c ? <div key={i} className="pack-thumb-cell"><span className="ms">{c.icon}</span></div>
            : <Picture key={i} url={thumbSized(c.url) ?? c.url} cls="pack-thumb-cell" />
      ))}
    </div>
  );
}

/** The pills after a name, each after a space, as the name line has always spaced them. */
export function Tags({ tags, onOpen }: { tags: Tag[]; onOpen?: (what: NonNullable<Tag['opens']>) => void }) {
  return (
    <>
      {tags.map((t, i) => {
        const cls = t.cls ? `lib-tag ${t.cls}` : 'lib-tag';
        const inner = <>{t.icon && <span className="ms">{t.icon}</span>}{t.text}</>;
        return (
          <Fragment key={i}>
            {' '}
            {t.opens && onOpen
              ? <button type="button" className={`${cls} opens`} title={t.title} onClick={() => onOpen(t.opens!)}>{inner}</button>
              : <span className={cls} title={t.title}>{inner}</span>}
          </Fragment>
        );
      })}
    </>
  );
}

/* The mod's file, named exactly as in the mods folder. Selectable on purpose: this is the one
 * string on the row somebody copies, to go and find the file or to paste it into a question. */
export function PakFile({ name }: { name: string }) {
  return <span className="lib-pak selectable" title={L`Файл в папке модов`}>{name}</span>;
}

/* The handle you drag to change the load order. Only a row in a numbered pak gets one; a font, a
 * cursor and a cosmetic pick get an empty space of the same width, so the thumbnails stay a
 * column. Not in the tab order and not announced: the same two moves are in the row's own menu,
 * which is the path that works without a pointer. */
export function Grip({ id, order }: { id: string; order: number | null }) {
  if (order == null) return <span className="lib-grip-gap" />;
  return (
    <button className="lib-grip" data-grip={id} tabIndex={-1} aria-hidden="true" title={L`Перетащи, чтобы изменить порядок загрузки`}>
      <span className="ms">drag_indicator</span>
    </button>
  );
}
