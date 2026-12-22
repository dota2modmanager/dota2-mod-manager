//! The light copy of the map (map_scene.rs): its tints, pictures and materials, on small made-up exports.

use super::*;
use crate::map_swaps::{material_swaps, set_swaps, swap_materials, MaterialSwap, SetSwap, Swapped};

#[test]
fn each_copy_of_a_model_takes_its_own_tint() {
    let tints: BTreeMap<String, Vec<[f64; 3]>> = [
        ("n0_lr0_agg_rocks_0".to_string(), vec![[0.2, 0.3, 0.4], [1.0, 1.0, 1.0], [0.5, 0.5, 0.5]]),
        ("overlay0".to_string(), vec![[0.1, 0.1, 0.1]]),
    ]
    .into();
    let mut j = json!({ "nodes": [
        { "name": "n0_lr0_agg_rocks_0" }, { "name": "n0_lr0_agg_rocks_0" }, { "name": "overlay0.meshset_0" },
        { "name": "n0_lr0_agg_rocks_0", "extras": { "x": 1 } }, { "name": "dire_tree1.dire_tree1_model" } ] });
    tint_nodes(&mut j, &tints);
    assert_eq!(j["nodes"][0]["extras"]["tint"], json!([0.2, 0.3, 0.4]));
    assert!(j["nodes"][1].get("extras").is_none(), "white is left off");
    assert_eq!(j["nodes"][2]["extras"]["tint"], json!([0.1, 0.1, 0.1]), "a mesh set takes its object's tint");
    assert_eq!(j["nodes"][3]["extras"], json!({ "x": 1, "tint": [0.5, 0.5, 0.5] }), "the third copy, the third tint");
    assert!(j["nodes"][4].get("extras").is_none());
    assert!((to_linear(115.0 / 255.0) - 0.171).abs() < 0.001);
}

#[test]
fn a_grey_picture_takes_the_tint_of_its_layer() {
    let m = json!({ "extras": { "vmat": {
        "TextureParams": { "g_tColor0": "materials/nature/sand_color.vtex", "g_tColor1": "materials/nature/grass_color.vtex" },
        "VectorParams": { "g_vColorTint0": [1, 1, 1, 0], "g_vColorTint1": [0.5, 1, 0, 1] } } } });
    let t = tint_of(&m, "grass_color.vtex").unwrap();
    assert!((t[0] - 0.214).abs() < 0.01 && (t[1] - 1.0).abs() < 1e-9 && t[2] == 0.0);
    assert_eq!(tint_of(&m, "sand_color.vtex"), None, "white is no tint");
    let plain = json!({ "extras": { "vmat": { "TextureParams": { "g_tColor": "a/rock.vtex" }, "VectorParams": { "g_vColorTint": [0.2, 0.2, 0.2, 0] } } } });
    assert!(tint_of(&plain, "rock.vtex").is_some());
    assert_eq!(tint_of(&json!({}), "x"), None);
}

#[test]
fn a_picture_is_halved_until_it_fits() {
    let px = vec![255u8; 8 * 4 * 4];
    let (out, w, h) = shrink(px, 8, 4, 3);
    assert_eq!((w, h), (2, 1));
    assert_eq!(out.len(), 2 * 4);
    assert!(out.iter().all(|&b| b == 255));
    let (same, w, h) = shrink(vec![1, 2, 3, 4], 1, 1, 256);
    assert_eq!((same, w, h), (vec![1, 2, 3, 4], 1, 1));
}

#[test]
fn a_blend_with_a_tint_mask_names_its_texture() {
    let textures = vec![json!({ "source": 0 }), json!({ "source": 1 })];
    let images =
        vec![json!({ "name": "sand_color_psd_1.vtex" }), json!({ "name": "sand_path002_mask_psd_52b589c0.vtex" })];
    let m = |on: i64| {
        json!({ "extras": { "vmat": { "IntParams": { "F_TINT_MASK": on },
            "TextureParams": { "g_tTintMasks": "materials/sand_path002_mask_psd_52b589c0.vtex" } } } })
    };
    assert_eq!(tint_mask(&m(1), &textures, &images), Some(1));
    assert_eq!(tint_mask(&m(0), &textures, &images), None, "the mask is read only where the blend uses it");
}

