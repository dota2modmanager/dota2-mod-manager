//! The five mini-games of the event, as pure steps (renderer/event/games/games.ts, frame.tsx). The
//! web window paints them on a canvas; here each game says what is where as a list of sprites, which
//! event.rs lays out as absolute boxes in a field. The field is H units tall and `w` wide; the
//! numbers (speeds, waits, sizes, points) are games.ts's. Time comes in as `dt` seconds.

use super::event_model::Side;

/// frame.tsx: the field's height in logical units; its width is whatever the window gives.
pub const H: f64 = 360.;
const POP_SECONDS: f64 = 0.9;

/// games.ts GAMES
pub struct Info {
    pub id: &'static str,
    pub icon: &'static str,
    pub side: Option<Side>,
    pub seconds: f64,
    pub lives: i64,
}

pub const INFOS: [Info; 5] = [
    Info { id: "catch", icon: "shopping_bag", side: None, seconds: 30., lives: 3 },
    Info { id: "snowballs", icon: "sports_baseball", side: Some(Side::Keepers), seconds: 30., lives: 3 },
    Info { id: "packing", icon: "redeem", side: Some(Side::Keepers), seconds: 60., lives: 0 },
    Info { id: "steal", icon: "back_hand", side: Some(Side::Pranksters), seconds: 30., lives: 3 },
    Info { id: "garland", icon: "lightbulb", side: Some(Side::Pranksters), seconds: 60., lives: 3 },
];

pub fn info(id: &str) -> Option<&'static Info> {
    INFOS.iter().find(|g| g.id == id)
}

/// What a sprite is painted with; the screen turns it into the theme's colour.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Col {
    Hex(u32),
    Snow,
    Primary,
    Deep,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Shape {
    Rect,
    Round,
}

/// A box centred on (x, y).
#[derive(Clone, Copy, Debug)]
pub struct Sprite {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub shape: Shape,
    pub col: Col,
    pub alpha: f64,
}

fn sp(x: f64, y: f64, w: f64, h: f64, shape: Shape, col: Col, alpha: f64) -> Sprite {
    Sprite { x, y, w, h, shape, col, alpha }
}

/// games.ts giftBox: a box with a ribbon across it.
fn gift_box(out: &mut Vec<Sprite>, x: f64, y: f64, w: f64, h: f64, wrap: (u32, u32), alpha: f64) {
    out.push(sp(x, y, w, h, Shape::Rect, Col::Hex(wrap.0), alpha));
    out.push(sp(x, y, w * 0.18, h, Shape::Rect, Col::Hex(wrap.1), alpha));
    out.push(sp(x, y, w, h * 0.18, Shape::Rect, Col::Hex(wrap.1), alpha));
}

/// "+N" over the field, rising and fading.
pub struct Pop {
    pub x: f64,
    pub y: f64,
    pub text: String,
    pub good: bool,
    pub age: f64,
}

/// frame.tsx Play: what every game shares.
pub struct Core {
    pub w: f64,
    pub elapsed: f64,
    pub score: i64,
    pub lives: i64,
    pub over: bool,
    pub pops: Vec<Pop>,
    rng: u64,
}

impl Core {
    fn next(&mut self) -> f64 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng = x;
        (x >> 11) as f64 / (1u64 << 53) as f64
    }

    fn rnd(&mut self, a: f64, b: f64) -> f64 {
        a + self.next() * (b - a)
    }

    fn pick(&mut self, n: usize) -> usize {
        ((self.next() * n as f64) as usize).min(n - 1)
    }

    /// frame.tsx add
    pub fn add(&mut self, n: i64, x: f64, y: f64) {
        if self.over {
            return;
        }
        self.score += n;
        self.pops.push(Pop { x, y, text: format!("+{n}"), good: true, age: 0. });
    }

    /// frame.tsx hurt: a life lost; the last one ends the game
    pub fn hurt(&mut self, x: f64, y: f64) {
        if self.over {
            return;
        }
        self.lives -= 1;
        self.pops.push(Pop { x, y, text: "\u{2665}\u{2212}1".to_string(), good: false, age: 0. });
        if self.lives <= 0 {
            self.over = true;
        }
    }
}

