/**
 * Mail to the project, forwarded and announced.
 *
 * A person or a company that wants to reach this project has had nowhere to write: issues are
 * public, Discord is not somewhere a company writes, and a personal address is not something to
 * publish on a site. So `hello@` and `security@` exist, and this is what happens to a message
 * sent to them.
 *
 * Two things, in this order:
 *   1. it is forwarded to the maintainer's own mailbox, whole, so nothing is lost or rewritten;
 *   2. a short line about it goes to a private Discord channel, so it is seen the same day.
 *
 * The line carries the headers and nothing else: no MIME parsing, no attachments, no body. That
 * is deliberate. Parsing a stranger's message in a worker to show it somewhere is a job for a
 * library and a job where a mistake is a security bug, and the forwarded copy already has
 * everything. The channel is a doorbell, not an inbox.
 *
 * Authentication results ride along, so a message claiming to be from a company that fails SPF
 * or DKIM says so on the same line as its subject.
 *
 * Cloudflare will not forward a letter that passes neither SPF nor DKIM. Such a letter is refused
 * with a reason and rings nobody: nearly all of them are spam, and the refusal is what tells an
 * honest sender with a misconfigured domain that the letter did not arrive.
 *
 * Deploy:
 *   npx wrangler deploy                      # from this folder
 *   npx wrangler secret put DISCORD_WEBHOOK  # the private channel's webhook
 *   npx wrangler secret put FORWARD_ALSO     # the other maintainers, comma-separated
 * Then in Cloudflare, Email Routing, Routes: send hello@ and security@ to this worker.
 */

/** Never let the doorbell hold up the letter: a failed webhook must not bounce the mail. */
async function ring(env, fields) {
  if (!env.DISCORD_WEBHOOK) return;
  const body = {
    username: 'Mailbox',
    embeds: [{
      title: fields.subject || '(no subject)',
      description: [
        `**From** ${fields.from}`,
        `**To** ${fields.to}`,
        fields.auth ? `**Checks** ${fields.auth}` : null,
        fields.size ? `**Size** ${fields.size}` : null,
        '',
        fields.forwarded === false
          ? `**Not forwarded**: ${fields.forwardError || 'no reason given'}. The letter itself was not kept.`
          : fields.forwardError
            ? `**Not every copy went**: ${fields.forwardError}. The others are in their mailboxes.`
            : 'The message itself is in the mailboxes it was forwarded to.',
      ].filter(Boolean).join('\n'),
      color: fields.suspect ? 0xe0533d : 0x8b6ff0,
      timestamp: new Date().toISOString(),
    }],
  };
  try {
    await fetch(env.DISCORD_WEBHOOK, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(body),
    });
  } catch { /* the mail still goes through, which is the part that matters */ }
}

/** A header, trimmed to something a chat message can hold. */
const head = (message, name, max = 200) => String(message.headers.get(name) || '').slice(0, max);

/** Every mailbox a letter goes to: FORWARD_TO, then each address in FORWARD_ALSO. */
export function recipientsOf(env) {
  return [env.FORWARD_TO, ...String(env.FORWARD_ALSO || '').split(',')]
    .map((s) => String(s || '').trim())
    .filter(Boolean);
}

/**
 * A subject as its sender wrote it: RFC 2047 encoded words (`=?utf-8?q?...?=`) decoded.
 *
 * Neighbours are joined as bytes before decoding, since a mailer may cut a letter of the alphabet
 * between two of them. Anything that does not decode is left the way it came.
 */
export function decodeSubject(raw) {
  const word = /=\?([^?\s*]+)(?:\*[^?\s]*)?\?([bq])\?([^?\s]*)\?=/gi;
  const run = /=\?[^?\s]+\?[bq]\?[^?\s]*\?=(?:\s*=\?[^?\s]+\?[bq]\?[^?\s]*\?=)*/gi;
  return String(raw || '').replace(run, (whole) => {
    try {
      const parts = [];
      for (const [, name, kind, text] of whole.matchAll(word)) {
        const charset = name.toLowerCase();
        const binary = kind.toLowerCase() === 'b'
          ? atob(text)
          : text.replace(/_/g, ' ').replace(/=([0-9a-f]{2})/gi, (_, hex) => String.fromCharCode(parseInt(hex, 16)));
        const bytes = [...binary].map((c) => c.charCodeAt(0));
        const last = parts[parts.length - 1];
        if (last && last.charset === charset) last.bytes.push(...bytes);
        else parts.push({ charset, bytes });
      }
      return parts.map((p) => new TextDecoder(p.charset).decode(new Uint8Array(p.bytes))).join('');
    } catch {
      return whole;
    }
  });
}

/** Cloudflare's refusal to forward a letter that passed neither SPF nor DKIM. */
const isUnauthenticated = (err) => /non-authenticated emails cannot be forwarded/i.test(errorText(err));

const errorText = (err) => String(err && err.message ? err.message : err).slice(0, 200);

export default {
  /**
   * @param {{from: string, to: string, headers: Headers, rawSize: number, forward: Function, setReject: Function}} message
   * @param {{FORWARD_TO?: string, DISCORD_WEBHOOK?: string}} env
   */
  async email(message, env, ctx) {
    const auth = head(message, 'authentication-results', 300);
    const suspect = /spf=fail|dkim=fail|dmarc=fail/i.test(auth);

    /* Forward first, then ring, so the line can say whether the letter actually went. A forward
       that throws used to take the handler with it, which tells us nothing. Now the line names
       what failed and who wrote, so they can be asked to send it again.

       One failure this cannot see: a copy sent from the same mailbox it forwards to arrives with
       a Message-ID that mailbox already has, and Gmail drops it without a word. The forward
       succeeded; the inbox simply refuses to show it twice. Test from somewhere else. */
    // FORWARD_TO is the maintainer's mailbox; FORWARD_ALSO, a secret, lists the other maintainers,
    // comma-separated, so their personal addresses stay out of this public repository. Cloudflare
    // forwards to one address per call, and every one has to be a verified destination.
    const recipients = [...new Set(recipientsOf(env))];
    const results = await Promise.allSettled(recipients.map((to) => message.forward(to)));

    // The same letter is refused for every mailbox, so one answer covers them all. Permanent, so
    // the sending server does not try again every few minutes.
    if (results.length && results.every((r) => r.status === 'rejected' && isUnauthenticated(r.reason))) {
      message.setReject('Message not accepted: it passed neither SPF nor DKIM. Fix the sending domain and send it again.');
      return;
    }

    const failures = results
      .map((r, i) => (r.status === 'rejected' ? `${recipients[i]}: ${errorText(r.reason)}` : null))
      .filter(Boolean);
    // "forwarded" means the letter is in at least one mailbox; a copy that did not arrive is still named
    const forwarded = !recipients.length || failures.length < recipients.length;
    const forwardError = failures.join('; ').slice(0, 300);

    // announced after it, and in the background: Discord being slow is not a reason to delay mail
    ctx.waitUntil(ring(env, {
      from: message.from,
      to: message.to,
      subject: decodeSubject(head(message, 'subject', 2000)).slice(0, 200),
      auth: auth ? auth.split(';')[0] : '',
      size: message.rawSize ? `${Math.round(message.rawSize / 1024)} KB` : '',
      suspect: suspect || !!forwardError,
      forwarded,
      forwardError,
    }));
  },
};
