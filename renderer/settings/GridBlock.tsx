/* Hero grids in the Workshop (crates/mm-core/src/game/hero_grid.rs, issue #428): a switch per grid,
 * on when the grid is in the account's file. A switch writes at once, so the state is always the
 * file's. The numbers are OpenDota's, and the line under the switches says from when. */
import { useEffect, useState } from 'react';
import { toast } from '../ui/toast.ts';
import { Toggle } from './Toggle.tsx';
import { Row } from './parts.tsx';
import type { GridKind, GridState } from '../api/app.ts';

const KINDS: Array<{ kind: GridKind; label: () => string }> = [
  { kind: 'winrate', label: () => L`По проценту побед` },
  { kind: 'attribute', label: () => L`По атрибутам, лучшие первыми` },
  { kind: 'popular', label: () => L`Чаще всего берут` },
];

export function GridRows({ initial, onChange }: { initial?: GridState | null; onChange?: (st: GridState) => void } = {}) {
  const [st, setSt] = useState<GridState | null>(initial ?? null);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    if (initial !== undefined) return;
    void window.api.grids.state().then(setSt).catch(() => setSt(null));
  }, [initial]);
  if (!st) return null;

  const flip = async (kind: GridKind) => {
    if (busy) return;
    const next = st.kinds.includes(kind) ? st.kinds.filter((k) => k !== kind) : [...st.kinds, kind];
    setBusy(true);
    try {
      const r = next.length ? await window.api.grids.apply(next) : await window.api.grids.remove();
      if (r.error) toast(r.error, 'error', 7000);
      else {
        const updated = await window.api.grids.state();
        setSt(updated);
        onChange?.(updated);
      }
    } finally {
      setBusy(false);
    }
  };

  const flipAll = async () => {
    if (busy) return;
    setBusy(true);
    try {
      const r = await window.api.grids.setAll(!st.all);
      if (r.error) toast(r.error, 'error', 7000);
      const updated = await window.api.grids.state();
      setSt(updated);
      onChange?.(updated);
    } finally {
      setBusy(false);
    }
  };

  const date = st.statsAt ? new Date(st.statsAt).toLocaleDateString(window.i18nLocale()) : null;
  return (
    <>
      <Row id="gridBlock" label={L`Сетки героев`}
        hint={<>
          {st.account
            ? L`Сетки появятся в выборе героя рядом с твоими, твои остаются как были. Цифры берутся с OpenDota по всем рангам за последние дни.`
            : L`Не нашёл аккаунт Steam, в который заходила Dota 2.`}
          {date && ` ${L`Цифры от ${date}.`}`}
        </>} />
      {KINDS.map(({ kind, label }) => (
        <Row sub key={kind} label={label()}>
          <Toggle id={`grid-${kind}`} on={st.kinds.includes(kind)} label={label()} disabled={busy || !st.account} onClick={() => { void flip(kind); }} />
        </Row>
      ))}
      <Row sub label={L`Записать во все аккаунты`}
        hint={L`Для тех, кто переключает аккаунты Steam: сетки попадут в каждый аккаунт на этом компьютере, где запускали Dota 2 (сейчас таких ${st.accounts}). Выключишь — останутся только в текущем.`}>
        <Toggle id="grid-all" on={st.all} label={L`Записать во все аккаунты`} disabled={busy || st.accounts === 0} onClick={() => { void flipAll(); }} />
      </Row>
    </>
  );
}
