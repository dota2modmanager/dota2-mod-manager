//! The cards a system's particles are drawn as: what a renderer of the file says, in the terms of the
//! game's `spritecard` shader. A sprite is one card, a trail one along its way, a rope one between two
//! neighbours.
//!
//! The shader's file does not name its constants. Where each lies was read off the game's own frames
//! and its Vulkan code on 2026-12-14; README.md has the table.

use serde_json::Value;

use super::layer::{layers, put, Layer};
use super::math::{hash, lerp, part, saturate, v3, V3};
use super::sheet::{Sheet, WIDTH};
use super::state::{Particle, Scope, VisKey, GAME_STEP};
use super::value::{Def, Number, Strength, Vector};

/// How a card goes over what is behind it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Over {
    /// The colour by its alpha; the number is how much of what is behind the alpha hides.
    Alpha(f32),
    /// Twice the product: grey leaves what is behind as it is.
    Modulate,
    /// The brighter of the two, colour by colour.
    Lighten,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    /// With the shader's number for the way it faces.
    Sprite(i64),
    Trail(i64),
    Rope(i64),
}

/// What the age of a particle means to the frames of its sheet.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Pace {
    Seconds,
    Life,
    /// So many frames a second.
    Frames,
    /// The particle names its frame.
    Named,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Tint {
    Times,
    Twice,
    Add,
    Least,
    Most,
    Instead,
    Screen,
}

struct Trail {
    length: Number,
    least: f64,
    most: f64,
    fade_in: f64,
    /// no wider than so many of its lengths
    ratio: f64,
    shift: f64,
    by_step: bool,
    /// how wide it is at the particle and at its other end, of its width
    tapers: [Number; 2],
    head: Number,
    tail: Number,
    head_color: Vector,
    tail_color: Vector,
}

struct Rope {
    /// how much of it the texture covers, in inches, and how fast it runs along
    size: Number,
    scroll: Number,
    offset: Number,
    /// a field of the particle that says where in the texture it is, and times what
    field: Option<(u8, f64)>,
    /// The two points whose distance adds to the three numbers above, and how much to each.
    apart: [i32; 2],
    by_distance: [f64; 3],
    closed: bool,
    reversed: bool,
}

struct Visibility {
    /// How far toward the camera the card is moved, and the place it asks about with it, so the model
    /// around it does not hide it; away from the camera when negative.
    camera_bias: f64,
    input: [f64; 2],
    dist: [f64; 2],
    alpha: [f64; 2],
    radius: [f64; 2],
    proxy_radius: f64,
    fade: f64,
    fallback: f64,
    cp: i32,
}

impl Visibility {
    fn read(d: &Def) -> Visibility {
        let Some(v) = d.inner("VisibilityInputs") else {
            return Visibility {
                camera_bias: 0.0,
                input: [0.0, 1.0],
                dist: [0.0, 0.0],
                alpha: [0.0, 1.0],
                radius: [1.0, 1.0],
                proxy_radius: 1.0,
                fade: 0.25,
                fallback: 1.0,
                cp: -1,
            };
        };
        Visibility {
            camera_bias: v.num("m_flCameraBias", 0.0),
            input: [v.num("m_flInputMin", 0.0), v.num("m_flInputMax", 1.0)],
            dist: [v.num("m_flDistanceInputMin", 0.0), v.num("m_flDistanceInputMax", 0.0)],
            alpha: [v.num("m_flAlphaScaleMin", 0.0), v.num("m_flAlphaScaleMax", 1.0)],
            radius: [v.num("m_flRadiusScaleMin", 1.0), v.num("m_flRadiusScaleMax", 1.0)],
            proxy_radius: v.num("m_flProxyRadius", 1.0),
            fade: v.num("m_flInputPixelVisFade", 0.25),
            fallback: v.num("m_flNoPixelVisibilityFallback", 1.0),
            cp: v.int("m_nCPin", -1),
        }
    }

    /// Control point, positive proxy radius and fade seconds when pixel visibility is needed.
    fn ask(&self) -> Option<(i32, f32, f64)> {
        if self.cp < 0 || self.input[0] == self.input[1] {
            return None;
        }
        let radius = self.proxy_radius as f32;
        (radius > 0.0 && radius.is_finite()).then_some((self.cp, radius, self.fade))
    }

    /// What the point of `m_nCPin` does to `(alpha, radius)`, as particles.dll counts it:
    /// a card that names no point is left alone.
    fn scale(&self, s: &Scope) -> (f64, f64) {
        if self.cp < 0 {
            return (1.0, 1.0);
        }
        let mut t = 1.0;
        if self.input[0] != self.input[1] {
            let share = self
                .ask()
                .and_then(|(cp, radius, _)| s.world.visibility.get(&VisKey::new(s.me, cp, radius)).copied())
                .unwrap_or(self.fallback);
            t *= saturate(part(share, self.input[0], self.input[1]));
        }
        if self.dist[0] != self.dist[1] {
            let dist = s.world.camera.far(s.point(self.cp).at);
            if dist.is_finite() {
                t *= saturate(part(dist, self.dist[0], self.dist[1]));
            }
        }
        (lerp(self.alpha[0], self.alpha[1], t), lerp(self.radius[0], self.radius[1], t))
    }
}

/// Moves a visibility share toward `target` by `dt / fade` at most; the first answer jumps straight to it.
pub fn smooth_share(current: Option<f64>, target: f64, dt: f64, fade: f64) -> f64 {
    let target = if target.is_finite() { target.clamp(0.0, 1.0) } else { 0.0 };
    let Some(prev) = current else { return target };
    if !fade.is_finite() || fade <= 0.0 {
        return target;
    }
    let step = (dt.max(0.0) / fade).min(1.0);
    (prev + (target - prev).clamp(-step, step)).clamp(0.0, 1.0)
}

pub struct Card {
    kind: Kind,
    pub over: Over,
    pub layers: Vec<Layer>,
    /// How far it bends what is behind it; None for a card that is seen itself.
    pub bend: Option<Number>,
    /// Drawn whatever is in front.
    pub through: bool,
    /// Only its blurred light is seen.
    pub glow: bool,
    /// It grows thin where it comes close to something solid: nearest and farthest, and how much less
    /// round its middle.
    pub soft: Option<[Number; 3]>,
    strength: Strength,
    radius: Number,
    alpha: Number,
    color: Vector,
    tint: Tint,
    linear: bool,
    overbright: Number,
    /// Nothing brighter than white before the alpha thins it.
    saturate: bool,
    /// Whether a frame of the sheet turns into the next one little by little.
    blends: bool,
    add_self: Number,
    desaturation: Number,
    depth_bias: Number,
    visibility: Visibility,
    center: [Number; 2],
    sizes: [Number; 4],
    edge_on: [f64; 2],
    rate: f64,
    pace: Pace,
    trail: Trail,
    rope: Rope,
}

