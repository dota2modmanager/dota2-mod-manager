-- Problem reports (worker.mjs). Applied with:
--   npx wrangler d1 execute d2mm-reports-2 --remote --file schema.sql

CREATE TABLE IF NOT EXISTS reports (
  id TEXT PRIMARY KEY,           -- six characters, shown to the sender as #K7Q2MX
  at INTEGER NOT NULL,           -- ms since 1970
  kind TEXT NOT NULL,            -- 'user' (the window) or 'crash' (sent after a crash)
  version TEXT, os TEXT, lang TEXT, channel TEXT,
  country TEXT,                  -- from Cloudflare, two letters; never the address
  note TEXT,                     -- the first words the sender wrote; NULL once they delete it
  discord TEXT,                  -- their Discord name, only if they ticked the box
  shots INTEGER NOT NULL DEFAULT 0,
  size INTEGER NOT NULL DEFAULT 0,
  signature TEXT,                -- groups reports of one bug (a crash's hash, or set by hand)
  secret TEXT NOT NULL,          -- sha256 of the sender's secret
  addr TEXT NOT NULL,            -- a keyed hash of the address, for the daily limit
  status TEXT NOT NULL DEFAULT 'new',   -- new, seen, fixed, wontfix, dup, deleted
  fixed_in TEXT                  -- the version the fix shipped in; nothing is ever deleted for it
);
CREATE INDEX IF NOT EXISTS reports_at ON reports (at);
CREATE INDEX IF NOT EXISTS reports_addr ON reports (addr, at);
CREATE INDEX IF NOT EXISTS reports_sig ON reports (signature);

-- Usage statistics (POST /ping): one row per install per day, merged when it pings twice.
-- Kept RAW_DAYS (worker.mjs); the nightly job folds each finished day into `daily` first.
-- WITHOUT ROWID and no second index: a free plan writes 100 000 rows a day and an index entry
-- counts as one, so a ping costs one write, not three.
CREATE TABLE IF NOT EXISTS pings (
  day TEXT NOT NULL,             -- YYYY-MM-DD, UTC
  id TEXT NOT NULL,              -- the install's random id; never joined to a report or a person
  at INTEGER NOT NULL,
  version TEXT, os TEXT, lang TEXT, build TEXT, beta INTEGER, discord INTEGER,
  country TEXT,
  mods INTEGER, own INTEGER,
  catalog TEXT,                  -- JSON array of public catalog keys switched on
  heroes TEXT,                   -- JSON {hero: picks in the item builder}
  usage TEXT,                    -- JSON {channel: calls}
  PRIMARY KEY (day, id)
) WITHOUT ROWID;

-- What is kept for good: per day, a count per metric and key (users by version, calls per channel...).
CREATE TABLE IF NOT EXISTS daily (
  day TEXT NOT NULL,
  metric TEXT NOT NULL,          -- users, version, os, lang, build, country, discord, usage, catalog, heroes
  key TEXT NOT NULL,
  value INTEGER NOT NULL,
  PRIMARY KEY (day, metric, key)
) WITHOUT ROWID;
