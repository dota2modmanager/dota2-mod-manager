/* The frame every mini-game of the event plays in: the score, the lives, the time left, the best
 * so far, and a cover with the rules that comes back at the end. What a game does is in games.ts;
 * this runs its clock and its canvas, and hands the score back when the game is over. */
import { useEffect, useRef, useState } from 'react';
import type { Side } from '../source.ts';

/** the game's own size: H is fixed, W follows the width of the field (set on every fit) */
export let W = 640;
export const H = 360;

/** A "+2" rising off the place that scored it. */
export interface Pop { x: number; y: number; text: string; color: string; age: number }

export interface Play {
  canvas: HTMLCanvasElement;
  score: number;
  lives: number;
  /** the game has ended: nothing counts any more */
  over: boolean;
  /** seconds since it began */
  elapsed: number;
  pops: Pop[];
  /** points, shown where they were earned */
  add(n: number, x: number, y: number): void;
  /** a life lost; the last one ends the game */
  hurt(x: number, y: number): void;
  end(): void;
}

/** What a game hands the frame: how it moves, how it looks, and what a press or a move of the pointer does (canvas coordinates). */
export interface Run {
  update(dt: number): void;
  draw(ctx: CanvasRenderingContext2D): void;
  down?(x: number, y: number): void;
  move?(x: number, y: number): void;
}

export interface Game {
  id: string;
  icon: string;
  title(): string;
  rules(): string;
  seconds: number;
  /** 0 for a game with no lives */
  lives: number;
  /** the side that plays it; null for everybody */
  side: Side | null;
  start(play: Play): Run;
}

const POP_SECONDS = 0.9;

/** The theme's colours as the games paint them; read from the page when a game starts, so every theme gets its own. */
export const palette = {
  field0: '#211f26', field1: '#141218', board0: '#2b2930', board1: '#1d1b20',
  line: '#79747e', ink: '#e6e0e9', primary: '#d0bcff', deep: '#2b2930', snow: '#e6e0e9',
};