/// The sizes of the shader's constants.
pub const PIXEL_SIZE: usize = 320;
pub const VERTEX_SIZE: usize = 288;
/// One card's numbers in the buffer the vertex shader reads: of a sprite, and of a trail or a rope.
const SPRITE_SIZE: u32 = 88;
const LINE_SIZE: u32 = 160;
/// The fields of a line, as `Card::fields` says them; the last two are the normals of its ends.
const LINE: [(u32, u32, u32); 12] = [
    (1, 4, 0),
    (2, 4, 16),
    (3, 4, 32),
    (4, 4, 48),
    (5, 4, 64),
    (6, 4, 80),
    (7, 4, 96),
    (8, 4, 112),
    (9, 4, 128),
    (10, 4, 144),
    (11, 3, 160),
    (12, 3, 172),
];
/// A rope bends between two particles in so many steps.
const ROPE_STEPS: usize = 4;

/// Dimmer than this is not drawn.
pub(crate) const DIMMEST: f64 = 1.0 / 255.0;

/// Renderers that show nothing on the page of a hero. Most light what is around them or shake the
/// camera; a projected picture lies on the ground by the depth and the normals of a deferred pass, and
/// that page has none, so the game draws none there either.
const UNSEEN: [&str; 5] = [
    "C_OP_RenderDeferredLight",
    "C_OP_RenderOmni2Light",
    "C_OP_RenderProjected",
    "C_OP_RenderScreenShake",
    "C_OP_RenderScreenVelocityRotate",
];

fn kind(d: &Def) -> Result<Kind, &'static str> {
    let way = match d.text("m_nOrientationType") {
        "" | "PARTICLE_ORIENTATION_SCREEN_ALIGNED" => Ok(0),
        "PARTICLE_ORIENTATION_SCREEN_Z_ALIGNED" => Ok(1),
        "PARTICLE_ORIENTATION_WORLD_Z_ALIGNED" => Ok(2),
        "PARTICLE_ORIENTATION_ALIGN_TO_PARTICLE_NORMAL" => Ok(3),
        "PARTICLE_ORIENTATION_SCREENALIGN_TO_PARTICLE_NORMAL" => Ok(4),
        "PARTICLE_ORIENTATION_FULL_3AXIS_ROTATION" => Err("a card turned about three axes"),
        _ => Err("an orientation not known here"),
    };
    Ok(match d.class() {
        "C_OP_RenderSprites" => Kind::Sprite(way?),
        // a line lies along its way, so only its width has a side to turn to
        "C_OP_RenderTrails" => Kind::Trail(way.unwrap_or(0)),
        "C_OP_RenderRopes" => Kind::Rope(way.unwrap_or(0)),
        _ => return Err("a renderer not known here"),
    })
}

fn over(d: &Def) -> Result<Over, &'static str> {
    Ok(match d.text("m_nOutputBlendMode") {
        "" if d.flag("m_bMod2X", false) => Over::Modulate,
        "" if d.flag("m_bAdditive", false) => Over::Alpha(0.0),
        "" | "PARTICLE_OUTPUT_BLEND_MODE_ALPHA" => Over::Alpha(1.0),
        "PARTICLE_OUTPUT_BLEND_MODE_ADD" => Over::Alpha(0.0),
        "PARTICLE_OUTPUT_BLEND_MODE_BLEND_ADD" => Over::Alpha(-1.0),
        "PARTICLE_OUTPUT_BLEND_MODE_HALF_BLEND_ADD" => Over::Alpha(0.5),
        "PARTICLE_OUTPUT_BLEND_MODE_NEG_HALF_BLEND_ADD" => Over::Alpha(-0.5),
        "PARTICLE_OUTPUT_BLEND_MODE_MOD2X" => Over::Modulate,
        "PARTICLE_OUTPUT_BLEND_MODE_LIGHTEN" => Over::Lighten,
        _ => return Err("a blend not known here"),
    })
}

pub(crate) fn tint(name: &str) -> Tint {
    match name {
        "PARTICLE_COLOR_BLEND_MULTIPLY2X" | "PARTICLE_COLOR_BLEND_MOD2X" => Tint::Twice,
        "PARTICLE_COLOR_BLEND_ADD" => Tint::Add,
        "PARTICLE_COLOR_BLEND_MIN" => Tint::Least,
        "PARTICLE_COLOR_BLEND_MAX" => Tint::Most,
        "PARTICLE_COLOR_BLEND_REPLACE" => Tint::Instead,
        "PARTICLE_COLOR_BLEND_SCREEN" => Tint::Screen,
        _ => Tint::Times,
    }
}

impl Tint {
    pub(crate) fn on(self, a: V3, b: V3) -> V3 {
        V3::of(|i| {
            let (a, b) = (a.at(i), b.at(i));
            match self {
                Tint::Times => a * b,
                Tint::Twice => a * b * 2.0,
                Tint::Add => a + b,
                Tint::Least => a.min(b),
                Tint::Most => a.max(b),
                Tint::Instead => b,
                Tint::Screen => 1.0 - (1.0 - a) * (1.0 - b),
            }
        })
    }
}

pub(crate) const WHITE: V3 = v3(1.0, 1.0, 1.0);

