/* The five mini-games of the winter event, each a small canvas game run by the frame (games/frame.tsx).
 * "Catch with the sack" is everybody's; the keepers also have the snowballs and the packing, the
 * pranksters the stealing and the garland. What a game scores goes to the player's side (event/source.ts). */
import type { Side } from '../source.ts';
import { H, W, mix, palette, type Game, type Play, type Run } from './frame.tsx';

const rnd = (a: number, b: number) => a + Math.random() * (b - a);
const pick = <T,>(list: readonly T[]): T => list[Math.floor(Math.random() * list.length)];
const clamp = (v: number, lo: number, hi: number) => Math.max(lo, Math.min(hi, v));
const shuffle = <T,>(list: T[]): T[] => {
  for (let i = list.length - 1; i > 0; i--) { const j = Math.floor(Math.random() * (i + 1)); [list[i], list[j]] = [list[j], list[i]]; }
  return list;
};

/** The board every game is played on: the theme's surface with a soft tint of its accent, and a snow floor. */
function backdrop(ctx: CanvasRenderingContext2D, floor = true): void {
  const g = ctx.createLinearGradient(0, 0, 0, H);
  g.addColorStop(0, palette.board1);
  g.addColorStop(1, palette.board0);
  ctx.fillStyle = g;
  ctx.fillRect(0, 0, W, H);
  if (floor) {
    ctx.fillStyle = palette.snow;
    ctx.fillRect(0, H - 14, W, 14);
  }
}

function giftBox(ctx: CanvasRenderingContext2D, x: number, y: number, w: number, h: number, box: string, ribbon: string): void {
  ctx.fillStyle = box;
  ctx.fillRect(x - w / 2, y - h / 2, w, h);
  ctx.fillStyle = ribbon;
  ctx.fillRect(x - w * 0.09, y - h / 2, w * 0.18, h);
  ctx.fillRect(x - w / 2, y - h * 0.09, w, h * 0.18);
  ctx.beginPath();
  ctx.ellipse(x - w * 0.14, y - h / 2 - 3, w * 0.14, 5, -0.4, 0, 6.3);
  ctx.ellipse(x + w * 0.14, y - h / 2 - 3, w * 0.14, 5, 0.4, 0, 6.3);
  ctx.fill();
}

function bell(ctx: CanvasRenderingContext2D, x: number, y: number, r: number): void {
  ctx.fillStyle = '#ffd34d';
  ctx.beginPath();
  ctx.arc(x, y, r, Math.PI, 0);
  ctx.lineTo(x + r * 1.25, y + r * 0.9);
  ctx.lineTo(x - r * 1.25, y + r * 0.9);
  ctx.closePath();
  ctx.fill();
  ctx.fillStyle = '#b8860b';
  ctx.beginPath();
  ctx.arc(x, y + r * 1.05, r * 0.28, 0, 6.3);
  ctx.fill();
}

// ---- Catch with the sack ----
type Fall = { x: number; y: number; vy: number; kind: 'flake' | 'candy' | 'coal'; rot: number; hue: string };

