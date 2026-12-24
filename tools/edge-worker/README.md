# Edge worker

Keeps the app off the free plans' daily limits and gets it past networks that block `workers.dev`.
`worker.mjs` says how; this page is how it is set up.

| What | Where | Notes |
| --- | --- | --- |
| Worker | `d2mm-edge` | `edge.dota2modmanager.com`, cron every 2 minutes |
| R2 | `d2mm-mods` | writes `live/<name>.bin`, read at `cdn.dota2modmanager.com/live/` |
| R2 | `d2mm-mods` | writes the authors' pages: `live/author/`, `live/people/`, `live/avatar/`, listed in `live/people.bin` |
| R2 | `d2mm-mods` | also answers at `api.dota2modmanager.com`: `api/counts` and `api/authors` are files there |
| Second hand | `.github/workflows/copies.yml` | makes the same copies once an hour from GitHub |

Deploy: `npx wrangler deploy` in this folder. There are no secrets.

## Limits worth knowing

- A free account's Workers answer 100 000 requests a day **together** (`error code: 1027` after
  that, until 00:00 UTC). Reads of the copies are not Worker requests. Calls through
  `/account`, `/upload`, `/event` and `/counter` are, and only copies of the app that could not
  reach `workers.dev` make them.
- R2 reads are free up to 10 million a month. The copies are named `.bin` because the CDN caches
  that extension by default and does not cache `.json`.
- The authors take turns, 15 every 10 minutes: a run may make 50 outside calls. The app takes a page up
  to 12 hours old, which is enough for about 1000 authors.
- A new list: a line in `COPIES` here and one in `gpui/crates/mm-core/src/catalog/edge.rs`.

## api.dota2modmanager.com

Copies of the app before 6.3.1 ask one address for everything the account service does: `cloud.api`
in `config/app.json`. Naming this host there moves them off `d2pfx-api.hrdq.workers.dev` without an
update. The counts and the authors are files; every other path is a request to this Worker **and** to
the service, so look at how many there are a day before switching.
