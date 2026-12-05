#!/usr/bin/env node
// Jean Claude - a Discord bot that a Claude Code session drives over the REST API.
// No gateway, no daemon: every command is one REST round and exits (watch is the one long-running loop).
// Data (token, message cache, downloads, watch state) lives outside the repo, in
// %LOCALAPPDATA%\JeanClaude (Windows), ~/.local/JeanClaude elsewhere, or $JC_HOME. See README.md.
//
//   node jc.mjs whoami
//   node jc.mjs invite                 -> invite link for the server owner
//   node jc.mjs servers                -> guilds, channels, threads (cached for name lookup)
//   node jc.mjs sync [--days 30]       -> pull new messages of every readable channel into the cache
//   node jc.mjs read <#name|id> [--last 50] [--since 3d]
//   node jc.mjs dump [--since 7d] [--max 400]   -> all channels, compact, for analysis
//   node jc.mjs search <regex> [--since 30d]
//   node jc.mjs corpus <userId> [--since 365d] [--out file]   -> one person's short messages with reply context (voice training)
//   node jc.mjs download <messageId>   -> attachments to downloads/<id>/ (untrusted data, never run)
//   node jc.mjs download-all [--since 7d]  -> attachments of every cached message since then
//   node jc.mjs send <#name|id> "text" [--reply <messageId>] [--chat] [--no-typo]
//   node jc.mjs react <#name|id> <messageId> <emoji...>
//   node jc.mjs gif list | gif <#name|id> <key> [--reply <messageId>]
//   node jc.mjs watch <#name|id> [--every 6]   -> one line per message addressed to the bot (run under Monitor)
//   node jc.mjs review <#name|id> [--limit 300]  -> bot's replies with reactions (what landed)
//   node jc.mjs profile [--name X] [--avatar file.png] [--nick X]

import fs from 'node:fs';
import path from 'node:path';

const API = 'https://discord.com/api/v10';
const HOME = process.env.JC_HOME || path.join(process.env.LOCALAPPDATA || path.join(process.env.HOME || '.', '.local'), 'JeanClaude');
const CACHE = path.join(HOME, 'cache');
const DL = path.join(HOME, 'downloads');
const STATE = path.join(HOME, 'state.json');
const CHANNELS = path.join(HOME, 'channels.json');
// View Channel, Send Messages, Send in Threads, Read History, Attach Files, Add Reactions, Change Nickname
const PERMS = (1024n + 2048n + 274877906944n + 65536n + 32768n + 64n + 67108864n).toString();
const TEXTUAL = new Set([0, 5, 10, 11, 12]); // text, news, threads
const FORUM = new Set([15, 16]);

fs.mkdirSync(CACHE, { recursive: true });

function token() {
  if (process.env.DISCORD_BOT_TOKEN) return process.env.DISCORD_BOT_TOKEN.trim();
  const f = path.join(HOME, 'token.txt');
  if (fs.existsSync(f)) return fs.readFileSync(f, 'utf8').trim();
  die(`No token. Put the bot token into ${f} (one line) or set DISCORD_BOT_TOKEN.`);
}
function die(msg) { console.error(msg); return process.exit(1); } // returns never; lets `x || die(...)` read as an expression

const readJson = (f, d) => { try { return JSON.parse(fs.readFileSync(f, 'utf8')); } catch { return d; } };
const writeJson = (f, v) => fs.writeFileSync(f, JSON.stringify(v, null, 2));
const idAt = (ms) => ((BigInt(Math.floor(ms)) - 1420070400000n) << 22n).toString();
const cmpId = (a, b) => (BigInt(a) < BigInt(b) ? -1 : BigInt(a) > BigInt(b) ? 1 : 0);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
async function api(method, route, body, { raw = false, quiet404 = false } = {}) {
  for (let attempt = 0; attempt < 6; attempt++) {
    const headers = { Authorization: `Bot ${token()}`, 'User-Agent': 'DiscordBot (local-cli, 1.0)' };
    let payload;
    if (body instanceof FormData) payload = body;
    else if (body !== undefined) { headers['Content-Type'] = 'application/json'; payload = JSON.stringify(body); }
    const res = await fetch(API + route, { method, headers, body: payload });
    if (res.status === 429) {
      const j = await res.json().catch(() => ({}));
      await sleep(Math.ceil((j.retry_after || 1) * 1000) + 100);
      continue;
    }
    if (res.status === 403 || (res.status === 404 && quiet404)) return null;
    if (!res.ok) die(`${method} ${route} -> ${res.status} ${await res.text()}`);
    if (raw) return res;
    return res.status === 204 ? null : res.json();
  }
  die(`${method} ${route}: rate limited too long`);
}

