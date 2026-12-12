/* One badge: the category's icon on a shield of the tier's material (styles/badges.css).
 *
 * I steel takes a sheen across it, II radiance a turning ring of runes and a blue breath, III gold
 * embers rising, IV legend a violet flame, a crown and sparks in orbit. The icon moves its own way
 * on hover (a heart beats, a quill sways); `live` keeps it moving, for the moment a badge is won.
 * A badge not reached yet is the same shield in grey. Drawn by code, not pictures, so the forty of
 * them are eight icons and four materials. */
import { useId } from 'react';

const SHIELD = 'M50 4 L88 18 V52 C88 74 70 90 50 97 C30 90 12 74 12 52 V18 Z';
const INNER = 'M50 12 L80 23 V51 C80 68 66 81 50 87 C34 81 20 68 20 51 V23 Z';
const GLINT = 'M22 24 L50 13 L78 24 V34 C64 28 36 28 22 34 Z';
const EMBERS = [18, 36, 55, 72, 84];

export interface BadgeProps {
  icon: string;
  /** 1 to 4; 0 draws the badge not reached yet, in the first tier's shape */
  tier: number;
  move?: string;
  size?: number;
  live?: boolean;
  /** what a screen reader says; without it the badge is decoration beside its own text */
  label?: string;
}

export function Badge({ icon, tier, move = '', size = 56, live = false, label }: BadgeProps) {
  const id = useId().replace(/[^a-zA-Z0-9]/g, '');
  const t = Math.max(1, Math.min(4, tier || 1));
  const c = (k: 'a' | 'b' | 'c') => `var(--bdg-t${t}${k})`;
  return (
    <span className={`bdg bdg-t${t} ${move}${tier ? '' : ' bdg-locked'}${live ? ' bdg-live' : ''}`}
      style={{ ['--s' as string]: `${size}px` }} role={label ? 'img' : undefined} aria-label={label} aria-hidden={label ? undefined : true}>
      <span className="bdg-back" />
      {t === 2 && (
        <svg className="bdg-ring" viewBox="0 0 100 100" aria-hidden="true">
          <circle cx="50" cy="50" r="47" fill="none" stroke="var(--bdg-t2a)" strokeWidth="1.4" strokeDasharray="2 5 9 5" opacity=".75" />
        </svg>
      )}
      <svg className="bdg-shape" viewBox="0 0 100 100" aria-hidden="true">
        <defs>
          <linearGradient id={`${id}f`} x1="0" y1="0" x2="0" y2="1">
            <stop offset="0" stopColor={c('a')} /><stop offset=".55" stopColor={c('b')} /><stop offset="1" stopColor={c('c')} />
          </linearGradient>
          <linearGradient id={`${id}e`} x1="0" y1="0" x2="1" y2="1">
            <stop offset="0" stopColor="#fff" stopOpacity=".9" /><stop offset=".5" stopColor={c('b')} /><stop offset="1" stopColor={c('c')} />
          </linearGradient>
        </defs>
        <path d={SHIELD} fill={`url(#${id}f)`} stroke={`url(#${id}e)`} strokeWidth="4" strokeLinejoin="round" />
        <path d={INNER} fill="#000" fillOpacity=".22" />
        <path d={GLINT} fill="#fff" fillOpacity=".16" />
      </svg>
      {t === 1 && <span className="bdg-sheen" />}
      {t === 3 && (
        <span className="bdg-fx">
          {EMBERS.map((x, i) => (
            <span key={x} className="bdg-ember" style={{ left: `${x}%`, animationDelay: `${i * 0.42}s`, ['--dx' as string]: `${(i % 2 ? 1 : -1) * 6}px` }} />
          ))}
        </span>
      )}
      {t === 4 && <><span className="bdg-orbit"><i /><i /><i /></span><span className="bdg-crown ms">crown</span></>}
      <span className="bdg-glyph ms">{icon}</span>
    </span>
  );
}