const WRAPS: [(u32, u32); 6] = [(0xd8283c, 0xffd34d), (0x2e9d63, 0xffffff), (0x3b82f6, 0xffd34d), (0x8e5bd8, 0xffffff), (0xff8a1f, 0x2b2b33), (0x14b8a6, 0xff5a6e)];
const BULBS: [u32; 5] = [0xff5a6e, 0xffd34d, 0x6fd16f, 0x5cb6ff, 0xc58bff];

#[derive(Clone, Copy, PartialEq)]
enum Fall {
    Flake,
    Candy,
    Coal,
}

struct Falling {
    x: f64,
    y: f64,
    vy: f64,
    kind: Fall,
    hue: u32,
}

pub struct Catch {
    bag: f64,
    wait: f64,
    falling: Vec<Falling>,
}

#[derive(Clone, Copy, PartialEq)]
enum Up {
    Imp,
    Gift,
}

pub struct Snowballs {
    mounds: [(Option<Up>, f64); 8],
    puffs: Vec<(f64, f64, f64)>,
    wait: f64,
}

/// games.ts packing: card size and gap
const CARD: (f64, f64, f64) = (110., 84., 14.);

pub struct Packing {
    pub deck: Vec<usize>,
    pub open: Vec<usize>,
    pub done: Vec<usize>,
    lock: f64,
}

struct Loot {
    x: f64,
    lane: usize,
    kind: LootKind,
    hue: usize,
}

#[derive(Clone, Copy, PartialEq)]
enum LootKind {
    Small,
    Big,
    Bell,
}

const LANES: [f64; 2] = [128., 248.];

pub struct Steal {
    loot: Vec<Loot>,
    wait: f64,
    belt: f64,
}

#[derive(Clone, Copy, PartialEq)]
enum Phase {
    Wait,
    Show,
    Input,
}

pub struct Garland {
    seq: Vec<usize>,
    phase: Phase,
    clock: f64,
    pos: usize,
    step: usize,
    lit: Option<usize>,
    lit_for: f64,
}

pub enum Game {
    Catch(Catch),
    Snowballs(Snowballs),
    Packing(Packing),
    Steal(Steal),
    Garland(Garland),
}

pub struct Arena {
    pub core: Core,
    pub game: Game,
    pub seconds: f64,
}

fn mound_at(w: f64, i: usize) -> (f64, f64) {
    (w / 2. + ((i % 4) as f64 - 1.5) * (w * 0.23).clamp(120., 210.), if i < 4 { 170. } else { 290. })
}

fn bulb_at(w: f64, i: usize) -> (f64, f64) {
    (w / 2. + (i as f64 - 2.) * (w * 0.18).clamp(90., 170.), 180. + (i % 2) as f64 * 22.)
}

fn card_at(w: f64, i: usize) -> (f64, f64) {
    (
        (w - (4. * CARD.0 + 3. * CARD.2)) / 2. + (i % 4) as f64 * (CARD.0 + CARD.2),
        (H - (3. * CARD.1 + 2. * CARD.2)) / 2. + (i / 4) as f64 * (CARD.1 + CARD.2),
    )
}

