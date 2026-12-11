// Builds one data object for the dashboard out of the raw dumps in stats/
import { readFileSync, writeFileSync } from "node:fs";
const S = process.argv[2], TPL = process.argv[3], OUT = process.argv[4];
const j = (f) => JSON.parse(readFileSync(`${S}/${f}`, "utf8"));
const d1 = j("d1.json");
const tally = (rows, f) => { const m = {}; for (const r of rows) { const k = f(r); m[k] = (m[k] || 0) + 1; } return Object.entries(m).sort((a, b) => b[1] - a[1]); };
const D = { generated: new Date().toISOString() };
const TODAY = new Date().toISOString().slice(0, 10);

// ---- telemetry ----
D.dau = d1.dau.map((r) => ({ day: r.day, users: r.users, discord: r.discord, mods: Math.round(r.mods), partial: r.day === TODAY }));
D.first = d1.first;
const L = d1.latest;
D.unique = L.length;
D.latest = {
  os: tally(L, (r) => r.os.replace(" x64", "").replace("win32", "Windows").replace("linux", "Linux").replace("darwin arm64", "macOS")),
  version: tally(L, (r) => r.version), lang: tally(L, (r) => r.lang), country: tally(L, (r) => r.country || "??"),
  build: tally(L, (r) => r.build), discord: L.filter((r) => r.discord).length,
};
const bucket = (m) => m === 0 ? "0" : m <= 5 ? "1-5" : m <= 15 ? "6-15" : m <= 30 ? "16-30" : m <= 60 ? "31-60" : m <= 120 ? "61-120" : m <= 250 ? "121-250" : "250+";
const order = ["0", "1-5", "6-15", "16-30", "31-60", "61-120", "121-250", "250+"];
const mb = Object.fromEntries(tally(L, (r) => bucket(r.mods || 0)));
D.modsBuckets = order.map((b) => [b, mb[b] || 0]);
const ms = L.map((r) => r.mods || 0).sort((a, b) => a - b);
D.modsMedian = ms[Math.floor(ms.length / 2)]; D.modsMean = Math.round(ms.reduce((a, b) => a + b, 0) / ms.length);
D.ownEver = d1.ownTotal[0].n; D.discordEver = d1.discordEver[0].n;
D.daysPerId = d1.daysPerId.map((r) => [r.n, r.ids]);
// cohorts
const days = D.dau.map((r) => r.day);
const coh = {}; for (const r of d1.cohort) (coh[r.f] ||= {})[r.day] = r.n;
D.cohort = days.map((f) => ({ f, size: coh[f]?.[f] || 0, cells: days.filter((x) => x >= f).map((x) => coh[f]?.[x] || 0) }));
// hours: UTC -> Moscow (UTC+3)
D.hourMsk = Array.from({ length: 24 }, (_, h) => d1.hour.find((x) => x.h === (h + 21) % 24)?.n || 0);
const heat = Array.from({ length: 7 }, () => Array(24).fill(0));
for (const r of d1.heat) { let h = r.h + 3, w = r.w; if (h >= 24) { h -= 24; w = (w + 1) % 7; } heat[w][h] += r.n; }
D.heat = [1, 2, 3, 4, 5, 6, 0].map((w) => heat[w]); // Mon..Sun
D.weekdayDays = [1, 2, 3, 4, 5, 6, 0].map((w) => days.filter((x) => new Date(x + "T00:00Z").getUTCDay() === w).length);
const vd = {}; for (const r of d1.versionDay) (vd[r.version] ||= {})[r.day] = r.n;
const vs = Object.keys(vd).sort((a, b) => a.localeCompare(b, undefined, { numeric: true }));
D.versionDay = { days, series: vs.map((v) => ({ name: v, values: days.map((x) => vd[v][x] || 0) })) };
D.usage = d1.usage; D.heroes = d1.heroes; D.catalogOn = d1.catalog;

// ---- reports ----
D.reports = d1.reports.map((r) => ({ ...r, day: new Date(r.at).toISOString().slice(0, 10) }));

// ---- GitHub ----
const rel = j("releases.json").filter((r) => r.published_at).sort((a, b) => a.published_at.localeCompare(b.published_at));
const plat = (n) => /latest|beta|portable\.yml|\.blockmap|\.sig|SHA256|cdx|intoto/.test(n) ? null
  : /Portable/.test(n) ? "Windows Portable" : /Setup.*\.exe$/.test(n) ? "Windows Setup" : /AppImage$/.test(n) ? "Linux AppImage"
  : /\.deb$/.test(n) ? "Linux .deb" : /\.rpm$/.test(n) ? "Linux .rpm" : /\.dmg$/.test(n) ? "macOS" : null;
