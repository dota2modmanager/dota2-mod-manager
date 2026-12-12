//! A dressed hero kept on the GPU and drawn again for each moment, turn and camera. Between frames
//! only the camera's buffer, the bones and the faces change.

use std::sync::Arc;

use crate::assembly::{assemble, bones, faces, faces_size, Files, BONES_BUFFER, FACES_IMAGE, VIEW_BUFFER};
use crate::gpu::Gpu;
use crate::library::Library;
use crate::loadout::{Air, Dress, Dressed};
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
    pub camera: Camera,
    pub width: u32,
    pub height: u32,
}

pub struct Viewer {
    dressed: Dressed,
    air: Air,
    renderer: Renderer,
    size: (u32, u32),
    /// The faces as the GPU has them.
    faces: Vec<u8>,
}

impl Viewer {
    pub fn open(gpu: Arc<Gpu>, files: &Files, library: &mut Library, dress: &Dress) -> Result<Viewer> {
        let dressed = Dressed::read(files, dress)?;
        // a frame brings the size it wants
        let size = (16, 16);
        let figures = dressed.figures(&mut Air::default(), None, 0.0, 0.0);
        let scene = assemble(files, library, &figures, &dressed.stage, size, [0.0, 0.0, 16.0, 16.0])?;
        let renderer = Renderer::new(gpu, &scene, 4)?;
        let faces = faces(&figures);
        drop(figures);
        Ok(Viewer { dressed, air: Air::default(), renderer, size, faces })
    }

    /// The camera the game gives this hero.
    pub fn camera(&self) -> &Camera {
        &self.dressed.stage.camera
    }

    /// Items left out, because their models could not be read.
    pub fn missing(&self) -> &[String] {
        &self.dressed.missing
    }

    /// How many draw calls a frame takes.
    pub fn draws(&self) -> usize {
        self.renderer.draws()
    }

    /// How long a clip of the hero's lasts, in seconds.
    pub fn length(&self, clip: &str) -> Option<f32> {
        self.dressed.length(clip)
    }

    /// RGBA rows from the top, sRGB, the colour already multiplied by alpha.
    pub fn frame(&mut self, shot: &Shot) -> Result<Vec<u8>> {
        let size = (shot.width, shot.height);
        if size != self.size {
            self.renderer.resize(size.0, size.1)?;
            self.size = size;
        }
        let (width, height) = (size.0 as f32, size.1 as f32);
        self.dressed.stage.camera = shot.camera.clone();
        let figures = self.dressed.figures(&mut self.air, shot.clip.as_deref(), shot.seconds, shot.turn);
        let sheet = faces_size(&figures);
        let view = self.dressed.stage.view([width, height], [0.0, 0.0, width, height], sheet, shot.seconds);
        self.renderer.set_buffer(VIEW_BUFFER, &view)?;
        self.renderer.set_buffer(BONES_BUFFER, &bones(&figures))?;
        let faces = faces(&figures);
        if faces != self.faces {
            self.renderer.set_image(FACES_IMAGE, sheet, &faces)?;
            self.faces = faces;
        }
        self.renderer.render()
    }
}