function catching(p: Play): Run {
  let bag = W / 2;
  let wait = 0.3;
  const falling: Fall[] = [];
  return {
    move(x) { bag = clamp(x, 34, W - 34); },
    down(x) { bag = clamp(x, 34, W - 34); },
    update(dt) {
      wait -= dt;
      if (wait <= 0) {
        // the sky fills up and falls faster as the half minute goes
        wait = Math.max(0.26, 0.7 - p.elapsed * 0.015);
        const k = Math.random();
        const kind = k < 0.2 ? 'coal' : k < 0.4 ? 'candy' : 'flake';
        falling.push({ x: rnd(20, W - 20), y: -12, vy: (100 + rnd(0, 60)) * (1 + p.elapsed / 35), kind, rot: 0, hue: pick(['#f0657a', '#f2c94c', '#6fcf8a', '#b99af0']) });
      }
      for (let i = falling.length - 1; i >= 0; i--) {
        const f = falling[i];
        f.y += f.vy * dt;
        f.rot += dt * 3;
        if (f.y > H - 52 && f.y < H - 12 && Math.abs(f.x - bag) < 38) {
          if (f.kind === 'flake') p.add(1, f.x, f.y);
          else if (f.kind === 'candy') p.add(3, f.x, f.y);
          else p.hurt(f.x, f.y);
          falling.splice(i, 1);
        } else if (f.y > H + 14) falling.splice(i, 1);
      }
    },
    draw(ctx) {
      backdrop(ctx);
      for (const f of falling) {
        ctx.save();
        ctx.translate(f.x, f.y);
        ctx.rotate(f.rot);
        if (f.kind === 'flake') {
          ctx.strokeStyle = palette.snow;
          ctx.lineWidth = 2;
          ctx.lineCap = 'round';
          for (let a = 0; a < 3; a++) { ctx.rotate(Math.PI / 3); ctx.beginPath(); ctx.moveTo(0, -9); ctx.lineTo(0, 9); ctx.stroke(); }
        } else if (f.kind === 'candy') {
          ctx.fillStyle = f.hue;
          ctx.beginPath(); ctx.arc(0, 0, 8, 0, 6.3); ctx.fill();
          ctx.fillRect(-15, -4, 7, 8); ctx.fillRect(8, -4, 7, 8);
        } else {
          ctx.fillStyle = mix('#000000', palette.board0, 0.6);
          ctx.beginPath();
          ctx.moveTo(-9, 4); ctx.lineTo(-4, -9); ctx.lineTo(6, -7); ctx.lineTo(10, 3); ctx.lineTo(0, 10);
          ctx.closePath(); ctx.fill();
        }
        ctx.restore();
      }
      // the sack
      ctx.fillStyle = '#a5784a';
      ctx.beginPath();
      ctx.moveTo(bag - 30, H - 14); ctx.quadraticCurveTo(bag - 40, H - 46, bag - 18, H - 56);
      ctx.lineTo(bag + 18, H - 56); ctx.quadraticCurveTo(bag + 40, H - 46, bag + 30, H - 14);
      ctx.closePath(); ctx.fill();
      ctx.strokeStyle = '#d8283c';
      ctx.lineCap = 'round';
      ctx.lineWidth = 4;
      ctx.beginPath(); ctx.moveTo(bag - 20, H - 54); ctx.lineTo(bag + 20, H - 54); ctx.stroke();
    },
  };
}

// ---- Snowballs ----
/** the burrows, laid out across whatever width the field has */
const moundAt = (i: number) => ({ x: W / 2 + ((i % 4) - 1.5) * clamp(W * 0.23, 120, 210), y: i < 4 ? 170 : 290 });
type Mound = { up: 'imp' | 'gift' | null; life: number };

function snowballs(p: Play): Run {
  const mounds: Mound[] = Array.from({ length: 8 }, () => ({ up: null, life: 0 }));
  const puffs: { x: number; y: number; age: number }[] = [];
  let wait = 0.4;
  return {
    update(dt) {
      wait -= dt;
      if (wait <= 0) {
        wait = Math.max(0.4, 0.85 - p.elapsed * 0.012);
        const free = mounds.filter((m) => !m.up);
        if (free.length) {
          const m = pick(free);
          m.up = Math.random() < 0.72 ? 'imp' : 'gift';
          m.life = Math.max(0.7, 1.5 - p.elapsed * 0.02);
        }
      }
      for (const m of mounds) if (m.up && (m.life -= dt) <= 0) m.up = null;
      for (let i = puffs.length - 1; i >= 0; i--) if ((puffs[i].age += dt) > 0.35) puffs.splice(i, 1);
    },
    down(x, y) {
      mounds.forEach((m, i) => {
        const at = moundAt(i);
        if (!m.up || Math.hypot(x - at.x, y - (at.y - 26)) > 40) return;
        puffs.push({ x: at.x, y: at.y - 26, age: 0 });
        if (m.up === 'imp') p.add(2, at.x, at.y - 50);
        else p.hurt(at.x, at.y - 50);
        m.up = null;
      });
    },
    draw(ctx) {
      backdrop(ctx, false);
      mounds.forEach((m, i) => {
        const at = moundAt(i);
        if (m.up === 'imp') {
          // a little purple imp: horns, a stripe-scarf, wide eyes
          ctx.fillStyle = '#8e5bd8';
          ctx.beginPath(); ctx.arc(at.x, at.y - 26, 22, 0, 6.3); ctx.fill();
          ctx.beginPath(); ctx.moveTo(at.x - 16, at.y - 40); ctx.lineTo(at.x - 22, at.y - 62); ctx.lineTo(at.x - 5, at.y - 46); ctx.fill();
          ctx.beginPath(); ctx.moveTo(at.x + 16, at.y - 40); ctx.lineTo(at.x + 22, at.y - 62); ctx.lineTo(at.x + 5, at.y - 46); ctx.fill();
          ctx.fillStyle = '#ffffff';
          ctx.beginPath(); ctx.arc(at.x - 8, at.y - 30, 5, 0, 6.3); ctx.arc(at.x + 8, at.y - 30, 5, 0, 6.3); ctx.fill();
          ctx.fillStyle = '#1e1230';
          ctx.beginPath(); ctx.arc(at.x - 8, at.y - 30, 2, 0, 6.3); ctx.arc(at.x + 8, at.y - 30, 2, 0, 6.3); ctx.fill();
          for (let s = 0; s < 4; s++) { ctx.fillStyle = s % 2 ? '#ffffff' : '#d8283c'; ctx.fillRect(at.x - 22 + s * 11, at.y - 12, 11, 7); }
        } else if (m.up === 'gift') {
          giftBox(ctx, at.x, at.y - 28, 38, 34, '#2e9d63', '#ffd34d');
        }
        // the mound hides the lower half of whatever is up
        const g = ctx.createRadialGradient(at.x, at.y - 10, 4, at.x, at.y, 56);
        g.addColorStop(0, palette.snow); g.addColorStop(1, mix(palette.snow, palette.primary, 0.75));
        ctx.fillStyle = g;
        ctx.beginPath(); ctx.ellipse(at.x, at.y + 6, 56, 26, 0, 0, 6.3); ctx.fill();
      });
      for (const f of puffs) {
        ctx.fillStyle = mix(palette.snow, palette.board0, 1, 1 - f.age / 0.35);
        ctx.beginPath(); ctx.arc(f.x, f.y, 12 + f.age * 60, 0, 6.3); ctx.fill();
      }
    },
  };
}

