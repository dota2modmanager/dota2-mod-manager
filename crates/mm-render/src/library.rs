//! The shader files read so far, kept between heroes: their tables are what takes the longest to
//! read of all a hero needs, and most heroes draw with the same two or three.

use std::collections::HashMap;
use std::sync::Arc;

use crate::assembly::Files;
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

impl Library {
    pub fn shaders(&mut self, name: &str, files: &Files) -> Result<Arc<Shaders>> {
        if let Some(known) = self.read.get(name) {
            return Ok(known.clone());
        }
        let read = |stage: &str| {
            let path = format!("shaders/vfx/{name}_vulkan_50_{stage}.vcs");
            (files.shaders)(&path).ok_or_else(|| Error::Shader(format!("no {path}")))
        };
        let (names, vertex, pixel) = (read("features")?, read("vs")?, read("ps")?);
        let dll = files.material_system;
        let (vertex, pixel) = std::thread::scope(|s| {
            let vertex = s.spawn(|| ShaderFile::read(vertex, dll));
            let pixel = ShaderFile::read(pixel, dll);
            (vertex.join().unwrap_or_else(|_| Err(Error::Shader(format!("{name} could not be read")))), pixel)
        });
        let all = Arc::new(Shaders { features: features(&names)?, vertex: vertex?, pixel: pixel? });
        self.read.insert(name.to_string(), all.clone());
        Ok(all)
    }
}
