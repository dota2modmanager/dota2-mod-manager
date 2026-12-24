//! What the mini-games look like: a winter night with the game's things in front of it, as a list
//! of shapes in the field's own units. `paint` puts them on the screen at the field's scale.

use std::f32::consts::{PI, TAU};

use gpui::{linear_color_stop, linear_gradient, point, px, rgb, size, Background, Bounds, PathBuilder, Pixels, Point, Rgba, Window};

use super::*;
use crate::theme::{alpha, mix};

type P = (f32, f32);

enum Seg {
    To(P),
    Line(P),
    Curve(P, P),
    Close,
}

enum Op {
    Box { x: f32, y: f32, w: f32, h: f32, r: f32, fill: Background },
    Fill(Vec<Seg>, Background),
    Stroke(Vec<Seg>, f32, Rgba),
}

pub struct Art {
    ops: Vec<Op>,
    /// where the thing being drawn stands, how far it is turned and how it is stretched
    at: P,
    turn: f32,
    stretch: P,
}

fn down(top: Rgba, bottom: Rgba) -> Background {
    linear_gradient(180., linear_color_stop(top, 0.), linear_color_stop(bottom, 1.))
}

/// A number in 0..1 that is always the same for the same `n`.
fn fixed(n: usize) -> f32 {
    let x = (n as f32 * 12.9898 + 4.1).sin() * 43758.547;
    x - x.floor()
}

const SNOW: u32 = 0xeef4ff;
const SHADE: u32 = 0xb3c4e6;
const INK: u32 = 0x161226;

impl Art {
    fn new() -> Self {
        Art { ops: Vec::new(), at: (0., 0.), turn: 0., stretch: (1., 1.) }
    }

    fn thing(&mut self, x: f64, y: f64) -> &mut Self {
        self.at = (x as f32, y as f32);
        self.turn = 0.;
        self.stretch = (1., 1.);
        self
    }

    fn put(&self, (x, y): P) -> P {
        let (x, y) = (x * self.stretch.0, y * self.stretch.1);
        let (s, c) = self.turn.sin_cos();
        (self.at.0 + x * c - y * s, self.at.1 + x * s + y * c)
    }

    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, fill: impl Into<Background>) {
        let (cx, cy) = self.put((x + w / 2., y + h / 2.));
        let (w, h) = (w * self.stretch.0, h * self.stretch.1);
        self.ops.push(Op::Box { x: cx - w / 2., y: cy - h / 2., w, h, r, fill: fill.into() });
    }

    fn disc(&mut self, x: f32, y: f32, r: f32, fill: impl Into<Background>) {
        let (cx, cy) = self.put((x, y));
        self.ops.push(Op::Box { x: cx - r, y: cy - r, w: r * 2., h: r * 2., r, fill: fill.into() });
    }

    fn segs(&self, segs: Vec<Seg>) -> Vec<Seg> {
        segs.into_iter()
            .map(|s| match s {
                Seg::To(p) => Seg::To(self.put(p)),
                Seg::Line(p) => Seg::Line(self.put(p)),
                Seg::Curve(p, c) => Seg::Curve(self.put(p), self.put(c)),
                Seg::Close => Seg::Close,
            })
            .collect()
    }

    fn fill(&mut self, segs: Vec<Seg>, fill: impl Into<Background>) {
        let s = self.segs(segs);
        self.ops.push(Op::Fill(s, fill.into()));
    }

    fn stroke(&mut self, segs: Vec<Seg>, width: f32, col: Rgba) {
        let s = self.segs(segs);
        self.ops.push(Op::Stroke(s, width, col));
    }

    fn poly(&mut self, pts: &[P], fill: impl Into<Background>) {
        self.fill(poly(pts), fill);
    }

    fn oval(&mut self, x: f32, y: f32, rx: f32, ry: f32, fill: impl Into<Background>) {
        self.fill(oval(x, y, rx, ry), fill);
    }
}

fn poly(pts: &[P]) -> Vec<Seg> {
    let mut s: Vec<Seg> = pts.iter().enumerate().map(|(i, p)| if i == 0 { Seg::To(*p) } else { Seg::Line(*p) }).collect();
    s.push(Seg::Close);
    s
}

