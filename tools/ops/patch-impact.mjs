#!/usr/bin/env node
/**
 * patch-impact.json: for each recent Dota build, which catalog mods replace files that build
 * changed or removed. The app reads it to warn in a mod's window before anybody installs the mod
 * (crates/mm-core/src/catalog/patch_impact.rs), not only after, as the pre-patch pill in My mods does.
 *
 * The same comparison tools/ops/dota-watch.mjs posts to the "Dota updates" issue, kept as data. The
 * issue is for the maintainer and the mod authors; nobody choosing a HUD reads it. This file holds
 * facts and no verdict: a build, its date, and per mod how many of its files the build reached.
 * Whether a mod is older than the build is decided in the app against the catalog's own upload
 * date, so an author's rebuild clears the mark the moment the catalog has it, with no run of this.
 *
 * Incremental. The file carries the last build it compared; each run compares every newer build
 * with the one before it (GameTracking-Dota2's listing of pak01, ~40 MB a build), and with no file
 * yet it starts `--seed` builds back. Builds that reached no catalog mod are not kept; the newest
 * `--keep` that did are.
 *
 * Nothing here fails the job that runs it: an unreachable GameTracking leaves the file as it was.
 *
 *   node tools/ops/patch-impact.mjs --catalog mod-paths.json --state data/patch-impact.json --out patch-impact.json
 *   node tools/ops/patch-impact.mjs --catalog mod-paths.json --dry      print what it would write
 */
import fs from 'node:fs';
import path from 'node:path';
import { createRequire } from 'node:module';
import { pathToFileURL } from 'node:url';
import { buildCommits, diffLists, fetchAt, parsePakList } from '../mods/dota-diff.mjs';
import { readCatalogPaths } from './dota-watch.mjs';

const require = createRequire(import.meta.url);
const { jsonLinesFile } = require('../catalog/json-lines.js');

export const FORMAT = 1;
const REPO = 'SteamTracking/GameTracking-Dota2';
const PAK = 'game/dota/pak01_dir.txt';

// ---------- pure parts (test/patch-impact.test.js) ----------

/** The file as read, or an empty one. Anything of another format starts over. */
export function readState(json) {
  if (!json || json.format !== FORMAT || !Array.isArray(json.builds)) return { format: FORMAT, last: null, builds: [] };
  const last = json.last && Number.isInteger(json.last.build) ? { build: json.last.build, sha: String(json.last.sha || '') } : null;
  return { format: FORMAT, last, builds: json.builds.filter((b) => Number.isInteger(b.build) && Array.isArray(b.mods)) };
}

/**
 * Builds newer than the last one compared, oldest first, each with the build before it. A build
 * GameTracking committed more than once is its newest commit, as dota-diff takes it. With no
 * state, the newest `seed` builds.
 */
export function pending(commits, last, seed) {
  const seen = new Set();
  const builds = [];
  for (const c of commits) {
    if (c.build == null || seen.has(c.build)) continue;
    seen.add(c.build);
    builds.push(c);
  }
  builds.sort((a, b) => b.build - a.build);
  // with no last build, the newest `seed`; and when the last one fell out of the listing
  // GameTracking gives, begin from the oldest it has
  const at = last ? builds.findIndex((b) => b.build <= last.build) : -1;
  const upTo = !last ? Math.min(seed, builds.length - 1) : at === -1 ? builds.length - 1 : at;
  const out = [];
  for (let i = upTo - 1; i >= 0; i--) out.push({ from: builds[i + 1], to: builds[i] });
  return out;
}

/* What kind of file decides what the app can say. A Panorama layout or script of an older game is
 * what stopped Dota at start after 7.42 ("Unable to load layout file hud/hud_reborn.xml",
 * crates/mm-core/src/looks/hud_repatch.rs); a model of an older game can lose animations the new
 * one has. A style, picture, material or sound that is a little off never stops anything. */
const LAYOUT = /^panorama\/.*\.(vxml_c|vjs_c)$/i;
const MODEL = /\.vmdl_c$/i;

/**
 * Catalog mods the diff reached: how many of each one's files it changed or removed, and of the
 * changed, how many were layouts or scripts and how many models. A file Valve ships for the first
 * time under a mod's path counts as changed, as it does in dota-watch.mjs and in the app.
 */
export function reach(catalog, diff) {
  const changed = new Set([...diff.modified, ...diff.added]);
  const gone = new Set(diff.removed);
  const out = [];
  for (const [, m] of catalog) {
    let c = 0; let r = 0; let layout = 0; let models = 0;
    for (const p of m.paths) {
      if (changed.has(p)) { c++; if (LAYOUT.test(p)) layout++; else if (MODEL.test(p)) models++; } else if (gone.has(p)) r++;
    }
    if (c || r) out.push({ categoryId: m.categoryId, name: m.name, styleLabel: m.styleLabel, changed: c, removed: r, layout, models });
  }
  return out;
}