impl Arena {
    pub fn new(id: &'static str, w: f64, seed: u64) -> Option<Arena> {
        let i = info(id)?;
        let w = w.max(80.);
        let mut core = Core { w, elapsed: 0., score: 0, lives: i.lives, over: false, pops: Vec::new(), rng: seed | 1 };
        let game = match id {
            "catch" => Game::Catch(Catch { bag: w / 2., wait: 0.3, falling: Vec::new() }),
            "snowballs" => Game::Snowballs(Snowballs { mounds: [(None, 0.); 8], puffs: Vec::new(), wait: 0.4 }),
            "packing" => {
                let mut p = Packing { deck: Vec::new(), open: Vec::new(), done: Vec::new(), lock: 0. };
                p.deal(&mut core);
                Game::Packing(p)
            }
            "steal" => Game::Steal(Steal { loot: Vec::new(), wait: 0.2, belt: 0. }),
            _ => {
                let seq = vec![core.pick(5), core.pick(5)];
                Game::Garland(Garland { seq, phase: Phase::Wait, clock: 0.6, pos: 0, step: 0, lit: None, lit_for: 0. })
            }
        };
        Some(Arena { core, game, seconds: i.seconds })
    }

    /// Seconds left, as the bar shows them.
    pub fn left(&self) -> u64 {
        (self.seconds - self.core.elapsed).max(0.).ceil() as u64
    }

    /// frame.tsx tick: the clock, the game's step, the pops aged, and the end on time.
    pub fn step(&mut self, dt: f64, w: f64) {
        if self.core.over {
            return;
        }
        let dt = dt.min(0.05);
        self.core.w = w.max(80.);
        self.core.elapsed += dt;
        let c = &mut self.core;
        match &mut self.game {
            Game::Catch(g) => g.update(dt, c),
            Game::Snowballs(g) => g.update(dt, c),
            Game::Packing(g) => g.update(dt, c),
            Game::Steal(g) => g.update(dt, c),
            Game::Garland(g) => g.update(dt, c),
        }
        c.pops.retain_mut(|p| {
            p.age += dt;
            p.age < POP_SECONDS
        });
        if c.elapsed >= self.seconds {
            c.over = true;
        }
    }

    pub fn down(&mut self, x: f64, y: f64) {
        if self.core.over {
            return;
        }
        let c = &mut self.core;
        match &mut self.game {
            Game::Catch(g) => g.bag = x.clamp(34., c.w.max(80.) - 34.),
            Game::Snowballs(g) => g.down(x, y, c),
            Game::Packing(g) => g.down(x, y, c),
            Game::Steal(g) => g.down(x, y, c),
            Game::Garland(g) => g.down(x, y, c),
        }
    }

    pub fn moved(&mut self, x: f64) {
        if let (Game::Catch(g), false) = (&mut self.game, self.core.over) {
            g.bag = x.clamp(34., self.core.w.max(80.) - 34.);
        }
    }

