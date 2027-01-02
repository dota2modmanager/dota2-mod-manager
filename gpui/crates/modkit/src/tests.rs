//! The decisions behind the commands, on made-up paths and models.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use mm_core::kv3::{self, Block};
use mm_core::{kv3_text, resource, vpk};

use super::clips::{restore_names, restore_weight_lists};
use super::parts::*;
use super::pictures::{hero_pictures, minimap_cell, naming_sheet, Cell};
use super::sounds::{event_for, files_of, kv_text, sound_spec, wav_channels, with_layer, Spec};

fn words(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}
fn kv(text: &str) -> Block {
    kv3::read(&kv3_text::compile(text).unwrap()).unwrap()
}

#[test]
fn flags_take_the_next_word_and_repeat() {
    let a = parse_args(
        &words(&["necrolyte", "190,6,6", "--out", "w", "--one-pass", "--include", "a/", "--include", "b/"]),
        &["one-pass"],
    );
    assert_eq!(a.words, ["necrolyte", "190,6,6"]);
    assert_eq!(a.text("out"), Some("w"));
    assert!(a.has("one-pass") && !a.has("json"));
    assert_eq!(a.list("include"), ["a/", "b/"]);
    assert!(a.list("none").is_empty());
}

#[test]
fn colours_and_the_two_passes_of_the_necrophos_set() {
    assert_eq!(parse_color("190,6,6"), Some([190.0, 6.0, 6.0]));
    assert_eq!(parse_color("#be0606"), Some([190.0, 6.0, 6.0]));
    assert_eq!((parse_color("300,0,0"), parse_color("red")), (None, None));
    assert_eq!(two_pass([190.0, 6.0, 6.0]), ([255.0, 0.0, 0.0], [255.0, 128.0, 128.0]));
    let (first, _) = two_pass([20.0, 60.0, 200.0]);
    assert!(first[2] == 255.0 && first[0] < 50.0);
}

#[test]
fn a_hero_by_any_of_its_names() {
    let names =
        [("necrolyte", "Necrophos"), ("queenofpain", "Queen of Pain")].map(|(a, b)| (a.to_string(), b.to_string()));
    let id = |t: &str| hero_id(t, names.iter().map(|(a, b)| (a, b)));
    assert_eq!(id("Necrophos").as_deref(), Some("necrolyte"));
    assert_eq!(id("queen of pain").as_deref(), Some("queenofpain"));
    assert_eq!(id("npc_dota_hero_axe").as_deref(), Some("axe"));
    assert_eq!(id("drow ranger").as_deref(), Some("drow_ranger"));
}

const PAK: [&str; 8] = [
    "particles/units/heroes/hero_necrolyte/necrolyte_pulse.vpcf_c",
    "particles/units/heroes/hero_necrolyte/necrolyte_pulse.vpcf_c.txt",
    "particles/units/heroes/hero_necrolyte_old/x.vpcf_c",
    "particles/status_fx/status_effect_necrolyte_spirit.vpcf_c",
    "particles/status_fx/status_effect_necrolytesomething.vpcf_c",
    "particles/econ/items/necrolyte/sullen/ult.vpcf_c",
    "particles/units/heroes/hero_axe/axe_counter.vpcf_c",
    "materials/models/heroes/necrolyte/necro.vmat_c",
];

#[test]
fn a_heros_particles_and_a_search() {
    assert_eq!(hero_particle_paths(PAK, "necrolyte", &[]), [PAK[3], PAK[0]]);
    assert!(hero_particle_paths(PAK, "necrolyte", &words(&["particles/econ/items/necrolyte/"])).contains(&PAK[5]));
    assert_eq!(heroes_with_particles(PAK), ["axe", "necrolyte", "necrolyte_old"]);
    assert_eq!(find_paths(PAK, &words(&["NECROLYTE", "pulse"]), Some("vpcf_c"), 200), [PAK[0]]);
    assert_eq!(find_paths(PAK, &words(&["necrolyte"]), None, 2).len(), 2);
    // a name is text, never a pattern
    let status = ["particles/status_fx/status_effect_aXb_s.vpcf_c", "particles/status_fx/status_effect_a.b_s.vpcf_c"];
    assert_eq!(hero_particle_paths(status, "a.b", &[]), [status[1]]);
    assert!(hero_pictures(["panorama/images/spellicons/aXb_q_png.vtex_c"], "a.b").is_empty());
}

