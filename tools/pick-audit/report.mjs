/**
 * The pick audit's report (tools/pick-audit.mjs): the kinds of failure ranked by how many picks
 * each breaks times how badly (checks.mjs KINDS), then each kind's picks.
 *
 * A kind's "causes" are the distinct files and details behind it: one base's texture missing breaks
 * every pick made over that base, and is still one thing to fix.
 */
import { KINDS } from './checks.mjs';

/**
 * The kinds ranked.
 * @param {{ pick: { key: string, hero: string }, mode: string, findings: { kind: string, path: string, detail: string }[] }[]} results
 */
export function rankKinds(results) {
  const kinds = new Map();
  for (const r of results) {
    for (const f of r.findings) {
      const k = kinds.get(f.kind) ?? { kind: f.kind, weight: KINDS[f.kind]?.weight ?? 1, picks: new Set(), modes: new Map(), heroes: new Set(), causes: new Map(), rows: [] };
      kinds.set(f.kind, k);
      k.picks.add(r.pick.key);
      k.modes.set(r.mode, new Set([...(k.modes.get(r.mode) ?? []), r.pick.key]));
      k.heroes.add(r.pick.hero);
      const cause = `${f.path}|${f.detail}`;
      k.causes.set(cause, (k.causes.get(cause) ?? 0) + 1);
      k.rows.push({ ...f, mode: r.mode, pick: r.pick });
    }
  }
  return [...kinds.values()]
    .map((k) => ({ ...k, score: k.weight * k.picks.size }))
    .sort((a, b) => b.score - a.score || a.kind.localeCompare(b.kind));
}

// a backslash first, so one written before a pipe cannot escape the pipe's own escape (CodeQL)
const cell = (s) => String(s ?? '').replace(/\\/g, '\\\\').replace(/\|/g, '\\|').replace(/\n/g, ' ');

/** A pick as the report names it. */
export function pickLabel(p) {
  return `${p.name ?? p.focus.itemId} (${p.focus.itemId})${p.style ? `, style ${p.style}` : ''}`;
}

/**
 * The report as Markdown.
 * @param {ReturnType<typeof rankKinds>} ranked
 * @param {{ title: string, facts: string[], rows?: number }} o  `rows` per kind, the rest in the JSON
 */
export function markdown(ranked, { title, facts, rows = 40 }) {
  const out = [`# ${title}`, '', ...facts.map((f) => `- ${f}`), ''];
  if (!ranked.length) return [...out, 'No pick failed a check.', ''].join('\n');
  out.push('## Ranked', '', '| # | Failure | Weight | Picks | By mode | Heroes | Causes | What it means in game |', '|---|---|---|---|---|---|---|---|');
  ranked.forEach((k, i) => {
    const by = [...k.modes].map(([m, s]) => `${m} ${s.size}`).join(', ');
    out.push(`| ${i + 1} | \`${k.kind}\` | ${k.weight} | ${k.picks.size} | ${by} | ${k.heroes.size} | ${k.causes.size} | ${cell(KINDS[k.kind]?.means)} |`);
  });
  ranked.forEach((k, i) => {
    out.push('', `## ${i + 1}. \`${k.kind}\`: ${k.picks.size} picks, ${k.heroes.size} heroes`, '', cell(KINDS[k.kind]?.means), '');
    const causes = [...k.causes].sort((a, b) => b[1] - a[1]);
    out.push('Most common causes:', '', ...causes.slice(0, 10).map(([c, n]) => { const [p, d] = c.split('|'); return `- ${n} × ${p ? `\`${p}\` ` : ''}${d}`; }), '');
    out.push('| Hero | Pick | With | Mode | Path | Detail |', '|---|---|---|---|---|---|');
    const sorted = [...k.rows].sort((a, b) => a.pick.hero.localeCompare(b.pick.hero) || a.pick.key.localeCompare(b.pick.key) || a.mode.localeCompare(b.mode));
    for (const r of sorted.slice(0, rows)) out.push(`| ${r.pick.hero} | ${cell(pickLabel(r.pick))} | ${cell(r.pick.context ?? '')} | ${r.mode} | ${cell(r.path)} | ${cell(r.detail)} |`);
    if (sorted.length > rows) out.push('', `… and ${sorted.length - rows} more in report.json.`);
  });
  return [...out, ''].join('\n');
}

/** The report as data: every failure of every pick. */
export function json(ranked, facts) {
  return {
    facts,
    kinds: ranked.map((k) => ({
      kind: k.kind, weight: k.weight, means: KINDS[k.kind]?.means, picks: k.picks.size, heroes: [...k.heroes].sort(),
      byMode: Object.fromEntries([...k.modes].map(([m, s]) => [m, s.size])),
      causes: [...k.causes].sort((a, b) => b[1] - a[1]).map(([c, n]) => ({ path: c.split('|')[0], detail: c.split('|').slice(1).join('|'), picks: n })),
      rows: k.rows.map((r) => ({ hero: r.pick.hero, item: r.pick.focus.itemId, name: r.pick.name, style: r.pick.style, with: r.pick.context, mode: r.mode, path: r.path, detail: r.detail })),
    })),
  };
}
