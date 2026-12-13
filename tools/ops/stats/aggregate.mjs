// Raw pings: one incremental read into a per-day cache, then every aggregate is computed in Node.
// The cache is the only long history (the worker drops raw pings after 90 days), so it is never pruned.
import { existsSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";

export const PAGE = 2000;
export const MAX_ROWS = 300000;
const COLS = "day, id, at, version, os, lang, country, build, discord, beta, mods, own, usage, heroes, catalog";
const q = (s) => `'${String(s).replace(/'/g, "''")}'`;
const addDays = (day, n) => new Date(Date.parse(day + "T00:00:00Z") + n * 864e5).toISOString().slice(0, 10);
const dayOf = (ms) => new Date(ms).toISOString().slice(0, 10);

/** Cached files are `{ fetched: ms, rows }`; a day is complete once it was read after that day had ended. */
export function cachedDays(dir) {
  if (!existsSync(dir)) return [];
  return readdirSync(dir).filter((f) => /^\d{4}-\d\d-\d\d\.json$/.test(f)).map((f) => {
    const day = f.slice(0, 10);
    const fetched = JSON.parse(readFileSync(join(dir, f), "utf8")).fetched;
    return { day, complete: dayOf(fetched) > day };
  }).sort((a, b) => a.day.localeCompare(b.day));
}

/** First day that must be read: right after the newest complete cached day (all of it when none). */
export function sinceDay(dir, firstDay) {
  const complete = cachedDays(dir).filter((d) => d.complete).map((d) => d.day);
  return complete.length ? addDays(complete[complete.length - 1], 1) : firstDay;
}

/**
 * Reads the days not cached yet (plus the unfinished ones) from D1 and writes one file per day.
 * `query(sql)` returns rows; `estimate(since)` returns an expected row count or null when unknown.
 * Returns the number of rows read.
 */
export async function syncPings({ dir, query, estimate, now = Date.now(), force = false, rawDays = 90, log = () => {} }) {
  mkdirSync(dir, { recursive: true });
  const today = dayOf(now), since = sinceDay(dir, addDays(today, -rawDays));
  const est = estimate ? await estimate(since, today) : null;
  if (est != null && est > MAX_ROWS && !force) throw new Error(`would read about ${est} ping rows (limit ${MAX_ROWS}); rerun with --force if that is fine`);
  let total = 0;
  for (let day = since; day <= today; day = addDays(day, 1)) {
    const rows = [];
    for (let after = ""; ;) {
      const page = await query(`select ${COLS} from pings where day = ${q(day)} and id > ${q(after)} order by id limit ${PAGE}`);
      rows.push(...page);
      if (page.length < PAGE) break;
      after = page[page.length - 1].id;
    }
    total += rows.length;
    if (rows.length) writeFileSync(join(dir, `${day}.json`), JSON.stringify({ fetched: now, rows }));
    log(`  pings ${day}: ${rows.length}`);
  }
  log(`  ping rows read this run: ${total}`);
  return total;
}

export function loadRows(dir) {
  return cachedDays(dir).flatMap((d) => JSON.parse(readFileSync(join(dir, d.day + ".json"), "utf8")).rows);
}

const parse = (s, fallback) => { try { return s ? JSON.parse(s) : fallback; } catch { return fallback; } };
const byKey = (a, b) => b[1] - a[1];

/** The same shapes the old SQL produced (see prep.mjs), except `reports`. */
export function aggregate(rows) {
  const inc = (m, k, n = 1) => { m.set(k, (m.get(k) || 0) + n); };
  const days = new Map(), firstDay = new Map(), latest = new Map(), perId = new Map();
  const hour = Array(24).fill(0), heat = new Map(), vd = new Map(), cohort = new Map();
  const usage = new Map(), heroes = new Map(), owners = new Set(), discordEver = new Set();
  const userSet = (m, k, id) => { let s = m.get(k); if (!s) m.set(k, (s = new Set())); s.add(id); };
  const usageUsers = new Map(), heroUsers = new Map(), catUsers = new Map();
  for (const r of rows) {
    const d = days.get(r.day) || { day: r.day, users: 0, discord: 0, beta: 0, ms: 0, mn: 0 };
    d.users++; d.discord += r.discord || 0; d.beta += r.beta || 0;
    if (r.mods != null) { d.ms += r.mods; d.mn++; }
    days.set(r.day, d);
    if (!firstDay.has(r.id) || r.day < firstDay.get(r.id)) firstDay.set(r.id, r.day);
    const l = latest.get(r.id); if (!l || r.day > l.day) latest.set(r.id, r);
    inc(perId, r.id);
    const h = Math.floor(r.at / 3600000) % 24; hour[h]++;
    inc(heat, `${new Date(r.day + "T00:00:00Z").getUTCDay()},${h}`);
    inc(vd, `${r.day}\t${r.version}`);
    if (r.own > 0) owners.add(r.id);
    if (r.discord === 1) discordEver.add(r.id);
    for (const [k, v] of Object.entries(parse(r.usage, {}))) { inc(usage, k, v); userSet(usageUsers, k, r.id); }
    for (const [k, v] of Object.entries(parse(r.heroes, {}))) { inc(heroes, k, v); userSet(heroUsers, k, r.id); }
    for (const k of parse(r.catalog, [])) userSet(catUsers, k, r.id);
  }
  const sortedDays = [...days.values()].sort((a, b) => a.day.localeCompare(b.day));
  for (const r of rows) { const f = firstDay.get(r.id); inc(cohort, `${f}\t${r.day}`); }
  const firstCount = new Map(); for (const f of firstDay.values()) inc(firstCount, f);
  const perDays = new Map(); for (const n of perId.values()) inc(perDays, n);
  return {
    dau: sortedDays.map((d) => ({ day: d.day, users: d.users, discord: d.discord, beta: d.beta, mods: d.mn ? d.ms / d.mn : null })),
    first: [...firstCount].sort((a, b) => a[0].localeCompare(b[0])).map(([day, n]) => ({ day, n })),
    cohort: [...cohort].map(([k, n]) => { const [f, day] = k.split("\t"); return { f, day, n }; }),
    daysPerId: [...perDays].sort((a, b) => a[0] - b[0]).map(([n, ids]) => ({ n, ids })),
    hour: hour.map((n, h) => ({ h, n })).filter((x) => x.n),
    heat: [...heat].map(([k, n]) => { const [w, h] = k.split(",").map(Number); return { w, h, n }; }),
    latest: [...latest.values()].map((r) => ({ id: r.id, day: r.day, os: r.os, version: r.version, lang: r.lang, country: r.country, build: r.build, discord: r.discord, beta: r.beta, mods: r.mods, own: r.own })),
    ownTotal: [{ n: owners.size }],
    discordEver: [{ n: discordEver.size }],
    usage: [...usage].sort(byKey).map(([k, calls]) => ({ k, calls, users: usageUsers.get(k).size })),
    heroes: [...heroes].sort(byKey).map(([k, picks]) => ({ k, picks, users: heroUsers.get(k).size })),
    catalog: [...catUsers].map(([k, s]) => ({ k, users: s.size })).sort((a, b) => b.users - a.users).slice(0, 300),
    versionDay: [...vd].map(([k, n]) => { const [day, version] = k.split("\t"); return { day, version, n }; }),
  };
}