#[test]
fn a_swaying_material_names_its_wind_mask_and_noise() {
    let textures = vec![json!({ "source": 0 }), json!({ "source": 1 })];
    let images = vec![
        json!({ "name": "armandpine_mask_psd_53929b27.vtex" }),
        json!({ "name": "two_channel_noise_psd_93f8d443.vtex" }),
    ];
    let m = |on: i64| {
        json!({ "extras": { "vmat": { "IntParams": { "F_ENABLE_WIND": on }, "TextureParams": {
            "g_tWindMask": "materials/models/props_tree/armandpine/armandpine_mask_psd_53929b27.vtex",
            "g_tWindNoise": "materials/dev/two_channel_noise_psd_93f8d443.vtex" } } } })
    };
    assert_eq!(wind_pictures(&m(1), &textures, &images), Some((Some(0), Some(1))));
    assert_eq!(wind_pictures(&m(0), &textures, &images), None, "a material that does not sway has none");
    assert_eq!(
        wind_pictures(&m(1), &textures[..1], &images),
        Some((Some(0), None)),
        "a picture the export left out is none"
    );
}

#[test]
fn a_bumpy_prop_keeps_its_normal_picture() {
    let mut bin = Vec::new();
    for f in [0f32, 0., 0., 1., 0., 0., 0., 1., 0.] {
        bin.extend_from_slice(&f.to_le_bytes());
    }
    let json = json!({
        "scene": 0, "scenes": [{ "nodes": [0] }], "nodes": [{ "mesh": 0 }],
        "meshes": [{ "primitives": [{ "attributes": { "POSITION": 0 }, "material": 0 }] }],
        "materials": [{ "extras": { "vmat": { "ShaderName": "global_lit_simple.vfx", "IntParams": { "F_NORMAL_MAP": 1 } } },
            "pbrMetallicRoughness": { "baseColorTexture": { "index": 0 } }, "normalTexture": { "index": 1 } }],
        "textures": [{ "source": 0, "sampler": 0 }, { "source": 1, "sampler": 0 }],
        "images": [{ "uri": "color.png" }, { "uri": "normal.png" }],
        "accessors": [{ "bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3" }],
        "bufferViews": [{ "buffer": 0, "byteOffset": 0, "byteLength": 36 }],
        "buffers": [{ "byteLength": 36 }],
    });
    let png = encode_rgba(&[128u8; 4 * 4 * 4], 4, 4).unwrap();
    let out = slim_glb(&json, &bin, &|_: &str| Some(png.clone()), 2, &[]).unwrap();
    let (j, _) = read_glb(&out).unwrap();
    let n = j["materials"][0]["normalTexture"]["index"].as_u64().expect("the normal picture is kept");
    assert_ne!(Some(n), j["materials"][0]["pbrMetallicRoughness"]["baseColorTexture"]["index"].as_u64());
    assert_eq!(j["textures"].as_array().unwrap().len(), 2);
}