type Rgb = [number, number, number];
function parse(c: string): Rgb | null {
  const t = c.trim();
  let m = /^#([0-9a-f]{3}|[0-9a-f]{6})$/i.exec(t);
  if (m) {
    const h = m[1].length === 3 ? [...m[1]].map((x) => x + x).join('') : m[1];
    return [parseInt(h.slice(0, 2), 16), parseInt(h.slice(2, 4), 16), parseInt(h.slice(4, 6), 16)];
  }
  m = /^rgba?\(\s*(\d+)[ ,]+(\d+)[ ,]+(\d+)/i.exec(t);
  return m ? [+m[1], +m[2], +m[3]] : null;
}
/** a over b, t of a, as an rgb() string */
export function mix(a: string, b: string, t: number, alpha = 1): string {
  const x = parse(a), y = parse(b);
  if (!x || !y) return a;
  const c = x.map((v, i) => Math.round(v * t + y[i] * (1 - t)));
  return alpha < 1 ? `rgba(${c[0]}, ${c[1]}, ${c[2]}, ${alpha})` : `rgb(${c[0]}, ${c[1]}, ${c[2]})`;
}

function readPalette(el: Element): void {
  const st = getComputedStyle(el);
  const v = (name: string, fallback: string) => st.getPropertyValue(name).trim() || fallback;
  const low = v('--md-surface-low', palette.board1), box = v('--md-surface-container', palette.field0);
  const high = v('--md-surface-high', palette.board0), base = v('--md-surface', palette.field1);
  const primary = v('--md-primary', palette.primary), ink = v('--md-on-surface', palette.ink), line = v('--md-outline', palette.line);
  palette.field0 = box; palette.field1 = base;
  palette.board0 = mix(primary, high, 0.1); palette.board1 = mix(primary, low, 0.04);
  palette.line = line; palette.ink = ink; palette.primary = primary;
  palette.deep = mix(base, high, 0.55); palette.snow = mix(ink, high, 0.88);
}

/** The game fills the whole canvas: height is H logical units, width is whatever that leaves. */
interface Fit { w: number; h: number; dpr: number; s: number }
function fit(cv: HTMLCanvasElement): Fit {
  const dpr = window.devicePixelRatio || 1;
  const w = cv.clientWidth, h = cv.clientHeight;
  const pw = Math.max(1, Math.round(w * dpr)), ph = Math.max(1, Math.round(h * dpr));
  if (cv.width !== pw || cv.height !== ph) { cv.width = pw; cv.height = ph; }
  const s = h / H;
  W = w / s;
  return { w, h, dpr, s };
}

/** The field under the board: a soft gradient of the theme's surfaces. */
function paintField(ctx: CanvasRenderingContext2D, f: Fit): void {
  ctx.setTransform(f.dpr, 0, 0, f.dpr, 0, 0);
  const g = ctx.createLinearGradient(0, 0, f.w * 0.4, f.h);
  g.addColorStop(0, palette.board0);
  g.addColorStop(1, palette.board1);
  ctx.fillStyle = g;
  ctx.fillRect(0, 0, f.w, f.h);
}

function paintIdle(cv: HTMLCanvasElement): void {
  const ctx = cv.getContext('2d');
  if (!ctx) return;
  paintField(ctx, fit(cv));
}

/** The frame's own part of a tick: the "+N"s drawn over the game and aged. */
function loop(ctx: CanvasRenderingContext2D, pops: Pop[], dt: number): void {
  ctx.save();
  ctx.font = '800 20px sans-serif';
  ctx.textAlign = 'center';
  for (let i = pops.length - 1; i >= 0; i--) {
    const p = pops[i];
    p.age += dt;
    if (p.age >= POP_SECONDS) { pops.splice(i, 1); continue; }
    ctx.globalAlpha = 1 - p.age / POP_SECONDS;
    ctx.lineWidth = 3;
    ctx.strokeStyle = mix('#000000', palette.board1, 0.55);
    ctx.strokeText(p.text, p.x, p.y - p.age * 34);
    ctx.fillStyle = p.color;
    ctx.fillText(p.text, p.x, p.y - p.age * 34);
  }
  ctx.restore();
}

interface Hud { score: number; lives: number; left: number }

export function GameFrame({ game, best, onEnd, onBack }: { game: Game; best: number; onEnd: (score: number) => number; onBack?: () => void }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const stop = useRef<(() => void) | null>(null);
  const [phase, setPhase] = useState<'idle' | 'play' | 'over'>('idle');
  const [hud, setHud] = useState<Hud>({ score: 0, lives: game.lives, left: game.seconds });
  const [result, setResult] = useState<{ score: number; fresh: boolean } | null>(null);
  const [record, setRecord] = useState(best);
  const live = useRef(false);
  // leaving the screen or the game ends the run without counting it; the idle board follows the column's size
  useEffect(() => {
    const cv = canvas.current;
    if (!cv) return;
    readPalette(cv);
    const redraw = () => { if (!live.current) paintIdle(cv); };
    redraw();
    const ro = new ResizeObserver(redraw);
    ro.observe(cv);
    return () => { ro.disconnect(); stop.current?.(); };
  }, []);

  const start = () => {
    const cv = canvas.current;
    const ctx = cv?.getContext('2d');
    if (!cv || !ctx) return;
    stop.current?.();
    readPalette(cv);
    live.current = true;
    const show = (): Hud => ({ score: play.score, lives: play.lives, left: Math.max(0, Math.ceil(game.seconds - play.elapsed)) });
    const play: Play = {
      canvas: cv, score: 0, lives: game.lives, over: false, elapsed: 0, pops: [],
      add(n, x, y) {
        if (play.over) return;
        play.score += n;
        play.pops.push({ x, y, text: `+${n}`, color: '#8fe36a', age: 0 });
        setHud(show());
      },
      hurt(x, y) {
        if (play.over) return;
        play.lives -= 1;
        play.pops.push({ x, y, text: '♥−1', color: '#ff6b7a', age: 0 });
        setHud(show());
        if (play.lives <= 0) play.end();
      },
      end() {
        if (play.over) return;
        play.over = true;
        halt();
        const score = play.score;
        const kept = onEnd(score);
        setRecord(kept);
        setResult({ score, fresh: score > 0 && score >= kept });
        setHud(show());
        setPhase('over');
      },
    };
    const run = game.start(play);
    const at = (e: PointerEvent): [number, number] => {
      const r = cv.getBoundingClientRect();
      const f = fit(cv);
      return [(e.clientX - r.left) / f.s, (e.clientY - r.top) / f.s];
    };
    const onDown = (e: PointerEvent) => { if (!play.over) run.down?.(...at(e)); };
    const onMove = (e: PointerEvent) => { if (!play.over) run.move?.(...at(e)); };
    cv.addEventListener('pointerdown', onDown);
    cv.addEventListener('pointermove', onMove);
    let raf = 0;
    let last = performance.now();
    let shown = game.seconds;
    const tick = (now: number) => {
      raf = requestAnimationFrame(tick);
      // a hidden window does not tick, and the time that passed is not the game's
      if (document.hidden) { last = now; return; }
      const dt = Math.min(0.05, (now - last) / 1000);
      last = now;
      play.elapsed += dt;
      run.update(dt);
      const f = fit(cv);
      paintField(ctx, f);
      ctx.setTransform(f.dpr * f.s, 0, 0, f.dpr * f.s, 0, 0);
      run.draw(ctx);
      loop(ctx, play.pops, dt);
      const left = Math.max(0, Math.ceil(game.seconds - play.elapsed));
      if (left !== shown) { shown = left; setHud(show()); }
      if (play.elapsed >= game.seconds) play.end();
    };
    function halt() {
      cancelAnimationFrame(raf);
      cv!.removeEventListener('pointerdown', onDown);
      cv!.removeEventListener('pointermove', onMove);
      stop.current = null;
      live.current = false;
    }
    stop.current = halt;
    setResult(null);
    setHud(show());
    setPhase('play');
    raf = requestAnimationFrame(tick);
  };

  return (
    <div className="ev-card ev-game">
      <div className="ev-game-bar">
        {onBack && <button className="btn" onClick={onBack}><span className="ms">arrow_back</span>{L`Все игры`}</button>}
        <h3 className="ev-h ev-game-title"><span className="ms">{game.icon}</span>{game.title()}</h3>
        <div className="ev-game-hud">
          <span className="ev-chip ev-hud-score"><span className="ms">stars</span><b>{hud.score}</b></span>
          {game.lives > 0 && (
            <span className="ev-chip ev-hud-lives" aria-label={L`Жизни`}>
              {Array.from({ length: game.lives }, (_, i) => <span key={i} className={i < hud.lives ? 'on' : ''}>♥</span>)}
            </span>
          )}
          <span className="ev-chip ev-hud-time"><span className="ms">timer</span>{hud.left} {L`с`}</span>
          <span className="ev-chip ev-hud-best"><span className="ms">emoji_events</span>{L`Рекорд`}: <b>{record}</b></span>
        </div>
      </div>
      <div className="ev-game-stage">
        <canvas ref={canvas} className={`ev-canvas ${phase === 'play' ? 'live' : ''}`} />
        {phase !== 'play' && (
          <div className="ev-cover">
            <div className="ev-cover-card">
              <span className="ms ev-cover-icon">{game.icon}</span>
              <h4>{game.title()}</h4>
              {result ? (
                <div className="ev-result">
                  <b>{L`Счёт: ${result.score}`}</b>
                  {result.fresh && <span className="ev-record">{L`Новый рекорд!`}</span>}
                </div>
              ) : <p>{game.rules()}</p>}
              <button className="btn btn-primary" onClick={start}>{result ? L`Ещё раз` : L`Начать игру`}</button>
            </div>
          </div>
        )}
      </div>
    </div>
  );
}
