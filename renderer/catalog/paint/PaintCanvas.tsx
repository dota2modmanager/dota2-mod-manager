/* Drawing on a part's texture, as the game has it: brush, eraser, pipette, undo, a picture of
 * one's own loaded over it. What is drawn goes into the texture before the paint, so the window's
 * colours, zones and material take it like the rest of the picture (crates/mm-core/src/looks/paint_art.rs).
 * The drawing is a layer of its own, saved after each stroke; the 3D hero beside shows it. */
import { useCallback, useEffect, useRef, useState, type PointerEvent as ReactPointerEvent } from 'react';

export interface PaintDrawModel {
  /** the part's key, `body@<part>` */
  key: string;
  parts: { id: string; name: string }[];
  part: string;
  /** the texture as the game has it; null while it is read */
  base: string | null;
  /** what was drawn before */
  art: string | null;
  /** colours offered beside the picker */
  colors: string[];
}

export interface PaintDrawActions {
  part: (id: string) => void;
  save: (key: string, png: string | null) => void;
  done: () => void;
}

type Tool = 'brush' | 'eraser' | 'pipette';
type Point = { x: number; y: number };

const UNDO = 20;

const load = (url: string) => new Promise<HTMLImageElement>((ok, no) => {
  const img = new Image();
  img.onload = () => ok(img);
  img.onerror = () => no(new Error('picture'));
  img.src = url;
});

function copyOf(c: HTMLCanvasElement): HTMLCanvasElement {
  const out = document.createElement('canvas');
  out.width = c.width;
  out.height = c.height;
  out.getContext('2d')!.drawImage(c, 0, 0);
  return out;
}

/** The drawing as a PNG, or null when nothing of it is left. */
function drawn(c: HTMLCanvasElement): string | null {
  const px = c.getContext('2d')!.getImageData(0, 0, c.width, c.height).data;
  for (let i = 3; i < px.length; i += 4) if (px[i]) return c.toDataURL('image/png');
  return null;
}