#[test]
fn a_prop_names_its_tint_mask_and_drops_the_exports_colour() {
    let mut bin = Vec::new();
    for f in [0f32, 0., 0., 1., 0., 0., 0., 1., 0.] {
        bin.extend_from_slice(&f.to_le_bytes());
    }
    let vmat = |mask: bool| {
        let mut v = json!({ "ShaderName": "global_lit_simple.vfx", "VectorParams": { "g_vColorTint": [0.5, 0.5, 0.5, 0] },
            "TextureParams": { "g_tColor": "color.vtex", "g_tTintMask": "mask.vtex" } });
        if mask {
            v["IntParams"] = json!({ "F_TINT_MASK": 1 });
        }
        v
    };
    let json = json!({
        "scene": 0, "scenes": [{ "nodes": [0] }], "nodes": [{ "mesh": 0 }],
        "meshes": [{ "primitives": [{ "attributes": { "POSITION": 0 }, "material": 0 }, { "attributes": { "POSITION": 0 }, "material": 1 }, { "attributes": { "POSITION": 0 }, "material": 2 }, { "attributes": { "POSITION": 0 }, "material": 3 }] }],
        "materials": [
            { "extras": { "vmat": vmat(true) }, "pbrMetallicRoughness": { "baseColorTexture": { "index": 0 }, "baseColorFactor": [0.03, 0.05, 0.03, 1] } },
            { "extras": { "vmat": vmat(false) }, "pbrMetallicRoughness": { "baseColorTexture": { "index": 0 }, "baseColorFactor": [0.03, 0.05, 0.03, 1] } },
            { "extras": { "vmat": { "ShaderName": "global_lit_simple.vfx" } }, "pbrMetallicRoughness": { "baseColorTexture": { "index": 0 }, "baseColorFactor": [0.27, 0.3, 0.19, 1] } },
            { "extras": { "vmat": { "ShaderName": "global_lit_simple.vfx", "IntParams": { "F_OVERLAY": 1 } } }, "pbrMetallicRoughness": { "baseColorTexture": { "index": 0 }, "baseColorFactor": [0.0032, 0.0049, 0.0032, 1] } }],
        "textures": [{ "source": 0, "sampler": 0 }, { "source": 1, "sampler": 0 }],
        "images": [{ "uri": "color.png", "name": "color.vtex" }, { "uri": "mask.png", "name": "mask.vtex" }],
        "accessors": [{ "bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3" }],
        "bufferViews": [{ "buffer": 0, "byteOffset": 0, "byteLength": 36 }],
        "buffers": [{ "byteLength": 36 }],
    });
    let png = encode_rgba(&[128u8; 4 * 4 * 4], 4, 4).unwrap();
    let out = slim_glb(&json, &bin, &|_: &str| Some(png.clone()), 2, &[]).unwrap();
    let (j, _) = read_glb(&out).unwrap();
    let masked = &j["materials"][0];
    assert!(masked["extras"]["propTintMask"].as_u64().is_some(), "the mask is kept and named");
    assert!(masked["pbrMetallicRoughness"].get("baseColorFactor").is_none(), "the masked tint is the window's");
    assert!(masked["extras"].get("copyTint").is_none(), "a material with a tint of its own has no copy's");
    let plain = &j["materials"][1];
    assert!(plain["extras"].get("propTintMask").is_none());
    let f = plain["pbrMetallicRoughness"]["baseColorFactor"].as_array().expect("the material's own tint");
    assert!((f[0].as_f64().unwrap() - 0.214).abs() < 0.01, "g_vColorTint, not the export's colour: {f:?}");
    let copy = &j["materials"][2];
    assert_eq!(copy["extras"]["copyTint"], json!([0.27, 0.3, 0.19]), "the export's colour is its copy's tint");
    assert!(copy["pbrMetallicRoughness"].get("baseColorFactor").is_none(), "not a colour as well");
    // an overlay's tint is its draw call's, linear already: the export's second linearisation undone
    let overlay = j["materials"][3]["extras"]["copyTint"].as_array().expect("the overlay's tint");
    assert!((overlay[0].as_f64().unwrap() - 0.0415).abs() < 0.002, "{overlay:?}");
}

#[test]
fn an_overlay_with_a_tint_of_its_own_keeps_its_draw_calls() {
    // TI10's cliff rims: a pale blue tint of the material's own, masked, and a near black draw call
    let vmat = json!({
        "ShaderName": "global_lit_simple.vfx",
        "IntParams": { "F_OVERLAY": 1, "F_TINT_MASK": 1 },
        "VectorParams": { "g_vColorTint": [0.89, 0.96, 1.0, 0.0] },
        "TextureParams": { "g_tColor": "color.vtex", "g_tTintMask": "mask.vtex" },
    });
    let json = json!({
        "scene": 0, "scenes": [{ "nodes": [0] }], "nodes": [{ "mesh": 0 }],
        "meshes": [{ "primitives": [{ "attributes": { "POSITION": 0 }, "material": 0 }] }],
        "materials": [{ "extras": { "vmat": vmat }, "pbrMetallicRoughness": { "baseColorTexture": { "index": 0 }, "baseColorFactor": [0.0082, 0.0056, 0.0051, 1] } }],
        "textures": [{ "source": 0, "sampler": 0 }, { "source": 1, "sampler": 0 }],
        "images": [{ "uri": "color.png", "name": "color.vtex" }, { "uri": "mask.png", "name": "mask.vtex" }],
        "accessors": [{ "bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3" }],
        "bufferViews": [{ "buffer": 0, "byteOffset": 0, "byteLength": 36 }],
        "buffers": [{ "byteLength": 36 }],
    });
    let png = encode_rgba(&[128u8; 4 * 4 * 4], 4, 4).unwrap();
    let out = slim_glb(&json, &[0u8; 36], &|_: &str| Some(png.clone()), 2, &[]).unwrap();
    let (j, _) = read_glb(&out).unwrap();
    let t = j["materials"][0]["extras"]["copyTint"].as_array().expect("the draw call's tint");
    assert!((t[0].as_f64().unwrap() - 0.0876).abs() < 0.003, "{t:?}");
}

