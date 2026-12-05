(() => { const out = []; for (const e of globalThis.__mmFx?.() || []) { for (const s of e.sim.all()) { const ps = s.particles; let mn = [1e9,1e9,1e9], mx = [-1e9,-1e9,-1e9];
  for (const p of ps) [p.pos.x, p.pos.y, p.pos.z].forEach((v, k) => { mn[k] = Math.min(mn[k], v); mx[k] = Math.max(mx[k], v); });
  const r = ps.length ? ps.reduce((a, p) => a + p.radius, 0) / ps.length : 0, al = ps.length ? ps.reduce((a, p) => a + (p.alpha ?? 1), 0) / ps.length : 0;
  out.push(`${(s.def._name || e.system).split('/').pop()} n=${ps.length} r=${r.toFixed(2)} a=${al.toFixed(2)} ${ps.length ? mn.map(v=>v.toFixed(0)) + '..' + mx.map(v=>v.toFixed(0)) : ''} renderers=${(s.def.m_Renderers||[]).map(x=>x._class).join(',')}`); } } return out.join('\n'); })()