fn oval(x: f32, y: f32, rx: f32, ry: f32) -> Vec<Seg> {
    const N: usize = 8;
    let step = TAU / N as f32;
    let out = 1. / (step / 2.).cos();
    let on = |a: f32, k: f32| (x + a.cos() * rx * k, y + a.sin() * ry * k);
    let mut s = vec![Seg::To(on(0., 1.))];
    for i in 0..N {
        let a = i as f32 * step;
        s.push(Seg::Curve(on(a + step, 1.), on(a + step / 2., out)));
    }
    s.push(Seg::Close);
    s
}

/// Six arms with a fork on each, `r` long.
fn flake(x: f32, y: f32, r: f32, turn: f32, out: &mut Vec<Seg>) {
    for arm in 0..6 {
        let (s, c) = (turn + arm as f32 * PI / 3.).sin_cos();
        let p = |along: f32, aside: f32| (x + (along * c - aside * s) * r, y + (along * s + aside * c) * r);
        out.extend([Seg::To((x, y)), Seg::Line(p(1., 0.)), Seg::To(p(0.92, 0.3)), Seg::Line(p(0.6, 0.)), Seg::Line(p(0.92, -0.3))]);
    }
}

fn fir(x: f32, foot: f32, h: f32, green: &mut Vec<Seg>, snow: &mut Vec<Seg>) {
    for i in 0..3 {
        let top = foot - h + i as f32 * h * 0.24;
        let (half, tall) = (h * (0.17 + i as f32 * 0.075), h * 0.46);
        green.extend(poly(&[(x, top), (x + half, top + tall), (x - half, top + tall)]));
        let cap = 0.42;
        snow.extend(poly(&[(x, top), (x + half * cap, top + tall * cap), (x + half * 0.12, top + tall * 0.3), (x - half * 0.14, top + tall * 0.46), (x - half * cap, top + tall * cap)]));
    }
}

/// The night; the snow in front begins at `snow`.
fn scene(a: &mut Art, w: f32, t: f32, snow: f32, tint: Rgba) {
    let h = H as f32;
    a.thing(0., 0.);
    let night = |p: f32, c: u32| mix(tint, p, rgb(c));
    a.rect(0., 0., w, h, 0., down(night(0.10, 0x0b1030), night(0.26, 0x35467c)));
    for i in 0..34 {
        let (x, y) = (fixed(i) * w, fixed(i + 50) * h * 0.55);
        let shine = 0.35 + 0.45 * (t * (0.8 + fixed(i + 9)) + i as f32).sin().abs();
        a.disc(x, y, 0.7 + fixed(i + 99) * 0.9, alpha(rgb(SNOW), shine));
    }
    let (mx, my) = (w * 0.84, 62.);
    for (r, p) in [(74., 0.05), (52., 0.07), (37., 0.10)] {
        a.disc(mx, my, r, alpha(rgb(0xfff3cf), p));
    }
    a.disc(mx, my, 26., down(rgb(0xfffaea), rgb(0xe9dcb4)));
    for (x, y, r) in [(-9., -5., 5.), (8., 7., 6.5), (5., -12., 3.)] {
        a.disc(mx + x, my + y, r, alpha(rgb(0xc9b88a), 0.35));
    }
    // two ridges and the snow in front, each a wave of its own
    let ridge = |base: f32, swell: f32, wave: f32, at: f32| {
        let y = |x: f32| base - swell * ((x / wave + at).sin() + 0.5 * (x / wave * 2.3 + at * 2.).sin());
        let mut s = vec![Seg::To((0., h)), Seg::Line((0., y(0.)))];
        let n = (w / 24.).ceil() as usize;
        s.extend((1..=n).map(|i| Seg::Line(((i as f32 * 24.).min(w), y((i as f32 * 24.).min(w))))));
        s.extend([Seg::Line((w, h)), Seg::Close]);
        s
    };
    a.fill(ridge(snow - 90., 22., 150., 0.6), night(0.22, 0x2b3a6b));
    a.fill(ridge(snow - 52., 14., 110., 2.4), night(0.18, 0x3f5490));
    let (mut green, mut caps) = (Vec::new(), Vec::new());
    let n = (w / 74.) as usize + 1;
    for i in 0..n {
        let x = (i as f32 + 0.15 + fixed(i + 20) * 0.7) * 74.;
        fir(x, snow - 6. + fixed(i + 40) * 10., 58. + fixed(i + 70) * 56., &mut green, &mut caps);
    }
    a.fill(green, down(night(0.08, 0x1d3a4c), night(0.10, 0x142a3c)));
    a.fill(caps, alpha(rgb(SNOW), 0.85));
    a.fill(ridge(snow, 5., 90., 1.1), down(rgb(SNOW), rgb(SHADE)));
    for i in 0..30 {
        let fall = 14. + fixed(i + 11) * 22.;
        let y = (fixed(i + 31) * h + t * fall) % h;
        let x = fixed(i + 61) * w + (t * 0.7 + i as f32).sin() * 12.;
        a.disc(x, y, 1. + fixed(i + 17) * 1.3, alpha(rgb(0xffffff), 0.35));
    }
}

