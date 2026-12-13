/* The channels the window calls that this build does not do yet (src/unported-channels.ts,
 * src/ipc-unported.ts): each one is answered, a call fails with a sentence that says why, the few
 * asked at every start answer "nothing here" instead, and a run's log names each one reached. */
import test from 'node:test';
import assert from 'node:assert/strict';

import { registerUnportedIpc } from '../src/ipc-unported.ts';
import { UNPORTED, UNPORTED_MESSAGE, UNPORTED_QUIET, UNPORTED_ARGS } from '../src/unported-channels.ts';
import { CHANNEL_ARGS, checkArgs } from '../src/channel-args.ts';
import { registerAgainst } from './helpers/fake-electron.ts';

function stand() {
  const log: string[] = [];
  const channels = registerAgainst(() => registerUnportedIpc({ diag: (m: string) => log.push(m) }));
  return { log, channels };
}

test('every unported channel has a handler, and no channel is on the list twice', () => {
  const { channels } = stand();
  assert.equal(new Set(UNPORTED).size, UNPORTED.length);
  assert.deepEqual([...channels.keys()].sort(), [...UNPORTED].sort());
});

test('a call fails with a sentence naming the channel, and the log names it once', { skip: UNPORTED.length === 0 && 'every channel is ported' }, async () => {
  const { log, channels } = stand();
  const channel = UNPORTED[0];
  const call = channels.get(channel);
  assert.ok(call);
  await assert.rejects(async () => call({}), (err: Error) => err.message === `${channel}: ${UNPORTED_MESSAGE}`);
  await assert.rejects(async () => call({}));
  assert.deepEqual(log, [`unported: ${channel}`]);
});

test('the channels asked at every start answer "nothing here", a fresh copy each time', async () => {
  const { log, channels } = stand();
  for (const [channel, want] of Object.entries(UNPORTED_QUIET)) {
    assert.ok(UNPORTED.includes(channel), `${channel} is unported`);
    const call = channels.get(channel);
    assert.ok(call);
    const first = await call({});
    assert.deepEqual(first, want);
    assert.notEqual(first === want && typeof want === 'object', true, 'not the shared object');
  }
  assert.deepEqual(log, []);
});

test('the guard lets an unported channel through with whatever the window sends', () => {
  for (const channel of UNPORTED) {
    assert.equal(CHANNEL_ARGS[channel], UNPORTED_ARGS[channel]);
    assert.equal(checkArgs(channel, ['x', 1, { a: [] }, null, undefined]), null, channel);
  }
});