#[test]
fn a_recompiled_shared_texture_stays_out_and_an_interface_picture_goes_in() {
    let none = HashSet::new();
    assert!(is_shared_texture("a.vtex_c", true, &none));
    assert!(!is_shared_texture("a.vtex_c", true, &HashSet::from(["a.vtex_c".to_string()])), "kept on purpose");
    assert!(!is_shared_texture("a.vtex_c", false, &none));
    assert!(!is_shared_texture("m.vmat_c", true, &none));
    assert!(!is_shared_texture("panorama/images/spellicons/hero_spell_png.vtex_c", true, &none));
    assert!(!is_shared_texture("materials/vgui/hud/minimap_hero_sheet_psd_3529892a.vtex_c", true, &none));
    assert!(is_shared_texture("materials/default/default_normal_tga_7652cb.vtex_c", true, &none));
}

#[test]
fn a_tool_is_found_by_its_variable_then_path_then_a_version_folder() {
    let have = ["/env/b.exe", "/bin/blender", "/pf/5.2/blender"].map(PathBuf::from);
    let exists = |p: &Path| have.iter().any(|h| h == p);
    let list = |_: &Path| words(&["4.2", "5.2"]);
    let c = Candidates { names: vec!["blender"], glob_dirs: vec!["/pf".into()], ..Default::default() };
    let find = |c: &Candidates, path: &[&str]| {
        locate_in(c, &path.iter().map(PathBuf::from).collect::<Vec<_>>(), &exists, &list)
    };
    assert_eq!(find(&Candidates { env: Some("/env/b.exe".into()), ..c.clone() }, &[]), Some(have[0].clone()));
    assert_eq!(find(&c, &["/bin"]), Some(have[1].clone()));
    assert_eq!(find(&c, &[]), Some(have[2].clone()));
    assert_eq!(find(&Candidates { glob_dirs: vec![], ..c }, &[]), None);
}