#[test]
fn the_water_names_its_normal_and_noise() {
    let textures = vec![json!({ "source": 0 }), json!({ "source": 1 })];
    let images = vec![
        json!({ "name": "water_river_normal_sharp_temp_normal_tga_4ab60bd5.vtex" }),
        json!({ "name": "water_noise_000_tga_d68b7ee6.vtex" }),
    ];
    let m = |shader: &str| {
        json!({ "extras": { "vmat": { "ShaderName": shader, "TextureParams": {
            "g_tNormal": "materials/water/water_river_normal_sharp_temp_normal_tga_4ab60bd5.vtex",
            "g_tNoise": "materials/water/water_noise_000_tga_d68b7ee6.vtex" } } } })
    };
    assert_eq!(water_pictures(&m("water_dota.vfx"), &textures, &images), Some((Some(0), Some(1))));
    assert_eq!(water_pictures(&m("global_lit_simple.vfx"), &textures, &images), None, "only the water");
}

#[test]
fn the_light_copy_keeps_shapes_and_colour_and_drops_the_rest() {
    // one triangle: positions (accessor 0), tangents (1), indices (2); a material with a colour and a normal picture
    let mut bin = Vec::new();
    for f in [0f32, 0., 0., 1., 0., 0., 0., 1., 0.] {
        bin.extend_from_slice(&f.to_le_bytes());
    }
    for f in [1f32; 12] {
        bin.extend_from_slice(&f.to_le_bytes());
    }
    for i in [0u16, 1, 2, 0] {
        bin.extend_from_slice(&i.to_le_bytes());
    }
    let json = json!({
        "scene": 0, "scenes": [{ "nodes": [0] }], "nodes": [{ "mesh": 0, "skin": 0 }], "skins": [{}],
        "meshes": [{ "primitives": [{ "attributes": { "POSITION": 0, "TANGENT": 1 }, "indices": 2, "material": 0 }] }],
        "materials": [{ "name": "grass", "extras": { "vmat": { "Name": "materials/nature/card_grass.vmat" } },
            "pbrMetallicRoughness": { "baseColorTexture": { "index": 0 }, "metallicRoughnessTexture": { "index": 1 } },
            "normalTexture": { "index": 1 } }],
        "textures": [{ "source": 0, "sampler": 0 }, { "source": 1, "sampler": 0 }],
        "images": [{ "uri": "color.png" }, { "uri": "normal.png" }],
        "accessors": [
            { "bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3" },
            { "bufferView": 1, "componentType": 5126, "count": 3, "type": "VEC4" },
            { "bufferView": 2, "componentType": 5123, "count": 3, "type": "SCALAR" },
        ],
        "bufferViews": [
            { "buffer": 0, "byteOffset": 0, "byteLength": 36 },
            { "buffer": 0, "byteOffset": 36, "byteLength": 48 },
            { "buffer": 0, "byteOffset": 84, "byteLength": 8 },
        ],
        "buffers": [{ "byteLength": 92 }],
    });
    let color = encode_rgba(&[10u8; 4 * 4 * 4], 4, 4).unwrap();
    let asked = std::cell::RefCell::new(Vec::new());
    let picture = |u: &str| {
        asked.borrow_mut().push(u.to_string());
        (u == "color.png").then(|| color.clone())
    };
    let out = slim_glb(&json, &bin, &picture, 2, &[]).unwrap();
    let (j, b) = read_glb(&out).unwrap();
    let prim = &j["meshes"][0]["primitives"][0];
    assert_eq!(prim["attributes"].as_object().unwrap().keys().collect::<Vec<_>>(), vec!["POSITION"]);
    assert_eq!(j["accessors"].as_array().unwrap().len(), 2, "the tangents' accessor is gone");
    assert!(j["nodes"][0].get("skin").is_none() && j.get("skins").is_none());
    assert_eq!(j["materials"][0]["extras"]["vmat"]["Name"], "materials/nature/card_grass.vmat");
    assert!(j["materials"][0].get("normalTexture").is_none());
    assert_eq!(j["images"].as_array().unwrap().len(), 1);
    assert_eq!(*asked.borrow(), vec!["color.png".to_string()], "only the colour picture is read");
    // the positions came across byte for byte
    let pos = &j["bufferViews"][j["accessors"][prim["attributes"]["POSITION"].as_u64().unwrap() as usize]["bufferView"]
        .as_u64()
        .unwrap() as usize];
    let m = &pos["extensions"]["EXT_meshopt_compression"];
    assert_eq!(m["mode"], "ATTRIBUTES");
    let (off, len) = (m["byteOffset"].as_u64().unwrap() as usize, m["byteLength"].as_u64().unwrap() as usize);
    let back = crate::meshopt::decode_vertex_buffer(3, 12, &b[off..off + len]).unwrap();
    assert_eq!(&back[..], &bin[..36]);
    assert_eq!(j["extensionsRequired"][0], "EXT_meshopt_compression");
    // the triangle came through its codec as the same three indices
    let iv = &j["bufferViews"]
        [j["accessors"][prim["indices"].as_u64().unwrap() as usize]["bufferView"].as_u64().unwrap() as usize];
    assert_eq!(iv["extensions"]["EXT_meshopt_compression"]["mode"], "TRIANGLES");
}

