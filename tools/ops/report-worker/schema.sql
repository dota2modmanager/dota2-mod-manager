-- Problem reports (worker.mjs). Applied with:
--   npx wrangler d1 execute d2mm-reports --remote --file schema.sql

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
