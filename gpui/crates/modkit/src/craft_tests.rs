//! What a mod is built of without Valve's compiler: names that lead back to the path they came
//! from, lists, and materials changed in place.

use std::collections::HashMap;

use mm_core::vtex_build::Format;
use serde_json::json;

use crate::catalog::{counts, listed};
use crate::compare::{apart, near, Near};
use crate::craft::{copy_list, format_for, made_of, source_name, Made};
use crate::explain::{kind_of, lines_changed, spaced_css, Kind};
use crate::paint::Paint;

#[test]
fn a_source_leads_back_to_the_path_it_was_opened_from() {
    for (path, made) in [
        ("materials/models/x/a_color_psd_1f.vtex_c", Made::Texture("materials/models/x/a_color_psd_1f.vtex_c".into())),
        (
            "panorama/images/heroes/npc_dota_hero_axe_png.vtex_c",
            Made::Texture("panorama/images/heroes/npc_dota_hero_axe_png.vtex_c".into()),
        ),
        // a texture of somebody's own may start with an underscore
        ("materials/mine/_noise_png_5f.vtex_c", Made::Texture("materials/mine/_noise_png_5f.vtex_c".into())),
        ("sounds/items/dagon.vsnd_c", Made::Sound("sounds/items/dagon.vsnd_c".into())),
        ("particles/items_fx/dagon.vpcf_c", Made::Source),
        ("soundevents/game_sounds_items.vsndevts_c", Made::Source),
        ("panorama/styles/hud/hud_reborn.vcss_c", Made::Source),
        ("panorama/layout/dashboard.vxml_c", Made::Source),
        ("materials/water/water_ti10_000.vmat_c", Made::Skip),
        ("models/props_gameplay/donkey.vmdl_c", Made::Skip),
    ] {
        assert_eq!(made_of(&source_name(path, "mp3")), made, "{path}");
    }
}

#[test]
fn a_picture_of_ones_own_goes_where_its_folder_says() {
    assert_eq!(
        made_of("panorama/images/heroes/npc_dota_hero_axe.png"),
        Made::Texture("panorama/images/heroes/npc_dota_hero_axe_png.vtex_c".into())
    );
    assert_eq!(made_of("materials/mine/skin.png"), Made::Texture("materials/mine/skin.vtex_c".into()));
    // what open writes beside a model's glb is no part of a mod
    assert_eq!(made_of("models/heroes/axe/axe_color_psd_1f.png"), Made::Skip);
    assert_eq!(made_of("_notes/readme.txt"), Made::Skip);
    assert_eq!(made_of("panorama/videos/mine.webm"), Made::AsIs);
    assert_eq!(made_of("models/mine/hat.vmdl"), Made::Valve);
}

#[test]
fn a_texture_for_the_world_has_mips_and_the_interface_none() {
    let solid = [9, 9, 9, 255].repeat(64);
    let clear = [9, 9, 9, 100].repeat(64);
    let of = |path: &str, px: &[u8], w, h| {
        let o = format_for(path, px, w, h);
        (o.format, o.mips)
    };
    assert!(matches!(of("materials/a.vtex_c", &solid, 8, 8), (Format::Dxt1, true)));
    assert!(matches!(of("materials/a.vtex_c", &clear, 8, 8), (Format::Dxt5, true)));
    assert!(matches!(of("panorama/images/a_png.vtex_c", &solid, 8, 8), (Format::Png, false)));
    assert!(matches!(of("materials/a.vtex_c", &solid, 64, 1), (Format::Rgba8888, false)));
}

#[test]
fn a_list_of_copies_is_read_and_a_slip_in_it_told() {
    assert_eq!(copy_list("# river\n a.vmat -> b.vmat \n\n").unwrap(), [("a.vmat".to_string(), "b.vmat".to_string())]);
    assert!(copy_list("a.vmat b.vmat").is_err());
}