const pt = {}; let updaterChecks = 0;
D.releases = rel.map((r) => {
  const row = { tag: r.tag_name, date: r.published_at.slice(0, 10), setup: 0, portable: 0, linux: 0, mac: 0, manifest: 0 };
  for (const a of r.assets) {
    const p = plat(a.name); if (p) pt[p] = (pt[p] || 0) + a.download_count;
    if (p === "Windows Setup") row.setup += a.download_count; else if (p === "Windows Portable") row.portable += a.download_count;
    else if (p?.startsWith("Linux")) row.linux += a.download_count; else if (p === "macOS") row.mac += a.download_count;
    if (/^latest\.(json|yml)$/.test(a.name)) row.manifest += a.download_count;
  }
  updaterChecks += row.manifest; return row;
});
D.platforms = Object.entries(pt).sort((a, b) => b[1] - a[1]);
D.binTotal = Object.values(pt).reduce((a, b) => a + b, 0); D.updaterChecks = updaterChecks;
const repo = j("repo.json"); D.repo = { stars: repo.stargazers_count, forks: repo.forks_count, created: repo.created_at };
const stars = j("stars.json").map((s) => s.starred_at.slice(0, 10)).sort();
const sc = {}; let acc = 0; for (const s of stars) sc[s] = ++acc; D.stars = Object.entries(sc);
D.ghViews = j("views.json"); D.ghClones = j("clones.json"); D.ghRef = j("referrers.json");
const iss = (() => { try { return j("issues.json"); } catch { return []; } })(); D.gh = { prs: iss.filter((x) => x.pull_request).length, issues: iss.filter((x) => !x.pull_request).length, open: iss.filter((x) => !x.pull_request && x.state === "open").length };

// ---- catalog, likes, presets ----
const dl = Object.entries(j("downloads.json")).sort((a, b) => b[1] - a[1]);
D.modDownloads = dl; D.modDownloadsTotal = dl.reduce((a, [, v]) => a + v, 0);
const cat = {}; for (const [k, v] of dl) { const c = k.split("/")[0]; cat[c] = (cat[c] || 0) + v; }
D.modDlByCat = Object.entries(cat).sort((a, b) => b[1] - a[1]);
const counts = j("counts.json");
D.likes = Object.entries(counts.likes).sort((a, b) => b[1] - a[1]); D.followers = Object.entries(counts.followers).sort((a, b) => b[1] - a[1]);
D.presets = j("presets.json").presets.map((p) => ({ name: p.name, author: p.author, mods: p.mods, likes: p.likes, dislikes: p.dislikes, created: new Date(p.created * 1000).toISOString().slice(0, 10) }));
D.discordServer = j("discord.json")[0];
D.pubstats = j("pubstats.json");

// ---- site ----
const sh = j("site_human.json").data.viewer.zones[0];
const dim = (a) => a.map((x) => [Object.values(x.dimensions)[0], x.count]);
D.site = { daily: dim(sh.a), country: dim(sh.b), path: dim(sh.c), browser: dim(sh.d), device: dim(sh.e) };
const rum = (n) => j(`rum_${n}.json`).data.viewer.accounts[0].rumPageloadEventsAdaptiveGroups.map((x) => [Object.values(x.dimensions)[0], x.sum.visits, x.count]);
D.rum = { date: rum("date").sort((a, b) => a[0].localeCompare(b[0])), country: rum("countryName"), ref: rum("refererHost"), os: rum("userAgentOS") };

// ---- history: nightly snapshot rows (gh:*, discord:*, mods:*, cloud:*) and window error keys ----
const opt = (f) => { try { return j(f); } catch { return []; } };
const hist = opt("history.json");
if (hist.length) {
  const m = {};
  for (const r of hist) { const name = r.key && !["total", "all"].includes(r.key) ? `${r.metric}:${r.key}` : r.metric; ((m[name] ||= {})[r.day] = r.value); }
  const hd = [...new Set(hist.map((r) => r.day))].sort();
  D.history = { days: hd, series: Object.entries(m).map(([name, v]) => ({ name, group: name.split(":")[0], values: hd.map((d) => v[d] ?? null) })) };
}
const rerr = {};
for (const r of opt("rerr.json")) { const o = (rerr[r.key] ||= { key: r.key, total: 0, days: 0, last: "" }); o.total += r.value; o.days++; if (r.day > o.last) o.last = r.day; }
D.rerr = Object.values(rerr).sort((a, b) => b.total - a.total);

writeFileSync(OUT, readFileSync(TPL, "utf8").replace("/*DATA*/null", JSON.stringify(D)));
console.log("ok", (JSON.stringify(D).length / 1024).toFixed(0) + " KB");