/// A present `w` by `h` centred on where the thing stands, with a lid, a ribbon and a bow.
fn gift(a: &mut Art, w: f32, h: f32, (wrap, ribbon): (u32, u32), p: f32) {
    let (wrap, ribbon) = (rgb(wrap), rgb(ribbon));
    let dark = |c: Rgba, k: f32| alpha(mix(rgb(INK), k, c), p);
    let (l, t) = (-w / 2., -h / 2.);
    let lid = h * 0.26;
    a.rect(l + w * 0.04, t + lid * 0.6, w * 0.92, h - lid * 0.6, w * 0.07, down(alpha(wrap, p), dark(wrap, 0.28)));
    a.rect(-w * 0.085, t + lid, w * 0.17, h - lid, 0., down(alpha(ribbon, p), dark(ribbon, 0.22)));
    a.rect(l, t, w, lid, w * 0.06, down(alpha(mix(rgb(0xffffff), 0.22, wrap), p), alpha(wrap, p)));
    a.rect(-w * 0.085, t, w * 0.17, lid, 0., alpha(ribbon, p));
    for s in [-1., 1.] {
        a.fill(
            vec![Seg::To((0., t)), Seg::Curve((s * w * 0.30, t - h * 0.20), (s * w * 0.10, t - h * 0.36)), Seg::Curve((0., t), (s * w * 0.36, t + h * 0.02)), Seg::Close],
            alpha(ribbon, p),
        );
        a.stroke(vec![Seg::To((s * w * 0.03, t - h * 0.03)), Seg::Curve((s * w * 0.21, t - h * 0.15), (s * w * 0.12, t - h * 0.16))], 1.3, dark(ribbon, 0.35));
    }
    a.disc(0., t - h * 0.02, w * 0.07, dark(ribbon, 0.12));
}

fn candy(a: &mut Art, hue: u32) {
    let c = rgb(hue);
    for s in [-1., 1.] {
        a.poly(&[(s * 7., 0.), (s * 18., -7.5), (s * 15.5, 0.), (s * 18., 7.5)], mix(rgb(0xffffff), 0.25, c));
    }
    a.disc(0., 0., 10., down(mix(rgb(0xffffff), 0.3, c), mix(rgb(INK), 0.18, c)));
    for k in 0..3 {
        let from = k as f32 * TAU / 3.;
        let on = |r: f32, by: f32| ((from + by).cos() * r, (from + by).sin() * r);
        a.stroke(vec![Seg::To((0., 0.)), Seg::Curve(on(9., 0.9), on(6., 0.))], 2.4, alpha(rgb(0xffffff), 0.85));
    }
    a.disc(-3.5, -4.5, 1.8, alpha(rgb(0xffffff), 0.8));
}

fn coal(a: &mut Art) {
    a.disc(0., 0., 17., alpha(rgb(0xff5a4a), 0.16));
    a.poly(&[(-11., -3.), (-5., -11.), (5., -10.), (12., -2.), (9., 8.), (-1., 12.), (-10., 7.)], rgb(0x231f2b));
    a.poly(&[(-5., -11.), (5., -10.), (1., -2.), (-6., -3.)], rgb(0x4d4759));
    a.poly(&[(5., -10.), (12., -2.), (5., 2.), (1., -2.)], rgb(0x38333f));
    a.stroke(vec![Seg::To((-7., 2.)), Seg::Line((-2., 5.)), Seg::Line((1., 1.))], 1.6, rgb(0xff8a4a));
    a.stroke(vec![Seg::To((4., 6.)), Seg::Line((7., 3.))], 1.6, rgb(0xff6a3a));
}

