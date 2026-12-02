# Problem reports

A Cloudflare Worker at `https://report.dota2modmanager.com` that takes the reports the app's
*Report a problem* window sends (`crates/mm-core/src/owner/owner_report.rs`). What it does and why is
at the top of `worker.mjs`; what it means for users is in `docs/PRIVACY.md`, *Reporting a problem*.

## What it runs on

| Piece | Name | Notes |
| --- | --- | --- |
| Worker | `d2mm-reports` | custom domain `report.dota2modmanager.com` |
| D1 | `d2mm-reports` | `schema.sql`: one row per report |
| R2 | `d2mm-reports` | `reports/<id>.zip` |
| Secrets | `ADDR_SALT`, `ADMIN_TOKEN` | random, 32 bytes each |
| Secret, optional | `DISCORD_WEBHOOK` | a line per new report in a private channel |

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