#[test]
fn an_overlay_comes_back_down_onto_what_it_lies_on() {
    // one triangle, interleaved as the toolchain writes it: position then normal, the normal straight up
    // (the export's y); its material an overlay, the export's lift of 1/2.54 m along that normal in it
    let lift = 1.0f32 / 2.54;
    let mut bin = Vec::new();
    for [x, z] in [[0f32, 0.], [1., 0.], [0., 1.]] {
        for f in [x, 2.0 + lift, z, 0., 1., 0.] {
            bin.extend_from_slice(&f.to_le_bytes());
        }
    }
    for i in [0u16, 1, 2, 0] {
        bin.extend_from_slice(&i.to_le_bytes());
    }
    let json = json!({
        "scene": 0, "scenes": [{ "nodes": [0] }], "nodes": [{ "mesh": 0 }],
        "meshes": [{ "primitives": [{ "attributes": { "POSITION": 0, "NORMAL": 1 }, "indices": 2, "material": 0 }] }],
        "materials": [{ "name": "cracks_glow_000", "extras": { "vmat": { "Name": "materials/overlays/cracks_glow_000.vmat",
            "ShaderName": "global_lit_simple.vfx", "IntParams": { "F_OVERLAY": 1, "F_ADDITIVE_BLEND": 1 } } } }],
        "accessors": [
            { "bufferView": 0, "byteOffset": 0, "componentType": 5126, "count": 3, "type": "VEC3", "min": [0, 2.39, 0], "max": [1, 2.4, 1] },
            { "bufferView": 0, "byteOffset": 12, "componentType": 5126, "count": 3, "type": "VEC3" },
            { "bufferView": 1, "componentType": 5123, "count": 3, "type": "SCALAR" },
        ],
        "bufferViews": [
            { "buffer": 0, "byteOffset": 0, "byteLength": 72, "byteStride": 24 },
            { "buffer": 0, "byteOffset": 72, "byteLength": 8 },
        ],
        "buffers": [{ "byteLength": 80 }],
    });
    let out = slim_glb(&json, &bin, &|_| None, 2, &[]).unwrap();
    let (j, b) = read_glb(&out).unwrap();
    let pa = j["meshes"][0]["primitives"][0]["attributes"]["POSITION"].as_u64().unwrap() as usize;
    let m = &j["bufferViews"][j["accessors"][pa]["bufferView"].as_u64().unwrap() as usize]["extensions"]
        ["EXT_meshopt_compression"];
    let (off, len) = (m["byteOffset"].as_u64().unwrap() as usize, m["byteLength"].as_u64().unwrap() as usize);
    let back = crate::meshopt::decode_vertex_buffer(3, 12, &b[off..off + len]).unwrap();
    let ys: Vec<f32> = back.as_chunks::<12>().0.iter().map(|c| f32::from_le_bytes([c[4], c[5], c[6], c[7]])).collect();
    assert!(ys.iter().all(|y| (y - 2.0).abs() < 1e-5), "on the plane it was cut from: {ys:?}");
    assert!((j["accessors"][pa]["max"][1].as_f64().unwrap() - 2.0).abs() < 1e-5, "its bounds came down with it");
    // a world we wrote has its overlays on the ground already
    assert!(!crate::map_overlays::overlay_positions(&json, &bin).is_empty());
    let mut ours = json.clone();
    ours["asset"] = json!({ "generator": crate::map_world_native::GENERATOR });
    assert!(crate::map_overlays::overlay_positions(&ours, &bin).is_empty());
}

