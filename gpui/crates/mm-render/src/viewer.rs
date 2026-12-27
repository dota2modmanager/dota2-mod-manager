//! A dressed hero kept on the GPU and drawn again for each moment, turn and camera. Between frames
//! only the camera's buffer, the bones and the faces change.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use mm_core::hero_abilities::HeroAbility;

use crate::assembly::{assemble, bones, faces, faces_size, Files, BONES_BUFFER, FACES_IMAGE, FADE_BUFFER, LAMP_BUFFER, VIEW_BUFFER};
use crate::backdrop::fade;
use crate::effects::Effects;
use crate::gpu::Gpu;
use crate::library::Library;
use crate::prop::{around, bounds, SHAPE};
use crate::loadout::{Air, Dress, Dressed, EFFECT_STEP};
use crate::renderer::Renderer;
use crate::stage::Camera;
use crate::Result;

/// What one frame shows.
#[derive(Debug, Clone, PartialEq)]
pub struct Shot {
    /// One of the hero's clips, None for the one it stands in.
    pub clip: Option<String>,
    pub seconds: f32,
    /// How far the hero and its pedestal are turned, in radians.
    pub turn: f32,
    /// Seconds since the frame before, for what goes on whatever the hero does: the particles.
    pub passed: f32,
    pub camera: Camera,
    pub width: u32,
    pub height: u32,
}

/// A frame is drawn this many times larger each way, then brought down.
const FINER: u32 = 2;
/// No side is drawn larger than this.
const LARGEST: u32 = 4096;
/// A card that takes longer than this for a frame, many in a row, draws them at their own size.
const SLOW: Duration = Duration::from_millis(24);
const SLOW_FRAMES: u32 = 20;

pub struct Viewer {
    gpu: Arc<Gpu>,
    dress: Dress,
    dressed: Dressed,
    /// Where the stage puts the camera.
    home: Camera,
    air: Air,
    effects: Effects,
    renderer: Renderer,
    /// Ability whose particle systems are currently loaded on the GPU (loaded lazily on demand).
    ability: Option<HeroAbility>,
    /// What is drawn now: the picture's size, and how many times finer.
    size: (u32, u32, u32),
    finer: u32,
    slow: u32,
    /// The step the particles go by.
    pace: f32,
    /// The faces as the GPU has them.
    faces: Vec<u8>,
    /// The camera was to go where everything is, and there was nothing to see.
    empty: bool,
}

impl Viewer {
    pub fn open(gpu: Arc<Gpu>, files: &Files, library: &mut Library, dress: &Dress) -> Result<Viewer> {
        let mut dressed = Dressed::read(files, dress)?;
        // a frame brings the size it wants
        let size = (16, 16);
        let figures = dressed.figures(&mut Air::default(), None, 0.0, 0.0);
        let mut effects = dressed.effects(files, dress);
        let seen = dress.fit.then(|| bounds(&figures).or_else(|| dressed.reach(files, dress))).flatten();
        let (behind, whole) = (dress.backdrop.as_ref(), (size, [0.0, 0.0, 16.0, 16.0]));
        let scene = assemble(files, library, behind, &figures, &mut effects, &dressed.stage, whole)?;
        let renderer = Renderer::new(gpu.clone(), &scene, 4)?;
        let faces = faces(&figures);
        drop(figures);
        if let Some(all) = seen {
            dressed.stage.camera = around(all);
            dressed.wide = Some(SHAPE);
        }
        let (home, empty) = (dressed.stage.camera.clone(), dress.fit && seen.is_none());
        let size = (size.0, size.1, 1);
        Ok(Viewer {
            gpu,
            dress: dress.clone(),
            dressed,
            home,
            air: Air::default(),
            effects,
            renderer,
            ability: None,
            size,
            finer: FINER,
            slow: 0,
            pace: 0.0,
            faces,
            empty,
        })
    }