impl Card {
    /// A renderer of a system, or why its particles are not drawn here. None for one turned off and for
    /// one of `UNSEEN`. The lights are there because the loadout draws its hero forward, with a shader
    /// that takes the one global light.
    pub fn read(d: &Def) -> Option<Result<Card, &'static str>> {
        if d.off() || UNSEEN.contains(&d.class()) {
            return None;
        }
        Some(Card::whole(d))
    }

    fn whole(d: &Def) -> Result<Card, &'static str> {
        let kind = kind(d)?;
        let over = over(d)?;
        let bend = d.flag("m_bRefract", false).then(|| d.number("m_flRefractAmount", 1.0));
        let mut layers = layers(d, over == Over::Modulate);
        if bend.is_some() {
            // the first is no colour, it says which way to bend
            layers.iter_mut().take(1).for_each(|l| l.raw = true);
        }
        let frames = d.flag("m_bAnimateInFPS", false);
        let sizes = [("m_flMinSize", 0.0), ("m_flStartFadeSize", 1e8), ("m_flEndFadeSize", 2e8), ("m_flMaxSize", 5000.0)];
        let scalar = |key: &str, or: f64| d.number(key, or);
        let feathered = matches!(
            d.text("m_nFeatheringMode"),
            "PARTICLE_DEPTH_FEATHERING_ON_OPTIONAL" | "PARTICLE_DEPTH_FEATHERING_ON_REQUIRED"
        );
        Ok(Card {
            layers,
            bend,
            // one that grows thin close to the solid is hidden behind it whatever the flag says: the sparks in
            // the wings of Mirana's mount do not shine through its chest
            through: d.flag("m_bDisableZBuffering", false) && !feathered,
            soft: feathered.then(|| {
                [("m_flFeatheringMinDist", 0.0), ("m_flFeatheringMaxDist", 15.0), ("m_flFeatheringFilter", 0.0)]
                    .map(|(key, or)| d.number(key, or))
            }),
            glow: d.flag("m_bOnlyRenderInEffectsBloomPass", false),
            strength: Strength::read(*d),
            radius: scalar("m_flRadiusScale", 1.0),
            alpha: scalar("m_flAlphaScale", 1.0),
            color: d.vector("m_vecColorScale", WHITE),
            tint: tint(d.text("m_nColorBlendType")),
            linear: d.flag("m_bGammaCorrectVertexColors", true),
            overbright: scalar("m_flOverbrightFactor", 1.0),
            saturate: d.flag("m_bSaturateColorPreAlphaBlend", true),
            blends: d.flag("m_bBlendFramesSeq0", true),
            add_self: scalar("m_flAddSelfAmount", 0.0),
            desaturation: scalar("m_flDesaturation", 0.0),
            depth_bias: scalar("m_flDepthBias", 0.0),
            visibility: Visibility::read(d),
            center: [scalar("m_flCenterXOffset", 0.0), scalar("m_flCenterYOffset", 0.0)],
            sizes: sizes.map(|(key, or)| scalar(key, or)),
            edge_on: [d.num("m_flStartFadeDot", 1.0), d.num("m_flEndFadeDot", 2.0)],
            rate: d.num("m_flAnimationRate", 0.1),
            pace: match d.text("m_nAnimationType") {
                "ANIMATION_TYPE_FIT_LIFETIME" => Pace::Life,
                "ANIMATION_TYPE_MANUAL_FRAMES" => Pace::Named,
                _ if frames => Pace::Frames,
                _ => Pace::Seconds,
            },
            trail: Trail {
                length: scalar("m_flLengthScale", 1.0),
                least: d.num("m_flMinLength", 0.0),
                most: d.num("m_flMaxLength", 2000.0),
                fade_in: d.num("m_flLengthFadeInTime", 0.0),
                ratio: d.num("m_flConstrainRadiusToLengthRatio", 1.0),
                shift: d.num("m_flForwardShift", 0.0),
                by_step: d.flag("m_bIgnoreDT", false),
                tapers: [scalar("m_flRadiusHeadTaper", 1.0), scalar("m_flRadiusTaper", 1.0)],
                head: scalar("m_flHeadAlphaScale", 1.0),
                tail: scalar("m_flTailAlphaScale", 1.0),
                head_color: d.vector("m_vecHeadColorScale", WHITE),
                tail_color: d.vector("m_vecTailColorScale", WHITE),
            },
            rope: Rope {
                size: scalar("m_flTextureVWorldSize", 10.0),
                scroll: scalar("m_flTextureVScrollRate", 0.0),
                offset: scalar("m_flTextureVOffset", 0.0),
                field: d.flag("m_bUseScalarForTextureCoordinate", false).then(|| {
                    (d.field("m_nScalarFieldForTextureCoordinate", 8), d.num("m_flScalarAttributeTextureCoordScale", 1.0))
                }),
                apart: [d.int("m_nScaleCP1", -1), d.int("m_nScaleCP2", -1)],
                by_distance: ["Size", "Scroll", "Offset"].map(|what| d.num(&format!("m_flScaleV{what}ByControlPointDistance"), 0.0)),
                closed: d.flag("m_bClosedLoop", false),
                reversed: d.flag("m_bReverseOrder", false),
            },
            kind,
            over,
        })
    }

    /// A rope runs along its texture, so its frames do not count.
    pub fn takes_sheets(&self) -> bool {
        !matches!(self.kind, Kind::Rope(_))
    }

    /// Control point, proxy radius and fade seconds when this renderer asks for pixel visibility.
    pub fn visibility_ask(&self) -> Option<(i32, f32, f64)> {
        self.visibility.ask()
    }

    /// The place to ask about for a control point at `at`. The game moves the point toward the camera
    /// by the camera bias and then puts the square on the near side of a sphere of the proxy radius,
    /// so a point inside a head still sees past the skin around it.
    pub fn visibility_place(&self, at: V3, camera: V3) -> V3 {
        let way = camera - at;
        let far = way.length();
        let step = self.visibility.camera_bias + self.visibility.proxy_radius;
        if far > 0.0 && far.is_finite() { at + way * (step / far) } else { at }
    }

    /// Where a sprite is drawn: the camera bias takes it that far toward the camera, or away from it. The
    /// game hands the bias of a trail and of a rope to the probe alone (particles.dll, C_OP_RenderTrails).
    fn nearer(&self, at: V3, s: &Scope) -> V3 {
        let (by, way) = (self.visibility.camera_bias, s.world.camera - at);
        let far = way.length();
        if by == 0.0 || !far.is_finite() || far <= by.abs() {
            return at;
        }
        at + way * (by / far)
    }

    /// The switches of the vertex and of the pixel shader.
    pub fn switches(&self) -> [Vec<(&'static str, i64)>; 2] {
        let more = self.layers.len().saturating_sub(1) as i64;
        // the game turns these two on for a texture with a sheet and for no other
        let sheeted = i64::from(self.layers.iter().any(|l| !l.sheet.is_empty()));
        let mut both = vec![("S_NUM_SEQUENCES_PER_PARTICLE", sheeted), ("S_TEXTURE_LAYERS", more)];
        let mut vertex = vec![("D_SUPPORT_FRAME_CROP", sheeted)];
        match self.kind {
            Kind::Sprite(way) => vertex.push(("S_PARTICLE_ORIENTATION", way)),
            Kind::Trail(way) | Kind::Rope(way) => {
                vertex.push(("S_PARTICLE_ORIENTATION", way));
                both.push(("S_DRAW_AS_TRAIL", 1));
            }
        }
        let mut pixel = vec![("S_BLENDFRAMES_SEQ0", i64::from(self.blends))];
        // the fast path was never made for one that bends, and the game keeps ropes off it
        if self.bend.is_some() {
            pixel.push(("S_REFRACT", 1));
        } else if !matches!(self.kind, Kind::Rope(_)) {
            pixel.push(("D_FASTPATH", 1));
        }
        pixel.push(("D_DEPTH_FEATHERING", i64::from(self.soft.is_some())));
        pixel.push(match self.over {
            Over::Modulate => ("S_MOD2X", 1),
            Over::Alpha(_) | Over::Lighten => ("S_SATURATE_COLOR_PRE_ALPHA_BLEND", i64::from(self.saturate)),
        });
        vertex.extend(&both);
        pixel.extend(&both);
        [vertex, pixel]
    }

    /// The fields of one card: where in the shader, how many floats, from which byte.
    pub fn fields(&self) -> (u32, &'static [(u32, u32, u32)]) {
        match self.kind {
            Kind::Sprite(0..=2) => (SPRITE_SIZE, &[(1, 4, 0), (2, 4, 16), (3, 4, 32), (4, 3, 48), (5, 4, 60)]),
            Kind::Sprite(_) => (SPRITE_SIZE, &[(1, 4, 0), (2, 4, 16), (3, 4, 32), (4, 3, 48), (5, 4, 60), (6, 3, 76)]),
            // those that lie across their particles' normals have the normal of each end
            Kind::Trail(3) | Kind::Rope(3) => (LINE_SIZE + 24, &LINE),
            Kind::Trail(_) | Kind::Rope(_) => (LINE_SIZE, &LINE[..10]),
        }
    }

    /// The corners of a card, from -1 to 1 with up positive, and the triangles between them.
    pub fn mesh(&self) -> (Vec<f32>, Vec<u16>) {
        let steps = if matches!(self.kind, Kind::Rope(_)) { ROPE_STEPS } else { 1 };
        let corners = (0..=steps).flat_map(|i| {
            let along = i as f32 / steps as f32 * 2.0 - 1.0;
            [-1.0, along, 1.0, along]
        });
        let between = (0..steps as u16).flat_map(|i| [0, 2, 1, 1, 2, 3].map(|v| v + i * 2));
        (corners.collect(), between.collect())
    }

    /// The shader's constants now: the pixel shader's, which the vertex shader reads too, and the
    /// vertex shader's own. `tall` is the height of the picture of the sheets.
    pub fn constants(&self, s: &Scope, tall: usize) -> ([u8; PIXEL_SIZE], [u8; VERTEX_SIZE]) {
        let (mut pixel, mut vertex) = ([0; PIXEL_SIZE], [0; VERTEX_SIZE]);
        let of = |n: &Number| n.system(s) as f32;

        let hides = match self.over {
            Over::Alpha(a) => a,
            Over::Modulate => 1.0,
            Over::Lighten => 0.0,
        };
        // what a card adds of itself multiplies how bright it is, as the game hands the two over; one that
        // doubles what is behind it adds nothing
        let more = if self.over == Over::Modulate { 0.0 } else { of(&self.add_self) };
        put(&mut pixel, 0, &[0.0, 1.0, -1000.0, 1000.0]);
        let [near, far, middle] = self.soft.as_ref().map_or([1.0, 1.0, 0.0], |soft| soft.each_ref().map(of));
        // the shader divides by what lies between the two
        put(&mut pixel, 16, &[near, if self.soft.is_some() { far.max(near + 0.01) } else { far }, 1.0 + more, hides]);
        put(&mut pixel, 32, &[self.bend.as_ref().map_or(1.0, of), middle, 1.0, 1.0]);
        let bright = of(&self.overbright);
        put(&mut pixel, 64, &[bright, bright, bright, 1.0]);
        put(&mut pixel, 96, &[1000.0, 0.0, 0.0, -1000.0]);
        put(&mut pixel, 112, &[0.0, 0.0, 0.0, 1.0]);
        for at in [128, 144, 160, 176, 192] {
            put(&mut pixel, at, &[0.0, 1.0, 1.0, 1.0]);
        }

        let [least, fade, gone, most] = self.sizes.each_ref().map(of);
        put(&mut vertex, 0, &[least, fade, gone, most]);
        put(&mut vertex, 16, &[-of(&self.depth_bias), of(&self.center[0]), of(&self.center[1]), self.rate as f32]);
        // the game holds the size on the screen of sprites only
        let held = if matches!(self.kind, Kind::Sprite(_)) { 1.0 } else { 0.0 };
        put(&mut vertex, 32, &[self.edge_on[0] as f32, self.edge_on[1] as f32, held, 1.0]);
        // a rope says where along the picture each of its ends is, a trail shows the whole of it
        let told = if matches!(self.kind, Kind::Trail(_)) { 0.0 } else { 1.0 };
        put(&mut vertex, 48, &[0.0, 1.0, 0.0, told]);
        put(&mut vertex, 176, &[WIDTH as f32, 1.0 / tall.max(1) as f32]);
        Layer::constants(&self.layers, s, tall, self.linear, &mut pixel, &mut vertex);
        put(&mut pixel, 144, &[of(&self.desaturation)]);
        (pixel, vertex)
    }

    /// The picture of the sheets of all layers, and its height; None when no layer has one.
    pub fn sheets(&self) -> Option<(Vec<f32>, u32)> {
        let tall: usize = self.layers.iter().map(|l| l.sheet.rows()).sum();
        (tall > 0).then(|| (self.layers.iter().flat_map(|l| l.sheet.picture()).collect(), tall as u32))
    }

    /// Writes the cards of the particles as the shader reads them, and says how many there are.
    pub fn fill(&self, ps: &[Particle], s: &Scope, out: &mut Vec<u8>) -> u32 {
        out.clear();
        if self.strength.now(s) <= 0.0 {
            return 0;
        }
        match self.kind {
            Kind::Sprite(_) => ps.iter().for_each(|p| self.sprite(p, s, out)),
            Kind::Trail(_) => ps.iter().for_each(|p| self.trail(p, s, out)),
            Kind::Rope(_) => self.rope(ps, s, out),
        }
        (out.len() / self.fields().0 as usize) as u32
    }

    fn color_of(&self, p: &Particle, s: &Scope, more: V3) -> V3 {
        self.tint.on(p.now.color, self.color.get(p, s)) * more
    }

    /// Its random number, the numbers kept for the shader, its age and its frames.
    fn common(&self, p: &Particle, s: &Scope) -> [f64; 6] {
        let sheet = |i: usize| self.layers.get(i).map(|l| &l.sheet).filter(|x| !x.is_empty());
        let wrapped = |v: f64, sheet: Option<&Sheet>| sheet.map_or(0.0, |x| v.trunc().rem_euclid(x.len() as f64));
        let first = wrapped(p.now.sequence, sheet(0));
        let length = sheet(0).map_or(1.0, |x| x.lengths()[first as usize]);
        let length = if length > 0.0 { length } else { 1.0 };
        let age = match self.pace {
            Pace::Seconds => p.age,
            Pace::Life => p.part(),
            Pace::Frames => p.age / length,
            Pace::Named => p.now.frame / length / if self.rate == 0.0 { 1.0 } else { self.rate },
        };
        let id = hash(p.born, s.node().seed);
        [id, p.now.extra[0], age, p.now.extra[1], first, wrapped(p.now.sequence2, sheet(1))]
    }

    fn sprite(&self, p: &Particle, s: &Scope, out: &mut Vec<u8>) {
        let (va, vr) = self.visibility.scale(s);
        let (radius, alpha) = (p.now.radius * self.radius.get(p, s) * vr, p.now.alpha * p.now.alpha2 * self.alpha.get(p, s) * va);
        if radius <= 0.0 || alpha < DIMMEST {
            return;
        }
        let [id, extra, age, extra2, first, second] = self.common(p, s);
        let (color, at, normal) = (self.color_of(p, s, WHITE), self.nearer(p.now.pos, s), p.now.normal);
        push(
            out,
            &[
                [id, extra, age, extra2].as_slice(),
                &[first, second, 0.0, 0.0],
                &shown(color, alpha),
                &[at.x, at.y, at.z, p.now.roll, p.now.yaw, p.now.pitch, radius, normal.x, normal.y, normal.z],
            ],
        );
    }

    /// From the particle back along its way, as long as the way of a second times its trail. The shader
    /// lays the foot of the picture at the first of its points, which the game gives to the trail's tail.
    fn trail(&self, p: &Particle, s: &Scope, out: &mut Vec<u8>) {
        let t = &self.trail;
        let way = p.now.prev - p.now.pos;
        let far = way.length();
        let (va, vr) = self.visibility.scale(s);
        let alpha = p.now.alpha * p.now.alpha2 * self.alpha.get(p, s) * va;
        if far < 1e-6 || alpha < DIMMEST {
            return;
        }
        let way = way * (1.0 / far);
        // how far it goes in a second, or in a step of the game's
        let speed = if s.dt > 0.0 { far / s.dt } else { far };
        let mut long = t.length.get(p, s) * p.now.trail * if t.by_step { speed * GAME_STEP } else { speed };
        if t.fade_in > 0.0 {
            long *= (p.age / t.fade_in).min(1.0);
        }
        let long = long.max(t.least).min(t.most);
        let wide = (p.now.radius * self.radius.get(p, s) * vr).min(t.ratio * long);
        if long <= 0.0 || wide <= 0.0 {
            return;
        }
        let head = p.now.pos - way * (long * t.shift);
        let [first, last] = [0, 1].map(|i| wide * t.tapers[i].get(p, s).max(0.0));
        let points = [(2.0, last), (1.0, last), (0.0, first), (-1.0, first)]
            .map(|(i, wide)| (head + way * (long * i), wide));
        let ends = [(&t.tail, &t.tail_color), (&t.head, &t.head_color)];
        let colors = ends.map(|(a, c)| (self.color_of(p, s, c.get(p, s)), alpha * a.get(p, s)));
        self.line(self.common(p, s), [p, p], points, colors, [0.0, 0.0], out);
    }

    fn rope(&self, ps: &[Particle], s: &Scope, out: &mut Vec<u8>) {
        if ps.len() < 2 {
            return;
        }
        let mut order: Vec<&Particle> = ps.iter().collect();
        order.sort_by_key(|p| p.born);
        if self.rope.reversed {
            order.reverse();
        }
        if self.rope.closed && order.len() > 2 {
            order.push(order[0]);
        }
        let mut along = [&self.rope.size, &self.rope.scroll, &self.rope.offset].map(|n| n.system(s));
        let [one, other] = self.rope.apart;
        if one >= 0 && other >= 0 {
            let far = s.point(one).at.far(s.point(other).at);
            for (v, by) in along.iter_mut().zip(self.rope.by_distance) {
                *v += by.max(0.0) * far;
            }
        }
        let [size, scroll, offset] = along;
        let size = size.max(f64::from(f32::EPSILON));
        let offset = offset / size;
        let mut from = s.node().age * scroll / size + offset;
        // the shader's numbers are single, and only the part of a whole turn matters
        from -= from.trunc();
        let point = |p: &Particle| {
            let (_, vr) = self.visibility.scale(s);
            (p.now.pos, p.now.radius * self.radius.get(p, s) * vr)
        };
        let end = |p: &Particle| {
            let (va, _) = self.visibility.scale(s);
            (self.color_of(p, s, WHITE), p.now.alpha * p.now.alpha2 * self.alpha.get(p, s) * va)
        };
        let last = order.len() - 1;
        for (i, pair) in order.windows(2).enumerate() {
            let (a, b) = (point(pair[0]), point(pair[1]));
            let long = a.0.far(b.0);
            let ends = [end(pair[0]), end(pair[1])];
            let to = from + long / size;
            let along = match self.rope.field {
                Some((f, by)) => [pair[0], pair[1]].map(|p| p.now.number(f) * by / size + offset),
                None => [from, to],
            };
            from = to;
            if long < 1e-4 || ends.iter().all(|e| e.1 < DIMMEST) {
                continue;
            }
            let round = self.rope.closed && last > 2;
            let before = match i {
                0 if round => point(order[last - 1]),
                0 => a,
                _ => point(order[i - 1]),
            };
            let after = match i + 1 {
                n if n == last && round => point(order[1]),
                n if n == last => b,
                n => point(order[n + 1]),
            };
            let mut common = self.common(pair[0], s);
            // the game gives no piece of a rope a random number
            common[0] = 0.0;
            self.line(common, [pair[0], pair[1]], [before, a, b, after], ends, along, out);
        }
    }

    fn line(
        &self,
        [id, extra, age, extra2, first, second]: [f64; 6],
        [p, next]: [&Particle; 2],
        points: [(V3, f64); 4],
        ends: [(V3, f64); 2],
        along: [f64; 2],
        out: &mut Vec<u8>,
    ) {
        let points = points.map(|(at, wide)| [at.x, at.y, at.z, wide]);
        let [n, m] = [p, next].map(|p| p.now.normal);
        let normals = [n.x, n.y, n.z, m.x, m.y, m.z];
        push(
            out,
            &[
                [id, extra, age, extra2].as_slice(),
                &[first, second, along[0], next.now.extra[0]],
                &shown(ends[0].0, ends[0].1),
                points.as_flattened(),
                &[along[1], p.now.roll, p.now.yaw, p.now.pitch],
                &[0.0, 0.0, 1.0, 1.0],
                &shown(ends[1].0, ends[1].1),
                if matches!(self.kind, Kind::Trail(3) | Kind::Rope(3)) { &normals } else { &[] },
            ],
        );
    }
}

