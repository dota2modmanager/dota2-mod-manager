/* The project mailbox (tools/email-worker/worker.js): a letter to hello@ or security@ goes whole
 * to every maintainer, and a line about it to a private Discord channel.
 *
 * Every maintainer gets a copy since there are two: FORWARD_TO names the first mailbox, a secret
 * FORWARD_ALSO the rest. One copy that cannot be sent must not stop the others, and the line has
 * to say which one did not go.
 */
const test = require('node:test');
const assert = require('node:assert/strict');

/** A message as Email Routing hands it over, keeping the addresses it was forwarded to. */
function letter({ refuse = [], why = 'destination address not verified', subject = 'A report' } = {}) {
  const sent = [];
  const rejected = [];
  return {
    sent,
    rejected,
    setReject: (reason) => rejected.push(reason),
    from: 'someone@example.com',
    to: 'security@dota2modmanager.com',
    rawSize: 4096,
    headers: new Headers({ subject, 'authentication-results': 'mx; spf=pass; dkim=pass' }),
    forward: async (to) => {
      if (refuse.includes(to)) throw new Error(why);
      sent.push(to);
    },
  };
}

/** Run the handler and hand back the Discord line it posted, if it posted one. */
async function deliver(env, message) {
  const { default: worker } = await import('../tools/email-worker/worker.js');
  const posted = [];
  const realFetch = globalThis.fetch;
  globalThis.fetch = async (url, init) => { posted.push(JSON.parse(init.body)); return new Response(null, { status: 204 }); };
  const waits = [];
  try {
    await worker.email(message, { DISCORD_WEBHOOK: 'https://discord.test/hook', ...env }, { waitUntil: (p) => waits.push(p) });
    await Promise.all(waits);
  } finally {
    globalThis.fetch = realFetch;
  }
  return posted[0]?.embeds[0];
}

test('every maintainer gets the letter: the first mailbox and each one in the secret', async () => {
  const m = letter();
  const line = await deliver({ FORWARD_TO: 'misha@example.com', FORWARD_ALSO: ' nikita@example.com, misha@example.com ,' }, m);
  assert.deepEqual(m.sent.sort(), ['misha@example.com', 'nikita@example.com'], 'each once, blanks and repeats left out');
  assert.match(line.description, /in the mailboxes it was forwarded to/);
  assert.equal(line.title, 'A report');
});

test('a copy that cannot be sent does not stop the others, and the line names it', async () => {
  const m = letter({ refuse: ['nikita@example.com'] });
  const line = await deliver({ FORWARD_TO: 'misha@example.com', FORWARD_ALSO: 'nikita@example.com' }, m);
  assert.deepEqual(m.sent, ['misha@example.com']);
  assert.match(line.description, /Not every copy went.*nikita@example\.com.*not verified/);
  assert.equal(line.color, 0xe0533d, 'shown in red');
});

test('when no copy goes, the line says so, and that the letter was not kept', async () => {
  const m = letter({ refuse: ['misha@example.com'] });
  const line = await deliver({ FORWARD_TO: 'misha@example.com' }, m);
  assert.deepEqual(m.sent, []);
  assert.match(line.description, /Not forwarded.*The letter itself was not kept/);
  assert.deepEqual(m.rejected, [], 'a fault on our side is not the sender\'s');
});

test('a letter with neither SPF nor DKIM is refused for good and rings nobody', async () => {
  const both = ['misha@example.com', 'nikita@example.com'];
  const m = letter({ refuse: both, why: 'non-authenticated emails cannot be forwarded' });
  const line = await deliver({ FORWARD_TO: both[0], FORWARD_ALSO: both[1] }, m);
  assert.equal(line, undefined);
  assert.equal(m.rejected.length, 1);
  assert.match(m.rejected[0], /SPF.*DKIM/);
});

test('an encoded subject is shown as it was written', async () => {
  const line = await deliver({ FORWARD_TO: 'misha@example.com' }, letter({ subject: '=?utf-8?q?Kindly_Proceed?=' }));
  assert.equal(line.title, 'Kindly Proceed');
  const { decodeSubject } = await import('../tools/email-worker/worker.js');
  assert.equal(decodeSubject('Re: =?UTF-8?B?0J/RgNC40LLQtdGC?= you'), 'Re: Привет you');
  assert.equal(decodeSubject('=?utf-8?q?=D0?= =?utf-8?q?=9F?='), 'П', 'a letter cut between two words');
  assert.equal(decodeSubject('=?windows-1251?q?=CF?='), 'П');
  assert.equal(decodeSubject('=?nonsense?q?a?='), '=?nonsense?q?a?=', 'left as it came');
  assert.equal(decodeSubject('plain = text?'), 'plain = text?');
});

test('the recipients are read from the two settings in order', async () => {
  const { recipientsOf } = await import('../tools/email-worker/worker.js');
  assert.deepEqual(recipientsOf({ FORWARD_TO: 'a@x', FORWARD_ALSO: 'b@x,c@x' }), ['a@x', 'b@x', 'c@x']);
  assert.deepEqual(recipientsOf({ FORWARD_TO: 'a@x' }), ['a@x']);
  assert.deepEqual(recipientsOf({}), []);
});