/**
 * One build's entry: the mods it reached, as
 * [category, name, look or null, changed, removed, layouts and scripts changed, models changed].
 */
export function buildEntry(to, impact) {
  const mods = impact
    .map((m) => [m.categoryId, m.name, m.styleLabel || null, m.changed, m.removed, m.layout || 0, m.models || 0])
    .sort((a, b) => a[0].localeCompare(b[0]) || a[1].localeCompare(b[1]) || String(a[2]).localeCompare(String(b[2])));
  return { build: to.build, date: to.date, mods };
}

/** The state with one more build compared: kept when it reached a mod, newest first, `keep` of them. */
export function addBuild(state, to, impact, keep) {
  const builds = state.builds.filter((b) => b.build !== to.build);
  if (impact.length) builds.push(buildEntry(to, impact));
  builds.sort((a, b) => b.build - a.build);
  return { format: FORMAT, last: { build: to.build, sha: to.sha }, builds: builds.slice(0, keep) };
}

/** The file. One build per line and one mod per line inside it, so a commit reads as what changed. */
export function render(state) {
  return jsonLinesFile(state, { inlineAt: 400 });
}

// ---------- GameTracking ----------

async function pakAt(sha) {
  if (!/^[0-9a-f]{40}$/.test(sha)) throw new Error(`not a commit: ${sha}`);
  const url = `https://raw.githubusercontent.com/${REPO}/${sha}/${PAK}`;
  const res = await fetchAt(url, url, { headers: { 'User-Agent': 'dota2-mod-manager/patch-impact' } });
  if (res.status === 404) return null;
  if (!res.ok) throw new Error(`${PAK} at ${sha.slice(0, 7)}: HTTP ${res.status}`);
  return parsePakList(Buffer.from(await res.arrayBuffer()).toString('latin1'));
}

function arg(argv, name, fallback) {
  const at = argv.indexOf(name);
  return at === -1 ? fallback : argv[at + 1];
}

function readJson(file) {
  try { return JSON.parse(fs.readFileSync(file, 'utf8')); } catch { return null; }
}

async function main(argv) {
  const dry = argv.includes('--dry');
  const catalogFile = arg(argv, '--catalog', 'mod-paths.json');
  const stateFile = arg(argv, '--state', 'patch-impact.json');
  const out = arg(argv, '--out', stateFile);
  const seed = Number(arg(argv, '--seed', 12));
  const keep = Number(arg(argv, '--keep', 60));
  const most = Number(arg(argv, '--most', 8));

  const json = readJson(catalogFile);
  if (!json) { console.log(`::warning::${catalogFile} not read; patch-impact.json left as it was`); return; }
  const catalog = readCatalogPaths(json);
  let state = readState(readJson(stateFile));

  const todo = pending(await buildCommits(), state.last, seed);
  if (!todo.length) { console.log(`nothing new: last compared build ${state.last ? state.last.build : 'none'}`); return; }
  // a long gap is caught up over several runs, oldest first, so the file is right at every step
  const now = todo.slice(0, most);
  // written after every build: a listing that fails to come halfway keeps the builds before it,
  // and the next run starts after them instead of fetching their 40 MB listings again
  const save = () => {
    if (dry) return;
    fs.mkdirSync(path.dirname(path.resolve(out)), { recursive: true });
    fs.writeFileSync(out, render(state));
  };
  let prev = null;
  for (const { from, to } of now) {
    const before = prev && prev.sha === from.sha ? prev.list : await pakAt(from.sha);
    const after = await pakAt(to.sha);
    prev = { sha: to.sha, list: after };
    if (!before || !after) { state = addBuild(state, to, [], keep); save(); continue; }
    const impact = reach(catalog, diffLists(before, after));
    console.log(`${from.build} -> ${to.build}: ${impact.length} catalog mod(s) reached`);
    state = addBuild(state, to, impact, keep);
    save();
  }
  if (dry) { console.log(render(state)); return; }
  console.log(`wrote ${out}: ${state.builds.length} build(s), last ${state.last.build}${todo.length > now.length ? `, ${todo.length - now.length} left for the next run` : ''}`);
  console.log(`wrote ${out}: ${state.builds.length} build(s), last ${state.last.build}${todo.length > now.length ? `, ${todo.length - now.length} left for the next run` : ''}`);
}

if (process.argv[1] && pathToFileURL(path.resolve(process.argv[1])).href === import.meta.url) {
  main(process.argv.slice(2)).catch((e) => { console.log(`::warning::patch-impact.json stopped, the builds compared before this are kept: ${e.message}`); });
}
