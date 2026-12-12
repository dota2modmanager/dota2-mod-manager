//! Tidehunter's frame built from the game's files against the same frame captured from the game.
//!
//! Runs where both are at hand: MM_TEST_GAME is the folder `game`, MM_TEST_CAPTURE a folder made by
//! tools/re/rd_bundle.py from a capture of the hero's loadout page with shader quality low.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

use ash::vk;
use mm_core::vpk::Index;
use mm_render::material::{Frame, Material, Program, TextureFrom};
use mm_render::texture;
use mm_render::vcs::{features, ShaderFile};
use serde_json::Value;

struct Game {
    root: PathBuf,
    pak: Index,
    shaders: Index,
}

impl Game {
    fn file(&self, path: &str) -> Vec<u8> {
        self.pak.read(path).unwrap().unwrap_or_else(|| panic!("no {path}"))
    }

    fn shader(&self, name: &str, stage: &str) -> Vec<u8> {
        self.shaders.read(&format!("shaders/vfx/{name}_vulkan_50_{stage}.vcs")).unwrap().unwrap()
    }
}

fn at_hand() -> Option<(Game, PathBuf, Vec<Value>)> {
    let root = PathBuf::from(std::env::var("MM_TEST_GAME").ok()?);
    let capture = PathBuf::from(std::env::var("MM_TEST_CAPTURE").ok()?);
    let game = Game {
        pak: Index::open(&root.join("dota/pak01_dir.vpk")).unwrap(),
        shaders: Index::open(&root.join("dota/shaders_vulkan_dir.vpk")).unwrap(),
        root,
    };
    let bundle = serde_json::from_slice(&std::fs::read(capture.join("bundle.json")).unwrap()).unwrap();
    Some((game, capture, bundle))
}

fn blob(capture: &Path, name: &Value) -> Vec<u8> {
    std::fs::read(capture.join(name.as_str().unwrap())).unwrap()
}

fn slot(list: &Value, set: u64, bind: u64) -> Option<&Value> {
    list.as_array().unwrap().iter().find(|x| x["set"] == set && x["bind"] == bind)
}

fn same_stage(what: &str, capture: &Path, theirs: &Value, ours: &Program, set: u64) {
    let code: Vec<u8> = ours.spirv.iter().flat_map(|w| w.to_le_bytes()).collect();
    assert!(code == blob(capture, &theirs["spv"]), "{what}: another variant of the shader");
    if let Some(buffer) = slot(&theirs["ubo"], set, 0) {
        let want = blob(capture, &buffer["data"]);
        let floats = |b: &[u8]| -> Vec<f32> { b.as_chunks::<4>().0.iter().map(|w| f32::from_le_bytes(*w)).collect() };
        let (want, got) = (floats(&want), floats(&ours.constants));
        assert_eq!(want.len(), got.len(), "{what}: the size of the constants");
        let off: Vec<_> = (0..want.len())
            .filter(|&i| (want[i] - got[i]).abs() > 1e-6 && want[i].to_bits() != got[i].to_bits())
            .map(|i| (i, want[i], got[i]))
            .collect();
        assert!(off.is_empty(), "{what}: constants (place, the game's, ours) {off:?}");
    }
}