#[test]
fn a_file_is_told_by_what_the_game_has_under_its_checksum() {
    let by = HashMap::from([
        (7, vec!["models/courier/baby/baby.vmdl_c", "models/props_gameplay/donkey_old.vmdl_c"]),
        (8, vec!["a.vmdl_c"]),
    ]);
    assert_eq!(kind_of("a.vmdl_c", 8, &by, true), Kind::Same);
    assert_eq!(
        kind_of("models/props_gameplay/donkey.vmdl_c", 7, &by, true),
        Kind::Copy("models/props_gameplay/donkey_old.vmdl_c".into())
    );
    assert_eq!(kind_of("a.vmdl_c", 9, &by, true), Kind::Edited);
    assert_eq!(kind_of("mine.vmdl_c", 9, &by, false), Kind::New);
}

#[test]
fn a_style_opens_one_property_a_line() {
    let css =
        spaced_css("#A .B{width:20px;background-image:url(\"s2r://x;y{z}.vtex\");}@keyframes 'k'{from{opacity:0;}}");
    assert_eq!(css.trim(), "#A .B {\n\twidth:20px;\n\tbackground-image:url(\"s2r://x;y{z}.vtex\");\n}\n@keyframes 'k' {\n\tfrom {\n\t\topacity:0;\n\t}\n}");
}

#[test]
fn only_the_lines_one_side_has_are_told() {
    let of = |t: &[&str]| t.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let (game, own) = (of(&["a", "b", "b"]), of(&["b", "c", "a"]));
    assert_eq!(lines_changed(&game, &own), (vec!["b"], vec!["c"]));
}

#[test]
fn pictures_are_held_by_their_pixels() {
    assert_eq!(apart(&[10, 10, 10, 255], &[14, 10, 10, 255]), 1.0);
    // colour under no alpha at all is nobody's to see
    assert_eq!(apart(&[200, 0, 0, 0], &[0, 90, 0, 0]), 0.0);
    assert_eq!(near("a.txt", b"x = 1", b"x = 1"), Near::Same);
    assert_eq!(near("a.txt", b"x = 1\n", b"x = 1"), Near::Alike);
    assert!(matches!(near("a.txt", b"x = 2", b"x = 1"), Near::Apart(_)));
}

#[test]
fn the_catalog_is_listed_by_installs_through_its_groups() {
    let mods = json!({ "modsData": {
        "huds": [{ "name": "Black" }, { "name": "White" }],
        "item-effects": { "groups": [{ "id": "dagon", "mods": [{ "name": "Purple Dagon" }] }] },
        "sites": [{ "name": "White pages" }]
    }});
    let count = json!({ "counts": { "huds/Black": 5, "huds/White": 9, "item-effects/dagon/Purple Dagon": 7 } });
    assert_eq!(counts(&count, "huds/Black"), 5);
    let names = |words: &[&str], c| {
        let words: Vec<String> = words.iter().map(|w| w.to_string()).collect();
        listed(&mods, &count, &words, c).into_iter().map(|(n, k, _)| (n, k)).collect::<Vec<_>>()
    };
    assert_eq!(
        names(&[], None),
        [(9, "huds/White".into()), (7, "item-effects/Purple Dagon".into()), (5, "huds/Black".into())]
    );
    assert_eq!(names(&["white"], Some("huds")), [(9, "huds/White".into())]);
}

#[test]
fn paint_keeps_light_and_turns_colour() {
    let plain = Paint { hue: 0.0, saturation: 1.0, tint: None, contrast: 1.0, light: 1.0 };
    assert_eq!(plain.over([12, 200, 90]), [12, 200, 90]);
    assert_eq!(Paint { hue: 120.0, ..plain }.over([255, 0, 0]), [0, 255, 0]);
    let grey = Paint { saturation: 0.0, ..plain }.over([255, 0, 0]);
    assert!(grey[0] == grey[1] && grey[1] == grey[2]);
    let gold = Paint { tint: Some([255.0, 190.0, 0.0]), ..plain };
    assert_eq!(gold.over([0, 0, 0]), [0, 0, 0]);
    assert_eq!(gold.over([255, 255, 255]), [255, 255, 255]);
    let mid = gold.over([128, 128, 128]);
    assert!(mid[0] > mid[1] && mid[1] > mid[2], "{mid:?}");
    assert_eq!(Paint { light: 0.5, ..plain }.over([200, 100, 50]), [100, 50, 25]);
}