    /// Loads an ability's particle effects on demand (never during `Viewer::open`), or deactivates
    /// them when `None`. Reuses the already-loaded models and shader library.
    pub fn set_ability(&mut self, files: &Files, library: &mut Library, ability: Option<&HeroAbility>) -> Result<()> {
        if self.ability.as_ref() == ability {
            return Ok(());
        }
        // left as it is when he goes back to standing: he may still be on his way out of the clip
        if let Some(ab) = ability {
            self.dressed.level(ab.clip.as_deref());
        }
        let Some(ab) = ability else {
            self.ability = None;
            self.effects.clear_abilities();
            return Ok(());
        };
        if ab.effects.is_empty() {
            self.ability = Some(ab.clone());
            self.effects.clear_abilities();
            return Ok(());
        }
        let (w, h, finer) = self.size;
        let px = (w * finer, h * finer);
        let figures = self.dressed.figures(&mut Air::default(), ab.clip.as_deref(), 0.0, 0.0);
        let mut effects = self.dressed.effects_with_ability(files, &self.dress, Some(ab));
        let whole = (px, [0.0, 0.0, px.0 as f32, px.1 as f32]);
        let scene = assemble(files, library, self.dress.backdrop.as_ref(), &figures, &mut effects, &self.dressed.stage, whole)?;
        let mut renderer = Renderer::new(self.gpu.clone(), &scene, 4)?;
        if w > 16 || h > 16 || finer > 1 {
            renderer.resize_finer(w, h, finer)?;
        }
        self.faces = faces(&figures);
        self.effects = effects;
        self.renderer = renderer;
        self.ability = Some(ab.clone());
        Ok(())
    }

    /// Nothing of what was asked for can be seen.
    pub fn is_empty(&self) -> bool {
        self.empty
    }

    /// The camera the game gives this hero.
    pub fn camera(&self) -> &Camera {
        &self.home
    }

    /// How wide a picture has to be, in heights, for all of what is on its own there to be in sight.
    pub fn wide(&self) -> Option<f32> {
        self.dressed.wide
    }

    /// How far below the middle of the picture a creature stands, in halves of the height.
    pub fn low(&self) -> f32 {
        self.dressed.low
    }

    /// Items left out, because their models could not be read.
    pub fn missing(&self) -> &[String] {
        &self.dressed.missing
    }

    /// How many draw calls a frame takes.
    pub fn draws(&self) -> usize {
        self.renderer.draws()
    }

    /// Why some particles are not drawn, and how many renderers each reason leaves out.
    pub fn undrawn(&self) -> &BTreeMap<String, usize> {
        &self.effects.undrawn
    }

    /// How many particles the last frame had.
    pub fn particles(&self) -> usize {
        self.effects.count()
    }

    /// How long a clip of the hero's lasts, in seconds.
    pub fn length(&self, clip: &str) -> Option<f32> {
        self.dressed.length(clip)
    }

    /// The particles go on by a time with nothing drawn.
    pub fn run(&mut self, seconds: f32) {
        self.dressed.figures(&mut self.air, None, 0.0, 0.0);
        for _ in 0..(seconds / EFFECT_STEP) as i32 {
            self.dressed.blow_on(&mut self.effects, &self.air, EFFECT_STEP.into());
        }
    }

    /// RGBA rows from the top, sRGB, the colour already multiplied by alpha.
    pub fn frame(&mut self, shot: &Shot) -> Result<Vec<u8>> {
        self.frame_with(shot, None)
    }

    /// Same as [`Viewer::frame`], while an ability plays at `ability_seconds` into its cycle.
    pub fn frame_ability(&mut self, shot: &Shot, ability_seconds: f32) -> Result<Vec<u8>> {
        self.frame_with(shot, Some(ability_seconds))
    }