// ---- Packing ----
const WRAPS: [string, string][] = [['#d8283c', '#ffd34d'], ['#2e9d63', '#ffffff'], ['#3b82f6', '#ffd34d'], ['#8e5bd8', '#ffffff'], ['#ff8a1f', '#2b2b33'], ['#14b8a6', '#ff5a6e']];
const CARD = { w: 110, h: 84, gap: 14 };

function packing(p: Play): Run {
  let deck: number[] = [];
  let open: number[] = [];
  const done = new Set<number>();
  let lock = 0;
  const deal = () => { deck = shuffle([0, 1, 2, 3, 4, 5, 0, 1, 2, 3, 4, 5]); open = []; done.clear(); };
  deal();
  const at = (i: number) => ({
    x: (W - (4 * CARD.w + 3 * CARD.gap)) / 2 + (i % 4) * (CARD.w + CARD.gap),
    y: (H - (3 * CARD.h + 2 * CARD.gap)) / 2 + Math.floor(i / 4) * (CARD.h + CARD.gap),
  });
  return {
    update(dt) {
      if (lock <= 0) return;
      lock -= dt;
      if (lock > 0) return;
      // a pair that does not match turns back; a finished batch is dealt again
      if (done.size === deck.length) deal(); else open = [];
    },
    down(x, y) {
      if (lock > 0) return;
      for (let i = 0; i < deck.length; i++) {
        const c = at(i);
        if (x < c.x || x > c.x + CARD.w || y < c.y || y > c.y + CARD.h || done.has(i) || open.includes(i)) continue;
        open.push(i);
        if (open.length === 2) {
          if (deck[open[0]] === deck[open[1]]) {
            done.add(open[0]); done.add(open[1]);
            p.add(5, c.x + CARD.w / 2, c.y);
            open = [];
            if (done.size === deck.length) lock = 0.5;
          } else lock = 0.6;
        }
        return;
      }
    },
    draw(ctx) {
      backdrop(ctx, false);
      deck.forEach((d, i) => {
        const c = at(i);
        const cx = c.x + CARD.w / 2, cy = c.y + CARD.h / 2;
        if (done.has(i)) {
          ctx.globalAlpha = 0.35;
          giftBox(ctx, cx, cy + 4, 60, 48, WRAPS[d][0], WRAPS[d][1]);
          ctx.globalAlpha = 1;
        } else if (open.includes(i)) {
          ctx.fillStyle = palette.snow;
          ctx.beginPath(); ctx.roundRect(c.x, c.y, CARD.w, CARD.h, 10); ctx.fill();
          giftBox(ctx, cx, cy + 4, 60, 48, WRAPS[d][0], WRAPS[d][1]);
        } else {
          ctx.fillStyle = mix(palette.primary, palette.board0, 0.28);
          ctx.beginPath(); ctx.roundRect(c.x, c.y, CARD.w, CARD.h, 10); ctx.fill();
          ctx.strokeStyle = mix(palette.primary, palette.board0, 0.6);
          ctx.lineWidth = 2;
          ctx.beginPath(); ctx.roundRect(c.x + 6, c.y + 6, CARD.w - 12, CARD.h - 12, 6); ctx.stroke();
          ctx.beginPath();
          for (let a = 0; a < 3; a++) { const r = (a * Math.PI) / 3; ctx.moveTo(cx - Math.cos(r) * 14, cy - Math.sin(r) * 14); ctx.lineTo(cx + Math.cos(r) * 14, cy + Math.sin(r) * 14); }
          ctx.stroke();
        }
      });
    },
  };
}