#[test]
fn each_sequence_plays_through_the_weight_list_valve_gives_it() {
    // a tail layer plays through a list with every bone at 0; the decompile put it on the default one
    let seq = |tail: u8, masks: &str| {
        kv(&format!(
            r#"{{ m_localS1SeqDescArray = [ {{ m_sName = "idle" m_nLocalWeightlist = 0 }}, {{ m_sName = "tail" m_nLocalWeightlist = {tail} }} ]
                m_localBoneMaskArray = [ {masks} ] }}"#
        ))
    };
    let valve = seq(1, r#""default", "tail_wl""#);
    let mut ours = seq(0, r#""default""#);
    assert_eq!(restore_weight_lists(&valve, &mut ours), Ok(1));
    let back = kv3::read(&kv3::write(&ours).unwrap()).unwrap();
    let list = |b: &Block, i: usize| {
        b.number_of(b.root.get("m_localS1SeqDescArray").unwrap().items()[i].get("m_nLocalWeightlist").unwrap())
    };
    assert_eq!((list(&back, 0), list(&back, 1)), (Some(0.0), Some(1.0)));
    assert_eq!(back.root.get("m_localBoneMaskArray").unwrap().items().len(), 2);
    assert_eq!(restore_weight_lists(&valve, &mut ours), Ok(0), "nothing to do the second time");
}

#[test]
fn a_renamed_clip_gets_valves_name_and_references_keep_their_target() {
    // cast plays the clip @@cast; the decompile gave both one name
    let mut aseq = kv(r#"{ m_localSequenceNameArray = [ "idle", "cast", "run" ]
        m_localS1SeqDescArray = [
            { m_sName = "idle" m_fetch = { m_localReferenceArray = [ 0 ] } m_autoLayerArray = [ ] },
            { m_sName = "cast" m_fetch = { m_localReferenceArray = [ 1 ] } m_autoLayerArray = [ ] },
            { m_sName = "run" m_fetch = { m_localReferenceArray = [ 2 ] } m_autoLayerArray = [ { m_nLocalReference = 1 } ] } ] }"#);
    let mut anim = kv(r#"{ m_animArray = [ { m_name = "idle" }, { m_name = "cast" }, { m_name = "run" } ] }"#);
    let valve = words(&["idle", "cast", "@@cast", "run"]);
    let clips = HashSet::from(["idle", "@@cast", "run"].map(String::from));
    let ours = words(&["idle", "cast", "run"]);
    assert_eq!(restore_names(&mut aseq, &mut anim, &valve, &ours, &clips), Ok(words(&["@@cast"])));
    let aseq = kv3::read(&kv3::write(&aseq).unwrap()).unwrap();
    let seqs = aseq.root.get("m_localS1SeqDescArray").unwrap().items();
    let fetch =
        |i: usize| aseq.number_of(&seqs[i].get("m_fetch").unwrap().get("m_localReferenceArray").unwrap().items()[0]);
    assert_eq!((fetch(0), fetch(1), fetch(2)), (Some(0.0), Some(2.0), Some(3.0)));
    let layer = &seqs[2].get("m_autoLayerArray").unwrap().items()[0];
    assert_eq!(aseq.number_of(layer.get("m_nLocalReference").unwrap()), Some(1.0), "a layer still plays the sequence");
}

#[test]
fn sound_events_replaced_and_layered() {
    let spec = Spec { event: "Hero_X.Cast".into(), file: "work/a b.wav".into(), volume: Some(0.9) };
    assert_eq!(sound_spec("Hero_X.Cast=work/a b.wav@0.9"), Ok(spec));
    assert!(sound_spec("work/a.wav").is_err());
    let b = kv(r#"{ type = "dota_update_default" vsnd_files = [ "sounds/a.vsnd" ] vsnd_duration = 2.5
        soundevent_layer2 = "Hero_X.Cast.ti7" soundevent_layer2_on = 1 }"#);
    let mine = event_for(&b.root, "sounds/mods/m/scream.vsnd", Some(0.9));
    assert_eq!(files_of(&mine), ["sounds/mods/m/scream.vsnd"]);
    assert_eq!(files_of(&b.root), ["sounds/a.vsnd"], "the template stays as it was");
    assert_eq!(
        kv_text(&b, &mine, 0).unwrap(),
        "{\n\ttype = \"dota_update_default\"\n\tvsnd_files = [\n\t\t\"sounds/mods/m/scream.vsnd\",\n\t]\n\tvolume = 0.90\n}"
    );
    let layered = with_layer(&b.root, "Hero_X.Cast.mine");
    assert_eq!(
        layered.get("soundevent_layer3").and_then(|n| n.as_str()),
        Some("Hero_X.Cast.mine"),
        "the first free layer"
    );
    let vo = kv(r#"{ vsnd_files = "sounds/vo/x.vsnd" }"#);
    let ring = event_for(&vo.root, "sounds/r.vsnd", None);
    assert_eq!(ring.get("vsnd_files").and_then(|n| n.as_str()), Some("sounds/r.vsnd"), "a voice line names one file");
}

#[test]
fn a_wav_the_compiler_takes() {
    let wav = |rate: u32, bits: u16, channels: u16| {
        let mut b = vec![0u8; 44];
        b[..4].copy_from_slice(b"RIFF");
        b[8..16].copy_from_slice(b"WAVEfmt ");
        b[16] = 16;
        b[20] = 1;
        b[22..24].copy_from_slice(&channels.to_le_bytes());
        b[24..28].copy_from_slice(&rate.to_le_bytes());
        b[34..36].copy_from_slice(&bits.to_le_bytes());
        b
    };
    assert_eq!(wav_channels(&wav(44100, 16, 1)), Ok(1));
    assert!(wav_channels(&wav(44100, 24, 1)).is_err());
    assert!(wav_channels(&wav(96000, 16, 2)).is_err());
    assert!(wav_channels(b"ID3 not a wav at all").is_err());
}

#[test]
fn a_heros_pictures_and_its_minimap_cell() {
    let found = hero_pictures(
        [
            "panorama/images/spellicons/necrolyte_death_pulse_png.vtex_c",
            "panorama/images/spellicons/necrolyte/sullen_hollow/necrophos_death_pulse_png.vtex_c",
            "panorama/images/heroes/npc_dota_hero_necrolyte_png.vtex_c",
            "panorama/images/heroes/selection/npc_dota_hero_necrolyte_png.vtex_c",
            "panorama/images/heroes/npc_dota_hero_nevermore_png.vtex_c",
        ],
        "necrolyte",
    );
    let pngs: Vec<&str> = found.iter().map(|(_, png)| png.as_str()).collect();
    assert_eq!(
        pngs,
        [
            "panorama/images/spellicons/necrolyte_death_pulse.png",
            "panorama/images/heroes/npc_dota_hero_necrolyte.png",
            "panorama/images/heroes/selection/npc_dota_hero_necrolyte.png",
        ]
    );
    let text = "\"minimap_heroicon_npc_dota_hero_necrolyte\"\n{\n \"x\" \"0\"\n \"y\" \"64\"\n \"width\" \"32\"\n \"height\" \"32\"\n}";
    assert_eq!(minimap_cell(text, "necrolyte"), Some(Cell { x: 0, y: 64, width: 32, height: 32 }));
    assert_eq!(minimap_cell(text, "axe"), None);
    assert_eq!(
        naming_sheet(&["panorama/images/spellicons/a.png"]),
        ".mm0 { background-image: url(\"file://{images}/spellicons/a.png\"); }\n"
    );
}

/// A compiled file made of these blocks.
fn compiled(blocks: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut out = vec![0u8; 16 + blocks.len() * 12];
    out[4..6].copy_from_slice(&12u16.to_le_bytes());
    out[8..12].copy_from_slice(&8u32.to_le_bytes());
    out[12..16].copy_from_slice(&(blocks.len() as u32).to_le_bytes());
    for (k, (name, bytes)) in blocks.iter().enumerate() {
        out.resize(out.len().next_multiple_of(16), 0);
        let (e, at) = (16 + k * 12, out.len());
        out[e..e + 4].copy_from_slice(name.as_bytes());
        out[e + 4..e + 8].copy_from_slice(&((at - (e + 4)) as u32).to_le_bytes());
        out[e + 8..e + 12].copy_from_slice(&(bytes.len() as u32).to_le_bytes());
        out.extend_from_slice(bytes);
    }
    let len = out.len() as u32;
    out[..4].copy_from_slice(&len.to_le_bytes());
    out
}

#[test]
fn warp_points_a_status_effect_at_another_colour_warp_and_refuses_what_is_not_there() {
    const OLD: &str = "materials/models/heroes/statuseffects/colorwarp_morphling1.vtex";
    const RED: &str = "materials/models/heroes/statuseffects/colorwarp_rupture.vtex";
    const EFFECT: &str = "particles/status_fx/status_effect_test.vpcf_c";
    let dir = std::env::temp_dir().join(format!("mm-ci-warp-{}", std::process::id()));
    let (game, out) = (dir.join("game"), dir.join("out"));
    std::fs::create_dir_all(game.join("dota")).unwrap();
    let data = kv3_text::compile(&format!("{{ m_pTextureColorWarp = \"{OLD}\" m_flWidth = 3 }}")).unwrap();
    let effect =
        resource::with_references(&compiled(&[("RERL", vec![8, 0, 0, 0, 0, 0, 0, 0]), ("DATA", data)]), &[OLD])
            .unwrap();
    let pak =
        vpk::build(&[vpk::entry_at(EFFECT, effect.into()), vpk::entry_at(&format!("{RED}_c"), b"lut".to_vec().into())]);
    std::fs::write(game.join("dota").join("pak01_dir.vpk"), pak).unwrap();
    let warp = |effect: &str, texture: &str| {
        let args = words(&["warp", effect, texture, "--out", out.to_str().unwrap(), "--game", game.to_str().unwrap()]);
        super::run(&args, &mut Vec::new())
    };
    assert!(warp(EFFECT, "materials/nowhere/colorwarp_x.vtex").unwrap_err().contains("no materials/nowhere"));
    assert!(warp("particles/status_fx/missing.vpcf_c", RED).unwrap_err().contains("no particles/status_fx/missing"));
    assert!(!out.exists(), "refused before anything is written");
    assert_eq!(warp(&EFFECT.replace(".vpcf_c", ".vpcf"), &format!("{RED}_c")), Ok(0));
    let file = std::fs::read(out.join(EFFECT)).unwrap();
    let made = kv3::read(resource::data_block(&file).unwrap()).unwrap();
    assert_eq!(made.root.get("m_pTextureColorWarp").and_then(|n| n.as_str()), Some(RED));
    assert!(resource::references(&file).unwrap().contains(&RED.to_string()), "named with no _c");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_item_is_found_by_the_path_of_its_model() {
    let table = br#""items_game" { "items" {
        "7" { "name" "Curious Frog" "model_player" "models/items/wards/frog/frog.vmdl" }
        "8" { "name" "Plain Hat" "model_player" "models/items/axe/hat.vmdl" }
    } }"#;
    let found = |q: &str| mm_core::item_visuals::find_items(table, q).unwrap();
    assert_eq!(found("models/items/wards/Frog/frog.vmdl_c"), [("7".to_string(), "Curious Frog".to_string())]);
    assert_eq!(found("hat"), [("8".to_string(), "Plain Hat".to_string())]);
    assert!(found("models/items/wards/toad").is_empty());
}

#[test]
fn a_normal_map_reads_back_as_it_was() {
    let px: Vec<u8> = [140, 110, 250, 255].repeat(64);
    let made = mm_core::vtex_build::compile_normal("materials/a_normal.png", "x", b"", &px, 8, 8, true).unwrap();
    let back = mm_core::vtex_decode::rgba_of(&made).unwrap();
    let close = |a: u8, b: u8| a.abs_diff(b) <= 3;
    assert!(back.pixels.as_chunks::<4>().0.iter().all(|p| close(p[0], 140) && close(p[1], 110) && p[2] > 245));
}
