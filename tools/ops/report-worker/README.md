# Problem reports

A Cloudflare Worker at `https://report.dota2modmanager.com` that takes the reports the app's
*Report a problem* window sends (`crates/mm-core/src/owner/owner_report.rs`). What it does and why is
at the top of `worker.mjs`; what it means for users is in `docs/PRIVACY.md`, *Reporting a problem*.

## What it runs on

| Piece | Name | Notes |
| --- | --- | --- |
| Worker | `d2mm-reports` | custom domain `report.dota2modmanager.com` |
| D1 | `d2mm-reports` | `schema.sql`: one row per report |
| R2 | `d2mm-reports` | `reports/<id>.zip`, `profile-stats/<id>.json` |
| Secrets | `ADDR_SALT`, `ADMIN_TOKEN` | random, 32 bytes each |
| Secret, optional | `DISCORD_WEBHOOK` | a line per new report in a private channel |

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
npx wrangler d1 create d2mm-reports            # put the id in wrangler.jsonc
npx wrangler d1 execute d2mm-reports --remote --file schema.sql
npx wrangler secret put ADDR_SALT
npx wrangler secret put ADMIN_TOKEN
npx wrangler deploy
```
