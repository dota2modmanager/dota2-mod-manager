//! The shader files read so far, kept between heroes: their tables are what takes the longest to
//! read of all a hero needs, and most heroes draw with the same two or three.

use std::collections::HashMap;
use std::sync::Arc;

use crate::assembly::Files;
use crate::cards::CARDS;
use crate::vcs::{features, ShaderFile};
use crate::{Error, Result};

/// Both stages of a shader and the material switches it knows.
pub struct Shaders {
    pub features: Vec<String>,
    pub vertex: ShaderFile,
    pub pixel: ShaderFile,
}

#[derive(Default)]
pub struct Library {
    read: HashMap<String, Arc<Shaders>>,
}

/// What every hero's loadout draws with: the pedestal the first, the heroes and their items the
/// second, the particles the third.
const USUAL: [&str; 3] = ["global_lit_simple", "hero", CARDS];

impl Library {
    /// Reads what most heroes need, ahead of them and all at once.
    pub fn prepare(&mut self, files: &Files) {
        let missing = USUAL.into_iter().filter(|name| !self.read.contains_key(*name));
        let missing: Vec<_> = missing.map(|name| (name, packed(name, files))).collect();
        let dll = files.material_system;
        let read: Vec<_> = std::thread::scope(|s| {
            let each = |(name, packed)| (name, s.spawn(move || unpacked(name, packed?, dll)));
            let threads: Vec<_> = missing.into_iter().map(each).collect();
            threads.into_iter().map(|(name, t)| (name, t.join())).collect()
        });
        // one that fails here fails again, with its reason, for the hero that needs it
        for (name, shaders) in read {
            if let Ok(Ok(shaders)) = shaders {
                self.read.insert(name.to_string(), Arc::new(shaders));
            }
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

/// The files of a shader: its features, then both stages.
fn packed(name: &str, files: &Files) -> Result<[Vec<u8>; 3]> {
    let read = |stage: &str| {
        let path = format!("shaders/vfx/{name}_vulkan_50_{stage}.vcs");
        (files.shaders)(&path).ok_or_else(|| Error::Shader(format!("no {path}")))
    };
    Ok([read("features")?, read("vs")?, read("ps")?])
}

fn unpacked(name: &str, [names, vertex, pixel]: [Vec<u8>; 3], dll: &[u8]) -> Result<Shaders> {
    let (vertex, pixel) = std::thread::scope(|s| {
        let vertex = s.spawn(|| ShaderFile::read(vertex, dll));
        let pixel = ShaderFile::read(pixel, dll);
        (vertex.join().unwrap_or_else(|_| Err(Error::Shader(format!("{name} could not be read")))), pixel)
    });
    Ok(Shaders { features: features(&names)?, vertex: vertex?, pixel: pixel? })
}