    /// What is where, back to front.
    pub fn sprites(&self) -> Vec<Sprite> {
        let w = self.core.w;
        let mut out = Vec::new();
        match &self.game {
            Game::Catch(g) => {
                // the snow floor
                out.push(sp(w / 2., H - 7., w, 14., Shape::Rect, Col::Snow, 1.));
                for f in &g.falling {
                    match f.kind {
                        Fall::Flake => out.push(sp(f.x, f.y, 14., 14., Shape::Round, Col::Snow, 1.)),
                        Fall::Candy => {
                            out.push(sp(f.x, f.y, 16., 16., Shape::Round, Col::Hex(f.hue), 1.));
                            out.push(sp(f.x - 11.5, f.y, 7., 8., Shape::Rect, Col::Hex(f.hue), 1.));
                            out.push(sp(f.x + 11.5, f.y, 7., 8., Shape::Rect, Col::Hex(f.hue), 1.));
                        }
                        Fall::Coal => out.push(sp(f.x, f.y, 19., 19., Shape::Round, Col::Hex(0x1d1b20), 1.)),
                    }
                }
                out.push(sp(g.bag, H - 35., 64., 42., Shape::Rect, Col::Hex(0xa5784a), 1.));
                out.push(sp(g.bag, H - 54., 40., 4., Shape::Rect, Col::Hex(0xd8283c), 1.));
            }
            Game::Snowballs(g) => {
                for (i, (up, _)) in g.mounds.iter().enumerate() {
                    let (x, y) = mound_at(w, i);
                    match up {
                        Some(Up::Imp) => {
                            out.push(sp(x, y - 26., 44., 44., Shape::Round, Col::Hex(0x8e5bd8), 1.));
                            out.push(sp(x - 8., y - 30., 10., 10., Shape::Round, Col::Hex(0xffffff), 1.));
                            out.push(sp(x + 8., y - 30., 10., 10., Shape::Round, Col::Hex(0xffffff), 1.));
                            out.push(sp(x - 8., y - 30., 4., 4., Shape::Round, Col::Hex(0x1e1230), 1.));
                            out.push(sp(x + 8., y - 30., 4., 4., Shape::Round, Col::Hex(0x1e1230), 1.));
                            for s in 0..4 {
                                out.push(sp(x - 22. + s as f64 * 11. + 5.5, y - 8.5, 11., 7., Shape::Rect, Col::Hex(if s % 2 == 1 { 0xffffff } else { 0xd8283c }), 1.));
                            }
                        }
                        Some(Up::Gift) => gift_box(&mut out, x, y - 28., 38., 34., (0x2e9d63, 0xffd34d), 1.),
                        None => {}
                    }
                    // the mound hides the lower half of whatever is up
                    out.push(sp(x, y + 6., 112., 52., Shape::Round, Col::Snow, 1.));
                }
                for (x, y, age) in &g.puffs {
                    let r = 12. + age * 60.;
                    out.push(sp(*x, *y, r * 2., r * 2., Shape::Round, Col::Snow, (1. - age / 0.35).max(0.)));
                }
            }
            Game::Packing(g) => {
                for (i, d) in g.deck.iter().enumerate() {
                    let (x, y) = card_at(w, i);
                    let (cx, cy) = (x + CARD.0 / 2., y + CARD.1 / 2.);
                    if g.done.contains(&i) {
                        gift_box(&mut out, cx, cy + 4., 60., 48., WRAPS[*d], 0.35);
                    } else if g.open.contains(&i) {
                        out.push(sp(cx, cy, CARD.0, CARD.1, Shape::Rect, Col::Snow, 1.));
                        gift_box(&mut out, cx, cy + 4., 60., 48., WRAPS[*d], 1.);
                    } else {
                        out.push(sp(cx, cy, CARD.0, CARD.1, Shape::Rect, Col::Primary, 0.35));
                        out.push(sp(cx, cy, 28., 4., Shape::Rect, Col::Primary, 0.6));
                        out.push(sp(cx, cy, 4., 28., Shape::Rect, Col::Primary, 0.6));
                    }
                }
            }
            Game::Steal(g) => {
                for (lane, y) in LANES.iter().enumerate() {
                    out.push(sp(w / 2., y + 8., w, 16., Shape::Rect, Col::Deep, 1.));
                    let off = if lane == 0 { g.belt } else { 24. - g.belt };
                    let mut x = -24. + off;
                    while x < w {
                        out.push(sp(x + 6., y + 8., 12., 6., Shape::Rect, Col::Primary, 0.3));
                        x += 24.;
                    }
                }
                for l in &g.loot {
                    let s = l.size();
                    let y = LANES[l.lane] - s / 2.;
                    gift_box(&mut out, l.x, y, s, s * 0.8, WRAPS[l.hue], 1.);
                    if l.kind == LootKind::Bell {
                        out.push(sp(l.x, y - s * 0.62, 16., 16., Shape::Round, Col::Hex(0xffd34d), 1.));
                    }
                }
            }
            Game::Garland(g) => {
                for (i, &bulb) in BULBS.iter().enumerate() {
                    let (x, y) = bulb_at(w, i);
                    let on = g.lit == Some(i);
                    if on {
                        out.push(sp(x, y, 124., 124., Shape::Round, Col::Hex(bulb), 0.25));
                    }
                    out.push(sp(x, y - 29., 14., 10., Shape::Rect, Col::Deep, 1.));
                    out.push(sp(x, y, 40., 52., Shape::Round, Col::Hex(bulb), if on { 1. } else { 0.3 }));
                }
                let n = g.seq.len();
                for i in 0..n {
                    let got = g.phase == Phase::Input && i < g.pos;
                    out.push(sp(w / 2. - (n as f64 - 1.) * 9. + i as f64 * 18., H - 40., 10., 10., Shape::Round, if got { Col::Hex(0x8fe36a) } else { Col::Primary }, if got { 1. } else { 0.4 }));
                }
            }
        }
        out
    }
}