function args(argv) {
  const out = { _: [] };
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a.startsWith('--')) {
      const k = a.slice(2);
      const v = argv[i + 1] && !argv[i + 1].startsWith('--') ? argv[++i] : true;
      out[k] = v;
    } else out._.push(a);
  }
  return out;
}
function since(spec) {
  if (!spec) return 0;
  const m = /^(\d+)([hdw])$/.exec(spec);
  if (m) return Date.now() - Number(m[1]) * { h: 3600e3, d: 86400e3, w: 604800e3 }[m[2]];
  const t = Date.parse(spec);
  if (Number.isNaN(t)) die(`Bad --since: ${spec} (use 12h, 3d, 2w or a date)`);
  return t;
}

function slim(m, ch) {
  return {
    id: m.id,
    ts: new Date(m.timestamp).toISOString(),
    ch: ch.id,
    author: m.author?.global_name || m.author?.username,
    user: m.author?.username,
    uid: m.author?.id,
    bot: !!m.author?.bot,
    content: m.content,
    att: (m.attachments || []).map((a) => ({ name: a.filename, size: a.size, type: a.content_type })),
    emb: (m.embeds || []).map((e) => [e.title, e.description].filter(Boolean).join(' - ')).filter(Boolean),
    reply: m.message_reference?.message_id || null,
    react: (m.reactions || []).map((r) => `${r.emoji?.name}x${r.count}`),
  };
}

