/* Which of the user's mods are theirs to send to the catalog (src/own-work.ts): main's
 * tools/own_work.rs tests, and where a mod came from kept through a pack. */
import test from 'node:test';
import assert from 'node:assert/strict';

import { origin, ownWork, type Verdict } from '../src/own-work.ts';
import { t } from '../src/i18n.ts';

const own = (r: Record<string, unknown>) => ownWork(r, (f) => f === 'catalog-fp');
const ok = (r: Record<string, unknown>) => own(r)?.ok === true;
const thin = (r: Record<string, unknown>) => own(r)?.ok === false;
const MUSIC = t('Своя музыка не уходит в каталог: она переписывает файлы событий всех музыкальных паков, и после обновления Доты чужая копия сломает игру. У тебя она пересобирается сама');

test('only real work of the user’s own goes to the catalog', () => {
  assert.equal(own({ categoryId: 'heroes', fileRef: 'Pudge Red' }), null);
  assert.equal(own({ categoryId: 'imported', kind: 'pack' }), null);
  assert.equal(own({ categoryId: 'imported', fileRef: 'x.vpk', shared: true }), null);
  assert.equal(own({ generated: { cursor: {} }, files: [{ root: 'cursor', relPath: 'a.cur' }] }), null);
  assert.ok(ok({ categoryId: 'imported', fileRef: 'glow.vpk', fp: 'mine' }));
  assert.equal(own({ categoryId: 'imported', fileRef: 'pak29_dir.vpk', fp: 'catalog-fp' }), null);
  assert.equal(own({ categoryId: 'imported', fp: 'mine', fpOriginal: 'catalog-fp' }), null, 'what it hashed to before a repack counts');
  // one button on a whole set, and picks from the game
  assert.ok(thin({ categoryId: 'hero-items', generated: { set: 'pudge', color: '#ff0000' } }));
  assert.ok(thin({ categoryId: 'huds', generated: { hud: 90 } }));
  assert.ok(thin({ generated: { abilityIcons: 'pudge', picks: [1, 2, 3, 4] } }));
  // a hero painted part by part
  const paint = (layers: unknown) => ({ generated: { paint: 'pudge', layers } });
  assert.ok(ok(paint({ body: '#f00', hook: '#0f0', arm: '#f00' })));
  assert.ok(thin(paint({ body: '#f00', hook: '#f00', arm: '#F00' })), 'one colour everywhere');
  assert.ok(thin(paint({ body: '#f00', hook: '#0f0' })));
  // sounds and effects of their own
  assert.ok(ok({ generated: { sounds: 'pudge', edits: [{}, {}, {}] } }));
  assert.ok(thin({ generated: { sounds: 'pudge', edits: [{}] } }));
  const fx = (edits: unknown) => ({ categoryId: 'imported', generated: { effect: 'p/x.vpcf', edits } });
  assert.ok(ok(fx({ '*': { size: 150 }, 'p/a.vpcf': { tint: '#fff', speed: 2 } })));
  assert.ok(thin(fx({ '*': { tint: '#fff' } })));
});

test('a pack goes when all of it is the user’s own', () => {
  const pack = (members: unknown[]) => ownWork({ kind: 'pack', categoryId: 'combined', members }, (f) => f === 'catalog-fp');
  const set = { name: 'Red set', categoryId: 'hero-items', generated: { set: 'pudge', color: '#f00' } };
  const hud = { name: 'HUD', categoryId: 'huds', generated: { hud: 90 } };
  const bg = { name: 'Bg', categoryId: 'backgrounds', generated: { background: 'x' } };
  const sounds = { name: 'Sounds', generated: { sounds: 'pudge', edits: [{}, {}, {}] } };
  const catalog = { name: 'Pudge Red', categoryId: 'heroes' };
  const shared = { name: 'Glow', categoryId: 'imported', shared: true };
  const dragged = { name: 'Emblem', categoryId: 'imported', fp: 'catalog-fp' };
  // catalog mods only: not the user's to send, no menu item
  assert.equal(pack([catalog, catalog]), null);
  // a piece of real work carries picks along with it
  assert.deepEqual(pack([set, sounds]), { ok: true });
  // picks alone: enough of them is an hour of work, two is not
  assert.equal(pack([set, hud])?.ok, false);
  assert.deepEqual(pack([set, hud, bg, { name: 'Mine', categoryId: 'imported' }]), { ok: true });
  // somebody else's mod inside stops it, by name, unless it is switched off
  const why = (pack([sounds, catalog, shared, dragged]) as Extract<Verdict, { ok: false }>).why;
  for (const n of ['Pudge Red', 'Glow', 'Emblem']) assert.ok(why.includes(n), why);
  assert.deepEqual(pack([sounds, { ...catalog, enabled: false }]), { ok: true });
  // the user's own music stays home, alone or inside a pack, unless it is switched off there
  const music = { name: 'Своя музыка', generated: { music: true, songs: [{}, {}] } };
  assert.deepEqual(ownWork(music, () => false), { ok: false, why: MUSIC });
  assert.deepEqual(pack([sounds, music]), { ok: false, why: MUSIC });
  assert.deepEqual(pack([sounds, { ...music, enabled: false }]), { ok: true });
});

test('a pack member keeps only where its mod came from', () => {
  assert.deepEqual(origin({ name: 'x', generated: { sounds: 'pudge' }, shared: true, files: [] }), { generated: { sounds: 'pudge' }, shared: true });
  assert.deepEqual(origin({ name: 'x', shared: false }), {});
});