/// A colour as the game packs it, a byte each.
pub(crate) fn shown(color: V3, alpha: f64) -> [f64; 4] {
    [color.x, color.y, color.z, alpha].map(|v| v.clamp(0.0, 1.0))
}

/// One card's numbers; one with a number that is none would be drawn as a solid square.
fn push(out: &mut Vec<u8>, parts: &[&[f64]]) {
    let all = || parts.iter().flat_map(|p| p.iter());
    if all().all(|v| (*v as f32).is_finite()) {
        out.extend(all().flat_map(|v| (*v as f32).to_le_bytes()));
    }
}

/// The renderers of a system as its file lists them.
pub fn renderers(tree: &serde_json::Map<String, Value>) -> impl Iterator<Item = &serde_json::Map<String, Value>> {
    super::list(tree, "m_Renderers")
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::particle::math::Place;
    use crate::particle::state::{Fields, World};
    use crate::particle::value::Reading;

    fn card_of(raw: Value) -> Card {
        let reading = Reading::default();
        Card::read(&Def { map: raw.as_object().unwrap(), reading: &reading }).unwrap().unwrap()
    }

    fn f32_at(bytes: &[u8], offset: usize) -> f32 {
        f32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
    }

    #[test]
    fn a_trail_shows_the_whole_of_its_picture() {
        let told = |class: &str| {
            let card = card_of(json!({ "_class": class }));
            let mut world = World::new(1);
            world.nodes.push(Default::default());
            let scope = Scope { world: &mut world, me: 0, dt: 0.05, strength: 1.0 };
            f32_at(&card.constants(&scope, 1).1, 60)
        };
        assert_eq!(["C_OP_RenderTrails", "C_OP_RenderRopes"].map(told), [0.0, 1.0]);
    }

    #[test]
    fn what_grows_thin_close_to_the_solid_is_hidden_behind_it() {
        let through = |mode: &str| {
            let file = json!({ "_class": "C_OP_RenderSprites", "m_bDisableZBuffering": true, "m_nFeatheringMode": mode });
            card_of(file).through
        };
        assert!(!through("PARTICLE_DEPTH_FEATHERING_ON_REQUIRED") && !through("PARTICLE_DEPTH_FEATHERING_ON_OPTIONAL"));
        assert!(through("PARTICLE_DEPTH_FEATHERING_OFF") && through(""));
    }

    #[test]
    fn a_trail_measured_in_steps_does_not_grow_when_we_draw_less_often() {
        let long = |steps: f64| {
            let card = card_of(json!({ "_class": "C_OP_RenderTrails", "m_bIgnoreDT": true, "m_flMaxLength": 9000.0 }));
            let mut world = World::new(1);
            world.nodes.push(Default::default());
            let scope = Scope { world: &mut world, me: 0, dt: 1.0 / steps, strength: 1.0 };
            let mut p = Particle::new(Fields::default(), 0, 0.0);
            p.now.prev = v3(-600.0 / steps, 0.0, 0.0);
            (p.now.radius, p.now.trail) = (1.0, 10.0);
            let mut out = Vec::new();
            card.trail(&p, &scope, &mut out);
            out
        };
        assert!(!long(120.0).is_empty());
        assert_eq!(long(120.0), long(30.0));
    }

    #[test]
    fn a_line_faces_the_way_its_file_says() {
        for (way, number, floats) in [("SCREEN_ALIGNED", 0, 40), ("WORLD_Z_ALIGNED", 2, 40), ("ALIGN_TO_PARTICLE_NORMAL", 3, 46)] {
            for class in ["C_OP_RenderTrails", "C_OP_RenderRopes"] {
                let card = card_of(json!({ "_class": class, "m_nOrientationType": format!("PARTICLE_ORIENTATION_{way}") }));
                assert!(card.switches()[0].contains(&("S_PARTICLE_ORIENTATION", number)), "{class} {way}");
                let mut world = World::new(1);
                world.nodes.push(Default::default());
                let scope = Scope { world: &mut world, me: 0, dt: 0.05, strength: 1.0 };
                let [a, b] = [0, 1].map(|i| Particle::new(crate::particle::state::Fields::default(), i, 0.0));
                let (points, ends) = ([(v3(0.0, 0.0, 0.0), 1.0); 4], [(WHITE, 1.0); 2]);
                let mut out = Vec::new();
                card.line(card.common(&a, &scope), [&a, &b], points, ends, [0.0, 1.0], &mut out);
                assert_eq!((out.len(), card.fields().0), (floats * 4, floats as u32 * 4), "{class} {way}");
            }
        }
    }

    #[test]
    fn camera_bias_moves_the_probe_and_a_sprite() {
        for class in ["C_OP_RenderSprites", "C_OP_RenderTrails", "C_OP_RenderRopes"] {
            let card = card_of(json!({
                "_class": class,
                "m_flDepthBias": 3.0,
                "VisibilityInputs": { "m_flCameraBias": 7.5 },
            }));
            let mut world = World::new(1);
            world.nodes.push(Default::default());
            let scope = Scope { world: &mut world, me: 0, dt: 0.05, strength: 1.0 };
            let (_, vertex) = card.constants(&scope, 1);
            assert_eq!(f32_at(&vertex, 16), -3.0, "{class}");
            let at = card.visibility_place(v3(0.0, 0.0, 0.0), v3(100.0, 0.0, 0.0));
            // 7.5 of camera bias and the default proxy radius of 1
            assert!((at.x - 8.5).abs() < 1e-9, "{class}");

            // Ancient Apparition's mist is pushed back past the shards it hangs around
            scope.world.camera = v3(100.0, 0.0, 0.0);
            let far = |z: f64| Fields { pos: v3(0.0, 0.0, z), prev: v3(0.0, 0.0, z - 1.0), radius: 1.0, ..Default::default() };
            let ps = [Particle::new(far(0.0), 0, 0.5), Particle::new(far(1.0), 1, 0.5)];
            let mut out = Vec::new();
            assert!(card.fill(&ps, &scope, &mut out) > 0, "{class}");
            // the first point of a line's piece that is drawn is its second
            let x = f32_at(&out, if class == "C_OP_RenderSprites" { 48 } else { 64 });
            let moved = if class == "C_OP_RenderSprites" { 7.5 } else { 0.0 };
            assert!((x - moved).abs() < 1e-3, "{class}: {x}");
        }
    }

    #[test]
    fn visibility_distance_scales_alpha_and_radius_for_sprites_trails_and_ropes() {
        let vis = json!({
            "m_flDistanceInputMin": 2000.0,
            "m_flDistanceInputMax": 1500.0,
            "m_flAlphaScaleMin": 0.2,
            "m_flAlphaScaleMax": 1.0,
            "m_flRadiusScaleMin": 0.5,
            "m_flRadiusScaleMax": 1.0,
            "m_flProxyRadius": 8.0,
            "m_flInputMin": 1.0,
            "m_nCPin": 0,
        });
        let sprite = card_of(json!({ "_class": "C_OP_RenderSprites", "VisibilityInputs": vis }));
        let trail = card_of(json!({ "_class": "C_OP_RenderTrails", "VisibilityInputs": vis }));
        let rope = card_of(json!({ "_class": "C_OP_RenderRopes", "VisibilityInputs": vis }));
        let cp_sprite = card_of(json!({
            "_class": "C_OP_RenderSprites",
            "VisibilityInputs": {
                "m_flDistanceInputMin": 1200.0,
                "m_flDistanceInputMax": 1000.0,
                "m_flRadiusScaleMin": 0.0,
                "m_nCPin": 1,
            },
        }));

        let f = Fields { pos: v3(0.0, 0.0, 0.0), prev: v3(-10.0, 0.0, 0.0), radius: 20.0, alpha: 1.0, ..Default::default() };
        let p0 = Particle::new(f, 0, 0.5);
        let p1 = Particle::new(Fields { pos: v3(50.0, 0.0, 0.0), ..f }, 1, 0.5);

        let mut world = World::new(1);
        world.nodes.push(Default::default());
        world.camera = v3(0.0, 0.0, 1750.0);
        world.points.insert(0, Place::default());
        let mut out = Vec::new();
        {
            let scope = Scope { world: &mut world, me: 0, dt: 0.05, strength: 1.0 };
            assert_eq!(sprite.fill(std::slice::from_ref(&p0), &scope, &mut out), 1);
            // sprite alpha at byte 44 (loc 3.w), radius at byte 72 (loc 5.w)
            assert!((f32_at(&out, 44) - 0.6).abs() < 1e-4, "sprite alpha={}", f32_at(&out, 44));
            assert!((f32_at(&out, 72) - 15.0).abs() < 1e-4, "sprite radius={}", f32_at(&out, 72));

            assert_eq!(trail.fill(std::slice::from_ref(&p0), &scope, &mut out), 1);
            // line alpha at byte 44, point[0] width at byte 60
            assert!((f32_at(&out, 44) - 0.6).abs() < 1e-4, "trail alpha={}", f32_at(&out, 44));
            assert!((f32_at(&out, 60) - 15.0).abs() < 1e-4, "trail radius={}", f32_at(&out, 60));

            assert_eq!(rope.fill(&[p0.clone(), p1], &scope, &mut out), 1);
            assert!((f32_at(&out, 44) - 0.6).abs() < 1e-4, "rope alpha={}", f32_at(&out, 44));
            assert!((f32_at(&out, 76) - 15.0).abs() < 1e-4, "rope radius={}", f32_at(&out, 76));
        }

        // the distance is that of the point, wherever the particle is: a far CP 1 hides the card
        world.camera = v3(0.0, 0.0, 0.0);
        world.points.insert(1, Place { at: v3(0.0, 0.0, 1500.0), ..Default::default() });
        let scope = Scope { world: &mut world, me: 0, dt: 0.05, strength: 1.0 };
        assert_eq!(cp_sprite.fill(std::slice::from_ref(&p0), &scope, &mut out), 0);

        // without a point of its own the card is drawn whole, however far it is
        let nowhere = card_of(json!({
            "_class": "C_OP_RenderSprites",
            "VisibilityInputs": { "m_flDistanceInputMin": 2000.0, "m_flDistanceInputMax": 1500.0 },
        }));
        assert_eq!(nowhere.fill(std::slice::from_ref(&p0), &scope, &mut out), 1);
        assert!((f32_at(&out, 44) - 1.0).abs() < 1e-4);

        // pixel visibility fields alone (no distance inputs) keep the card fully visible
        let pixel_only = card_of(json!({
            "_class": "C_OP_RenderSprites",
            "VisibilityInputs": { "m_flProxyRadius": 8.0, "m_flInputMin": 1.0, "m_flAlphaScaleMin": 0.0 },
        }));
        assert_eq!(pixel_only.fill(&[p0], &scope, &mut out), 1);
        assert!((f32_at(&out, 44) - 1.0).abs() < 1e-4);
    }

    #[test]
    fn pixel_visibility_rule_scales_alpha_and_radius_for_shares_fallback_and_missing_cp() {
        let vis = json!({
            "m_nCPin": 2,
            "m_flProxyRadius": 6.0,
            "m_flInputMin": 0.2,
            "m_flInputMax": 0.8,
            "m_flAlphaScaleMin": 0.1,
            "m_flAlphaScaleMax": 0.9,
            "m_flRadiusScaleMin": 0.5,
            "m_flRadiusScaleMax": 1.5,
            "m_flNoPixelVisibilityFallback": 0.5,
            "m_flInputPixelVisFade": 0.125,
        });
        let sprite = card_of(json!({ "_class": "C_OP_RenderSprites", "VisibilityInputs": vis }));
        let trail = card_of(json!({ "_class": "C_OP_RenderTrails", "VisibilityInputs": vis }));
        let rope = card_of(json!({ "_class": "C_OP_RenderRopes", "VisibilityInputs": vis }));
        assert_eq!(sprite.visibility_ask(), Some((2, 6.0, 0.125)));

        let f = Fields { pos: v3(0.0, 0.0, 0.0), prev: v3(-10.0, 0.0, 0.0), radius: 10.0, alpha: 1.0, ..Default::default() };
        let p0 = Particle::new(f, 0, 0.5);
        let p1 = Particle::new(Fields { pos: v3(40.0, 0.0, 0.0), ..f }, 1, 0.5);
        let mut world = World::new(1);
        world.nodes.push(Default::default());
        let key = VisKey::new(0, 2, 6.0);
        let mut out = Vec::new();

        // no answer yet -> uses m_flNoPixelVisibilityFallback (0.5 -> t = 0.5 -> alpha 0.5, radius 10.0)
        {
            let scope = Scope { world: &mut world, me: 0, dt: 0.05, strength: 1.0 };
            assert_eq!(sprite.fill(std::slice::from_ref(&p0), &scope, &mut out), 1);
            assert!((f32_at(&out, 44) - 0.5).abs() < 1e-4, "fallback alpha={}", f32_at(&out, 44));
            assert!((f32_at(&out, 72) - 10.0).abs() < 1e-4, "fallback radius={}", f32_at(&out, 72));
        }

        // share = 0.0 -> t = 0 -> alpha 0.1, radius 5.0 (sprites, trails, ropes)
        world.visibility.insert(key, 0.0);
        {
            let scope = Scope { world: &mut world, me: 0, dt: 0.05, strength: 1.0 };
            assert_eq!(sprite.fill(std::slice::from_ref(&p0), &scope, &mut out), 1);
            assert!((f32_at(&out, 44) - 0.1).abs() < 1e-4);
            assert!((f32_at(&out, 72) - 5.0).abs() < 1e-4);
            assert_eq!(trail.fill(std::slice::from_ref(&p0), &scope, &mut out), 1);
            assert!((f32_at(&out, 44) - 0.1).abs() < 1e-4);
            assert!((f32_at(&out, 60) - 5.0).abs() < 1e-4);
            assert_eq!(rope.fill(&[p0.clone(), p1.clone()], &scope, &mut out), 1);
            assert!((f32_at(&out, 44) - 0.1).abs() < 1e-4);
            assert!((f32_at(&out, 76) - 5.0).abs() < 1e-4);
        }

        // share = 0.5 -> t = 0.5 -> alpha 0.5, radius 10.0; share = 1.0 -> t = 1 -> alpha 0.9, radius 15.0
        for (share, want_a, want_r) in [(0.5, 0.5, 10.0), (1.0, 0.9, 15.0)] {
            world.visibility.insert(key, share);
            let scope = Scope { world: &mut world, me: 0, dt: 0.05, strength: 1.0 };
            assert_eq!(sprite.fill(std::slice::from_ref(&p0), &scope, &mut out), 1);
            assert!((f32_at(&out, 44) - want_a).abs() < 1e-4, "share={share} alpha={}", f32_at(&out, 44));
            assert!((f32_at(&out, 72) - want_r).abs() < 1e-4, "share={share} radius={}", f32_at(&out, 72));
        }

        // no point (m_nCPin omitted -> -1): alpha and radius scale stay 1 regardless of other fields
        let no_cp = card_of(json!({
            "_class": "C_OP_RenderSprites",
            "VisibilityInputs": {
                "m_flInputMin": 0.0,
                "m_flInputMax": 1.0,
                "m_flAlphaScaleMin": 0.0,
                "m_flAlphaScaleMax": 0.2,
                "m_flRadiusScaleMin": 0.0,
                "m_flRadiusScaleMax": 0.3,
            },
        }));
        assert_eq!(no_cp.visibility_ask(), None);
        let scope = Scope { world: &mut world, me: 0, dt: 0.05, strength: 1.0 };
        assert_eq!(no_cp.fill(std::slice::from_ref(&p0), &scope, &mut out), 1);
        assert!((f32_at(&out, 44) - 1.0).abs() < 1e-4);
        assert!((f32_at(&out, 72) - 10.0).abs() < 1e-4);

        // InputMin == InputMax: no request, t stays 1 so Max scales apply
        let equal_in = card_of(json!({
            "_class": "C_OP_RenderSprites",
            "VisibilityInputs": {
                "m_nCPin": 0,
                "m_flInputMin": 1.0,
                "m_flRadiusScaleMin": 0.5,
                "m_flRadiusScaleMax": 1.5,
            },
        }));
        assert_eq!(equal_in.visibility_ask(), None);
        assert_eq!(equal_in.fill(std::slice::from_ref(&p0), &scope, &mut out), 1);
        assert!((f32_at(&out, 44) - 1.0).abs() < 1e-4);
        assert!((f32_at(&out, 72) - 15.0).abs() < 1e-4);

        // combined pixel visibility and distance fade multiply their factors
        let both = card_of(json!({
            "_class": "C_OP_RenderSprites",
            "VisibilityInputs": {
                "m_nCPin": 2,
                "m_flProxyRadius": 6.0,
                "m_flDistanceInputMin": 200.0,
                "m_flDistanceInputMax": 100.0,
            },
        }));
        world.camera = v3(0.0, 0.0, 150.0);
        world.points.insert(2, Place::default());
        world.visibility.insert(key, 0.5);
        let scope = Scope { world: &mut world, me: 0, dt: 0.05, strength: 1.0 };
        assert_eq!(both.fill(&[p0], &scope, &mut out), 1);
        assert!((f32_at(&out, 44) - 0.25).abs() < 1e-4, "combined alpha={}", f32_at(&out, 44));
    }

    #[test]
    fn pixel_visibility_smoothing_jumps_first_then_caps_rate_by_dt_over_fade() {
        // first answer jumps straight to target regardless of dt
        assert!((smooth_share(None, 0.25, 0.0, 0.25) - 0.25).abs() < 1e-9);
        assert!((smooth_share(None, 0.0, 0.01, 0.25) - 0.0).abs() < 1e-9);
        // subsequent moves cap at dt / fade
        let s1 = smooth_share(Some(0.0), 1.0, 0.05, 0.25);
        assert!((s1 - 0.2).abs() < 1e-9, "{s1}");
        let s2 = smooth_share(Some(s1), 1.0, 0.05, 0.25);
        assert!((s2 - 0.4).abs() < 1e-9, "{s2}");
        // does not overshoot target
        assert!((smooth_share(Some(0.9), 1.0, 0.05, 0.25) - 1.0).abs() < 1e-9);
        // moves downward at the same rate
        assert!((smooth_share(Some(1.0), 0.0, 0.125, 0.25) - 0.5).abs() < 1e-9);
        // zero fade snaps immediately
        assert!((smooth_share(Some(0.1), 0.8, 0.01, 0.0) - 0.8).abs() < 1e-9);
        // zero dt keeps the current share once answered
        assert!((smooth_share(Some(0.4), 1.0, 0.0, 0.25) - 0.4).abs() < 1e-9);
    }
}