async function discover() {
  const guilds = (await api('GET', '/users/@me/guilds')) || [];
  const list = [];
  for (const g of guilds) {
    const chans = (await api('GET', `/guilds/${g.id}/channels`)) || [];
    const byId = Object.fromEntries(chans.map((c) => [c.id, c]));
    const push = (c, parent) => list.push({ id: c.id, name: c.name, type: c.type, guild: g.id, guildName: g.name,
      parent: parent || (c.parent_id && byId[c.parent_id]?.name) || null });
    for (const c of chans) if (TEXTUAL.has(c.type) || FORUM.has(c.type)) push(c);
    const active = await api('GET', `/guilds/${g.id}/threads/active`);
    for (const t of active?.threads || []) push(t, byId[t.parent_id]?.name);
    // recently archived public threads (forums keep their posts here)
    for (const c of chans.filter((c) => FORUM.has(c.type) || c.type === 0 || c.type === 5)) {
      const arch = await api('GET', `/channels/${c.id}/threads/archived/public?limit=50`);
      for (const t of arch?.threads || []) if (!list.some((x) => x.id === t.id)) push(t, c.name);
    }
  }
  writeJson(CHANNELS, list);
  return list;
}
function channels() { return readJson(CHANNELS, null); }
function resolve(ref) {
  const list = channels() || die('Run `servers` first.');
  const name = ref.replace(/^#/, '').toLowerCase();
  const hit = list.find((c) => c.id === ref) || list.filter((c) => c.name.toLowerCase() === name);
  if (Array.isArray(hit)) {
    if (hit.length === 1) return hit[0];
    if (!hit.length) die(`No channel "${ref}". See \`servers\`.`);
    die(`"${ref}" is ambiguous: ${hit.map((c) => `${c.id} (${c.parent || c.guildName})`).join(', ')}`);
  }
  return hit;
}
const label = (c) => (c.parent && c.type >= 10 && c.type <= 12 ? `${c.parent} > ${c.name}` : `#${c.name}`);

function loadMsgs(chId) {
  const f = path.join(CACHE, `${chId}.jsonl`);
  if (!fs.existsSync(f)) return [];
  return fs.readFileSync(f, 'utf8').split('\n').filter(Boolean).map((l) => JSON.parse(l));
}
function fmt(m, names) {
  const t = m.ts.slice(0, 16).replace('T', ' ');
  const extra = [
    m.reply ? `↩${m.reply}` : '',
    m.att.length ? `[files: ${m.att.map((a) => `${a.name} ${Math.round(a.size / 1024)}KB`).join(', ')}]` : '',
    m.emb.length ? `[embed: ${m.emb.join(' | ').slice(0, 200)}]` : '',
    m.react.length ? `(${m.react.join(' ')})` : '',
  ].filter(Boolean).join(' ');
  return `${t} ${m.author}${m.bot ? ' [bot]' : ''} (${m.id})${names ? ' ' + names : ''}: ${m.content}${extra ? ' ' + extra : ''}`;
}

const cmds = {
  async whoami() {
    const me = await api('GET', '/users/@me');
    console.log(`${me.username} (${me.global_name || '-'}) id=${me.id}`);
  },
  async invite() {
    const me = await api('GET', '/oauth2/applications/@me');
    console.log(`https://discord.com/oauth2/authorize?client_id=${me.id}&scope=bot&permissions=${PERMS}`);
  },
  async servers() {
    const list = await discover();
    let g = null;
    for (const c of list) {
      if (c.guild !== g) { g = c.guild; console.log(`\n== ${c.guildName} (${c.guild})`); }
      console.log(`  ${c.id}  ${FORUM.has(c.type) ? '[forum] ' : ''}${label(c)}`);
    }
  },
  async sync(o) {
    const list = (await discover()).filter((c) => TEXTUAL.has(c.type));
    const st = readJson(STATE, {});
    const floor = idAt(Date.now() - Number(o.days || 30) * 86400e3);
    let total = 0, emptyText = 0, seen = 0;
    for (const ch of list) {
      let after = st[ch.id] || floor;
      const fresh = [];
      for (;;) {
        const page = await api('GET', `/channels/${ch.id}/messages?limit=100&after=${after}`);
        if (!page || !page.length) break;
        page.sort((a, b) => cmpId(a.id, b.id));
        fresh.push(...page);
        after = page[page.length - 1].id;
        if (page.length < 100) break;
      }
      if (!fresh.length) continue;
      const rows = fresh.map((m) => slim(m, ch));
      for (const r of rows) { seen++; if (!r.content && !r.att.length && !r.emb.length) emptyText++; }
      fs.appendFileSync(path.join(CACHE, `${ch.id}.jsonl`), rows.map((r) => JSON.stringify(r)).join('\n') + '\n');
      st[ch.id] = after;
      total += rows.length;
      console.log(`${label(ch)}: +${rows.length}`);
    }
    writeJson(STATE, st);
    console.log(`synced ${total} new messages`);
    if (seen > 10 && emptyText / seen > 0.5)
      console.log('WARNING: most messages came back empty - enable "Message Content Intent" in the Developer Portal (Bot tab).');
  },
  read(o) {
    const ch = resolve(o._[1] || die('read <#channel|id>'));
    let msgs = loadMsgs(ch.id).filter((m) => Date.parse(m.ts) >= since(o.since));
    msgs = msgs.slice(-Number(o.last || 50));
    console.log(`-- ${label(ch)} (${msgs.length})`);
    for (const m of msgs) console.log(fmt(m));
  },
  dump(o) {
    const t0 = since(o.since || '7d');
    const max = Number(o.max || 400);
    for (const ch of channels() || die('Run `sync` first.')) {
      const msgs = loadMsgs(ch.id).filter((m) => Date.parse(m.ts) >= t0);
      if (!msgs.length) continue;
      console.log(`\n-- ${label(ch)} [${ch.guildName}] ${msgs.length} msgs`);
      for (const m of msgs.slice(-max)) console.log(fmt(m).slice(0, 600));
    }
  },
  search(o) {
    const re = new RegExp(o._[1] || die('search <regex>'), 'i');
    const t0 = since(o.since);
    for (const ch of channels() || die('Run `sync` first.'))
      for (const m of loadMsgs(ch.id))
        if (Date.parse(m.ts) >= t0 && (re.test(m.content) || m.att.some((a) => re.test(a.name)))) console.log(fmt(m, label(ch)));
  },
  // corpus <userId>: the person's own short messages (what the bot should sound like), each with the message
  // it answered. Long or list-shaped texts are dropped: they are usually pasted AI answers, not the person's voice.
  corpus(o) {
    const uid = o._[1] || die('corpus <userId> [--since 365d] [--out file]');
    const t0 = since(o.since || '365d');
    const all = new Map();
    for (const ch of channels() || die('Run `sync` first.')) for (const m of loadMsgs(ch.id)) all.set(m.id, m);
    const pasted = (t) => t.length > 220 || t.includes('\u2014') || t.split('\n').length > 4 || (t.length > 120 && /^\s*([-*]|\d+[.)])\s/m.test(t));
    const lines = [];
    for (const m of [...all.values()].sort((a, b) => cmpId(a.id, b.id))) {
      if (m.uid !== uid || !m.content.trim() || Date.parse(m.ts) < t0 || pasted(m.content)) continue;
      const r = m.reply && all.get(m.reply);
      lines.push(`${JSON.stringify(m.content)}${r ? `   <- ${r.author}: ${JSON.stringify(r.content.slice(0, 120))}` : ''}`);
    }
    if (o.out) fs.writeFileSync(o.out, lines.join('\n') + '\n');
    else console.log(lines.join('\n'));
    console.error(`${lines.length} messages`);
  },
  async download(o) {
    const id = o._[1] || die('download <messageId>');
    if (!/^\d{15,22}$/.test(id)) die('download: messageId is a number');
    let chId = o.channel;
    if (!chId) for (const ch of channels() || []) if (loadMsgs(ch.id).some((m) => m.id === id)) { chId = ch.id; break; }
    if (!chId) die('Message not in cache; pass --channel <id>.');
    const m = await api('GET', `/channels/${chId}/messages/${id}`); // fresh, signed attachment URLs
    if (!m?.attachments?.length) die('No attachments.');
    const dir = path.join(DL, id);
    fs.mkdirSync(dir, { recursive: true });
    for (const [i, a] of m.attachments.entries()) {
      if (a.size > 50 * 1024 * 1024) { console.log(`skip ${a.filename}: ${a.size} bytes`); continue; }
      const res = await fetch(a.url);
      // two attachments often share a name (image.png): number them so the second does not replace the first
      const safe = `${i + 1}-${path.basename(a.filename).replace(/[^\w.\-]+/g, '_')}`;
      fs.writeFileSync(path.join(dir, safe), Buffer.from(await res.arrayBuffer()));
      console.log(path.join(dir, safe));
    }
  },
  // every attachment of every cached message since a date, one folder per message; a folder that
  // is already there is skipped, so a second run fetches only what is new
  async 'download-all'(o) {
    const t0 = since(o.since || '7d');
    let n = 0;
    for (const ch of channels() || die('Run `sync` first.'))
      for (const m of loadMsgs(ch.id)) {
        if (Date.parse(m.ts) < t0 || !m.att.length || fs.existsSync(path.join(DL, m.id))) continue;
        console.log(`-- ${label(ch)} ${m.ts} ${m.id}`);
        await cmds.download({ _: ["download", m.id], channel: ch.id });
        n++;
      }
    console.log(`downloaded the attachments of ${n} messages into ${DL}`);
  },
  async send(o) {
    const ch = resolve(o._[1] || die('send <#channel|id> "text"'));
    const text = o.file ? fs.readFileSync(o.file, 'utf8') : o._.slice(2).join(' ');
    if (!text.trim()) die('Empty message.');
    if (text.length > 2000) die(`Message is ${text.length} chars, Discord allows 2000.`);
    // --chat: casual mode. Each line becomes its own message, like a person typing in bursts,
    // with the typing indicator, a pause that fits the length, and a rare keyboard slip (typo.mjs).
    const parts = o.chat ? text.split('\n').map((s) => s.trim()).filter(Boolean).slice(0, 4) : [text];
    const { slip } = o.chat ? await import('./typo.mjs') : {};
    for (const [k, raw] of parts.entries()) {
      const content = o.chat && o['no-typo'] === undefined ? slip(raw, 0.01) : raw;
      if (o.chat) {
        await api('POST', `/channels/${ch.id}/typing`);
        await sleep(Math.min(900 + content.length * 70, 6000));
      }
      const body = { content, allowed_mentions: { parse: [], replied_user: false } };
      if (o.reply && k === 0) body.message_reference = { message_id: String(o.reply), fail_if_not_exists: false };
      const m = await api('POST', `/channels/${ch.id}/messages`, body);
      console.log(`sent ${m.id} to ${label(ch)}${content !== raw ? ` (slip: ${content})` : ''}`);
    }
  },
  // Long-running: prints one line per new message addressed to the bot (tag, reply to the bot,
  // or "жан клод"/"клод" in the text) with a little context. Run under Monitor; the session answers.
  // State in watch-<channel>.json, so a restart neither replays nor skips messages.
  async watch(o) {
    const ch = resolve(o._[1] || die('watch <#channel|id> [--every 6]'));
    const every = Number(o.every || 6) * 1000;
    const me = (await api('GET', '/users/@me')).id;
    const stateFile = path.join(HOME, `watch-${ch.id}.json`);
    const named = /(^|[^а-яёa-z])(жан[\s-]*клод|клод|jean[\s-]*claude|claude)/i;
    const one = (s) => (s || '').replace(/\s+/g, ' ').slice(0, 300);
    const who = (m) => m.author.global_name || m.author.username;
    const recent = [];
    // Roles: names of the author's server roles, so the session knows who is team (Mod Dev etc).
    const roleName = new Map(((ch.guild && (await api('GET', `/guilds/${ch.guild}/roles`))) || [])
      .filter((r) => r.name !== '@everyone' && !r.managed).map((r) => [r.id, r.name]));
    const members = new Map();
    const rolesOf = async (u) => {
      if (!ch.guild || !roleName.size) return '';
      const c = members.get(u.id);
      if (c && Date.now() - c.at < 600000) return c.txt;
      const mem = await api('GET', `/guilds/${ch.guild}/members/${u.id}`, undefined, { quiet404: true });
      const names = (mem?.roles || []).map((id) => roleName.get(id)).filter(Boolean);
      const txt = names.length ? ` [${names.join(', ')}]` : '';
      members.set(u.id, { at: Date.now(), txt });
      return txt;
    };
    let last = readJson(stateFile, {}).last;
    if (!last) last = ((await api('GET', `/channels/${ch.id}/messages?limit=1`)) || [])[0]?.id || idAt(Date.now());
    console.log(`watching ${label(ch)} as ${me}, every ${every / 1000}s`);
    for (;;) {
      try {
        const batch = ((await api('GET', `/channels/${ch.id}/messages?after=${last}&limit=50`)) || []).sort((a, b) => cmpId(a.id, b.id));
        for (const m of batch) {
          last = m.id;
          const mine = m.author.id === me;
          const hit = !mine && !m.author.bot && (
            m.mentions?.some((u) => u.id === me) || m.content.includes(`<@${me}>`) ||
            m.referenced_message?.author?.id === me || named.test(m.content));
          if (hit) {
            const att = m.attachments?.length ? ` [+${m.attachments.length} файл]` : '';
            const re = m.referenced_message ? ` | в ответ на ${who(m.referenced_message)}: ${one(m.referenced_message.content)}` : '';
            const ctx = recent.slice(-4).map((r) => `${r.who}: ${r.text}`).join(' // ');
            console.log(`>> id=${m.id} ${who(m)}${await rolesOf(m.author)}: ${one(m.content)}${att}${re} | до этого: ${ctx || '-'}`);
          }
          recent.push({ who: mine ? 'Я' : who(m), text: one(m.content).slice(0, 120) });
          if (recent.length > 8) recent.shift();
        }
        if (batch.length) writeJson(stateFile, { last });
      } catch (e) {
        console.log(`watch error: ${e.message}`);
      }
      await sleep(every);
    }
  },
  // review <#channel|id> [--limit 300]  -> the bot's messages with their reactions and what came around them,
  // to see which replies landed. Lines: ">>JC" = bot, "(→JC)" = reply to the bot, [💀2] = reactions.
  async review(o) {
    const ch = resolve(o._[1] || die('review <#channel|id> [--limit 300]'));
    const me = (await api('GET', '/users/@me')).id;
    const all = [];
    for (let before = ''; all.length < Number(o.limit || 300); ) {
      const b = (await api('GET', `/channels/${ch.id}/messages?limit=100${before}`)) || [];
      if (!b.length) break;
      all.push(...b);
      before = `&before=${b.at(-1).id}`;
    }
    all.reverse();
    const first = all.findIndex((m) => m.author.id === me);
    let hit = 0;
    for (const m of all.slice(Math.max(0, first))) {
      const r = (m.reactions || []).map((x) => `${x.emoji.name}${x.count}`).join(' ');
      const mine = m.author.id === me;
      if (mine && r) hit++;
      const re = !mine && m.referenced_message?.author?.id === me ? ' (→JC)' : '';
      console.log(`${mine ? '>>JC' : m.author.global_name || m.author.username}${re}: ${m.content.replace(/\s+/g, ' ').slice(0, 140)}${r ? `  [${r}]` : ''}`);
    }
    console.log(`-- bot messages with reactions: ${hit}`);
  },
  // react <#channel|id> <messageId> <emoji...>  -> put reactions (unicode, or name:id for server emoji)
  async react(o) {
    const ch = resolve(o._[1] || die('react <#channel|id> <messageId> <emoji...>'));
    const id = o._[2] || die('react: messageId?');
    for (const e of o._.slice(3)) {
      await api('PUT', `/channels/${ch.id}/messages/${id}/reactions/${encodeURIComponent(e)}/@me`);
      console.log(`reacted ${e} on ${id}`);
    }
  },
  // gif <#channel|id> <key> [--reply id]  -> sends a gif from gifs.json; `gif list` prints the keys
  async gif(o) {
    const gifs = readJson(new URL('./gifs.json', import.meta.url), {});
    if (o._[1] === 'list') return Object.entries(gifs).filter(([k]) => k !== '_').forEach(([k, v]) => console.log(`${k}: ${v.when}`));
    const g = gifs[o._[2]] || die(`gif: no "${o._[2]}" (gif list)`);
    await cmds.send({ ...o, _: ['send', o._[1], g.url], chat: undefined });
  },
  async profile(o) {
    const patch = {};
    if (o.name) patch.username = o.name;
    if (o.avatar) {
      const ext = path.extname(o.avatar).slice(1).toLowerCase().replace('jpg', 'jpeg');
      patch.avatar = `data:image/${ext};base64,${fs.readFileSync(o.avatar).toString('base64')}`;
    }
    if (Object.keys(patch).length) {
      const me = await api('PATCH', '/users/@me', patch);
      console.log(`profile: ${me.username}`);
    }
    if (o.nick) {
      for (const g of (await api('GET', '/users/@me/guilds')) || []) {
        await api('PATCH', `/guilds/${g.id}/members/@me`, { nick: o.nick });
        console.log(`nick "${o.nick}" on ${g.name}`);
      }
    }
  },
};

const o = args(process.argv.slice(2));
const cmd = cmds[o._[0]];
if (!cmd) {
  console.log(fs.readFileSync(new URL(import.meta.url), 'utf8').split(/\r?\n\r?\n/)[0].split(/\r?\n/).slice(1).join('\n').replace(/^\/\/ ?/gm, ''));
  process.exit(o._[0] ? 1 : 0);
}
await cmd(o);