#[test]
fn a_shiny_prop_names_its_specular_picture() {
    let textures = vec![json!({ "source": 0 })];
    let images = vec![json!({ "name": "rock_refl_psd_1.vtex" })];
    let m = |shader: &str, spec: i64| {
        json!({ "extras": { "vmat": { "ShaderName": shader, "IntParams": { "F_SPECULAR": spec },
            "TextureParams": { "g_tSpecular": "materials/rock_refl_psd_1.vtex" } } } })
    };
    assert_eq!(prop_specular(&m("global_lit_simple.vfx", 1), &textures, &images), Some(0));
    assert_eq!(prop_specular(&m("global_lit_simple.vfx", 0), &textures, &images), None, "no F_SPECULAR, no shine");
    assert_eq!(prop_specular(&m("multiblend.vfx", 1), &textures, &images), None, "the ground shines its own way");
    assert_eq!(prop_specular(&m("global_lit_simple.vfx", 1), &[], &images), None, "a picture the export left out");
}

#[test]
fn a_glow_names_its_colour_beside_the_scroll_picture_the_export_gives_it() {
    let textures = vec![json!({ "source": 0 }), json!({ "source": 1 })];
    let images = vec![
        json!({ "name": "glow_00_trans_tga_9465ced8.vtex" }),
        json!({ "name": "glow_00_color_psd_fe064f15.vtex" }),
    ];
    let m = |overlay: i64| {
        json!({ "extras": { "vmat": {
            "IntParams": { "F_TRANSLUCENT": 1, "F_ADDITIVE_BLEND": 1, "F_OVERLAY": overlay },
            "TextureParams": { "g_tColor": "materials/models/effects/glow_00_color_psd_fe064f15.vtex",
                "g_tScrollSpeed": "materials/models/effects/glow_00_trans_tga_9465ced8.vtex" } } } })
    };
    assert_eq!(glow_colour(&m(0), &textures, &images), Some(1));
    assert_eq!(glow_colour(&m(1), &textures, &images), None, "an overlay's glow keeps its own colour");
}

#[test]
fn a_layer_the_map_starts_with_off_draws_nothing() {
    let mut j = json!({ "nodes": [
        { "name": "n0_lr1_agg_merge_dire_lava_0", "mesh": 0 },
        { "name": "n0_lr4_agg_merge_mod_dire_path_000_2", "mesh": 1 },
        { "name": "n0_lr0_agg_prop_cliff_wall001_0", "mesh": 2 },
        { "name": "n0_lr1_agg_merge_dire_lava_0.meshset_0", "mesh": 3 },
    ] });
    let layers = BTreeMap::from([
        ("n0_lr1_agg_merge_dire_lava_0".to_string(), "world_layer_dire_destruction".to_string()),
        ("n0_lr4_agg_merge_mod_dire_path_000_2".to_string(), "world_layer_dire_base".to_string()),
    ]);
    let hidden = BTreeSet::from(["world_layer_dire_destruction".to_string()]);
    hide_layers(&mut j, &layers, &hidden);
    assert!(j["nodes"][0].get("mesh").is_none(), "the destruction layer is off");
    assert_eq!(j["nodes"][1]["mesh"], json!(1), "the base layer stays");
    assert_eq!(j["nodes"][2]["mesh"], json!(2), "a model on no layer stays");
    assert!(j["nodes"][3].get("mesh").is_none(), "a mesh set goes with its object");
}

