// Pulls every raw dump the dashboard needs into out/stats/raw. Each source is independent:
// when one fails it logs a warning and the previous file (if any) stays.
import { execFileSync } from "node:child_process";
import { aggregate, loadRows, syncPings } from "./aggregate.mjs";
import { existsSync, mkdirSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "../../..");
const RAW = join(ROOT, "out/stats/raw");
const WRANGLER = join(ROOT, "site/node_modules/wrangler/bin/wrangler.js");
const REPO = "dota2modmanager/dota2-mod-manager";
const ZONE = "b1b7154350d99e0812859bbc6d775806", ACCOUNT = "ec5e23319254720ab206fe2ca6eccabc", SITE_TAG = "ce97babd32d34aa8a69ac053624eae3a";
const sleep = (ms) => Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, ms);
const FILES = new Set(["repo", "releases", "issues", "views", "clones", "referrers", "stars", "counts", "presets", "downloads", "pubstats", "discord", "site_human", "d1", "history", "rerr", ...["date", "countryName", "refererHost", "userAgentOS", "userAgentBrowser", "deviceType", "requestPath"].map((d) => "rum_" + d)].map((n) => n + ".json"));
// Only whitelisted file names and re-serialised JSON ever reach the disk.
const save = (name, data) => {
  if (!FILES.has(name)) throw new Error(`unexpected raw file name: ${name}`);
  writeFileSync(join(RAW, name), JSON.stringify(JSON.parse(JSON.stringify(data))));
};
const warn = (what, e) => console.warn(`WARN ${what}: ${String(e?.message || e).split("\n")[0].slice(0, 200)} (keeping previous file if any)`);
const ok = [], failed = [];
const only = process.argv.find((a) => a.startsWith("--only="))?.slice(7); // debugging: run just matching sources
async function source(name, fn) {
  if (only && !name.includes(only)) return;
  try { await fn(); ok.push(name); console.log("ok  ", name); } catch (e) { failed.push(name); warn(name, e); }
}

const gh = (args) => JSON.parse(execFileSync("gh", ["api", ...args], { encoding: "utf8", maxBuffer: 1 << 28 }));
// `--paginate --slurp` gives an array of pages; flatten into one list
const ghAll = (path, extra = []) => gh([path, "--paginate", "--slurp", ...extra]).flat();
const getJson = async (url, init) => {
  const r = await fetch(url, { ...init, signal: AbortSignal.timeout(60000) });
  if (!r.ok) throw new Error(`${url} -> HTTP ${r.status}`);
  return r.json();
};
const wrangler = (args) => execFileSync(process.execPath, [WRANGLER, ...args], { encoding: "utf8", maxBuffer: 1 << 28, env: { ...process.env, WRANGLER_HIDE_BANNER: "true" } });

mkdirSync(RAW, { recursive: true });

// ---- GitHub ----
await source("github repo", () => save("repo.json", gh([`repos/${REPO}`])));
await source("github releases", () => save("releases.json", ghAll(`repos/${REPO}/releases?per_page=100`)));
await source("github issues", () => save("issues.json", ghAll(`repos/${REPO}/issues?state=all&per_page=100`).map((x) => ({ state: x.state, pull_request: x.pull_request ? {} : undefined }))));
await source("github traffic", () => {
  const views = gh([`repos/${REPO}/traffic/views`]), clones = gh([`repos/${REPO}/traffic/clones`]), ref = gh([`repos/${REPO}/traffic/popular/referrers`]);
  save("views.json", views); save("clones.json", clones); save("referrers.json", ref);
});
await source("github stars", () => {
  const all = ghAll(`repos/${REPO}/stargazers?per_page=100`, ["-H", "Accept: application/vnd.github.star+json"]);
  save("stars.json", all.map((s) => ({ starred_at: s.starred_at })));
});

// ---- public JSON ----
await source("counts", async () => save("counts.json", await getJson("https://d2pfx-api.hrdq.workers.dev/api/counts")));
await source("presets", async () => save("presets.json", await getJson("https://d2pfx-api.hrdq.workers.dev/api/presets")));
await source("downloads", async () => save("downloads.json", await getJson("https://d2pfx-counter.hrdqfck.workers.dev/downloads.json")));
await source("pubstats", async () => save("pubstats.json", await getJson("https://report.dota2modmanager.com/stats")));
await source("discord", async () => {
  const d = await getJson("https://discord.com/api/v10/invites/PBvG8D9MxT?with_counts=true");
  save("discord.json", [{ name: d.guild?.name || "Discord", members: d.approximate_member_count, online: d.approximate_presence_count }]);
});

