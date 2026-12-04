/* Where views/profile.ts and views/person.ts hand the profile pages to React: one root in the pane
 * the router gives each, drawn synchronously inside paint() so a view transition captures it whole. */
import { createRoot, type Root } from 'react-dom/client';
import { flushSync } from 'react-dom';
import { MotionConfig } from 'motion/react';
import { pane } from '../core/router.ts';
import { ProfileScreen } from './ProfileScreen.tsx';
import { PersonScreen } from './PersonScreen.tsx';
import type { ProfileActions, ProfileModel } from '../views/profile.ts';
import type { PersonActions, PersonModel } from '../views/person.ts';

let root: Root | null = null;

export function showProfile(m: ProfileModel, a: ProfileActions): void {
  root ||= createRoot(pane('profile'));
  const r = root;
  flushSync(() => r.render(<MotionConfig reducedMotion="user"><ProfileScreen m={m} a={a} /></MotionConfig>));
}

let personRoot: Root | null = null;

/** Another person's page, in a pane of its own: keyed by the name so the tab starts again for each. */
export function showPerson(m: PersonModel, a: PersonActions): void {
  personRoot ||= createRoot(pane('person'));
  const r = personRoot;
  flushSync(() => r.render(<MotionConfig reducedMotion="user"><PersonScreen key={m.name} m={m} a={a} /></MotionConfig>));
}
