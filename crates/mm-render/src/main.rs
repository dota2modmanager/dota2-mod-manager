//! The renderer from the command line, for working on it.
//!
//! ```text
//! mm-render replay <folder of tools/re/rd_bundle.py> <out.png> [--until <event>] [--size WxH]
//! mm-render shader <game folder> <name> <vs|ps> <out.spv> [SWITCH=value ...]
//! ```

mod replay;

use std::path::Path;

type AnyError = Box<dyn std::error::Error>;

const USAGE: &str = "mm-render replay <folder> <out.png> [--until <event>] [--size WxH]
mm-render shader <game folder> <name> <vs|ps> <out.spv> [SWITCH=value ...]";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let done = match args.as_slice() {
        ["replay", folder, out, rest @ ..] => replay::run(Path::new(folder), Path::new(out), rest),
        ["shader", game, name, stage, out, on @ ..] => shader(Path::new(game), name, stage, Path::new(out), on),
        _ => Err(USAGE.into()),
    };
    if let Err(e) = done {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

fn shader(game: &Path, name: &str, stage: &str, out: &Path, switches: &[&str]) -> Result<(), AnyError> {
    let path = format!("shaders/vfx/{name}_vulkan_50_{stage}.vcs");
    let mut file = None;
    for pak in ["dota/shaders_vulkan_dir.vpk", "core/shaders_vulkan_dir.vpk"] {
        let pak = game.join(pak);
        if file.is_none() && pak.exists() {
            file = mm_core::vpk::Index::open(&pak)?.read(&path)?;
        }
    }
    let file = file.ok_or("no such shader: is the Vulkan add-on installed?")?;
    let dll = std::fs::read(game.join("bin/win64/materialsystem2.dll"))?;
    let mut on = Vec::new();
    for s in switches {
        let (name, value) = s.split_once('=').ok_or("a switch is NAME=value")?;
        on.push((name, value.parse()?));
    }
    let words = mm_render::vcs::ShaderFile::read(file, &dll)?.compiled(&on)?.spirv;
    std::fs::write(out, words.iter().flat_map(|w| w.to_le_bytes()).collect::<Vec<_>>())?;
    println!("{} bytes", words.len() * 4);
    Ok(())
}
