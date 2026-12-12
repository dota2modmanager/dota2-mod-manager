/* Own art for the catalog's events and awards (styles/event-badges.css). EventBadge looks the event's id up
 * here; an id without art gets the generic badge. Each drawing is a function of a unique id prefix,
 * so several badges on one page never share a gradient or a filter. Original drawings, no one's
 * characters or logos. Add an event: one entry. */
import type { JSX } from 'react';

export type EventArt = (p: { id: string }) => JSX.Element;

const FRAME = 'M50 3 L90 17 V52 C90 75 72 91 50 98 C28 91 10 75 10 52 V17 Z';
const GRIN = 'M30 60 Q50 76 70 60 L66 59 L62 65 L57 61 L50 67 L43 61 L38 65 L34 59 Z';

function Halloween({ id }: { id: string }) {
  const u = (k: string) => `url(#${id}${k})`;
  return (
    <svg className="evb-art evb-halloween" viewBox="0 0 100 100" aria-hidden="true">
      <defs>
        <linearGradient id={`${id}bg`} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" stopColor="#2a0f4d" /><stop offset=".55" stopColor="#4a1450" /><stop offset="1" stopColor="#a9400c" />
        </linearGradient>
        <linearGradient id={`${id}ed`} x1="0" y1="0" x2="1" y2="1">
          <stop offset="0" stopColor="#ffd9a0" /><stop offset=".5" stopColor="#ff7a1a" /><stop offset="1" stopColor="#6b1d6e" />
        </linearGradient>
        <radialGradient id={`${id}pk`} cx=".5" cy=".55" r=".6">
          <stop offset="0" stopColor="#ffa43a" /><stop offset=".6" stopColor="#e2560c" /><stop offset="1" stopColor="#8a2406" />
        </radialGradient>
        <radialGradient id={`${id}gl`} cx=".5" cy=".5" r=".5">
          <stop offset="0" stopColor="#fff2b0" /><stop offset=".45" stopColor="#ffc233" /><stop offset="1" stopColor="#ff7a1a" stopOpacity="0" />
        </radialGradient>
        <filter id={`${id}f`} x="-40%" y="-40%" width="180%" height="180%">
          <feGaussianBlur stdDeviation="1.6" result="b" />
          <feMerge><feMergeNode in="b" /><feMergeNode in="SourceGraphic" /></feMerge>
        </filter>
        <clipPath id={`${id}c`}><path d={FRAME} /></clipPath>
      </defs>
      <path d={FRAME} fill={u('bg')} stroke={u('ed')} strokeWidth="4" strokeLinejoin="round" />
      <g clipPath={u('c')}>
        <circle cx="50" cy="58" r="30" fill={u('gl')} className="evb-glow" opacity=".35" />
        <path d="M70 14 A11 11 0 1 0 79 32 A8.5 8.5 0 1 1 70 14 Z" fill="#f6e6b8" opacity=".9" filter={u('f')} />
        <g className="evb-wisps" fill="none" stroke="#c9a4ff" strokeWidth="1.2" strokeLinecap="round" opacity=".7">
          <path className="evb-w1" d="M18 48 q-5 -6 0 -11 q5 -5 0 -10" />
          <path className="evb-w2" d="M84 56 q4 -5 0 -9 q-4 -4 0 -9" />
        </g>
        <g className="evb-bats" fill="#14061f">
          <path className="evb-bat1" d="M20 20 q4 -4 7 0 q3 -4 7 0 q-3 1 -4 4 q-2 -2 -3 0 q-1 -2 -3 0 q-1 -3 -4 -4 Z" />
          <path className="evb-bat2" d="M60 10 q3 -3 5 0 q2 -3 5 0 q-2 1 -3 3 q-1 -1 -2 0 q-1 -1 -2 0 q-1 -2 -3 -3 Z" />
        </g>
        <path d="M46 28 Q50 20 56 24 Q53 28 52 32 Z" fill="#3b7a2a" />
        <ellipse cx="50" cy="58" rx="28" ry="24" fill={u('pk')} />
        <path d="M36 36 Q27 58 36 80 M50 34 Q44 58 50 82 M64 36 Q73 58 64 80" fill="none" stroke="#7a2005" strokeWidth="1.3" opacity=".55" />
        <g className="evb-lit" filter={u('f')}>
          <path d="M31 50 L45 53 L38 44 Z M69 50 L55 53 L62 44 Z M48 58 L50 54 L52 58 Z" fill={u('gl')} stroke="#fff2b0" strokeWidth=".6" strokeLinejoin="round" />
          <path d={GRIN} fill={u('gl')} stroke="#fff2b0" strokeWidth=".6" strokeLinejoin="round" />
        </g>
        <path d="M2 82 L98 82 L98 94 L2 94 Z" fill="none" />
      </g>
      <g className="evb-banner">
        <path d="M22 80 H78 L73 86.5 L78 93 H22 L27 86.5 Z" fill="#1a0a2b" stroke="#ffb347" strokeWidth="1.4" strokeLinejoin="round" />
        <text x="50" y="90.3" textAnchor="middle" fontSize="9" fontWeight="800" fill="#ffd27a" fontFamily="inherit" letterSpacing=".6">2026</text>
      </g>
      <path className="evb-sheen" d="M10 17 L50 3 L90 17 V30 C70 22 30 22 10 30 Z" fill="#fff" opacity="0" />
    </svg>
  );
}