/// The sack, its foot on the thing's place; `gulp` is 1 right after a catch.
fn sack(a: &mut Art, gulp: f32) {
    a.stretch = (1. + gulp * 0.14, 1. - gulp * 0.12);
    a.oval(0., 1., 38., 5., alpha(rgb(0x4a5f94), 0.35));
    let red = down(rgb(0xe23c50), rgb(0x97182f));
    a.fill(
        vec![
            Seg::To((-28., -42.)),
            Seg::Curve((-33., -4.), (-42., -20.)),
            Seg::Curve((0., 1.), (-26., 2.)),
            Seg::Curve((33., -4.), (26., 2.)),
            Seg::Curve((28., -42.), (42., -20.)),
            Seg::Close,
        ],
        red,
    );
    let fold = alpha(rgb(0x6d0d20), 0.55);
    a.stroke(vec![Seg::To((-17., -36.)), Seg::Curve((-19., -9.), (-24., -20.))], 1.8, fold);
    a.stroke(vec![Seg::To((17., -36.)), Seg::Curve((19., -9.), (24., -20.))], 1.8, fold);
    let mut mark = Vec::new();
    flake(0., -19., 9.5, 0.26, &mut mark);
    a.stroke(mark, 1.9, alpha(rgb(SNOW), 0.92));
    a.oval(0., -43., 27., 6., rgb(0x3d0813));
    // the fur round the mouth: the far edge is behind the hole
    for i in 0..9 {
        let s = PI * (i as f32 + 0.5) / 9.;
        a.disc(s.cos() * 29., -43. + s.sin() * 6., 6., down(rgb(0xffffff), rgb(0xd3dcf0)));
    }
}

fn imp(a: &mut Art, t: f32, seed: usize) {
    for s in [-1., 1.] {
        a.poly(&[(s * 8., -17.), (s * 20., -31.), (s * 18., -11.)], down(rgb(0xffe2a6), rgb(0xd99a4c)));
        a.poly(&[(s * 18., -4.), (s * 33., -11.), (s * 20., 6.)], rgb(0x7443bd));
        a.poly(&[(s * 20., -3.), (s * 28., -8.), (s * 21., 3.)], rgb(0xe79bd0));
    }
    a.disc(0., 0., 22., down(rgb(0xb184f0), rgb(0x6a39b5)));
    let look = ((t * 1.7 + seed as f32).sin() * 2.2, 0.8);
    let shut = (t * 0.9 + seed as f32 * 1.3) % 3. < 0.12;
    for s in [-1., 1.] {
        if shut {
            a.stroke(vec![Seg::To((s * 8. - 5., -4.)), Seg::Curve((s * 8. + 5., -4.), (s * 8., -1.))], 2., rgb(INK));
        } else {
            a.disc(s * 8., -4., 6.2, rgb(0xffffff));
            a.disc(s * 8. + look.0, -4. + look.1, 3.1, rgb(INK));
            a.disc(s * 8. + look.0 - 1., -5. + look.1, 1., rgb(0xffffff));
        }
        a.stroke(vec![Seg::To((s * 3., -11.)), Seg::Line((s * 13., -14.))], 2.4, rgb(0x3f1f78));
    }
    a.fill(vec![Seg::To((-10., 6.)), Seg::Curve((10., 6.), (0., 19.)), Seg::Curve((-10., 6.), (0., 9.)), Seg::Close], rgb(0x3a0f35));
    a.poly(&[(-6., 7.), (-2., 7.6), (-4., 11.)], rgb(0xffffff));
    a.poly(&[(6., 7.), (2., 7.6), (4., 11.)], rgb(0xffffff));
    a.rect(-21., 14., 42., 9., 4.5, down(rgb(0xef4b5f), rgb(0xb32138)));
    for i in 0..3 {
        a.rect(-14. + i as f32 * 11., 14., 5., 9., 0., alpha(rgb(0xffffff), 0.85));
    }
}

fn mound(a: &mut Art) {
    a.oval(0., 20., 66., 14., alpha(rgb(0x3b4f86), 0.35));
    a.fill(
        vec![Seg::To((-60., 22.)), Seg::Curve((-22., -14.), (-54., -10.)), Seg::Curve((20., -15.), (0., -24.)), Seg::Curve((60., 22.), (52., -12.)), Seg::Curve((-60., 22.), (0., 36.)), Seg::Close],
        down(rgb(0xffffff), rgb(0xa9bce2)),
    );
    a.stroke(vec![Seg::To((-38., 10.)), Seg::Curve((-10., 12.), (-24., 4.))], 2., alpha(rgb(0x8ea5d3), 0.6));
    a.stroke(vec![Seg::To((14., 6.)), Seg::Curve((38., 11.), (28., 2.))], 2., alpha(rgb(0x8ea5d3), 0.6));
}

