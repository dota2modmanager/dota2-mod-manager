//! The hero preview drawn off screen through Vulkan, with Valve's own shaders read from the
//! player's disk (the free "Dota 2 - Vulkan support" add-on). Nothing of Valve's is shipped.
//!
//! `vcs` takes a shader variant out of the game's files, `scene` says what to draw, `renderer`
//! draws it and gives the pixels back. README.md says what is done and what is next.

pub mod animation;
pub mod assembly;
pub mod backdrop;
mod blob;
mod cable;
mod cards;
pub mod cloth;
pub mod effects;
pub mod expression;
pub mod face;
mod flock;
pub mod gems;
mod glow;
mod gpu;
mod floor;
mod lamps;
pub mod library;
pub mod loadout;
pub mod map;
pub mod map_fx;
pub mod map_light;
pub mod material;
pub mod model;
pub mod paint;
pub mod particle;
pub mod pose;
pub mod prop;
pub mod renderer;
pub mod scene;
pub mod spirv;
pub mod states;
pub mod stage;
pub mod tables;
pub mod texture;
pub mod vcs;
pub mod viewer;

pub use ash::vk;
pub use gpu::Gpu;
pub use renderer::Renderer;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("no Vulkan on this machine: {0}")]
    NoVulkan(String),
    #[error("vulkan: {0}")]
    Vk(#[from] vk::Result),
    #[error("scene: {0}")]
    Scene(String),
    #[error("shader: {0}")]
    Shader(String),
    #[error("material: {0}")]
    Material(String),
    #[error("texture: {0}")]
    Texture(String),
}

pub type Result<T> = std::result::Result<T, Error>;

/// RGBA rows into the BGRA rows a window's picture takes, each pixel made solid. It lives here
/// because this crate is built for speed in a debug build and the window's is not: the swap over
/// a whole frame took longer there than drawing it.
pub fn bgra_solid(pixels: &mut [u8]) {
    for p in pixels.as_chunks_mut::<4>().0 {
        p.swap(0, 2);
        p[3] = 255;
    }
}
