/* One of an author's works on the profile, drawn as the catalog's card (catalog/card/ModCard.tsx):
 * the picture with its chips over it, the name under it, and a line of what it is. The catalog's
 * own classes do the look, so the card follows whatever the catalog's cards become. A work the
 * catalog does not list yet (a submission still on moderation) has no mod to hand to ModCard, so
 * it is the same markup with what the history knows about it. */
import type { MouseEvent } from 'react';
import { Media } from '../catalog/card/Media.tsx';
import { CardName } from '../catalog/card/CardName.tsx';
import { catIcon } from '../core/categories.ts';
import { formatCount } from '../core/download-counts.ts';
import { catalogName } from '../ui/catalog-name.ts';

export type WorkMark = 'moderation' | 'rejected' | null;

interface Props {
  name: string;
  /** the picture's address as the catalog resolves it, or null */
  picture: string | null;
  category: string | null;
  /** a chip over the picture: where the work stands, or that it is an update */
  mark?: { label: string; icon: string; kind: WorkMark } | null;
  update?: boolean;
  downloads?: number;
  /** the line's last word, a day or a date */
  day?: string;
  /** the pin: shown on a hover, always when pinned; absent when the work cannot be pinned */
  pin?: { on: boolean; toggle: () => void };
  title?: string;
  onOpen: (from: HTMLElement) => void;
}

const stop = (e: MouseEvent) => e.stopPropagation();

export function WorkCard({ name, picture, category, mark, update, downloads = 0, day, pin, title, onOpen }: Props) {
  const pinLabel = pin?.on ? L`Открепить` : L`Закрепить в профиле`;
  return (
    <div className={`card profile-work${mark ? ` state-${mark.kind}` : ''}`} title={title} onClick={(e) => onOpen(e.currentTarget)}>
      <div className="card-media">
        <Media key={picture || ''} url={picture} fallbackIcon={category ? catIcon(category) : 'image'} />
        {pin && (
          <div className="card-actions">
            <button type="button" className={`fav-btn profile-pin${pin.on ? ' on' : ''}`} aria-pressed={pin.on} title={pinLabel} aria-label={pinLabel}
              onClick={(e) => { stop(e); pin.toggle(); }}>
              <span className="ms">push_pin</span>
            </button>
          </div>
        )}
        {(mark || update) && (
          <div className="media-tags">
            {update && <span className="mtag soft"><span className="ms">sync_alt</span>{L`Обновление`}</span>}
            {mark && <span className="mtag warn"><span className="ms">{mark.icon}</span>{mark.label}</span>}
          </div>
        )}
      </div>
      <div className="card-body">
        <CardName>{catalogName(name)}</CardName>
        <div className="card-meta">
          {category && <span>{category}</span>}
          {downloads > 0 && (
            <span className="dl-count" title={L`Скачиваний: ${downloads}`} aria-label={L`Скачиваний: ${downloads}`}>
              <span className="ms">download</span>{formatCount(downloads)}
            </span>
          )}
          {day && <span>{day}</span>}
        </div>
      </div>
    </div>
  );
}
