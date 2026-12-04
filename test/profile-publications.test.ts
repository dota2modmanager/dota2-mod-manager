/* An author's publication history (renderer/profile/publications.ts): the catalog's submissions
 * and its dated mods on one timeline, newest first by month, a mod a submission already covers
 * counted once, and without the submissions the catalog's dates alone. */
import test from 'node:test';
import assert from 'node:assert/strict';

import { publications } from '../renderer/profile/publications.ts';
import type { Submission } from '../renderer/api/app.ts';
import type { Mod } from '../renderer/catalog/types.ts';

const mod = (name: string, iso?: string): Mod => ({ name, _cat: 'heroes', meta: iso ? { date: Date.parse(iso) / 1000 } : {} });
const sub = (n: number, name: string, state: Submission['state'], iso: string, kind: Submission['kind'] = 'new'): Submission => ({
  number: n, name, kind, state, role: 'author', createdAt: iso, closedAt: null, category: 'heroes', preview: null,
  url: `https://github.com/h6rd/Dota2PornFxData/pull/${n}`,
});
const now = Date.parse('2026-11-30T12:00:00Z');

test('submissions and older catalog mods on one timeline, a covered mod once', () => {
  const p = publications(
    [mod('Kunkka Viking', '2026-10-29T12:00:00Z'), mod('Old One', '2024-03-05T10:00:00Z'), mod('No date')],
    [
      sub(572, 'Kunkka Viking', 'accepted', '2026-10-29T10:00:00Z'),
      sub(600, 'Kunkka Viking', 'rejected', '2026-11-02T10:00:00Z', 'update'),
      sub(840, 'Next', 'moderation', '2026-11-25T10:00:00Z'),
    ],
    now,
  );
  assert.deepEqual(p.months.map((m) => m.key), ['2026-11', '2026-10', '2024-03']);
  assert.deepEqual(p.months[0].entries.map((e) => [e.name, e.state, e.kind]), [['Next', 'moderation', 'new'], ['Kunkka Viking', 'rejected', 'update']]);
  assert.deepEqual(p.months[1].entries.map((e) => e.key), ['pr-572'], 'the accepted submission stands for the catalog mod');
  assert.equal(p.months[1].entries[0].mod?.name, 'Kunkka Viking', 'and carries its picture and window');
  assert.equal(p.months[2].entries[0].state, 'listed');
  assert.deepEqual([p.total, p.moderation, p.rejected, p.recent], [5, 1, 1, 2]);
  assert.deepEqual(p.undated.map((m) => m.name), ['No date']);
  assert.ok(p.fromSubmissions);
});

test('without the submissions the catalog dates alone', () => {
  const p = publications([mod('A', '2026-11-03T10:00:00Z')], null, now);
  assert.deepEqual(p.months.map((m) => m.entries.map((e) => e.state)), [['listed']]);
  assert.equal(p.fromSubmissions, false);
  assert.deepEqual(publications([], [], now).months, []);
});