fn bell(a: &mut Art, t: f32) {
    let by = (t * 16.).sin() * 0.3;
    a.turn = by;
    a.disc(0., -9., 3., rgb(0xb97a12));
    a.fill(
        vec![Seg::To((-11., 8.)), Seg::Curve((-7., -3.), (-7., 4.)), Seg::Curve((0., -10.), (-7., -10.)), Seg::Curve((7., -3.), (7., -10.)), Seg::Curve((11., 8.), (7., 4.)), Seg::Close],
        down(rgb(0xffe27a), rgb(0xe09a1c)),
    );
    a.rect(-12., 6., 24., 4., 2., rgb(0xc98315));
    a.disc(0., 11., 3.2, rgb(0x8a560b));
    a.turn = 0.;
    for s in [-1., 1.] {
        a.stroke(vec![Seg::To((s * 16., -7.)), Seg::Curve((s * 16., 7.), (s * 21., 0.))], 1.8, alpha(rgb(0xffe27a), 0.8));
    }
}

fn belt(a: &mut Art, w: f32, y: f32, off: f32, way: f32, tint: Rgba) {
    a.thing(0., y as f64);
    let steel = |k: f32| mix(tint, 0.14, mix(rgb(0xffffff), k, rgb(0x20263f)));
    let mut x = 60.;
    while x < w {
        a.rect(x, 22., 9., H as f32 - 24. - y, 2., down(steel(0.12), steel(0.02)));
        x += 170.;
    }
    a.rect(0., 0., w, 26., 0., down(steel(0.16), steel(0.0)));
    a.rect(0., 0., w, 2.5, 0., steel(0.55));
    let mut arrows = Vec::new();
    let mut x = -24. + off;
    while x < w + 24. {
        arrows.extend([Seg::To((x - way * 4., 8.)), Seg::Line((x + way * 3., 13.)), Seg::Line((x - way * 4., 18.))]);
        x += 24.;
    }
    a.stroke(arrows, 2.4, alpha(tint, 0.6));
}

fn card(a: &mut Art, f: f32, dim: bool, wrap: (u32, u32), tint: Rgba) {
    let (w, h) = (CARD.0 as f32, CARD.1 as f32);
    a.stretch = ((PI * f).cos().abs().max(0.04), 1. + (PI * f).sin() * 0.05);
    let p = if dim { 0.35 } else { 1. };
    a.rect(-w / 2., -h / 2. + 4., w, h, 12., alpha(rgb(0x05060f), 0.3 * p));
    if f < 0.5 {
        a.rect(-w / 2., -h / 2., w, h, 12., alpha(rgb(0xffffff), 0.35));
        a.rect(-w / 2. + 1.5, -h / 2. + 1.5, w - 3., h - 3., 10.5, down(mix(tint, 0.62, rgb(0x2b3a78)), mix(tint, 0.32, rgb(0x18204a))));
        let mut s = Vec::new();
        flake(0., 0., 21., 0.52, &mut s);
        a.stroke(s, 2.6, alpha(rgb(0xffffff), 0.85));
        for (x, y) in [(-41., -29.), (41., -29.), (-41., 29.), (41., 29.)] {
            a.disc(x, y, 2., alpha(rgb(0xffffff), 0.45));
        }
    } else {
        a.rect(-w / 2., -h / 2., w, h, 12., down(alpha(rgb(0xffffff), p), alpha(rgb(0xd0dbf3), p)));
        a.at.1 += 6.;
        gift(a, 56., 44., wrap, p);
    }
}

