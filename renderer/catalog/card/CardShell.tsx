/* A card's outer box: a motion element for a card in the first screenful, which slides to its new
 * place and fades out when it goes, and plain markup for every card past it (ModGrid.tsx says why). */
import { useState, type CSSProperties, type MouseEvent, type ReactNode, type Ref } from 'react';
import { motion } from 'motion/react';
import { cardMotion } from './card-motion.ts';

interface Props {
  moves: boolean;
  /** whether a card drawn now plays its entrance: not when scrolling brought it in */
  enters?: boolean;
  /** what a move is measured for: the list itself, so a scroll that redraws rows measures nothing */
  list?: unknown;
  installed: boolean;
  dataKey: string;
  index: number;
  onClick: (e: MouseEvent<HTMLDivElement>) => void;
  ref?: Ref<HTMLDivElement>;
  children: ReactNode;
}

export function CardShell({ moves, enters = true, list, installed, dataKey, index, onClick, ref, children }: Props) {
  // settled when the card is drawn and kept: an entrance switched on later would play then. One the
  // scroll brought in has none (cardIn in catalog.css): waiting its turn it stood invisible for up
  // to a second, and a quick scroll ran through empty rows
  const [entered] = useState(enters);
  const common = {
    className: `card ${installed ? 'installed' : ''}`,
    'data-key': dataKey,
    style: { '--i': Math.min(index, 28), ...(entered ? null : { animation: 'none' }) } as CSSProperties,
    onClick,
  };
  return moves
    ? <motion.div ref={ref} layout="position" layoutDependency={list} {...cardMotion()} {...common}>{children}</motion.div>
    : <div ref={ref} {...common}>{children}</div>;
}