// ---- Stealing ----
type Loot = { x: number; lane: 0 | 1; kind: 'small' | 'big' | 'bell'; hue: [string, string] };
const LANES = [128, 248];

function stealing(p: Play): Run {
  const loot: Loot[] = [];
  let wait = 0.2;
  let belt = 0;
  const size = (l: Loot) => (l.kind === 'big' ? 64 : 42);
  return {
    update(dt) {
      const speed = (95 + p.elapsed * 3.2);
      belt = (belt + speed * dt) % 24;
      wait -= dt;
      if (wait <= 0) {
        wait = Math.max(0.5, 1.05 - p.elapsed * 0.015);
        const lane = Math.random() < 0.5 ? 0 : 1;
        const k = Math.random();
        loot.push({ x: lane === 0 ? -40 : W + 40, lane, kind: k < 0.2 ? 'bell' : k < 0.45 ? 'big' : 'small', hue: pick(WRAPS) });
      }
      for (let i = loot.length - 1; i >= 0; i--) {
        const l = loot[i];
        l.x += (l.lane === 0 ? 1 : -1) * speed * dt;
        if (l.x < -60 || l.x > W + 60) loot.splice(i, 1);
      }
    },
    down(x, y) {
      for (let i = loot.length - 1; i >= 0; i--) {
        const l = loot[i];
        const s = size(l);
        if (Math.abs(x - l.x) > s / 2 + 4 || Math.abs(y - (LANES[l.lane] - s / 2)) > s / 2 + 6) continue;
        // a gift with a bell rings, and the keepers hear it
        if (l.kind === 'bell') p.hurt(l.x, LANES[l.lane] - s);
        else p.add(l.kind === 'big' ? 4 : 2, l.x, LANES[l.lane] - s);
        loot.splice(i, 1);
        return;
      }
    },
    draw(ctx) {
      backdrop(ctx, false);
      LANES.forEach((y, lane) => {
        ctx.fillStyle = palette.deep;
        ctx.fillRect(0, y, W, 16);
        ctx.fillStyle = mix(palette.line, palette.deep, 0.5);
        const off = lane === 0 ? belt : 24 - belt;
        for (let x = -24 + off; x < W; x += 24) ctx.fillRect(x, y + 5, 12, 6);
      });
      for (const l of loot) {
        const s = size(l), y = LANES[l.lane] - s / 2;
        giftBox(ctx, l.x, y, s, s * 0.8, l.hue[0], l.hue[1]);
        if (l.kind === 'bell') bell(ctx, l.x, y - s * 0.62, 8);
      }
    },
  };
}

// ---- Garland ----
const BULBS = ['#ff5a6e', '#ffd34d', '#6fd16f', '#5cb6ff', '#c58bff'];
/** the lamps, spread across the field's width */
const bulbAt = (i: number) => ({ x: W / 2 + (i - 2) * clamp(W * 0.18, 90, 170), y: 180 + (i % 2) * 22 });

