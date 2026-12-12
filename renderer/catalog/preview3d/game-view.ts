/* The canvas under the preview drawn by Dota's shaders (src-tauri/src/render3d.rs): asks for a frame
 * when the last one has come, never faster than a 60 Hz screen, and puts it on the canvas. */
import type { OpenHero } from '../../api/render3d.ts';
import { viewControls } from './camera.ts';
import { orbit } from './orbit.ts';

/** Longest side of a frame, in pixels: a larger one costs more to hand over than it shows. */
const LARGEST = 1600;
const FRAME_MS = 1000 / 61;

export interface GameView {
  /** Another hero or other clothes on the same canvas; the view stays where the player put it. */
  show(hero: OpenHero, keepView: boolean): void;
  play(clip: string, length: number, onEnd?: () => void): void;
  resetView(): void;
  dispose(): void;
}

export function gameView(host: HTMLElement, label: string, onError: (error: unknown) => void): GameView {
  const canvas = document.createElement('canvas');
  canvas.tabIndex = 0;
  canvas.setAttribute('role', 'img');
  canvas.setAttribute('aria-label', label);
  host.append(canvas);
  const draw = canvas.getContext('2d')!;
  let hero: OpenHero | null = null;
  let camera: ReturnType<typeof orbit> | null = null;
  let playing = { clip: '', seconds: 0, length: 0, onEnd: undefined as (() => void) | undefined };
  let waiting = false;
  let gone = false;
  let last = 0;
  const controls = viewControls(canvas, {
    onTilt: (dy) => camera?.tilt(dy),
    onPan: (dx, dy) => camera?.pan(dx, dy, canvas.clientHeight),
    onZoom: (dy) => camera?.zoom(dy),
    onReset: () => camera?.reset(),
  });

  const frame = async (dt: number) => {
    if (!hero || !camera || !canvas.clientWidth || !canvas.clientHeight) return;
    const turn = controls.step();
    camera.keys(controls.keys, dt);
    playing.seconds += dt;
    if (playing.onEnd && playing.seconds >= playing.length) {
      const { onEnd } = playing;
      playing = { clip: '', seconds: 0, length: 0, onEnd: undefined };
      onEnd();
    }
    const scale = Math.min(devicePixelRatio, LARGEST / Math.max(canvas.clientWidth, canvas.clientHeight));
    const width = Math.max(1, Math.round(canvas.clientWidth * scale));
    const height = Math.max(1, Math.round(canvas.clientHeight * scale));
    const pixels = await window.api.render3d.frame(hero.id, { clip: playing.clip, seconds: playing.seconds, turn, width, height, ...camera.at() });
    if (gone) return;
    if (canvas.width !== width || canvas.height !== height) { canvas.width = width; canvas.height = height; }
    draw.putImageData(new ImageData(new Uint8ClampedArray(pixels.buffer as ArrayBuffer, pixels.byteOffset, pixels.byteLength), width, height), 0, 0);
  };

  const tick = (now: number) => {
    if (gone) return;
    requestAnimationFrame(tick);
    if (waiting || now - last < FRAME_MS) return;
    const dt = Math.min(0.1, (now - last) / 1000);
    last = now;
    waiting = true;
    const asked = hero;
    frame(dt).catch((error) => {
      // a hero taken off meanwhile has no frames, and none are missed
      if (!gone && asked === hero) { hero = null; onError(error); }
    }).finally(() => { waiting = false; });
  };
  requestAnimationFrame(tick);

  const close = () => { if (hero) void window.api.render3d.close(hero.id); };
  return {
    show(next, keepView) {
      const view = keepView ? camera?.state() : undefined;
      close();
      hero = next;
      camera = orbit(next.camera);
      if (view) camera.restore(view);
      else controls.reset();
    },
    play(clip, length, onEnd) { playing = { clip, seconds: 0, length, onEnd }; },
    resetView: () => controls.reset(),
    dispose() { gone = true; close(); controls.dispose(); canvas.remove(); },
  };
}
