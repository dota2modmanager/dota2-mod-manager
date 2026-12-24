# Problem reports

A Cloudflare Worker at `https://report.dota2modmanager.com` that takes the reports the app's
*Report a problem* window sends (`gpui/crates/mm-core/src/owner/owner_report.rs`). What it does and why is
at the top of `worker.mjs`; what it means for users is in `docs/PRIVACY.md`, *Reporting a problem*.

## What it runs on

| Piece | Name | Notes |
| --- | --- | --- |
| Worker | `d2mm-reports` | custom domain `report.dota2modmanager.com` |
| D1 | `d2mm-reports-2` | `schema.sql`: one row per report, the last 7 days of pings, the daily totals |
| D1, archive | `d2mm-reports` | raw pings of 4-24 December 2026. It reached the free plan's 500 MB on 2026-12-21 and takes no more; delete it after 2027-03-25 |
| R2 | `d2mm-reports` | `reports/<id>.zip`, `profile-stats/<id>.json` |
| Secrets | `ADDR_SALT`, `ADMIN_TOKEN` | random, 32 bytes each |
| Secret, optional | `DISCORD_WEBHOOK` | a line per new report in a private channel |
| Secret, optional | `GITHUB_TOKEN` | Bearer token for GitHub REST snapshots (raises rate limit) |

## Profile statistics

`PUT`/`DELETE /profile-stats` (Bearer `statsKey`) and `GET /profile-stats/<id>` keep the numbers a
signed-in catalog user chose to show on their profile: one R2 object per key, named by the first
24 hex characters of `sha256(statsKey)`, up to 5 computers per key. They use no D1 table. The key itself
comes from the catalog account service, not from here.

A write is checked for plausibility against the previous one and the clock; one that fails is
stored nowhere. Rules:

- A second write for the object within 60 s of any device's last one: `429 slow_down`.
- A known device: hours may not go down (`hours_down`) nor grow faster than the clock plus 10% and
  5 minutes (`hours_fast`); installed may fall freely but grow at most 300 per hour elapsed plus 50
  (`installed_fast`).
- A new device: at most 1000 hours (`hours_first`), 3000 installed (`installed_first`), and only one
  new device per object per 24 h once it has any (`device_fast`).

Refusals are `422 {error: "implausible", why}`.

## Nightly snapshots

After folding yesterday's pings into `daily`, the nightly cron (`17 0 * * *`) takes a point-in-time snapshot of live external counters and writes rows `(day, metric, key, value)` into `daily` with `INSERT OR REPLACE`. Each source is fetched independently with an 8 s timeout; failures are logged and never abort the cron.

| Metric | Keys | Source |
| --- | --- | --- |
| `gh:downloads` | release tag (newest 30) | GitHub REST releases (`dota2modmanager/dota2-mod-manager`), sum of asset `download_count` |
| `gh:repo` | `stars`, `forks`, `watchers`, `openIssues` | GitHub REST repo (`subscribers_count` for `watchers`, falling back to `watchers_count`) |
| `discord:members` | `total`, `online` | Discord invite `PBvG8D9MxT?with_counts=true` (`approximate_member_count` / `approximate_presence_count`) |
| `mods:downloads` | `total`, `mods` | `d2pfx-counter.hrdqfck.workers.dev/downloads.json` (sum of downloads and mod count) |
| `cloud:counts` | `likes`, `likedMods`, `follows` | `d2pfx-api.hrdq.workers.dev/api/counts` |
| `cloud:presets` | `total` | `d2pfx-api.hrdq.workers.dev/api/presets` (preset count) |

GitHub requests send `User-Agent: d2mm-report-worker` and use `GITHUB_TOKEN` as a Bearer token when set.

## Reading the reports

```
REPORT_ADMIN_TOKEN=... node tools/ops/report-worker/reports.mjs list [new|seen|fixed|...]
REPORT_ADMIN_TOKEN=... node tools/ops/report-worker/reports.mjs get K7Q2MX      # saves K7Q2MX.zip
REPORT_ADMIN_TOKEN=... node tools/ops/report-worker/reports.mjs mark K7Q2MX fixed 4.9.1
```

Nothing is deleted when a fix ships: mark the report instead, so the next time the same bug comes
back its old reports are there to compare with.

## Setting it up again

From this folder, with wrangler logged in to the account that owns the domain:

```
npx wrangler r2 bucket create d2mm-reports
npx wrangler d1 create d2mm-reports-2          # put the id in wrangler.jsonc
npx wrangler d1 execute d2mm-reports-2 --remote --file schema.sql
npx wrangler secret put ADDR_SALT
npx wrangler secret put ADMIN_TOKEN
npx wrangler deploy
```