// ---- Cloudflare GraphQL ----
let cfToken = null;
const gql = async (query) => {
  cfToken ||= JSON.parse(wrangler(["auth", "token", "--json"]).replace(/^[^{]*/, "")).token;
  const r = await getJson("https://api.cloudflare.com/client/v4/graphql", { method: "POST", headers: { Authorization: `Bearer ${cfToken}`, "Content-Type": "application/json" }, body: JSON.stringify({ query }) });
  if (r.errors?.length) throw new Error("GraphQL: " + r.errors[0].message);
  return r;
};
const day = (offset) => new Date(Date.now() + offset * 864e5).toISOString().slice(0, 10);
await source("cloudflare site (zone)", async () => {
  // HTML responses to browsers only, last 29 days, bots and unknown agents left out (the plan allows 30 at most)
  const f = `{ date_geq: "${day(-29)}", date_leq: "${day(0)}", requestSource: "eyeball", edgeResponseContentTypeName: "html", userAgentBrowser_notin: ["Unknown", "YandexBot", "Googlebot", "bingbot"] }`;
  const g = (alias, dim, n) => `${alias}: httpRequestsAdaptiveGroups(limit: ${n}, filter: ${f}, orderBy: [count_DESC]) { count dimensions { ${dim} } }`;
  const r = await gql(`{ viewer { zones(filter: { zoneTag: "${ZONE}" }) { ${g("a", "date", 40)} ${g("b", "clientCountryName", 40)} ${g("c", "clientRequestPath", 40)} ${g("d", "userAgentBrowser", 8)} ${g("e", "clientDeviceType", 3)} } } }`);
  save("site_human.json", r);
});
await source("cloudflare web analytics", async () => {
  const f = `{ siteTag: "${SITE_TAG}", date_geq: "${day(-89)}", date_leq: "${day(0)}" }`;
  for (const dim of ["date", "countryName", "refererHost", "userAgentOS", "userAgentBrowser", "deviceType", "requestPath"]) {
    const r = await gql(`{ viewer { accounts(filter: { accountTag: "${ACCOUNT}" }) { rumPageloadEventsAdaptiveGroups(limit: ${dim === "date" ? 100 : 400}, filter: ${f}, orderBy: [count_DESC]) { count sum { visits } dimensions { ${dim} } } } } }`);
    save(`rum_${dim}.json`, r);
  }
});

// ---- D1 ----
const REPORTS = "select id, at, kind, version, os, lang, channel, country, shots, size, signature, status, fixed_in, discord is not null hasDiscord, substr(note,1,140) note from reports order by at";
const HISTORY = () => `select day, metric, key, value from daily where day >= '${day(-400)}' and (metric like 'gh:%' or metric like 'discord:%' or metric like 'mods:%' or metric like 'cloud:%') order by day`;
// `daily` holds one row per day, metric and key (see fold() in report-worker/worker.mjs); window errors are usage keys
const RERR = () => `select day, key, value from daily where day >= '${day(-400)}' and metric='usage' and key like 'rerr:%' order by day`;
function d1(sql) {
  for (let t = 0; t < 6; t++) {
    try {
      const raw = wrangler(["d1", "execute", "d2mm-reports-2", "--remote", "--json", "--command", sql]);
      const out = JSON.parse(raw.slice(raw.indexOf("[")))[0].results;
      sleep(4000);
      return out;
    } catch (e) {
      const msg = String(e.stdout || e).match(/"text": "([^"]*)/g)?.pop() || String(e.message).split("\n")[0];
      if (t === 5 || !/overloaded/i.test(String(e.stdout || e))) throw new Error(msg);
      console.log("d1 retry", t, msg); sleep(20000 * (t + 1));
    }
  }
}
const force = process.argv.includes("--force");
await source("d1 pings and reports", async () => {
  // Rows read are billed, so only days not cached yet are read; the estimate comes from the small daily table.
  const estimate = (since) => {
    const known = d1(`select day, value from daily where metric='users' and key='all' and day >= '${since}' order by day`);
    if (!known.length) return null;
    const last = known[known.length - 1].value;
    return known.reduce((n, r) => n + r.value, 0) + 2 * last; // yesterday and today may not be folded yet
  };
  await syncPings({ dir: join(RAW, "pings"), query: async (sql) => d1(sql), estimate: async (since) => estimate(since), force, log: console.log });
  const res = aggregate(loadRows(join(RAW, "pings")));
  res.reports = d1(REPORTS);
  console.log("  d1 reports", res.reports.length);
  save("d1.json", res);
});
await source("d1 history", () => save("history.json", d1(HISTORY())));
await source("d1 window errors", () => save("rerr.json", d1(RERR())));

console.log(`fetch: ${ok.length} ok, ${failed.length} failed${failed.length ? " (" + failed.join(", ") + ")" : ""}`);
if (failed.some((n) => !existsSync(RAW))) process.exitCode = 1;