export function PaintCanvas({ m, actions }: { m: PaintDrawModel; actions: PaintDrawActions }) {
  const [tool, setTool] = useState<Tool>('brush');
  const [color, setColor] = useState(m.colors[0] ?? '#c40f2c');
  const [size, setSize] = useState(8);
  const [opacity, setOpacity] = useState(100);
  const [zoom, setZoom] = useState(1);
  const [dims, setDims] = useState<{ w: number; h: number } | null>(null);
  const [steps, setSteps] = useState(0);
  const canvas = useRef<HTMLCanvasElement>(null);
  const history = useRef<HTMLCanvasElement[]>([]);
  const stroke = useRef<{ before: HTMLCanvasElement; points: Point[] } | null>(null);
  const last = useRef<Point | null>(null);
  const baseImage = useRef<HTMLImageElement | null>(null);

  // a part's texture and its drawing, put on the canvas once both are read
  useEffect(() => {
    let off = false;
    setDims(null);
    history.current = [];
    last.current = null;
    setSteps(0);
    const url = m.base;
    if (!url) return undefined;
    void (async () => {
      const base = await load(url);
      const art = m.art ? await load(m.art) : null;
      const c = canvas.current;
      if (off || !c) return;
      baseImage.current = base;
      c.width = base.naturalWidth;
      c.height = base.naturalHeight;
      if (art) c.getContext('2d')!.drawImage(art, 0, 0, c.width, c.height);
      setDims({ w: c.width, h: c.height });
    })();
    return () => { off = true; };
    // the drawing changes under the hand: only another part or texture reloads it
  }, [m.key, m.base]);

  const save = useCallback(() => {
    const c = canvas.current;
    if (c) actions.save(m.key, drawn(c));
  }, [actions, m.key]);

  const remember = () => {
    const c = canvas.current!;
    history.current.push(copyOf(c));
    if (history.current.length > UNDO) history.current.shift();
    setSteps(history.current.length);
  };

  const undo = useCallback(() => {
    const c = canvas.current;
    const back = history.current.pop();
    if (!c || !back) return;
    const g = c.getContext('2d')!;
    g.clearRect(0, 0, c.width, c.height);
    g.drawImage(back, 0, 0);
    setSteps(history.current.length);
    last.current = null;
    save();
  }, [save]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.code === 'KeyZ') { e.preventDefault(); undo(); }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [undo]);

  const at = (e: ReactPointerEvent): Point => {
    const c = canvas.current!;
    const r = c.getBoundingClientRect();
    return { x: ((e.clientX - r.left) / r.width) * c.width, y: ((e.clientY - r.top) / r.height) * c.height };
  };

  // the whole stroke over the picture it started on, so half-clear paint does not pile up on itself
  const paint = () => {
    const c = canvas.current!;
    const s = stroke.current!;
    const g = c.getContext('2d')!;
    g.clearRect(0, 0, c.width, c.height);
    g.drawImage(s.before, 0, 0);
    g.save();
    g.globalCompositeOperation = tool === 'eraser' ? 'destination-out' : 'source-over';
    g.globalAlpha = opacity / 100;
    g.strokeStyle = g.fillStyle = color;
    g.lineWidth = size;
    g.lineCap = g.lineJoin = 'round';
    g.beginPath();
    if (s.points.length === 1) {
      g.arc(s.points[0].x, s.points[0].y, size / 2, 0, Math.PI * 2);
      g.fill();
    } else {
      s.points.forEach((p, i) => (i ? g.lineTo(p.x, p.y) : g.moveTo(p.x, p.y)));
      g.stroke();
    }
    g.restore();
  };

  const pick = (p: Point) => {
    const one = document.createElement('canvas');
    one.width = one.height = 1;
    const g = one.getContext('2d', { willReadFrequently: true })!;
    for (const layer of [baseImage.current, canvas.current]) if (layer) g.drawImage(layer, p.x, p.y, 1, 1, 0, 0, 1, 1);
    const [r, gg, b] = g.getImageData(0, 0, 1, 1).data;
    setColor(`#${[r, gg, b].map((n) => n.toString(16).padStart(2, '0')).join('')}`);
  };

  const down = (e: ReactPointerEvent) => {
    if (!dims || e.button !== 0) return;
    const p = at(e);
    if (tool === 'pipette' || e.altKey) { pick(p); if (tool === 'pipette') setTool('brush'); return; }
    e.currentTarget.setPointerCapture(e.pointerId);
    remember();
    // Shift draws a straight line on from where the last stroke ended
    stroke.current = { before: copyOf(canvas.current!), points: e.shiftKey && last.current ? [last.current, p] : [p] };
    paint();
  };
  const move = (e: ReactPointerEvent) => {
    if (!stroke.current) return;
    stroke.current.points.push(at(e));
    paint();
  };
  const up = () => {
    const s = stroke.current;
    if (!s) return;
    last.current = s.points[s.points.length - 1];
    stroke.current = null;
    save();
  };

  const own = async (file: File | undefined) => {
    const c = canvas.current;
    if (!file || !c || !dims) return;
    const url = URL.createObjectURL(file);
    try {
      const img = await load(url);
      remember();
      const g = c.getContext('2d')!;
      g.clearRect(0, 0, c.width, c.height);
      g.drawImage(img, 0, 0, c.width, c.height);
      save();
    } catch { /* not a picture: the drawing stays */ } finally { URL.revokeObjectURL(url); }
  };

  const clear = () => {
    const c = canvas.current;
    if (!c || !dims) return;
    remember();
    c.getContext('2d')!.clearRect(0, 0, c.width, c.height);
    save();
  };

  const tools: { tool: Tool; icon: string; name: string }[] = [
    { tool: 'brush', icon: 'brush', name: L`Кисть` },
    { tool: 'eraser', icon: 'ink_eraser', name: L`Ластик` },
    { tool: 'pipette', icon: 'colorize', name: L`Пипетка` },
  ];

  return (
    <div className="paint-draw" id="paintDraw">
      <div className="paint-draw-head">
        <button className="btn btn-sm" id="paintDrawDone" onClick={actions.done}><span className="ms">arrow_back</span>{L`Готово`}</button>
        <span className="paint-editor-name">{L`Рисунок на текстуре`}</span>
      </div>
      {m.parts.length > 1 && (
        <div className="paint-model-row" role="radiogroup" aria-label={L`Часть`}>
          {m.parts.map((p) => (
            <button key={p.id} role="radio" aria-checked={m.part === p.id} className={`paint-zone ${m.part === p.id ? 'active' : ''}`} onClick={() => actions.part(p.id)}>{p.name}</button>
          ))}
        </div>
      )}
      <div className="paint-model-row">
        {tools.map((t) => (
          <button key={t.tool} className={`paint-preset ${tool === t.tool ? 'active' : ''}`} aria-pressed={tool === t.tool} data-tool={t.tool} onClick={() => setTool(t.tool)}>
            <span className="ms">{t.icon}</span>{t.name}
          </button>
        ))}
        <input type="color" className="paint-draw-color" value={color} aria-label={L`Цвет кисти`} onChange={(e) => setColor(e.target.value)} />
        {m.colors.map((hex) => (
          <button key={hex} className={`paint-ready ${color === hex ? 'active' : ''}`} style={{ background: hex }} title={hex} aria-label={hex} onClick={() => setColor(hex)} />
        ))}
        <button className="btn btn-sm btn-ghost" disabled={!steps} onClick={undo} title="Ctrl+Z"><span className="ms">undo</span>{L`Отменить`}</button>
        <button className="btn btn-sm btn-ghost" onClick={clear}><span className="ms">delete</span>{L`Стереть всё`}</button>
        <label className="btn btn-sm btn-ghost">
          <span className="ms">upload</span>{L`Своя картинка`}
          <input type="file" accept="image/png,image/jpeg,image/webp" hidden onChange={(e) => { void own(e.target.files?.[0]); e.target.value = ''; }} />
        </label>
      </div>
      <div className="paint-sliders">
        <label className="paint-slider">
          <span className="paint-slider-name">{L`Размер`}</span>
          <input type="range" min={1} max={96} value={size} onChange={(e) => setSize(Number(e.target.value))} />
          <span className="paint-slider-value">{size}</span>
        </label>
        <label className="paint-slider">
          <span className="paint-slider-name">{L`Плотность`}</span>
          <input type="range" min={5} max={100} step={5} value={opacity} onChange={(e) => setOpacity(Number(e.target.value))} />
          <span className="paint-slider-value">{opacity}%</span>
        </label>
        <label className="paint-slider">
          <span className="paint-slider-name">{L`Масштаб`}</span>
          <input type="range" min={1} max={6} step={0.5} value={zoom} onChange={(e) => setZoom(Number(e.target.value))} />
          <span className="paint-slider-value">×{zoom}</span>
        </label>
      </div>
      <div className="paint-draw-view">
        <div className="paint-draw-sheet" style={dims ? { width: `calc(min(100%, 52vh * ${dims.w / dims.h}) * ${zoom})`, aspectRatio: `${dims.w} / ${dims.h}` } : undefined}>
          {m.base && <img src={m.base} alt="" draggable={false} />}
          <canvas ref={canvas} onPointerDown={down} onPointerMove={move} onPointerUp={up} onPointerCancel={up} />
        </div>
        {!dims && <span className="ms paint-model-wait" aria-label={L`Читаю текстуры`}>progress_activity</span>}
      </div>
      <div className="text-meta">{L`Shift — прямая линия, Alt — взять цвет. Нарисованное хранится на этом компьютере; перекраска и материал накладываются и на него.`}</div>
    </div>
  );
}