impl Catch {
    /// games.ts catching
    fn update(&mut self, dt: f64, c: &mut Core) {
        self.wait -= dt;
        if self.wait <= 0. {
            // the sky fills up and falls faster as the half minute goes
            self.wait = (0.7 - c.elapsed * 0.015).max(0.26);
            let k = c.next();
            let kind = if k < 0.2 { Fall::Coal } else if k < 0.4 { Fall::Candy } else { Fall::Flake };
            let x = c.rnd(20., c.w - 20.);
            let vy = (100. + c.rnd(0., 60.)) * (1. + c.elapsed / 35.);
            let hue = [0xf0657a, 0xf2c94c, 0x6fcf8a, 0xb99af0][c.pick(4)];
            self.falling.push(Falling { x, y: -12., vy, kind, hue });
        }
        let bag = self.bag;
        let mut i = self.falling.len();
        while i > 0 {
            i -= 1;
            let f = &mut self.falling[i];
            f.y += f.vy * dt;
            let (x, y, kind) = (f.x, f.y, f.kind);
            if y > H - 52. && y < H - 12. && (x - bag).abs() < 38. {
                match kind {
                    Fall::Flake => c.add(1, x, y),
                    Fall::Candy => c.add(3, x, y),
                    Fall::Coal => c.hurt(x, y),
                }
                self.falling.remove(i);
            } else if y > H + 14. {
                self.falling.remove(i);
            }
        }
    }
}

impl Snowballs {
    /// games.ts snowballs update
    fn update(&mut self, dt: f64, c: &mut Core) {
        self.wait -= dt;
        if self.wait <= 0. {
            self.wait = (0.85 - c.elapsed * 0.012).max(0.4);
            let free: Vec<usize> = (0..8).filter(|i| self.mounds[*i].0.is_none()).collect();
            if !free.is_empty() {
                let i = free[c.pick(free.len())];
                let imp = c.next() < 0.72;
                self.mounds[i] = (Some(if imp { Up::Imp } else { Up::Gift }), (1.5 - c.elapsed * 0.02).max(0.7));
            }
        }
        for m in self.mounds.iter_mut() {
            if m.0.is_some() {
                m.1 -= dt;
                if m.1 <= 0. {
                    m.0 = None;
                }
            }
        }
        self.puffs.retain_mut(|p| {
            p.2 += dt;
            p.2 <= 0.35
        });
    }

    fn down(&mut self, x: f64, y: f64, c: &mut Core) {
        for i in 0..8 {
            let (mx, my) = mound_at(c.w, i);
            let Some(up) = self.mounds[i].0 else { continue };
            if (x - mx).hypot(y - (my - 26.)) > 40. {
                continue;
            }
            self.puffs.push((mx, my - 26., 0.));
            match up {
                Up::Imp => c.add(2, mx, my - 50.),
                Up::Gift => c.hurt(mx, my - 50.),
            }
            self.mounds[i].0 = None;
        }
    }
}

impl Packing {
    fn deal(&mut self, c: &mut Core) {
        let mut deck: Vec<usize> = (0..12).map(|i| i % 6).collect();
        for i in (1..deck.len()).rev() {
            let j = c.pick(i + 1);
            deck.swap(i, j);
        }
        self.deck = deck;
        self.open.clear();
        self.done.clear();
    }