function garland(p: Play): Run {
  let seq = [Math.floor(Math.random() * 5), Math.floor(Math.random() * 5)];
  let phase: 'wait' | 'show' | 'input' = 'wait';
  let clock = 0.6;
  let pos = 0;
  let step = 0;
  let lit = -1;
  let litFor = 0;
  const flash = (i: number, s: number) => { lit = i; litFor = s; };
  return {
    update(dt) {
      if (litFor > 0 && (litFor -= dt) <= 0) lit = -1;
      if (phase === 'wait') {
        if ((clock -= dt) <= 0) { phase = 'show'; step = 0; clock = 0; }
      } else if (phase === 'show') {
        clock -= dt;
        if (clock > 0) return;
        if (step >= seq.length) { phase = 'input'; pos = 0; return; }
        flash(seq[step++], 0.45);
        clock = 0.7;
      }
    },
    down(x, y) {
      if (phase !== 'input') return;
      const i = BULBS.findIndex((_, k) => { const b = bulbAt(k); return Math.hypot(x - b.x, y - b.y) < 40; });
      if (i < 0) return;
      flash(i, 0.25);
      if (i !== seq[pos]) {
        // a wrong one costs a life, and the same row is shown again
        p.hurt(bulbAt(i).x, bulbAt(i).y - 30);
        phase = 'wait'; clock = 0.9;
        return;
      }
      if (++pos < seq.length) return;
      p.add(2 * seq.length, bulbAt(i).x, bulbAt(i).y - 30);
      seq = [...seq, Math.floor(Math.random() * 5)];
      phase = 'wait'; clock = 0.9;
    },
    draw(ctx) {
      backdrop(ctx, false);
      ctx.strokeStyle = mix(palette.line, palette.board0, 0.6);
      ctx.lineWidth = 3;
      ctx.beginPath();
      ctx.moveTo(0, 150);
      BULBS.forEach((_, k) => { const b = bulbAt(k), half = clamp(W * 0.09, 45, 85); ctx.quadraticCurveTo(b.x - half, b.y - 62, b.x, b.y - 22); });
      ctx.lineTo(W, 150);
      ctx.stroke();
      BULBS.forEach((_, i) => {
        const b = bulbAt(i);
        const on = lit === i;
        if (on) {
          const g = ctx.createRadialGradient(b.x, b.y, 4, b.x, b.y, 62);
          g.addColorStop(0, BULBS[i]); g.addColorStop(1, 'rgba(0, 0, 0, 0)');
          ctx.fillStyle = g;
          ctx.fillRect(b.x - 64, b.y - 64, 128, 128);
        }
        ctx.fillStyle = on ? BULBS[i] : mix(BULBS[i], palette.board1, 0.3);
        ctx.beginPath(); ctx.ellipse(b.x, b.y, 20, 26, 0, 0, 6.3); ctx.fill();
        ctx.fillStyle = palette.deep;
        ctx.fillRect(b.x - 7, b.y - 34, 14, 10);
      });
      // how far into the row the player is
      for (let i = 0; i < seq.length; i++) {
        ctx.fillStyle = phase === 'input' && i < pos ? '#8fe36a' : mix(palette.line, palette.board0, 0.6);
        ctx.beginPath(); ctx.arc(W / 2 - (seq.length - 1) * 9 + i * 18, H - 40, 5, 0, 6.3); ctx.fill();
      }
    },
  };
}

export const GAMES: Game[] = [
  {
    id: 'catch', icon: 'shopping_bag', seconds: 30, lives: 3, side: null, start: catching,
    title: () => L`Лови мешком`,
    rules: () => L`Двигай мышь: мешок ловит снежинки (+1) и конфеты (+3). Уголь отнимает жизнь. Тридцать секунд, три жизни.`,
  },
  {
    id: 'snowballs', icon: 'sports_baseball', seconds: 30, lives: 3, side: 'keepers', start: snowballs,
    title: () => L`Снежки`,
    rules: () => L`Из сугробов выглядывают проказники: попади в них снежком (+2). Попадёшь в подарок — потеряешь жизнь. Тридцать секунд.`,
  },
  {
    id: 'packing', icon: 'redeem', seconds: 60, lives: 0, side: 'keepers', start: packing,
    title: () => L`Упаковка`,
    rules: () => L`Открывай по два подарка и ищи одинаковые: пара даёт +5. Когда пар не осталось, выдают новую партию. Шестьдесят секунд.`,
  },
  {
    id: 'steal', icon: 'back_hand', seconds: 30, lives: 3, side: 'pranksters', start: stealing,
    title: () => L`Кража`,
    rules: () => L`Хватай подарки с лент: обычный +2, большой +4. Подарок с колокольчиком звенит и отнимает жизнь. Тридцать секунд.`,
  },
  {
    id: 'garland', icon: 'lightbulb', seconds: 60, lives: 3, side: 'pranksters', start: garland,
    title: () => L`Гирлянда`,
    rules: () => L`Запомни порядок вспышек и повтори его: круг даёт +2 за каждую лампочку, с каждым кругом ряд длиннее. Ошибка отнимает жизнь. Шестьдесят секунд.`,
  },
];

/** The games a side plays: its own and everybody's; without a side, only everybody's. */
export const gamesFor = (side: Side | null): Game[] => GAMES.filter((g) => !g.side || g.side === side);
export const gameTitle = (id: string): string => GAMES.find((g) => g.id === id)?.title() ?? id;
