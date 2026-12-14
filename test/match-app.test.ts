/* Match mode's ties to the app (src/match-app.ts, src/deep-links.ts, src/channel-args.ts): how Dota is
 * asked to close, the Windows reminder, the heads-up's links, and what the window may send. */
import test from 'node:test';
import assert from 'node:assert/strict';

import { closeCommand, closeDota, toastXml } from '../src/match-app.ts';
import { handleDeepLink } from '../src/deep-links.ts';
import { RESTART_LINK, SHOW_LINK } from '../src/match-notify.ts';
import { checkArgs } from '../src/channel-args.ts';

test('Dota is asked to close by its exact name, and ended only with force', () => {
  assert.deepEqual(closeCommand('win32', false), ['taskkill', ['/IM', 'dota2.exe']]);
  assert.deepEqual(closeCommand('win32', true), ['taskkill', ['/F', '/IM', 'dota2.exe']]);
  assert.deepEqual(closeCommand('linux', false), ['pkill', ['-TERM', '-x', 'dota2']]);
  assert.deepEqual(closeCommand('linux', true), ['pkill', ['-KILL', '-x', 'dota2']]);
});

test('a close the system refuses comes back as what it said', async () => {
  const run = ((cmd: string, args: string[], opts: unknown, done: (e: Error | null, out: string, err: string) => void) => {
    done(new Error('exit 1'), '', 'no process found');
  }) as never;
  await assert.rejects(closeDota(false, { platform: 'linux', run }), /pkill: no process found/);
  const ok = ((cmd: string, args: string[], opts: unknown, done: (e: Error | null) => void) => done(null)) as never;
  await closeDota(true, { platform: 'win32', run: ok });
});

test("the reminder's words are escaped, and its button and click open the two links", () => {
  const text = toastXml("Nature's <Prophet>", 'Body & more', 'Restart & play');
  assert.ok(text.includes(`launch="${SHOW_LINK}"`));
  assert.ok(text.includes(`arguments="${RESTART_LINK}"`));
  assert.ok(text.includes('Restart &amp; play'));
  assert.ok(text.includes('Nature&apos;s &lt;Prophet&gt;'));
  assert.ok(text.includes('scenario="reminder"'));
});

test("the heads-up's button presses Restart & play, a click only shows it, and neither imports anything", () => {
  const sent: unknown[][] = [];
  const steps: string[] = [];
  const win = { isDestroyed: () => false, show: () => steps.push('show'), focus: () => steps.push('focus'), webContents: { send: (...a: unknown[]) => sent.push(a) } };
  let imported = 0;
  const importPresetLink = () => { imported++; return null; };
  handleDeepLink(RESTART_LINK, { importPresetLink, win: () => win });
  handleDeepLink(`${SHOW_LINK}/`, { importPresetLink, win: () => win });
  assert.deepEqual(sent, [['match:focus-restart', true], ['match:focus-restart', false]]);
  assert.deepEqual(steps, ['show', 'focus', 'show', 'focus']);
  assert.equal(imported, 0);
});

test("match mode's channels take what the window sends and nothing else", () => {
  const ok = (ch: string, args: unknown[]) => assert.equal(checkArgs(ch, args), null, `${ch} ${JSON.stringify(args)}`);
  const bad = (ch: string, args: unknown[]) => assert.notEqual(checkArgs(ch, args), null, `${ch} ${JSON.stringify(args)}`);
  ok('match:state', []); ok('match:state', [true]);
  ok('match:setEnabled', [true]); bad('match:setEnabled', ['yes']);
  ok('match:restart', []); ok('match:restart', [true]);
  ok('match:plan', []); ok('match:plan', ['luna']); ok('match:plan', [['luna', 'axe']]); ok('match:plan', [[]]);
  bad('match:plan', [['a', 'b', 'c', 'd', 'e', 'f']]); bad('match:plan', ['']); bad('match:plan', [7]);
  ok('match:setPlanStock', [false]); ok('match:setNotify', [true]); bad('match:setNotify', []);
});