    fn update(&mut self, dt: f64, c: &mut Core) {
        if self.lock <= 0. {
            return;
        }
        self.lock -= dt;
        if self.lock > 0. {
            return;
        }
        // a pair that does not match turns back; a finished batch is dealt again
        if self.done.len() == self.deck.len() {
            self.deal(c);
        } else {
            self.open.clear();
        }
    }

    fn down(&mut self, x: f64, y: f64, c: &mut Core) {
        if self.lock > 0. {
            return;
        }
        for i in 0..self.deck.len() {
            let (cx, cy) = card_at(c.w, i);
            if x < cx || x > cx + CARD.0 || y < cy || y > cy + CARD.1 || self.done.contains(&i) || self.open.contains(&i) {
                continue;
            }
            self.open.push(i);
            if self.open.len() == 2 {
                if self.deck[self.open[0]] == self.deck[self.open[1]] {
                    self.done.append(&mut self.open);
                    c.add(5, cx + CARD.0 / 2., cy);
                    if self.done.len() == self.deck.len() {
                        self.lock = 0.5;
                    }
                } else {
                    self.lock = 0.6;
                }
            }
            return;
        }
    }
}

impl Loot {
    fn size(&self) -> f64 {
        if self.kind == LootKind::Big { 64. } else { 42. }
    }
}

impl Steal {
    fn update(&mut self, dt: f64, c: &mut Core) {
        let speed = 95. + c.elapsed * 3.2;
        self.belt = (self.belt + speed * dt) % 24.;
        self.wait -= dt;
        if self.wait <= 0. {
            self.wait = (1.05 - c.elapsed * 0.015).max(0.5);
            let lane = if c.next() < 0.5 { 0 } else { 1 };
            let k = c.next();
            let kind = if k < 0.2 { LootKind::Bell } else if k < 0.45 { LootKind::Big } else { LootKind::Small };
            let hue = c.pick(WRAPS.len());
            self.loot.push(Loot { x: if lane == 0 { -40. } else { c.w + 40. }, lane, kind, hue });
        }
        let w = c.w;
        for l in self.loot.iter_mut() {
            l.x += if l.lane == 0 { 1. } else { -1. } * speed * dt;
        }
        self.loot.retain(|l| l.x >= -60. && l.x <= w + 60.);
    }

    fn down(&mut self, x: f64, y: f64, c: &mut Core) {
        for i in (0..self.loot.len()).rev() {
            let l = &self.loot[i];
            let s = l.size();
            if (x - l.x).abs() > s / 2. + 4. || (y - (LANES[l.lane] - s / 2.)).abs() > s / 2. + 6. {
                continue;
            }
            // a gift with a bell rings, and the keepers hear it
            let (lx, ly) = (l.x, LANES[l.lane] - s);
            match l.kind {
                LootKind::Bell => c.hurt(lx, ly),
                LootKind::Big => c.add(4, lx, ly),
                LootKind::Small => c.add(2, lx, ly),
            }
            self.loot.remove(i);
            return;
        }
    }
}

impl Garland {
    fn flash(&mut self, i: usize, s: f64) {
        self.lit = Some(i);
        self.lit_for = s;
    }

    fn update(&mut self, dt: f64, _c: &mut Core) {
        if self.lit_for > 0. {
            self.lit_for -= dt;
            if self.lit_for <= 0. {
                self.lit = None;
            }
        }
        match self.phase {
            Phase::Wait => {
                self.clock -= dt;
                if self.clock <= 0. {
                    self.phase = Phase::Show;
                    self.step = 0;
                    self.clock = 0.;
                }
            }
            Phase::Show => {
                self.clock -= dt;
                if self.clock > 0. {
                    return;
                }
                if self.step >= self.seq.len() {
                    self.phase = Phase::Input;
                    self.pos = 0;
                    return;
                }
                let i = self.seq[self.step];
                self.step += 1;
                self.flash(i, 0.45);
                self.clock = 0.7;
            }
            Phase::Input => {}
        }
    }