fn bulb(a: &mut Art, hue: u32, on: bool) {
    let c = rgb(hue);
    if on {
        for (r, p) in [(74_f32, 0.10_f32), (54., 0.14), (38., 0.22)] {
            a.disc(0., 2., r, alpha(c, p));
        }
    }
    a.rect(-8., -36., 16., 13., 3., down(rgb(0x6d7899), rgb(0x343c59)));
    a.rect(-8., -31., 16., 2., 0., alpha(rgb(0x1a2038), 0.6));
    let (top, foot) = if on { (mix(rgb(0xffffff), 0.65, c), c) } else { (mix(rgb(0x232b50), 0.45, c), mix(rgb(0x161c38), 0.68, c)) };
    a.fill(vec![Seg::To((-8., -24.)), Seg::Curve((-20., 4.), (-20., -10.)), Seg::Curve((0., 28.), (-18., 24.)), Seg::Curve((20., 4.), (18., 24.)), Seg::Curve((8., -24.), (20., -10.)), Seg::Close], down(top, foot));
    a.stroke(vec![Seg::To((-12., 4.)), Seg::Curve((-7., -13.), (-13., -6.))], 3., alpha(rgb(0xffffff), if on { 0.9 } else { 0.4 }));
}

impl Arena {
    /// The field as it is now, back to front.
    pub fn art(&self, tint: Rgba) -> Art {
        let c = &self.core;
        let (w, t) = (c.w as f32, c.elapsed as f32);
        let mut art = Art::new();
        let a = &mut art;
        // the burrows stand on the snow, so there is more of it
        scene(a, w, t, if matches!(self.game, Game::Snowballs(_)) { 150. } else { 322. }, tint);
        match &self.game {
            Game::Catch(g) => {
                a.thing(0., 0.);
                let mut flakes = Vec::new();
                for f in g.falling.iter().filter(|f| f.kind == Fall::Flake) {
                    a.disc(f.x as f32, f.y as f32, 13., alpha(rgb(0xbfe0ff), 0.18));
                    flake(f.x as f32, f.y as f32, 10., f.y as f32 * 0.015 + f.x as f32, &mut flakes);
                }
                a.stroke(flakes, 2.2, rgb(0xffffff));
                for f in &g.falling {
                    a.thing(f.x, f.y);
                    a.turn = (f.y * 0.02 + f.x).sin() as f32 * 0.7;
                    match f.kind {
                        Fall::Candy => candy(a, f.hue),
                        Fall::Coal => coal(a),
                        Fall::Flake => {}
                    }
                }
                a.thing(g.bag, H - 12.);
                a.turn = g.lean as f32;
                sack(a, (g.gulp / GULP) as f32);
            }
            Game::Snowballs(g) => {
                for (i, (up, left)) in g.mounds.iter().enumerate() {
                    let (x, y) = mound_at(c.w, i);
                    if let Some(up) = up {
                        let out = (g.rose[i] / 0.14).min(left / 0.14).clamp(0., 1.);
                        a.thing(x, y - 26. + (1. - out) * 40.);
                        match up {
                            Up::Imp => imp(a, t, i),
                            Up::Gift => gift(a, 42., 38., WRAPS[1], 1.),
                        }
                    }
                    a.thing(x, y);
                    mound(a);
                }
                for (x, y, age) in &g.puffs {
                    let k = (age / 0.35) as f32;
                    a.thing(*x, *y);
                    for i in 0..9 {
                        let (s, co) = (i as f32 * TAU / 9. + fixed(i)).sin_cos();
                        let far = 8. + k * (26. + fixed(i + 5) * 16.);
                        a.disc(co * far, s * far, (11. - k * 7.) * (0.6 + fixed(i + 3) * 0.6), alpha(rgb(0xffffff), 1. - k));
                    }
                }
            }
            Game::Packing(g) => {
                for (i, d) in g.deck.iter().enumerate() {
                    let (x, y) = card_at(c.w, i);
                    a.thing(x + CARD.0 / 2., y + CARD.1 / 2.);
                    card(a, g.flip[i] as f32, g.done.contains(&i), WRAPS[*d], tint);
                }
            }
            Game::Steal(g) => {
                belt(a, w, LANES[0] as f32, g.belt as f32, 1., tint);
                belt(a, w, LANES[1] as f32, 24. - g.belt as f32, -1., tint);
                for l in &g.loot {
                    let s = l.size() as f32;
                    // on the belt, bow and all
                    a.thing(l.x, LANES[l.lane] - s as f64 * 0.4);
                    gift(a, s, s * 0.8, WRAPS[l.hue], 1.);
                    if l.kind == LootKind::Bell {
                        a.thing(l.x, LANES[l.lane] - s as f64 * 0.8 - 14.);
                        bell(a, t);
                    }
                }
            }
            Game::Garland(g) => {
                a.thing(0., 0.);
                let at = |i: usize| {
                    let (x, y) = bulb_at(c.w, i);
                    (x as f32, y as f32 - 36.)
                };
                let mut wire = vec![Seg::To((0., 92.))];
                let mut from = (0_f32, 92_f32);
                for i in 0..=BULBS.len() {
                    let to = if i < BULBS.len() { at(i) } else { (w, 92.) };
                    wire.push(Seg::Curve(to, ((from.0 + to.0) / 2., from.1.max(to.1) + 26.)));
                    from = to;
                }
                a.stroke(wire, 3.5, mix(tint, 0.35, rgb(0x8794bf)));
                for (i, &hue) in BULBS.iter().enumerate() {
                    let (x, y) = bulb_at(c.w, i);
                    a.thing(x, y);
                    bulb(a, hue, g.lit == Some(i));
                }
                let n = g.seq.len() as f32;
                a.thing(c.w / 2., H - 34.);
                a.rect(-n * 9. - 8., -12., n * 18. + 16., 24., 12., alpha(rgb(0x0c1230), 0.8));
                for i in 0..g.seq.len() {
                    let got = g.phase == Phase::Input && i < g.pos;
                    a.disc((i as f32 - (n - 1.) / 2.) * 18., 0., if got { 6. } else { 4.5 }, if got { rgb(0x8fe36a) } else { alpha(rgb(0xffffff), 0.4) });
                }
            }
        }
        a.thing(0., 0.);
        for s in &c.sparks {
            let k = (s.age / SPARK) as f32;
            a.disc(s.x as f32, s.y as f32, 3.6 * (1. - k) + 0.6, alpha(rgb(if s.good { 0xffe58a } else { 0xff5a5a }), 1. - k * k));
        }
        if c.hit > 0. {
            a.rect(0., 0., w, H as f32, 0., alpha(rgb(0xff2a3c), (c.hit / HIT) as f32 * 0.22));
        }
        art
    }
}

