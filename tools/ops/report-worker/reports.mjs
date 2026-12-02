#!/usr/bin/env node
/**
 * The maintainers' side of the problem reports (worker.mjs): list them, save one's zip, mark what
 * was done about it. Needs REPORT_ADMIN_TOKEN, the worker's ADMIN_TOKEN secret.
 *
 *   node reports.mjs list [status]     newest first; without a status, everything not deleted
 *   node reports.mjs get <id>          writes <id>.zip here
 *   node reports.mjs mark <id> <status> [fixed_in]
 */
import fs from 'node:fs';

const API = process.env.REPORT_API || 'https://report.dota2modmanager.com';
const token = process.env.REPORT_ADMIN_TOKEN;
if (!token) { console.error('REPORT_ADMIN_TOKEN is not set'); process.exit(1); }
const auth = { Authorization: `Bearer ${token}` };
const [cmd, a, b, c] = process.argv.slice(2);
const id = String(a || '').toUpperCase().replace(/[^0-9A-Z]/g, '');

if (cmd === 'list') {
  const r = await fetch(`${API}/admin/reports${a ? `?status=${encodeURIComponent(a)}` : ''}`, { headers: auth });
  const { reports = [] } = await r.json();
  for (const x of reports) {
    const day = new Date(x.at).toISOString().slice(0, 16).replace('T', ' ');
    console.log(`#${x.id}  ${day}  ${x.status}${x.fixed_in ? ` (${x.fixed_in})` : ''}  v${x.version}  ${x.lang}  ${x.discord ? `@${x.discord}  ` : ''}${(x.note || '').replace(/\s+/g, ' ').slice(0, 90)}`);
  }
  console.log(`${reports.length} report(s)`);
} else if (cmd === 'get' && id) {
  const r = await fetch(`${API}/admin/reports/${id}`, { headers: auth });
  if (!r.ok) { console.error(`HTTP ${r.status}`); process.exit(1); }
  fs.writeFileSync(`${id}.zip`, Buffer.from(await r.arrayBuffer()));
  console.log(`${id}.zip`);
} else if (cmd === 'mark' && id && b) {
  const r = await fetch(`${API}/admin/reports/${id}`, { method: 'POST', headers: { ...auth, 'Content-Type': 'application/json' }, body: JSON.stringify({ status: b, fixed_in: c }) });
  console.log(r.status, await r.text());
} else {
  console.error('usage: reports.mjs list [status] | get <id> | mark <id> <status> [fixed_in]');
  process.exit(1);
}
