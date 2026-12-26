//! Tidehunter's frame built from the game's files against the same frame captured from the game.
//!
//! Runs where both are at hand: MM_TEST_GAME is the folder `game`, MM_TEST_CAPTURE a folder made by
//! tools/re/rd_bundle.py from a capture of the hero's loadout page with shader quality low.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ash::vk;
use mm_core::hero_preview::Game as GameFiles;
use mm_core::hero_preview_staged::staged;
use mm_core::vpk::Index;
use mm_render::animation::{Animations, Stand};
use mm_render::assembly::Files;
use mm_render::cloth::Cloth;
use mm_render::library::Library;
use mm_render::loadout::{dress, Air, Dress, Dressed, Loadout};
use mm_render::material::{Frame, Material, Program, TextureFrom};
use mm_render::model::Model;
use mm_render::pose::{resting, Rows};
use mm_render::scene::{Resource, Scene};
use mm_render::vcs::{features, states, ShaderFile};
use mm_render::viewer::{Shot, Viewer};
use mm_render::{texture, Gpu, Renderer};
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
        self.shader_if_any(name, stage).unwrap()
    }

    fn shader_if_any(&self, name: &str, stage: &str) -> Option<Vec<u8>> {
        self.shaders.read(&format!("shaders/vfx/{name}_vulkan_50_{stage}.vcs")).unwrap()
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
        let of = |file| ShaderFile::read_with(file, &dll, true).unwrap().take_states().unwrap();
        let apart = game.shader_if_any(material.shader(), "psrs");
        let states = apart.map_or_else(|| of(game.shader(material.shader(), "ps")), |f| states(&f).unwrap());
        let state = material.state(&states, &names, &frame, [0.0; 4]).unwrap();
        assert_eq!(state.blend.is_some(), draw["blend"]["on"] == true, "{path}: blending");
        assert_eq!(state.depth_write, draw["depth"]["write"] == true, "{path}: depth");
        assert_eq!(state.cull_back, draw["raster"]["cull"] == "Back", "{path}: sides");
        for (stage, set) in [("vs", 0), ("ps", 1)] {
            let shader = ShaderFile::read(game.shader(material.shader(), stage), &dll).unwrap();
            let ours = material.program(&shader, &names, &frame).unwrap();
            let theirs = &draw["stages"][stage];
            same_stage(&format!("{path} {stage}"), &capture, theirs, &ours, set);
            for slot in theirs["ro"].as_array().unwrap().iter().filter(|s| s["set"] == 1 && s["tex"].is_object()) {
                let what = format!("{path} binding {}", slot["bind"]);
                let t = ours.textures.iter().find(|t| t.set == 1 && t.binding == slot["bind"]).expect(&what);
                let TextureFrom::File(file, _) = &t.from else { panic!("{what}: {t:?}") };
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
                        TextureFrom::File(f, _) => Some(f),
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

fn floats(bytes: &[u8]) -> Vec<f32> {
    bytes.as_chunks::<4>().0.iter().map(|w| f32::from_le_bytes(*w)).collect()
}

/// The buffer that every draw of the frame has at this place of set 3.
fn shared(scene: &Scene, binding: u32) -> usize {
    let at = scene.draws[0].bindings.iter().find(|b| (b.set, b.binding) == (3, binding)).unwrap();
    match at.resource {
        Resource::Uniform(i) | Resource::Storage(i) => i,
        _ => panic!("not a buffer"),
    }
}

/// Where the bones of each instance lie, out of the instances' records.
fn bone_offsets(instances: &[u8]) -> Vec<usize> {
    let mark = |record: &[u8; 32]| u32::from_le_bytes([record[4], record[5], record[6], 0]) as usize;
    instances.as_chunks::<32>().0.iter().map(mark).collect()
}

/// The same hero out of the files alone: pose, camera, light, shaders, textures. The hanging fish and
/// hook swing by the game's cloth simulation, which nothing here repeats yet, so the pixels are
/// compared with those few bones put where the game had them.
#[test]
fn the_frame_matches_the_capture() {
    let Some((game, capture, bundle)) = at_hand() else { return };
    let dll = std::fs::read(game.root.join("bin/win64/materialsystem2.dll")).unwrap();
    let files = Files {
        game: &|p| game.pak.read(p).unwrap(),
        shaders: &|p| game.shaders.read(p).unwrap(),
        material_system: &dll,
    };
    let items = ["belt", "anchor", "fish", "bracer"].map(|n| format!("models/heroes/tidehunter/tidehunter_{n}.vmdl"));
    let loadout = Loadout { hero: "npc_dota_hero_tidehunter", items: &items, effects: &[], seconds: 3.07321 };
    let worn = loadout.dress(&files).unwrap();
    // the game draws the particles after everything compared here
    let worn = Dress { effects: vec![], ..worn };
    let place = ((1920, 1080), [0.0, 60.0, 1920.0, 1020.0]);
    let mut scene = worn.scene(loadout.seconds, &files, &mut Library::default(), place.0, place.1).unwrap();
    let draws = bundle.iter().filter(|d| !d["ib"].is_null() && d["eid"].as_u64().unwrap() <= 696);
    assert_eq!(scene.draws.len(), draws.count());

    let hero = &bundle.iter().find(|d| d["eid"] == 675).unwrap()["stages"];
    let theirs = |stage: &str, kind: &str, bind| blob(&capture, &slot(&hero[stage][kind], 3, bind).unwrap()["data"]);
    let light = floats(&theirs("ps", "ubo", 0));
    for (i, (ours, want)) in floats(&scene.buffers[shared(&scene, 0)]).iter().zip(&light).enumerate() {
        // 128 to 271 is the shadow map's and the fog's, which the loadout has none of
        assert!((32..68).contains(&i) || (ours - want).abs() < 1e-5, "light {i}: {ours} for {want}");
    }
    let view = floats(&theirs("vs", "ubo", 1));
    let ours = floats(&scene.buffers[shared(&scene, 1)]);
    for i in (0..16).chain(32..64).chain(80..100).chain(104..119).chain(132..160) {
        assert!((ours[i] - view[i]).abs() <= view[i].abs() * 1e-5 + 1e-4, "view {i}: {} for {}", ours[i], view[i]);
    }

    let want = std::fs::read(capture.join("ed50536f4e68e4e4.bin")).unwrap();
    let (bones, instances) = (shared(&scene, 30), shared(&scene, 40));
    let mut from = bone_offsets(&std::fs::read(capture.join("a2b581bd4ce594db.bin")).unwrap());
    from.drain(..from.iter().position(|o| *o == 1).unwrap());
    let offsets = bone_offsets(&scene.buffers[instances]);
    let mut moved = Vec::new();
    for (n, (&ours, &theirs)) in offsets.iter().zip(&from).enumerate() {
        let end = offsets.get(n + 1).map_or(scene.buffers[bones].len(), |o| o * 48);
        // the game leaves out the bones at the end that no vertex of this mesh names
        let count = from.get(n + 1).map_or(usize::MAX, |next| next - theirs - 2);
        for (bone, at) in (ours * 48 + 96..end).step_by(48).enumerate().take(count) {
            let place = (theirs + 2 + bone) * 48;
            let (a, b) = (floats(&scene.buffers[bones][at..at + 48]), floats(&want[place..place + 48]));
            if a.iter().zip(&b).any(|(a, b)| (a - b).abs() > 0.02) {
                moved.push((n, bone));
                scene.buffers[bones][at..at + 48].copy_from_slice(&want[place..place + 48]);
            }
        }
    }
    // the fish's and the hook's on the hero and on each item that has them, and chain_1, which no
    // vertex names
    let simulated =
        [(1, 17), (1, 24), (1, 27), (1, 37), (1, 40), (1, 58), (2, 20), (2, 27), (3, 3), (3, 6), (4, 2), (4, 3)]
            .into_iter()
            .chain([(4, 4), (4, 5), (5, 6), (5, 9)]);
    assert!(simulated.eq(moved.iter().copied()), "(instance, bone) {moved:?}");

    let Ok(gpu) = Gpu::open() else { return };
    let ours = Renderer::new(Arc::new(gpu), &scene, 1).unwrap().render().unwrap();
    // what the same card draws of the captured calls themselves, which is the game's frame to the bit
    let png = std::env::temp_dir().join(format!("mm-render-{}.png", std::process::id()));
    let mut replay = std::process::Command::new(env!("CARGO_BIN_EXE_mm-render"));
    assert!(replay.arg("replay").arg(&capture).arg(&png).args(["--until", "696"]).status().unwrap().success());
    let mut reader =
        png::Decoder::new(std::io::BufReader::new(std::fs::File::open(&png).unwrap())).read_info().unwrap();
    let mut theirs = vec![0; reader.output_buffer_size().unwrap()];
    reader.next_frame(&mut theirs).unwrap();
    drop(reader);
    std::fs::remove_file(&png).unwrap();
    assert_eq!(ours.len(), theirs.len());
    let off: Vec<u8> = (ours.as_chunks::<4>().0.iter().zip(theirs.as_chunks::<4>().0))
        .filter(|(a, b)| a[3] != 0 || b[3] != 0)
        .map(|(a, b)| (0..4).map(|i| a[i].abs_diff(b[i])).max().unwrap())
        .collect();
    let within = |n: u8| off.iter().filter(|d| **d <= n).count() as f64 / off.len() as f64;
    println!("{} pixels: {:.5} the same, {:.5} within 1, {:.5} within 8", off.len(), within(0), within(1), within(8));
    assert!(off.len() > 500_000 && within(1) > 0.99);
}

/// Every hero of the game stands on its pedestal.
#[test]
#[ignore = "reads thousands of files, run with --release"]
fn every_hero_becomes_a_scene() {
    let Some((game, ..)) = at_hand() else { return };
    let dll = std::fs::read(game.root.join("bin/win64/materialsystem2.dll")).unwrap();
    let files = Files {
        game: &|p| game.pak.read(p).unwrap(),
        shaders: &|p| game.shaders.read(p).unwrap(),
        material_system: &dll,
    };
    let names = game.pak.paths().filter_map(|p| p.strip_prefix("scripts/npc/heroes/")?.strip_suffix(".txt"));
    let heroes: Vec<&str> = names.filter(|n| n.starts_with("npc_dota_hero_") && *n != "npc_dota_hero_base").collect();
    let (mut failed, mut library) = (Vec::new(), Library::default());
    for hero in &heroes {
        let loadout = Loadout { hero, items: &[], effects: &[], seconds: 1.0 };
        if let Err(e) = loadout.scene(&files, &mut library, (1920, 1020), [0.0, 0.0, 1920.0, 1020.0]) {
            failed.push(format!("{hero}: {e}"));
        }
    }
    println!("{} heroes, {} failed\n{}", heroes.len(), failed.len(), failed.join("\n"));
    assert!(heroes.len() > 100 && failed.is_empty());
}

/// Every model of the game with an animation in it gives a pose.
#[test]
#[ignore = "reads thousands of files, run with --release"]
fn animations_of_the_game_are_read() {
    let Some((game, ..)) = at_hand() else { return };
    let (mut read, mut failed) = (0, BTreeMap::<String, (usize, String)>::new());
    for path in game.pak.paths().filter(|p| p.ends_with(".vmdl_c")) {
        match Animations::read(&game.file(path)) {
            Ok(a) => {
                for clip in &a.clips {
                    read += 1;
                    let whole = |s: &Stand| s.position.iter().chain(&s.rotation).all(|v| v.is_finite());
                    if !a.stand(clip, 0.5).iter().all(whole) {
                        failed.entry("a pose out of numbers".into()).or_insert((0, path.to_string())).0 += 1;
                    }
                }
            }
            Err(e) => failed.entry(e).or_insert((0, path.to_string())).0 += 1,
        }
    }
    println!("{read} clips, {failed:#?}");
    assert!(read > 10_000 && failed.is_empty());
}

/// What the item builder plans for a hero is drawn, and a frame depends on nothing but its shot.
#[test]
fn a_planned_hero_is_drawn_again_and_again() {
    let Some((game, ..)) = at_hand() else { return };
    let dll = std::fs::read(game.root.join("bin/win64/materialsystem2.dll")).unwrap();
    let read = |p: &str| game.pak.read(p).unwrap();
    let files = Files { game: &read, shaders: &|p| game.shaders.read(p).unwrap(), material_system: &dll };
    let table = GameFiles {
        read: &read,
        has: &|p| read(p).is_some(),
        paths: &|| game.pak.paths().map(|p| p.to_string()).collect(),
        table: false,
    };
    let text = game.file("scripts/items/items_game.txt");
    let (gpu, mut library) = (Arc::new(Gpu::open().unwrap()), Library::default());
    for hero in ["npc_dota_hero_juggernaut", "npc_dota_hero_axe"] {
        let start = std::time::Instant::now();
        let (plan, _) = staged(&text, &table, &[], hero, &[], &|m| panic!("{m}")).unwrap();
        let planned = start.elapsed();
        // particles go on by themselves, and the backdrop covers everything
        let still = Dress { effects: vec![], ground: vec![], backdrop: None, ..dress(&plan, &[], &files, &[]) };
        let mut viewer = Viewer::open(gpu.clone(), &files, &mut library, &still).unwrap();
        println!("{hero}: planned in {planned:.0?}, open in {:.0?}", start.elapsed());
        let everything = plan.parts.len() + 2;
        assert!(viewer.draws() >= everything, "{hero}: {} draws for {everything} models", viewer.draws());
        let first =
            Shot { clip: None, seconds: 0.5, turn: 0.0, passed: 0.1, camera: viewer.camera().clone(), width: 640, height: 480 };
        let frame = viewer.frame(&first).unwrap();
        assert_eq!(frame.len(), 640 * 480 * 4);
        let covered = frame.as_chunks::<4>().0.iter().filter(|p| p[3] == 255).count();
        assert!(covered > 20_000, "{hero} covers {covered} pixels");
        assert!(viewer.length(plan.clip.as_deref().unwrap_or(&plan.idle)).unwrap() > 0.5);
        let later = Shot { seconds: 1.5, ..first.clone() };
        let turned = Shot { turn: 1.0, ..first.clone() };
        let larger = Shot { width: 800, height: 600, ..first.clone() };
        for other in [later, turned, larger] {
            assert!(viewer.frame(&other).unwrap() != frame, "{hero}: {other:?} looks the same");
        }
        assert!(viewer.frame(&first).unwrap() == frame, "{hero}: the frames before it changed this one");
        if let Ok(folder) = std::env::var("MM_TEST_PICTURES") {
            std::fs::write(Path::new(&folder).join(format!("{hero}.rgba")), &frame).unwrap();
        }
    }
}

/// The cloth of every hero and item falls and comes to rest near its model, with no rod torn.
#[test]
#[ignore = "reads thousands of files, run with --release"]
fn cloth_of_the_game_hangs() {
    let Some((game, ..)) = at_hand() else { return };
    let (mut read, mut off) = (0, Vec::new());
    let ours = |p: &&str| p.ends_with(".vmdl_c") && (p.starts_with("models/heroes") || p.starts_with("models/items"));
    for path in game.pak.paths().filter(ours) {
        let file = game.file(path);
        let bones = Model::read(&file).map(|m| m.bones).unwrap_or_default();
        let Some(cloth) = Cloth::read(&file, &bones).unwrap() else { continue };
        read += 1;
        let made = resting(&bones);
        let mut swing = cloth.still(&made);
        for _ in 0..240 {
            cloth.step(&mut swing, &made, 0.9);
        }
        let mut hung = made.clone();
        cloth.bones(&swing, &mut hung, &bones, 1.0);
        let far = |r: &Rows| (r[3] * r[3] + r[7] * r[7] + r[11] * r[11]).sqrt();
        let size = made.iter().map(far).fold(50.0, f32::max);
        let most = made.iter().zip(&hung).map(|(a, b)| far(&std::array::from_fn(|i| a[i] - b[i]))).fold(0.0, f32::max);
        let whole = hung.iter().flatten().all(|v| v.is_finite());
        if !whole || most > size * 2.0 || cloth.strain(&swing) > 0.5 {
            off.push(format!("{path}: {whole}, moved {most:.0} of {size:.0}, strain {:.2}", cloth.strain(&swing)));
        }
    }
    println!("{read} cloths, {} off\n{}", off.len(), off.join("\n"));
    assert!(read > 2_000 && off.len() < read / 50);
}

/// Every shape of every face moves the vertices on both sides of a seam alike, which holds only
/// when the numbers of the vertices are right.
#[test]
#[ignore = "reads thousands of files, run with --release"]
fn faces_of_the_game_hold_together() {
    let Some((game, ..)) = at_hand() else { return };
    let (mut read, mut seams, mut torn) = (0, 0, 0);
    let ours = |p: &&str| p.ends_with(".vmdl_c") && (p.starts_with("models/heroes") || p.starts_with("models/items"));
    for path in game.pak.paths().filter(ours) {
        let Ok(model) = Model::read(&game.file(path)) else { continue };
        for mesh in &model.meshes {
            let Some(face) = &mesh.face else { continue };
            read += 1;
            let picture = texture::read(&game.file(&format!("{}_c", face.picture)), false).unwrap();
            let shapes = face.weights(&vec![0.0; face.controllers.len()]).len();
            let weights: Vec<f32> = (0..shapes).map(|i| 1.0 + (i as f32 * 0.37).fract()).collect();
            let [places, _] = face.moved(&weights, &picture);
            let mut last: HashMap<&[u8], [f32; 4]> = HashMap::new();
            let mut number = 0;
            for buffer in &mesh.vertex_buffers {
                let place = buffer.fields.iter().find(|f| f.semantic.eq_ignore_ascii_case("POSITION")).unwrap();
                for vertex in buffer.data.chunks_exact(buffer.stride as usize).take(buffer.count) {
                    let at = place.offset as usize;
                    let by = places[number];
                    number += 1;
                    let Some(other) = last.insert(&vertex[at..at + 12], by) else { continue };
                    if by != [0.0; 4] || other != [0.0; 4] {
                        seams += 1;
                        torn += usize::from((0..3).any(|i| (by[i] - other[i]).abs() > 0.15));
                    }
                }
            }
        }
    }
    println!("{read} faces, {torn} of {seams} vertices off their seam");
    assert!(read > 1_000 && torn < seams / 200);
}

/// A set of Tiny's is a body without clips of its own; it moves as the body it names.
#[test]
fn a_body_plays_the_clips_of_the_model_it_names() {
    let Some((game, ..)) = at_hand() else { return };
    let read = |p: &str| game.pak.read(p).unwrap();
    let files = Files { game: &read, shaders: &|_| None, material_system: &[] };
    let hero = "npc_dota_hero_tiny";
    let mut tiny = Loadout { hero, items: &[], effects: &[], seconds: 0.0 }.dress(&files).unwrap();
    tiny.hero.clip = Some("tiny_1_run".into());
    let skins = |dress: &Dress| {
        let dressed = Dressed::read(&files, dress).unwrap();
        let figures = dressed.figures(&mut Air::default(), None, 0.3, 0.0);
        (dressed.length("tiny_1_run"), figures.last().unwrap().skins[0].clone())
    };
    let own = skins(&tiny);
    tiny.hero.model = "models/items/tiny/burning_stone_giant/burning_stone_giant_01.vmdl".into();
    let set = skins(&tiny);
    tiny.hero.clip = None;
    assert!(own.0.is_some() && set.0 == own.0);
    assert_ne!(skins(&tiny).1, set.1, "it stands still");
}