#[test]
fn a_swapped_draw_takes_its_material_and_the_other_copies_keep_theirs() {
    let vmat = |colour: &str| {
        json!({ "IntParams": { "F_TRANSLUCENT": 1, "F_ADDITIVE_BLEND": 1 },
        "FloatParams": { "g_flScrollUvSpeed": 1.25 },
        "TextureParams": { "g_tColor": colour, "g_tScrollSpeed": "materials/models/effects/fountain_radiant_00_scroll_tga_2aa7d8c.vtex" } })
    };
    let mut j = json!({
        "nodes": [{ "name": "fountain_dire_00.meshset_0", "mesh": 0 }, { "name": "fountain_dire_00.meshset_0", "mesh": 0 }],
        "meshes": [{ "primitives": [{ "attributes": { "POSITION": 0 }, "material": 0 }] }],
        "materials": [{ "name": "fountain_dire_00", "extras": { "vmat": vmat("materials/models/effects/fountain_dire_00_color_psd_df815c13.vtex") } }],
        "textures": [{ "source": 0 }],
        "images": [{ "uri": "scroll.png", "name": "fountain_radiant_00_scroll_tga_2aa7d8c.vtex" }],
    });
    let mut dire01 = vmat("materials/models/effects/fountain_dire_01_color_psd_a0bbbb6c.vtex");
    dire01["FloatParams"]["g_flScrollUvSpeed"] = json!(0.66);
    let materials = BTreeMap::from([(
        "materials/models/effects/fountain_dire_01.vmat".to_string(),
        Swapped {
            vmat: dire01,
            colour: "materials/models/effects/fountain_dire_01_color_psd_a0bbbb6c.png".to_string(),
            scroll: None,
        },
    )]);
    let swap = |copy, draw| MaterialSwap {
        model: "fountain_dire_00".into(),
        copy,
        draw,
        material: "materials/models/effects/fountain_dire_01.vmat".into(),
    };
    swap_materials(&mut j, &[swap(1, 0), swap(0, 3)], &materials);
    assert_eq!(j["nodes"][0]["mesh"], json!(0), "the first copy and a draw it does not have stay");
    assert_eq!(j["nodes"][1]["mesh"], json!(1), "the second copy draws a mesh of its own");
    assert_eq!(j["meshes"][0]["primitives"][0]["material"], json!(0));
    assert_eq!(j["meshes"][1]["primitives"][0]["material"], json!(1));
    let m = &j["materials"][1];
    assert_eq!(m["name"], json!("fountain_dire_01"));
    assert_eq!(m["extras"]["vmat"]["FloatParams"]["g_flScrollUvSpeed"], json!(0.66));
    let (textures, images) = (arr(&j, "textures"), arr(&j, "images"));
    assert_eq!(images[1]["uri"], json!("materials/models/effects/fountain_dire_01_color_psd_a0bbbb6c.png"));
    assert_eq!(glow_colour(m, &textures, &images), Some(1), "the swap's colour picture is the glow's");
}

