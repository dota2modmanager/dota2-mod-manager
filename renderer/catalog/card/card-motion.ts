/* How a card moves when the list around it changes: a chip or a filter narrows the grid, and the
 * cards that stay slide to their new places while the ones that go fade out, so the eye can follow
 * a mod it was looking at instead of finding it again in a grid drawn from scratch. A card coming
 * in plays the entrance it always had (cardIn in catalog.css). Read once: every card shares it. */
import type { Transition, Variants } from 'motion/react';
import { dur, ease } from '../../motion/tokens.ts';

/** Why a card leaves the page: 'list' - the list no longer has it, so it fades; 'scroll' - the window
 *  of drawn rows moved on (ui/windowed.ts) and it is out of sight, so it goes at once. The grid hands
 *  it to its cards as AnimatePresence's `custom`. */
export type Leaving = 'list' | 'scroll';

let cached: ReturnType<typeof cardMotion> | null = null;

/** Spread on a card's motion element. It names where the card stands (`here`) as well as how it
 *  goes: a card taken back while it was going, its row drawn again a frame later, has nothing else
 *  to return to, and stayed in the list at no opacity at all, an empty place (4.15.1). */
export function cardMotion(): { transition: Transition; variants: Variants; initial: false; animate: string; exit: string } {
  if (!cached) {
    /* A card that goes and a card that takes its place share the spot for a moment, and two names
     * printed over each other read as a glitch. So the one leaving fades on a curve that is mostly
     * gone in its first half (standard, not the ease-in a lone exit would get), and the ones
     * moving set off after that first half. */
    const fast = dur('--dur-fast');
    cached = {
      transition: { layout: { duration: dur('--dur-medium-long'), ease: ease('--ease-standard'), delay: fast / 2 } },
      initial: false,
      animate: 'here',
      exit: 'gone',
      variants: {
        here: { opacity: 1, scale: 1 },
        gone: (why: Leaving) => (why === 'scroll'
          ? { transition: { duration: 0 } }
          : { opacity: 0, scale: 0.94, transition: { duration: fast, ease: ease('--ease-standard') } }),
      },
    };
  }
  return cached;
}