    fn down(&mut self, x: f64, y: f64, c: &mut Core) {
        if self.phase != Phase::Input {
            return;
        }
        let Some(i) = (0..BULBS.len()).find(|k| {
            let b = bulb_at(c.w, *k);
            (x - b.0).hypot(y - b.1) < 40.
        }) else {
            return;
        };
        self.flash(i, 0.25);
        let (bx, by) = bulb_at(c.w, i);
        if i != self.seq[self.pos] {
            // a wrong one costs a life, and the same row is shown again
            c.hurt(bx, by - 30.);
            self.phase = Phase::Wait;
            self.clock = 0.9;
            return;
        }
        self.pos += 1;
        if self.pos < self.seq.len() {
            return;
        }
        c.add(2 * self.seq.len() as i64, bx, by - 30.);
        let next = c.pick(5);
        self.seq.push(next);
        self.phase = Phase::Wait;
        self.clock = 0.9;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arena(id: &'static str) -> Arena {
        Arena::new(id, 1000., 5).unwrap()
    }

    #[test]
    fn every_game_has_its_time_and_lives() {
        let l: Vec<(f64, i64)> = INFOS.iter().map(|g| (g.seconds, g.lives)).collect();
        assert_eq!(l, [(30., 3), (30., 3), (60., 0), (30., 3), (60., 3)]);
        assert!(Arena::new("nope", 1000., 1).is_none());
    }

    #[test]
    fn the_clock_ends_a_game_and_a_step_is_at_most_fifty_ms() {
        let mut a = arena("catch");
        a.core.lives = 1000;
        a.step(10., 1000.);
        assert!((a.core.elapsed - 0.05).abs() < 1e-9);
        for _ in 0..700 {
            a.step(0.05, 1000.);
        }
        assert!(a.core.over);
        assert_eq!(a.left(), 0);
    }

    #[test]
    fn the_sack_catches_what_falls_into_it() {
        let mut a = arena("catch");
        let Game::Catch(g) = &mut a.game else { panic!() };
        g.wait = 99.;
        g.bag = 500.;
        g.falling.push(Falling { x: 520., y: H - 40., vy: 1., kind: Fall::Candy, hue: 0 });
        g.falling.push(Falling { x: 100., y: H - 40., vy: 1., kind: Fall::Flake, hue: 0 });
        g.falling.push(Falling { x: 510., y: H - 40., vy: 1., kind: Fall::Coal, hue: 0 });
        a.step(0.01, 1000.);
        assert_eq!(a.core.score, 3);
        assert_eq!(a.core.lives, 2);
        let Game::Catch(g) = &a.game else { panic!() };
        // the flake beside the sack stays in the air
        assert_eq!(g.falling.len(), 1);
        a.moved(5.);
        let Game::Catch(g) = &a.game else { panic!() };
        assert_eq!(g.bag, 34.);
    }

    #[test]
    fn the_last_life_ends_the_game_and_nothing_counts_after() {
        let mut a = arena("steal");
        for _ in 0..3 {
            a.core.hurt(0., 0.);
        }
        assert!(a.core.over);
        a.core.add(5, 0., 0.);
        assert_eq!((a.core.score, a.core.lives), (0, 0));
    }

    #[test]
    fn a_snowball_hits_an_imp_for_two_and_a_gift_costs_a_life() {
        let mut a = arena("snowballs");
        let Game::Snowballs(g) = &mut a.game else { panic!() };
        g.mounds[0].0 = Some(Up::Imp);
        g.mounds[0].1 = 5.;
        g.mounds[5].0 = Some(Up::Gift);
        g.mounds[5].1 = 5.;
        let (x0, y0) = mound_at(1000., 0);
        let (x5, y5) = mound_at(1000., 5);
        a.down(x0, y0 - 26.);
        assert_eq!(a.core.score, 2);
        a.down(x5 + 39., y5 - 26.);
        assert_eq!(a.core.lives, 2);
        let Game::Snowballs(g) = &mut a.game else { panic!() };
        g.mounds[6].0 = Some(Up::Gift);
        g.mounds[6].1 = 5.;
        let (x6, y6) = mound_at(1000., 6);
        a.down(x6 + 41., y6 - 26.);
        assert_eq!(a.core.lives, 2, "a miss beside the burrow does nothing");
    }

    #[test]
    fn a_pair_of_gifts_gives_five_and_a_miss_turns_back_after_the_lock() {
        let mut a = arena("packing");
        let w = 1000.;
        let at = |i: usize| {
            let (x, y) = card_at(w, i);
            (x + 5., y + 5.)
        };
        let Game::Packing(g) = &a.game else { panic!() };
        let first = 0;
        let mate = (1..12).find(|i| g.deck[*i] == g.deck[first]).unwrap();
        let other = (1..12).find(|i| g.deck[*i] != g.deck[first]).unwrap();
        let (x, y) = at(first);
        a.down(x, y);
        a.down(x, y);
        let Game::Packing(g) = &a.game else { panic!() };
        assert_eq!(g.open, [0], "the same gift twice is nothing");
        let (x, y) = at(other);
        a.down(x, y);
        let Game::Packing(g) = &a.game else { panic!() };
        assert_eq!((g.open.len(), g.lock), (2, 0.6));
        a.step(0.05, w);
        let (x, y) = at(mate);
        a.down(x, y);
        let Game::Packing(g) = &a.game else { panic!() };
        assert_eq!(g.open.len(), 2, "a click during the lock is ignored");
        for _ in 0..13 {
            a.step(0.05, w);
        }
        let Game::Packing(g) = &a.game else { panic!() };
        assert!(g.open.is_empty());
        let (x, y) = at(first);
        a.down(x, y);
        let (x, y) = at(mate);
        a.down(x, y);
        assert_eq!(a.core.score, 5);
    }

    #[test]
    fn a_gift_on_the_belt_is_taken_and_a_bell_costs_a_life() {
        let mut a = arena("steal");
        let Game::Steal(g) = &mut a.game else { panic!() };
        g.wait = 99.;
        g.loot.push(Loot { x: 300., lane: 0, kind: LootKind::Big, hue: 0 });
        g.loot.push(Loot { x: 600., lane: 1, kind: LootKind::Bell, hue: 0 });
        a.down(300., LANES[0] - 32.);
        assert_eq!(a.core.score, 4);
        a.down(600., LANES[1] - 21.);
        assert_eq!((a.core.score, a.core.lives), (4, 2));
    }

    #[test]
    fn the_garland_shows_a_row_then_takes_it_back_and_grows() {
        let mut a = arena("garland");
        let Game::Garland(g) = &mut a.game else { panic!() };
        g.seq = vec![0, 3];
        for _ in 0..80 {
            a.step(0.05, 1000.);
        }
        let Game::Garland(g) = &a.game else { panic!() };
        assert!(g.phase == Phase::Input);
        let (b0, b3) = (bulb_at(1000., 0), bulb_at(1000., 3));
        a.down(b0.0, b0.1);
        a.down(b3.0, b3.1);
        assert_eq!(a.core.score, 4);
        let Game::Garland(g) = &a.game else { panic!() };
        assert_eq!(g.seq.len(), 3);
        assert!(g.phase == Phase::Wait);
    }

    #[test]
    fn a_side_plays_its_own_games_and_everybodys() {
        let ids = |s: Option<Side>| INFOS.iter().filter(|g| g.side.is_none() || g.side == s).map(|g| g.id).collect::<Vec<_>>();
        assert_eq!(ids(None), ["catch"]);
        assert_eq!(ids(Some(Side::Keepers)), ["catch", "snowballs", "packing"]);
    }

    #[test]
    fn a_narrow_field_never_panics_on_pointer_input() {
        let mut a = Arena::new("catch", 10., 1).unwrap();
        a.step(0.016, 10.);
        a.down(5., 100.);
        a.moved(5.);
    }
}
