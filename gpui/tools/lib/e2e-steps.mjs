// What the end-to-end run does in each window of the app, as the lists the app's own hands go
// through (gpui/app/src/hands_steps.rs): every click is the mouse's, on what is drawn. The names
// after `what` are the ones the window gives its elements; test/gpui-e2e.test.js holds the two
// sides to each other. A row of a list is there only while it is in sight, so it is `seek`ed: with
// the wheel, when the screen is too small for it.
import { MOD } from './e2e-sandbox.mjs';

const KEY = `${MOD.categoryId}|${MOD.name}`;
const row = (part) => `${part}:${MOD.name}`;

/** The first launch, with the catalog open on heroes. */
export const INSTALL = [
  { do: 'wait', what: `hero:${MOD.hero}`, ms: 60000, name: 'its hero is on the heroes grid' },
  { do: 'gone', what: 'dialog*', ms: 0, name: 'no dialog stands in front of the catalog' },
  { do: 'click', what: `hero:${MOD.hero}`, name: 'the hero is clicked' },
  { do: 'wait', what: `card:${KEY}`, ms: 20000, name: 'the fixture mod is in the catalog' },
  { do: 'click', what: `card:${KEY}`, name: 'its card is clicked' },
  { do: 'wait', what: 'mod-install', name: 'its card opens with an Install button' },
  { do: 'click', what: 'mod-install', name: 'Install is pressed' },
  { do: 'wait', what: 'mod-remove', ms: 90000, name: 'Install finishes and the card shows the installed state' },
  { do: 'picture' },
  { do: 'click', what: 'mod-close', name: 'the mod\'s window is closed' },
  { do: 'gone', what: 'mod-window', name: 'and is gone' },
  { do: 'click', what: 't-library', name: 'My mods is opened' },
  { do: 'wait', what: row('row'), seek: true, on: true, ms: 15000, name: 'My mods lists it, switched on' },
  { do: 'set', what: row('row-switch'), seek: true, on: false, ms: 30000, name: 'switching it off takes effect' },
];

/** The second launch, with My mods open. */
export const REMOVE = [
  { do: 'wait', what: row('row'), seek: true, on: false, ms: 60000, name: 'after a restart My mods still lists it, switched off' },
  // The fixture's preview cannot be drawn, so the row's picture fails, and it has to fail into
  // the row's own small box. Issue #243: a failed picture took the whole row, and the name was left
  // a column a word wide.
  { do: 'wait', what: row('row-picture'), seek: true, on: false, minWidth: 1, maxWidth: 100, soft: true, name: 'a picture that does not load keeps to its box' },
  { do: 'wait', what: row('row-name'), seek: true, minWidth: 200, soft: true, name: 'and leaves the name its room' },
  { do: 'gone', what: 'dialog*', ms: 0, name: 'no dialog stands in front of My mods' },
  { do: 'set', what: row('row-switch'), seek: true, on: true, ms: 30000, name: 'switching it back on takes effect' },
  { do: 'click', what: row('row-remove'), seek: true, name: 'Remove is pressed' },
  { do: 'wait', what: 'dialog', text: MOD.name, ms: 5000, name: 'Remove asks for confirmation, naming the mod' },
  // the run's check of itself: were a click under a dialog let through here, it would be anywhere
  { do: 'covered', what: row('row-switch'), name: 'the question stands between the pointer and the row' },
  { do: 'picture' },
  { do: 'click', what: 'dialog-yes', name: 'the removal is confirmed' },
  { do: 'gone', what: row('row'), ms: 30000, name: 'confirming removes it from My mods' },
  { do: 'version', name: 'the app says its version' },
];

/**
 * Gives the app the fixture mod, and optionally a favourite, by its channels rather than its
 * screens: the app may be the release before this one, whose screens may differ.
 */
