//! modkit: making a Dota 2 mod, as a program of its own and as a part of mm-ci. It needs the game
//! and nothing else; a model of your own comes to it as a glb from Blender.

use std::io::Write;

/// Where a command prints.
pub type Out<'a> = &'a mut dyn Write;

/// A line of a command's answer; a closed pipe stops the command.
macro_rules! tell {
    ($out:expr, $($arg:tt)*) => {
        writeln!($out, $($arg)*).map_err(|e| e.to_string())?
    };
}

mod animate;
mod catalog;
mod check;
mod clips;
mod commands;
mod compare;
mod craft;
#[cfg(test)]
mod craft_tests;
pub mod dress;
mod explain;
pub mod game;
pub mod hear;
#[cfg(feature = "look")]
mod look;
mod loose;
mod mesh;
#[cfg(test)]
mod mesh_tests;
mod paint;
mod paks;
pub mod parts;
mod pictures;
#[cfg(feature = "look")]
mod sheet;
#[cfg(test)]
mod skill_tests;
mod sounds;
mod steps;
#[cfg(test)]
mod tests;
pub mod tools;

pub use steps::run;

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
