/* The item builder's hero drawn by Dota's own shaders (src/render3d-host.ts, src/page/render3d-gl.js),
 * in place of Preview3d. It is on unless the player turns it off with the Vulkan button over the stage
 * (HeroPreview.tsx), which puts Preview3d back when this one fails (`onFailed`). It has no particles
 * or gem colours yet. */
import { useEffect, useRef, useState, type ReactNode } from 'react';
import type { PreviewSlot } from '../../api/preview3d.ts';
import type { OpenHero } from '../../api/render3d.ts';
import { gameView, type GameView } from './game-view.ts';
import { HomeButton, MotionPicker, MoveHints } from './stage-tools.tsx';

type Status = { kind: 'loading' } | { kind: 'shown'; missing: string[] } | { kind: 'failed'; text: string };
const textOf = (error: unknown) => String((error as Error)?.message || error);

export function GamePreview({ hero, slots, sig, onSettled, onFailed, tools }: {
  hero: string; slots: PreviewSlot[]; sig: string; onSettled?: (result: { sig: string; ok: boolean }) => void;
  /** Dota's shaders could not draw the hero: the error */
  onFailed?: (text: string) => void; tools?: ReactNode;
}) {
  const host = useRef<HTMLDivElement>(null);
  const view = useRef<GameView | null>(null);
  const shownHero = useRef('');
  const wanted = useRef('');
  const [status, setStatus] = useState<Status>({ kind: 'loading' });
  const [motions, setMotions] = useState<OpenHero['motions']>([]);
  const [motion, setMotion] = useState('');
  // the frame loop's errors reach the latest onFailed, not the one of the first draw
  const failed = useRef(onFailed);
  failed.current = onFailed;

  const play = (list: OpenHero['motions'], name: string) => {
    wanted.current = name;
    setMotion(name);
    const found = list.find((m) => m.name === name);
    view.current?.play(name, found?.length ?? 0, found?.once ? () => { wanted.current = ''; setMotion(''); } : undefined);
  };

  useEffect(() => {
    const made = gameView(host.current!, L`Герой в 3D`, (error) => { setStatus({ kind: 'failed', text: textOf(error) }); failed.current?.(textOf(error)); });
    view.current = made;
    return () => { made.dispose(); view.current = null; };
  }, []);

  useEffect(() => {
    // an object, so a check after an await reads what the cleanup set since
    const life = { gone: false };
    setStatus((current) => (current.kind === 'shown' ? current : { kind: 'loading' }));
    window.api.render3d.open(hero, slots).then((opened) => {
      if (life.gone) { if (opened.ok) void window.api.render3d.close(opened.id); return; }
      if (!opened.ok) throw new Error(opened.error);
      view.current?.show(opened, shownHero.current === hero);
      shownHero.current = hero;
      setMotions(opened.motions);
      // an item that swaps the body takes the clips of the old one with it
      if (wanted.current && !opened.motions.some((m) => m.name === wanted.current)) play(opened.motions, '');
      setStatus({ kind: 'shown', missing: opened.missing });
      onSettled?.({ sig, ok: opened.missing.length === 0 });
    }).catch((error) => {
      if (life.gone) return;
      setStatus({ kind: 'failed', text: textOf(error) });
      onSettled?.({ sig, ok: false });
      onFailed?.(textOf(error));
    });
    return () => { life.gone = true; };
    // the slots are what `sig` says; a new array each draw is not a new look
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [hero, sig]);

  const shown = status.kind === 'shown';
  return (
    <div className="preview3d preview3d-studio" id="preview3d" data-status={status.kind} data-renderer="game">
      <div className="preview3d-stage" ref={host} />
      <div className="preview3d-tools">
        {shown && <MotionPicker motions={motions} value={motion} onPick={(name) => play(motions, name)} />}
        {shown && <HomeButton onClick={() => view.current?.resetView()} />}
        {tools}
      </div>
      {status.kind === 'loading' && <div className="preview3d-note"><span className="ms">progress_activity</span>{L`Читаю героя и шейдеры из игры…`}</div>}
      {status.kind === 'failed' && (
        <div className="preview3d-note"><span className="ms">error</span><span>{L`Шейдеры игры не нарисовали героя. Выключи Vulkan, и покажется обычный вид.`}</span><small>{status.text}</small></div>
      )}
      {status.kind === 'shown' && status.missing.length > 0 && (
        <div className="preview3d-missing" title={status.missing.join(', ')}>{L`Без модели: ${status.missing.length}`}</div>
      )}
      {shown && <MoveHints />}
    </div>
  );
}