impl Art {
    /// On the screen, `k` pixels to a unit, from the field's corner. A picture is cut square, so its
    /// corners (the lower two as well, if `whole`) are painted over to `round` in the colour `around`.
    pub fn paint(self, bounds: Bounds<Pixels>, k: f32, round: f32, whole: bool, around: Rgba, window: &mut Window) {
        let (ox, oy) = (f32::from(bounds.origin.x), f32::from(bounds.origin.y));
        let at = |(x, y): P| -> Point<Pixels> { point(px(ox + x * k), px(oy + y * k)) };
        let line = |mut b: PathBuilder, segs: Vec<Seg>| {
            for s in segs {
                match s {
                    Seg::To(p) => b.move_to(at(p)),
                    Seg::Line(p) => b.line_to(at(p)),
                    Seg::Curve(p, c) => b.curve_to(at(p), at(c)),
                    Seg::Close => b.close(),
                }
            }
            b.build().ok()
        };
        for op in self.ops {
            match op {
                Op::Box { x, y, w, h, r, fill } => {
                    window.paint_quad(gpui::fill(Bounds::new(at((x, y)), size(px(w * k), px(h * k))), fill).corner_radii(px(r * k)));
                }
                Op::Fill(segs, fill) => {
                    if let Some(p) = line(PathBuilder::fill(), segs) {
                        window.paint_path(p, fill);
                    }
                }
                Op::Stroke(segs, width, col) => {
                    if let Some(p) = line(PathBuilder::stroke(px(width * k)), segs) {
                        window.paint_path(p, col);
                    }
                }
            }
        }
        let (l, t, r, b) = (ox, oy, ox + f32::from(bounds.size.width), oy + f32::from(bounds.size.height));
        for (x, y, dx, dy) in [(l, t, 1., 1.), (r, t, -1., 1.), (l, b, 1., -1.), (r, b, -1., -1.)] {
            if dy < 0. && !whole {
                continue;
            }
            // a pixel past the edge, so no thread of the picture is left along it
            let (x, y) = (x - dx, y - dy);
            let far = round + 1.;
            let bend = far * 0.4477;
            let mut c = PathBuilder::fill();
            c.move_to(point(px(x), px(y)));
            c.line_to(point(px(x + dx * far), px(y)));
            c.cubic_bezier_to(point(px(x), px(y + dy * far)), point(px(x + dx * bend), px(y)), point(px(x), px(y + dy * bend)));
            c.close();
            if let Ok(c) = c.build() {
                window.paint_path(c, around);
            }
        }
    }
}