export function seeding({ off = false, favorite = false } = {}) {
  return [
    { do: 'wait', what: `hero:${MOD.hero}`, ms: 60000, name: 'the catalog is in' },
    { do: 'call', channel: 'mods:install', args: [{ categoryId: MOD.categoryId, name: MOD.name, styleLabel: null, fileRef: MOD.file }], name: 'the app installs the fixture mod through its own channels' },
    ...(off ? [{ do: 'call', channel: 'mods:setEnabled', args: [{ $from: '/record/id' }, false], name: 'and switches it off' }] : []),
    ...(favorite ? [{ do: 'call', channel: 'settings:set', args: ['favorites', [KEY]], name: 'a favourite is saved' }] : []),
    { do: 'version', name: 'the app says its version' },
  ];
}

/** What a start after an update brings up. */
export const ORDINARY_WINDOW = [
  { do: 'wait', what: 't-library', ms: 60000, name: 'an update gets the ordinary window' },
  { do: 'gone', what: 'uninstall*', ms: 0, name: 'and not the removal one' },
];

/* The removal window, only looked at. It opened once where it should not have, in the middle of an
   update, with the destructive boxes ticked, for everybody who updated to 2.6.1; what made that
   frightening rather than merely wrong was the ticks. */
export const REMOVAL_WINDOW = [
  { do: 'wait', what: 'optData', ms: 60000, name: 'the removal window is up, with its questions' },
  { do: 'check', what: 'optMods', on: false, soft: true, name: 'deleting the mods is not ticked for the person' },
  { do: 'check', what: 'optData', on: false, soft: true, name: 'deleting the app data is not ticked for the person' },
  { do: 'check', what: 'optRevert', on: true, optional: true, soft: true, name: 'putting the game back is ticked, because nothing else can do it later' },
  // counted by the core from the real folder: a window that draws and is told nothing shows here
  { do: 'check', what: 'optData', digit: true, soft: true, name: 'it says how much it is talking about' },
  { do: 'picture' },
];

/** The removal window answered as a person would; its last click ends the app with the answer. */
export function answering({ mods = false, data = false, revert = false, cancel = false } = {}) {
  return [
    { do: 'wait', what: 'optData', ms: 60000, name: 'the removal window is up' },
    ...(mods ? [{ do: 'check', what: 'optMods', text: '1', name: 'it counts the one mod' }] : []),
    { do: 'set', what: 'optMods', on: mods, name: `delete the mods: ${mods ? 'yes' : 'no'}` },
    { do: 'set', what: 'optData', on: data, name: `delete the app data: ${data ? 'yes' : 'no'}` },
    { do: 'set', what: 'optRevert', on: revert, optional: true, name: `put the game back: ${revert ? 'yes' : 'no'}` },
    { do: 'click', what: cancel ? 'uninstallNo' : 'uninstallYes', name: cancel ? 'Cancel is pressed' : 'Remove is pressed' },
  ];
}

/** The same seeding for a release that is still Electron, as a script for its window (MM_EVAL). */
export function electronSeeding() {
  const install = { categoryId: MOD.categoryId, name: MOD.name, styleLabel: null, fileRef: MOD.file };
  return `
  const out = { steps: [] };
  const step = (name, ok, detail) => { out.steps.push({ name, ok: Boolean(ok), detail: ok ? '' : String(detail || '') }); return Boolean(ok); };
  await new Promise((r) => setTimeout(r, 1000));
  const r = await window.api.mods.install(${JSON.stringify(install)});
  if (!step('the app installs the fixture mod through its own channels', r && r.ok && r.record, JSON.stringify(r).slice(0, 300))) return out;
  const s = await window.api.mods.setEnabled(r.record.id, false);
  step('and switches it off', s && s.ok, JSON.stringify(s).slice(0, 300));
  const saved = await window.api.settings.set('favorites', [${JSON.stringify(KEY)}]);
  step('a favourite is saved', (saved && saved.favorites || []).includes(${JSON.stringify(KEY)}), JSON.stringify(saved && saved.favorites));
  out.version = await window.api.update.version();
  return out;
`;
}