#[test]
fn materials_match_the_capture() {
    let Some((game, capture, bundle)) = at_hand() else { return };
    let dll = std::fs::read(game.root.join("bin/win64/materialsystem2.dll")).unwrap();
    let base = "materials/models/heroes";
    for (event, path, morph, weights) in [
        (642, "pedestal/loadout_pedestal_bricks", 0, 3),
        (644, "pedestal/pedestal_2_color", 0, 3),
        (675, "tidehunter/tidehunter", 1, 4),
        (681, "tidehunter/belt", 0, 4),
        (686, "tidehunter/anchor", 0, 2),
        (691, "tidehunter/fish", 0, 4),
        (696, "tidehunter/bracer", 0, 2),
    ] {
        let draw = bundle.iter().find(|d| d["eid"] == event).unwrap();
        let material = Material::read(&game.file(&format!("{base}/{path}.vmat_c"))).unwrap();
        let names = features(&game.shader(material.shader(), "features")).unwrap();
        let on = |s: &str, v| (s.to_string(), v);
        let frame = Frame {
            switches: vec![
                on("S_MODE_FORWARD", 1),
                on("D_MORPH", morph),
                on("D_FORCE_FOG_IN_FORWARD", 1),
                on("D_BLEND_WEIGHT_COUNT", weights),
                on("D_COMPRESSED_NORMALS_AND_TANGENTS", 1),
            ],
            ..Default::default()
        };
        for (stage, set) in [("vs", 0), ("ps", 1)] {
            let shader = ShaderFile::read(game.shader(material.shader(), stage), &dll).unwrap();
            let ours = material.program(&shader, &names, &frame).unwrap();
            let theirs = &draw["stages"][stage];
            same_stage(&format!("{path} {stage}"), &capture, theirs, &ours, set);
            for slot in theirs["ro"].as_array().unwrap().iter().filter(|s| s["set"] == 1 && s["tex"].is_object()) {
                let what = format!("{path} binding {}", slot["bind"]);
                let t = ours.textures.iter().find(|t| t.set == 1 && t.binding == slot["bind"]).expect(&what);
                let TextureFrom::File(file) = &t.from else { panic!("{what}: {t:?}") };
                let image = texture::read(&game.file(&format!("{file}_c")), t.srgb).unwrap();
                assert_eq!(
                    (image.width, image.height),
                    (slot["tex"]["w"].as_u64().unwrap() as u32, slot["tex"]["h"].as_u64().unwrap() as u32),
                    "{what}"
                );
                assert_eq!(
                    format!("{:?}", image.format).contains("SRGB"),
                    slot["view"]["fmt"].as_str().unwrap().contains("SRGB"),
                    "{what}"
                );
                let subs = slot["tex"]["subs"].as_array().unwrap();
                assert_eq!(image.mips.len(), subs.len(), "{what}: mips");
                for (m, s) in image.mips.iter().zip(subs) {
                    assert!(*m == blob(&capture, &s["data"]), "{what}: the pixels of a mip");
                }
            }
            for s in theirs["samp"].as_array().unwrap() {
                let what = format!("{path} sampler {} {}", s["set"], s["bind"]);
                let (_, _, got) = ours.samplers.iter().find(|x| x.0 == s["set"] && x.1 == s["bind"]).expect(&what);
                let address = |a: &Value| match a.as_str().unwrap() {
                    "Wrap" => vk::SamplerAddressMode::REPEAT,
                    "ClampEdge" => vk::SamplerAddressMode::CLAMP_TO_EDGE,
                    "ClampBorder" => vk::SamplerAddressMode::CLAMP_TO_BORDER,
                    other => panic!("{what}: {other}"),
                };
                assert_eq!(
                    got.address.to_vec(),
                    s["addr"].as_array().unwrap().iter().map(address).collect::<Vec<_>>(),
                    "{what}"
                );
                assert_eq!(f64::from(got.anisotropy), s["aniso"].as_f64().unwrap(), "{what}");
                assert_eq!(got.compare.is_some(), s["func"] == "Comparison", "{what}");
                assert_eq!(got.border == vk::BorderColor::FLOAT_OPAQUE_WHITE, s["border"][0] == 1.0, "{what}");
            }
        }
    }
}

/// Every hero and item material of the game goes through, with its textures.
#[test]
#[ignore = "reads thousands of files, run with --release"]
fn materials_of_the_game_are_built() {
    let Some((game, ..)) = at_hand() else { return };
    let dll = std::fs::read(game.root.join("bin/win64/materialsystem2.dll")).unwrap();
    let mut shaders: HashMap<String, Option<(Vec<String>, ShaderFile, ShaderFile)>> = HashMap::new();
    let mut textures = HashSet::new();
    let mut built = 0;
    let mut failed: BTreeMap<String, (usize, String)> = BTreeMap::new();
    let mut fail = |why: String, path: &str| failed.entry(why).or_insert((0, path.to_string())).0 += 1;
    let frame = Frame { switches: vec![("S_MODE_FORWARD".into(), 1)], ..Default::default() };
    let paths = game.pak.paths().filter(|p| {
        p.ends_with(".vmat_c") && (p.starts_with("materials/models/heroes") || p.starts_with("materials/models/items"))
    });
    for path in paths {
        let material = match Material::read(&game.file(path)) {
            Ok(m) => m,
            Err(e) => {
                fail(format!("material: {e}"), path);
                continue;
            }
        };
        let name = material.shader().to_string();
        let known = shaders.entry(name.clone()).or_insert_with(|| {
            let read = |stage: &str| game.shaders.read(&format!("shaders/vfx/{name}_vulkan_50_{stage}.vcs")).unwrap();
            let open = |file| ShaderFile::read(file, &dll).unwrap();
            Some((features(&read("features")?).unwrap(), open(read("vs")?), open(read("ps")?)))
        });
        let Some((names, vs, ps)) = known else {
            fail(format!("shader: no {name}"), path);
            continue;
        };
        for shader in [vs, ps] {
            match material.program(shader, names, &frame) {
                Ok(p) => {
                    built += 1;
                    textures.extend(p.textures.into_iter().filter_map(|t| match t.from {
                        TextureFrom::File(f) => Some(f),
                        _ => None,
                    }));
                }
                Err(e) => fail(format!("{name}: {e}"), path),
            }
        }
    }
    let (count, mut gone) = (textures.len(), 0);
    for t in textures {
        match game.pak.read(&format!("{t}_c")).unwrap() {
            Some(f) => {
                if let Err(e) = texture::read(&f, false) {
                    fail(format!("texture: {e}"), &t);
                }
            }
            // some old items name a picture the game no longer has
            None => gone += 1,
        }
    }
    println!("{built} stages, {count} textures, {gone} of them gone");
    for (why, (n, example)) in &failed {
        println!("{n} {why} ({example})");
    }
    assert!(built > 10_000 && failed.is_empty());
}