/** The "Проверенный" award: a blue shield with a check, the way a verified mark reads at any size. */
function Verified({ id }: { id: string }) {
  const u = (k: string) => `url(#${id}${k})`;
  return (
    <svg className="evb-art evb-verified" viewBox="0 0 100 100" aria-hidden="true">
      <defs>
        <linearGradient id={`${id}bg`} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" stopColor="#4aa8ff" /><stop offset=".55" stopColor="#1f63c8" /><stop offset="1" stopColor="#10306e" />
        </linearGradient>
        <linearGradient id={`${id}ed`} x1="0" y1="0" x2="1" y2="1">
          <stop offset="0" stopColor="#eaf6ff" /><stop offset=".5" stopColor="#7cc4ff" /><stop offset="1" stopColor="#2a5fb0" />
        </linearGradient>
        <radialGradient id={`${id}gl`} cx=".5" cy=".42" r=".5">
          <stop offset="0" stopColor="#fff" stopOpacity=".55" /><stop offset="1" stopColor="#fff" stopOpacity="0" />
        </radialGradient>
        <clipPath id={`${id}c`}><path d={FRAME} /></clipPath>
      </defs>
      <path d={FRAME} fill={u('bg')} stroke={u('ed')} strokeWidth="4" strokeLinejoin="round" />
      <g clipPath={u('c')}>
        <circle cx="50" cy="46" r="34" fill={u('gl')} />
        <path d="M10 17 L50 3 L90 17 V30 C70 22 30 22 10 30 Z" fill="#fff" opacity=".14" />
      </g>
      <circle cx="50" cy="50" r="23" fill="#0c2a63" fillOpacity=".55" stroke="#bfe4ff" strokeWidth="2.4" />
      <path d="M38 50.5 L47 59.5 L63 41" fill="none" stroke="#fff" strokeWidth="7" strokeLinecap="round" strokeLinejoin="round" />
      <path d="M71 21 l1.6 4.2 4.2 1.6 -4.2 1.6 -1.6 4.2 -1.6 -4.2 -4.2 -1.6 4.2 -1.6 Z" fill="#fff" opacity=".9" />
    </svg>
  );
}

const LEAVES = [0, 1, 2, 3, 4, 5];
const STARS = [[30, 32], [50, 24], [70, 32]];
const star = (x: number, y: number, r: number) => `M${x} ${y - r} L${x + r * 0.3} ${y - r * 0.3} L${x + r} ${y} L${x + r * 0.3} ${y + r * 0.3} L${x} ${y + r} L${x - r * 0.3} ${y + r * 0.3} L${x - r} ${y} L${x - r * 0.3} ${y - r * 0.3} Z`;

/** The "Зал славы" award: a gold shield, a laurel on both sides, a crown, three stars over it. */
function HallOfFame({ id }: { id: string }) {
  const u = (k: string) => `url(#${id}${k})`;
  return (
    <svg className="evb-art evb-fame" viewBox="0 0 100 100" aria-hidden="true">
      <defs>
        <linearGradient id={`${id}bg`} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" stopColor="#ffe08a" /><stop offset=".5" stopColor="#d99a1b" /><stop offset="1" stopColor="#6b3d05" />
        </linearGradient>
        <linearGradient id={`${id}ed`} x1="0" y1="0" x2="1" y2="1">
          <stop offset="0" stopColor="#fff6cf" /><stop offset=".5" stopColor="#f2b52e" /><stop offset="1" stopColor="#8a5206" />
        </linearGradient>
        <linearGradient id={`${id}cr`} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" stopColor="#fffbe6" /><stop offset="1" stopColor="#f0b323" />
        </linearGradient>
        <clipPath id={`${id}c`}><path d={FRAME} /></clipPath>
      </defs>
      <path d={FRAME} fill={u('bg')} stroke={u('ed')} strokeWidth="4" strokeLinejoin="round" />
      <g clipPath={u('c')}><path d="M10 17 L50 3 L90 17 V30 C70 22 30 22 10 30 Z" fill="#fff" opacity=".2" /></g>
      {[1, -1].map((side) => (
        <g key={side} transform={`translate(50 0) scale(${side} 1) translate(-50 0)`} fill="#2f6b2a" stroke="#143d12" strokeWidth=".6">
          <path d="M27 76 C16 66 14 50 20 38" fill="none" stroke="#143d12" strokeWidth="1.6" strokeLinecap="round" />
          {LEAVES.map((i) => (
            <ellipse key={i} cx={22 + (i % 2) * -4.5 + (i < 3 ? i * 0.8 : 0)} cy={72 - i * 6.6} rx="6" ry="2.6"
              transform={`rotate(${-35 - i * 9} ${22 + (i % 2) * -4.5 + (i < 3 ? i * 0.8 : 0)} ${72 - i * 6.6})`} />
          ))}
        </g>
      ))}
      <path d="M35 66 L33 47 L42 55 L50 41 L58 55 L67 47 L65 66 Z" fill={u('cr')} stroke="#7a4a05" strokeWidth="1.6" strokeLinejoin="round" />
      <rect x="35" y="66" width="30" height="6" rx="1.5" fill="#f0b323" stroke="#7a4a05" strokeWidth="1.4" />
      <circle cx="50" cy="59" r="2.4" fill="#d33a3a" /><circle cx="39.5" cy="60" r="1.6" fill="#3a8fe0" /><circle cx="60.5" cy="60" r="1.6" fill="#3a8fe0" />
      {STARS.map(([x, y], i) => <path key={x} d={star(x, y + (i === 1 ? 0 : 3), i === 1 ? 5.4 : 4)} fill="#fff7d0" stroke="#8a5206" strokeWidth=".7" strokeLinejoin="round" />)}
    </svg>
  );
}

export const EVENT_ART: Record<string, EventArt> = {
  'halloween-2026': Halloween,
  verified: Verified,
  'hall-of-fame': HallOfFame,
};
