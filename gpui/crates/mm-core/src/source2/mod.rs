//! A compiled Source 2 model read into plain data: its meshes, skeleton, clips and faces. What
//! the Vulkan renderer draws (mm-render) and what the GLB export writes (model_glb_native.rs)
//! both start from here, so the file formats are read once.

pub mod animation;
pub mod face;
pub mod model;