    fn frame_with(&mut self, shot: &Shot, ability_seconds: Option<f32>) -> Result<Vec<u8>> {
        let began = Instant::now();
        let largest = shot.width.max(shot.height) * self.finer;
        let finer = if largest <= LARGEST { self.finer } else { 1 };
        let size = (shot.width, shot.height, finer);
        let anew = size != self.size;
        if anew {
            self.renderer.resize_finer(size.0, size.1, size.2)?;
            self.size = size;
        }
        let pixels = self.drawn(shot, ability_seconds, [size.0 * finer, size.1 * finer])?;
        // the first of a size is slow on any card
        self.slow = if began.elapsed() > SLOW && !anew { self.slow + 1 } else { 0 };
        if self.slow >= SLOW_FRAMES {
            self.finer = 1;
        }
        Ok(pixels)
    }

    fn drawn(&mut self, shot: &Shot, ability_seconds: Option<f32>, size: [u32; 2]) -> Result<Vec<u8>> {
        let (width, height) = (size[0] as f32, size[1] as f32);
        self.dressed.stage.camera = shot.camera.clone().away_from(&self.home);
        if shot.passed <= 0.0 {
            self.air.still(shot.clip.as_deref());
        } else if self.air.over(shot.clip.as_deref(), shot.seconds) {
            self.effects.start_over();
        }
        let figures = self.dressed.figures(&mut self.air, shot.clip.as_deref(), shot.seconds, shot.turn);
        let sheet = faces_size(&figures);
        let viewport = [0.0, 0.0, width, height];
        let view = self.dressed.stage.view([width, height], viewport, sheet, shot.seconds);
        self.renderer.set_buffer(VIEW_BUFFER, &view)?;
        if let Some(lamp) = self.dressed.stage.view_of_lamp(sheet, shot.seconds) {
            self.renderer.set_buffer(LAMP_BUFFER, &lamp)?;
        }
        let fade_home = if ability_seconds.is_some() { &self.dressed.stage.camera } else { &self.home };
        self.renderer.set_buffer(FADE_BUFFER, &fade(fade_home, &self.dressed.stage.camera, [width, height]))?;
        self.renderer.set_buffer(BONES_BUFFER, &bones(&figures))?;
        let faces = faces(&figures);
        if faces != self.faces {
            self.renderer.set_image(FACES_IMAGE, sheet, &faces)?;
            self.faces = faces;
        }
        drop(figures);
        self.pace = even(self.pace, shot.passed);
        let passed = f64::from(self.pace);
        self.dressed.blow_on_ability(&mut self.effects, &self.air, passed, ability_seconds);
        if shot.passed <= 0.0 {
            // a standalone still shot should jump straight to this pose's visibility
            self.effects.clear_visibility();
        }
        let plan = self.effects.visibility_plan();
        if plan.probes.is_empty() {
            self.effects.show(&mut self.renderer)?;
            return self.renderer.render();
        }
        self.effects.show(&mut self.renderer)?;
        let camera = &self.dressed.stage.camera;
        if plan.first {
            // first answer jumps straight to its value so a single frame does not show the fallback
            let (_, shares) = self.renderer.render_with_probes(camera, viewport, &plan.probes)?;
            self.effects.apply_visibility(&plan, &shares, passed);
            self.effects.show(&mut self.renderer)?;
            return self.renderer.render();
        }
        let (pixels, shares) = self.renderer.render_with_probes(camera, viewport, &plan.probes)?;
        self.effects.apply_visibility(&plan, &shares, passed);
        Ok(pixels)
    }
}

/// The particles' next step, after one of `pace`, when `passed` seconds went by. A system's look hangs
/// on the length of its step in many small ways, and with the frames' own, which come early and late,
/// most effects flickered; this one follows them slowly and in the long run takes as much time.
fn even(pace: f32, passed: f32) -> f32 {
    // a still picture, the first frame, or a pause
    if passed <= 0.0 || pace <= 0.0 || passed > pace * 8.0 {
        return passed;
    }
    pace + (passed - pace) * 0.04
}
