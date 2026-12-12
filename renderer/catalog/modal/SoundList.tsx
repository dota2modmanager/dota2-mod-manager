/* A sound mod's sounds, heard in its window before it goes in (sounds.ts decides, the list comes
 * from crates/mm-core/src/catalog/mod_sounds.rs). Nothing is downloaded until the player asks,
 * since a music pack is tens of MB, and a sound is fetched and played only when its row is
 * clicked. One sound plays at a time; closing the window stops it. */
import { useEffect, useRef, useState } from 'react';
import type { ModSoundListed } from '../../api/content.ts';
import { clock, soundLabel } from './sounds.ts';

type List =
  | { kind: 'idle' }
  | { kind: 'wait' }
  | { kind: 'failed'; text: string }
  | { kind: 'shown'; sounds: ModSoundListed[] };

type Row = { state: 'loading' | 'ready' | 'silent' | 'failed'; seconds?: number; text?: string };

export function SoundList({ category, file }: { category: string; file: string }) {
  const [list, setList] = useState<List>({ kind: 'idle' });
  const [rows, setRows] = useState<Record<string, Row>>({});
  const [playing, setPlaying] = useState<string | null>(null);
  const audio = useRef<HTMLAudioElement | null>(null);
  const urls = useRef(new Map<string, string>());
  // the last row clicked: a sound that arrives after another was clicked is not played over it
  const asked = useRef<string | null>(null);
  const key = `${category}|${file}`;
  // the mod this list is of now: an answer for a mod the window has left (or a window that closed)
  // is dropped, not shown under the next one
  const current = useRef<string | null>(key);

  useEffect(() => {
    current.current = key;
    setList({ kind: 'idle' });
    setRows({});
    setPlaying(null);
    const made = urls.current;
    return () => {
      current.current = null;
      asked.current = null;
      audio.current?.pause();
      for (const u of made.values()) URL.revokeObjectURL(u);
      made.clear();
    };
  }, [key]);

  const setRow = (path: string, row: Row) => setRows((r) => ({ ...r, [path]: row }));

  const load = async () => {
    const of = key;
    setList({ kind: 'wait' });
    try {
      const r = await window.api.catalog.modSounds(category, file);
      if (current.current !== of) return;
      setList('error' in r ? { kind: 'failed', text: r.error } : { kind: 'shown', sounds: r.sounds });
    } catch (err) {
      if (current.current !== of) return;
      setList({ kind: 'failed', text: String((err as Error)?.message || err) });
    }
  };

  const stop = () => {
    asked.current = null;
    audio.current?.pause();
    setPlaying(null);
  };

  const play = async (path: string) => {
    if (playing === path) { stop(); return; }
    stop();
    asked.current = path;
    let url = urls.current.get(path);
    if (!url) {
      const of = key;
      setRow(path, { state: 'loading' });
      try {
        const r = await window.api.catalog.modSound(category, file, path);
        if (current.current !== of) return;
        if ('error' in r) {
          setRow(path, { state: 'failed', text: r.error === 'ADPCM' ? L`этот формат звука здесь не проигрывается` : r.error });
          return;
        }
        if (r.silent) { setRow(path, { state: 'silent', seconds: r.seconds }); return; }
        url = URL.createObjectURL(new Blob([r.bytes as Uint8Array<ArrayBuffer>], { type: r.mime }));
        urls.current.set(path, url);
        setRow(path, { state: 'ready', seconds: r.seconds });
      } catch (err) {
        if (current.current === of) setRow(path, { state: 'failed', text: String((err as Error)?.message || err) });
        return;
      }
    }
    if (asked.current !== path) return;
    const a = (audio.current ??= new Audio());
    a.onended = () => setPlaying((p) => (p === path ? null : p));
    a.src = url;
    setPlaying(path);
    a.play().catch(() => setPlaying((p) => (p === path ? null : p)));
  };

  if (list.kind === 'idle') {
    return (
      <div className="mod-sounds" id="modSounds" data-state="idle">
        <button className="btn btn-sm" id="modSoundsBtn" onClick={() => void load()}>
          <span className="ms">volume_up</span>{L`Послушать звуки мода`}
        </button>
      </div>
    );
  }
  if (list.kind === 'wait') {
    return (
      <div className="mod-sounds" id="modSounds" data-state="loading">
        <div className="modal-note mod-sounds-note"><span className="spinner" />{L`Скачиваю мод, чтобы достать из него звуки…`}</div>
      </div>
    );
  }
  if (list.kind === 'failed') {
    return (
      <div className="mod-sounds" id="modSounds" data-state="failed">
        <div className="modal-note warn mod-sounds-note">
          <span>{L`Не удалось достать звуки: ${list.text}`}</span>
          <button className="btn btn-sm" onClick={() => void load()}>{L`Ещё раз`}</button>
        </div>
      </div>
    );
  }
  const fromGame = list.sounds.some((s) => s.game);
  return (
    <div className="mod-sounds" id="modSounds" data-state="shown">
      <div className="mod-sounds-head">
        <span className="ms">graphic_eq</span>
        <span>{fromGame ? L`Звуки игры, которые включает мод` : L`Звуки мода`}</span>
        <span className="mod-sounds-count">{list.sounds.length}</span>
      </div>
      {list.sounds.length === 0
        ? <div className="modal-note">{L`Своих звуков в моде нет, а звуков игры, на которые он ссылается, нет в папке игры.`}</div>
        : (
          <div className="pack-list mod-sounds-list">
            {list.sounds.map((s) => {
              const { name, folder } = soundLabel(s.path);
              const row = rows[s.path];
              const on = playing === s.path;
              const time = clock(row?.seconds);
              const note = row?.state === 'silent' ? L`тишина: мод убирает этот звук` : row?.state === 'failed' ? row.text : '';
              const icon = on ? 'stop' : row?.state === 'loading' ? 'progress_activity' : row?.state === 'silent' ? 'volume_off' : 'play_arrow';
              return (
                <div key={s.path} className={`pack-row sound-row ${on ? 'playing' : ''}`} data-sound={s.path} data-state={row?.state ?? 'idle'}>
                  <button className="sound-play" aria-pressed={on} aria-label={on ? L`Остановить` : L`Послушать`}
                    onClick={() => void play(s.path)}>
                    <span className={`ms ${row?.state === 'loading' ? 'spin' : ''}`}>{icon}</span>
                  </button>
                  <div className="pack-info">
                    <div className="pack-mod-name" title={s.path}>{name}</div>
                    <div className="pack-mod-cat">{[folder, time, note].filter(Boolean).join(' · ')}</div>
                  </div>
                </div>
              );
            })}
          </div>
        )}
    </div>
  );
}
