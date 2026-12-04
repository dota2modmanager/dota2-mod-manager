/* Where views/profile.ts hands the profile to React: one root in the pane the router gives it,
 * drawn synchronously inside paint() so a view transition captures it whole. */
import { createRoot, type Root } from 'react-dom/client';
import { flushSync } from 'react-dom';
import { MotionConfig } from 'motion/react';
import { pane } from '../core/router.ts';
import { ProfileScreen } from './ProfileScreen.tsx';
import type { ProfileActions, ProfileModel } from '../views/profile.ts';

let root: Root | null = null;

export function showProfile(m: ProfileModel, a: ProfileActions): void {
  root ||= createRoot(pane('profile'));
  const r = root;
  flushSync(() => r.render(<MotionConfig reducedMotion="user"><ProfileScreen m={m} a={a} /></MotionConfig>));
}