#[test]
fn an_outpost_wears_its_sides_set_and_draws_its_colour() {
    // two outposts of one model, the southern at -4096,-448,256 (game inches) on the Radiant's side
    let at = |x: f64, y: f64| {
        let i = 0.0254;
        json!([1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, y * i, 256.0 * i, x * i, 1])
    };
    let mut j = json!({
        "nodes": [
            { "name": "outpost.outpost", "mesh": 0, "matrix": at(-4096.0, -448.0) },
            { "name": "outpost.outpost", "mesh": 0, "matrix": at(3392.0, -448.0) },
        ],
        "meshes": [{ "primitives": [
            { "attributes": { "POSITION": 0 }, "material": 0 },
            { "attributes": { "POSITION": 0 }, "material": 1 },
        ] }],
        "materials": [
            { "name": "outpost", "pbrMetallicRoughness": { "baseColorTexture": { "index": 0 } } },
            { "name": "waterfall_00" },
        ],
        "textures": [{ "source": 0 }],
        "images": [{ "uri": "outpost.png", "name": "outpost_color_psd_16ddb90d.vtex" }],
    });
    let radiant = "materials/models/props_structures/outpost_radiant.vmat".to_string();
    let sets = [SetSwap {
        model: "outpost".into(),
        at: [-4096.0, -448.0, 256.0],
        swap: [("materials/models/props_structures/outpost.vmat".to_string(), radiant.clone())].into_iter().collect(),
    }];
    let swaps = set_swaps(&j, &sets);
    assert_eq!(swaps, vec![MaterialSwap { model: "outpost".into(), copy: 0, draw: 0, material: radiant.clone() }]);
    let vmat = json!({ "ShaderName": "global_lit_simple.vfx", "IntParams": { "F_TINT_MASK": 1 },
        "TextureParams": { "g_tColor": "materials/models/props_structures/outpost_radiant_color_psd_861e96a5.vtex" } });
    let materials = BTreeMap::from([(radiant, Swapped { vmat, colour: "radiant.png".into(), scroll: None })]);
    swap_materials(&mut j, &swaps, &materials);
    assert_eq!(j["nodes"][1]["mesh"], json!(0), "the Dire's outpost keeps the model's mesh");
    let m = &j["materials"][j["meshes"][1]["primitives"][0]["material"].as_u64().unwrap() as usize];
    assert_eq!(m["name"], json!("outpost_radiant"));
    let t = m["pbrMetallicRoughness"]["baseColorTexture"]["index"].as_u64().unwrap() as usize;
    assert_eq!(j["images"][j["textures"][t]["source"].as_u64().unwrap() as usize]["uri"], json!("radiant.png"));
    assert_eq!(j["meshes"][1]["primitives"][1]["material"], json!(1), "the draw the set keeps stays");
}

#[test]
fn the_dire_pit_haze_is_the_world_nodes_swap() {
    let Ok(p) = std::env::var("MM_TEST_VWNOD") else { return };
    let swaps = material_swaps(&std::fs::read(p).unwrap());
    assert!(
        swaps.contains(&MaterialSwap {
            model: "fountain_dire_00".into(),
            copy: 0,
            draw: 0,
            material: "materials/models/effects/fountain_dire_01.vmat".into(),
        }),
        "{swaps:?}"
    );
}

/// The toolchain gives a skinned copy's every primitive the skin's first material; the Dire's lotus
/// pool lost its algae and plants to the stone's material.
#[test]
fn a_skinned_copy_swaps_its_materials_one_for_one() {
    let mut j = json!({
        "materials": [
            { "name": "fountain_of_life_update" }, { "name": "fountain_of_life_algae" },
            { "name": "fountain_of_life_update_dire" },
            { "name": "divine_sentinel_base_dormant" }, { "name": "divine_sentinel_base" },
            { "name": "divine_sentinel_base_dire_dormant" }, { "name": "divine_sentinel_base_dire" } ],
        "meshes": [
            { "name": "fountain_of_life_update.fountain", "primitives": [ { "material": 0 }, { "material": 1 } ] },
            { "name": "fountain_of_life_update.fountain.1", "primitives": [ { "material": 2 }, { "material": 2 } ] },
            { "name": "divine_sentinel.unnamed_1", "primitives": [ { "material": 3 }, { "material": 4 } ] },
            { "name": "divine_sentinel.unnamed_1.1", "primitives": [ { "material": 5 }, { "material": 5 } ] },
            { "name": "rock.1", "primitives": [ { "material": 2 }, { "material": 2 } ] } ] });
    fix_skins(&mut j);
    let of = |m: usize| j["meshes"][m]["primitives"].as_array().unwrap().iter().map(|p| p["material"].as_u64().unwrap()).collect::<Vec<_>>();
    assert_eq!(of(1), [2, 1], "the stone in the skin's, the algae the default's: no skin of its own");
    assert_eq!(of(3), [5, 6], "the same change of name, made to the second");
    assert_eq!(of(4), [2, 2], "no default beside it: left");
}
