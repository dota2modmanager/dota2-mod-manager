# Usage stats dashboard

Maintainer tool. Builds one offline HTML page with app usage, crashes, downloads, GitHub and site numbers.

    node tools/ops/stats/build.mjs            # fetch fresh data, then build
    node tools/ops/stats/build.mjs --offline  # build from the last fetched data

Output: `out/stats/mod-manager-stats.html` (raw dumps are kept in `out/stats/raw`; `out/` is git-ignored).

## What it reads
- GitHub (repo, releases, issues, stars, traffic) through `gh api`.
- Public JSON: cloud API counts and presets, the mod download counter, the report worker's `/stats`, the Discord invite counts.
- Cloudflare GraphQL: site HTML requests (zone) and Web Analytics (30 and 90 day limits).
- D1 `d2mm-reports-2` through wrangler: raw pings (see below), reports, nightly snapshot rows (History section) and window error keys `rerr:*` (Stability section). Those two sections stay hidden while there is no data.

## Needs
- `gh` logged in (`gh auth status`).
- Wrangler logged in to the Cloudflare account that owns D1 and the site (`node site/node_modules/wrangler/bin/wrangler.js whoami`).
- Network. D1 queries are spaced out, so a full run takes a couple of minutes. If one source fails, a warning is printed and its previous file is kept.

## D1 read budget and the ping cache
D1 bills every row read and the free tier is small: running out takes the report worker down until 00:00 UTC. So pings are read once:
- Each finished day is stored in `out/stats/raw/pings/<day>.json` and never read again. Only days after the newest finished cached day (so yesterday and today, which can still change) are requested, key by key, 2000 rows per query.
- All aggregates (DAU, cohorts, heatmap, usage, ...) are computed in Node from that cache. Do not delete the cache: the server drops raw pings after 7 days, so it is the only long history.
- Before reading, the run estimates the rows from the small `daily` table and stops above 300000 unless you pass `--force`. It prints the rows read.
- Tests (`test/ops-stats-aggregate.test.js`) run offline.
