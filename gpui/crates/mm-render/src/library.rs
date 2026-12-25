//! The shader files read so far, kept between heroes: their tables are what takes the longest to
//! read of all a hero needs, and most heroes draw with the same two or three.

use std::collections::HashMap;
use std::sync::Arc;

use crate::assembly::Files;
use crate::cards::CARDS;
use crate::states::States;
use crate::vcs::{features, in_scene, states, ShaderFile};
use crate::{Error, Result};

/// Both stages of a shader and the material switches it knows.
pub struct Shaders {
    pub features: Vec<String>,
    /// Whether it draws things of the scene, not the whole screen.
    pub in_scene: bool,
    pub vertex: ShaderFile,
    pub pixel: ShaderFile,
    pub states: States,
}

#[derive(Default)]
pub struct Library {
    read: HashMap<String, Arc<Shaders>>,
}

/// What every hero's loadout draws with: the pedestal the first, the heroes and their items the
/// second, the particles the third.
const USUAL: [&str; 3] = ["global_lit_simple", "hero", CARDS];

impl Library {
    /// Reads what most heroes need, ahead of them. One after another: a shader's tables take up to
    /// half a gigabyte while they are read, and all at once took them all together.
    pub fn prepare(&mut self, files: &Files) {
        for name in USUAL {
            // one that fails here fails again, with its reason, for the hero that needs it
            let _ = self.shaders(name, files);
        }
    }

    pub fn shaders(&mut self, name: &str, files: &Files) -> Result<Arc<Shaders>> {
        if let Some(known) = self.read.get(name) {
            return Ok(known.clone());
        }
        let all = Arc::new(unpacked(name, packed(name, files)?, files.material_system)?);
        self.read.insert(name.to_string(), all.clone());
        Ok(all)
    }
}

/// The files of a shader: its features, both stages, and the states where they have a file of their own.
struct Packed {
    features: Vec<u8>,
    vertex: Vec<u8>,
    pixel: Vec<u8>,
    states: Option<Vec<u8>>,
}

fn packed(name: &str, files: &Files) -> Result<Packed> {
    let path = |part: &str| format!("shaders/vfx/{name}_vulkan_50_{part}.vcs");
    let read = |part| (files.shaders)(&path(part)).ok_or_else(|| Error::Shader(format!("no {}", path(part))));
    Ok(Packed {
        features: read("features")?,
        vertex: read("vs")?,
        pixel: read("ps")?,
        states: (files.shaders)(&path("psrs")),
    })
}

fn unpacked(name: &str, files: Packed, dll: &[u8]) -> Result<Shaders> {
    let Packed { features: names, vertex, pixel, states: apart } = files;
    let (vertex, pixel) = std::thread::scope(|s| {
        let vertex = s.spawn(|| ShaderFile::read(vertex, dll));
        let pixel = ShaderFile::read_with(pixel, dll, apart.is_none());
        (vertex.join().unwrap_or_else(|_| Err(Error::Shader(format!("{name} could not be read")))), pixel)
    });
    let mut pixel = pixel?;
    let states = match (apart, pixel.take_states()) {
        (Some(file), _) => states(&file)?,
        (None, Some(own)) => own,
        (None, None) => return Err(Error::Shader(format!("{name} has no states"))),
    };
    Ok(Shaders { in_scene: in_scene(&names)?, features: features(&names)?, vertex: vertex?, pixel, states })
}
