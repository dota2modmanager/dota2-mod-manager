/* A badge for one of the catalog's events (styles/event-badges.css). An event with its own art in
 * event-art.tsx is drawn from it; any other gets the shield of the "event" material with the icon
 * the catalog names, in Material Symbols. A badge with levels wears its level's numeral. */
import { useId } from 'react';
import { EVENT_ART } from './event-art';
import { ROMAN } from './badges.ts';

const SIZE = { sm: 30, md: 56, lg: 96 } as const;

export interface EventInfo { id: string; kind?: string; name: string; about?: string; icon?: string; tier?: number | null; tierName?: string | null }

export function EventBadge({ event, size = 'md' }: { event: EventInfo; size?: keyof typeof SIZE }) {
  const id = useId().replace(/[^a-zA-Z0-9]/g, '');
  const title = event.tierName ? `${event.name} · ${event.tierName}` : event.name;
  const Art = Object.prototype.hasOwnProperty.call(EVENT_ART, event.id) ? EVENT_ART[event.id] : null;
  return (
    <span className={`evb evb-${size}${Art ? ` evb-own evb-own--${event.id}` : ' evb-generic'}${event.kind === 'award' ? ' evb-award' : ''}`} style={{ ['--s' as string]: `${SIZE[size]}px` }}
      role="img" aria-label={title} title={event.about ? `${title}: ${event.about}` : title}>
      {Art ? <Art id={id} /> : (
        <>
          <svg className="evb-art" viewBox="0 0 100 100" aria-hidden="true">
            <defs>
              <linearGradient id={`${id}g`} x1="0" y1="0" x2="0" y2="1">
                <stop offset="0" stopColor="var(--evb-a)" /><stop offset=".55" stopColor="var(--evb-b)" /><stop offset="1" stopColor="var(--evb-c)" />
              </linearGradient>
            </defs>
            <path d="M50 4 L88 18 V52 C88 74 70 90 50 97 C30 90 12 74 12 52 V18 Z" fill={`url(#${id}g)`} stroke="var(--evb-edge)" strokeWidth="4" strokeLinejoin="round" />
            <path d="M22 24 L50 13 L78 24 V34 C64 28 36 28 22 34 Z" fill="#fff" fillOpacity=".16" />
          </svg>
          <span className="evb-glyph ms">{event.icon || (event.kind === 'award' ? 'workspace_premium' : 'celebration')}</span>
        </>
      )}
      {event.tier && event.tierName ? <span className="evb-tier" aria-hidden="true">{ROMAN[event.tier] ?? event.tier}</span> : null}
    </span>
  );
}
