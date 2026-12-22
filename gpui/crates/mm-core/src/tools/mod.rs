//! Valve's tools and the programs the app runs: the resource compiler, Wine, Workshop Tools, the creator.

pub mod creator;
pub mod creator_preview;
pub mod creator_upload;
pub mod ffmpeg;
pub mod own_compiler;
pub mod own_work;
pub mod resource_compiler;
pub mod run_process;
pub mod toolchain;
/// Only the comparisons with ValveResourceFormat run it: the app reads the game itself.
#[cfg(test)]
pub mod vrf;
pub mod wine;
pub mod workshop_tools;
