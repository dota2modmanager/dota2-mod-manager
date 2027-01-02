use super::*;

#[test]
fn a_terrain_path_moves_to_the_default_map() {
    assert_eq!(moved("maps/dota_winter/world.vwrld_c", "winter"), "maps/dota/world.vwrld_c");
    assert_eq!(moved("maps/dota_winter.vmap_c", "winter"), "maps/dota.vmap_c");
    assert_eq!(moved("maps/dota_winter", "winter"), "maps/dota");
    assert_eq!(moved("maps/dota_wintery/x", "winter"), "maps/dota_wintery/x");
    assert_eq!(moved("materials/maps/dota_winter/x.vmat", "winter"), "materials/maps/dota_winter/x.vmat");
}

/// The look of the rain's zone beside the everyday one, printed (MM_TEST_MAP is maps/dota.vpk).
#[test]
fn the_rain_zone_look() {
    let Ok(map) = std::env::var("MM_TEST_MAP") else { return };
    let default_map = Index::open(std::path::Path::new(&map)).unwrap();
    let lumps: Vec<Vec<u8>> = default_map
        .paths()
        .filter(|p| p.ends_with(".vents_c"))
        .filter_map(|p| default_map.read(p).ok().flatten())
        .collect();
    let v = weather_light(&light_lumps(&lumps), Some(WEATHERS[1]), "RF");
    eprintln!("{}", serde_json::to_string_pretty(&v).unwrap());
    assert!(v["plain"].is_object() && v["weather"].is_object());
}

/// The real map's small lights and standing effects (MM_TEST_MAP is maps/dota.vpk): the 327 lamps and braziers, each
/// somewhere on the map with a colour and a reach.
#[test]
fn the_map_has_its_small_lights_and_effects() {
    let Ok(map) = std::env::var("MM_TEST_MAP") else { return };
    let default_map = Index::open(std::path::Path::new(&map)).unwrap();
    let lumps: Vec<Vec<u8>> = default_map
        .paths()
        .filter(|p| p.ends_with(".vents_c"))
        .filter_map(|p| default_map.read(p).ok().flatten())
        .collect();
    let lights = local_lights(&light_lumps(&lumps));
    assert!(lights.len() > 300, "{}", lights.len());
    assert!(lights.iter().all(|l| l[7] > 0.0 && l[0].abs() < 10000.0 && l[3].max(l[4]).max(l[5]) > 0.0));
    let v = weather_lights(&lumps, &["snow"]);
    assert_eq!(v["plain"]["local_lights"].as_array().map(Vec::len), Some(lights.len()));
    // the night's light too, which the window turns to as the game's clock does
    eprintln!(
        "night: {} {} {}",
        v["plain"]["color_night"], v["plain"]["light_scale_night"], v["plain"]["ambient_color_night"]
    );
    assert!(v["plain"]["color_night"].as_array().is_some_and(|a| a.len() == 3));
    // the four everyday zones, each with its place and reach: the Dire's sun is bluer than the Radiant's
    let zones = v["plain"]["zones"].as_array().unwrap();
    let names: Vec<&str> = zones.iter().filter_map(|z| z["zone"].as_str()).collect();
    assert_eq!(names.len(), 4, "{names:?}");
    assert!(["RF", "RB", "DF", "DT"].iter().all(|n| names.contains(n)), "{names:?}");
    let of = |n: &str| zones.iter().find(|z| z["zone"] == n).unwrap();
    assert_eq!(of("RF")["inner"], 7000.0);
    assert_eq!(of("DT")["outer"], 4500.0);
    assert!(of("DF")["at"][1].as_f64().unwrap() > 5000.0);
    assert_ne!(of("DF")["light"]["color_day"], of("RF")["light"]["color_day"]);
    assert_eq!(v["snow"]["zones"].as_array().map(Vec::len), Some(4));
    // and its standing effects: the river's flow among them, each with a place
    // the picture the water runs by, a field of the zones a look leaves alone
    assert_eq!(water_flow_map(&lumps).map(|t| t.replace('\\', "/")).as_deref(), Some("maps/dota/water_flow_map.vtex"));
    let fx = world_effects(&light_lumps(&lumps));
    assert!(fx.len() > 800, "{}", fx.len());
    assert!(fx.iter().any(|f| f["fx"] == "particles/world_environmental_fx/map_riverflow_edges.vpcf"));
    // a building's own too: the Radiant's Ancient
    assert!(fx.iter().any(|f| f["fx"] == "particles/radiant_fx2/good_ancient001_ambient.vpcf"));
    assert!(fx.iter().all(|f| f["at"].as_array().is_some_and(|a| a.len() == 3)));
}

/// The real map's trees at one size and straight (MM_TEST_MAP is maps/dota.vpk): nearly every
/// tree changes (each is turned its own way), and none is left to change after.
#[test]
fn the_maps_trees_come_to_one_size() {
    let Ok(map) = std::env::var("MM_TEST_MAP") else { return };
    let ix = Index::open(std::path::Path::new(&map)).unwrap();
    let lump = ix.read("maps/dota/entities/default_ents.vents_c").unwrap().unwrap();
    let (out, n) = one_size_trees(&lump).unwrap();
    assert!(n > 2000, "{n}");
    assert_eq!(one_size_trees(&out).unwrap().1, 0);
}

/// The real map's trees sorted by side (MM_TEST_MAP is maps/dota.vpk): after `side_trees`
/// every tree wears a model of its half, a second pass changes 0, and >300 trees moved.
#[test]
fn the_maps_trees_go_by_side() {
    let Ok(map) = std::env::var("MM_TEST_MAP") else { return };
    let ix = Index::open(std::path::Path::new(&map)).unwrap();
    let lump = ix.read("maps/dota/entities/default_ents.vents_c").unwrap().unwrap();
    let (out, n) = side_trees(&lump).unwrap();
    assert!(n > 300, "{n}");
    assert_eq!(side_trees(&out).unwrap().1, 0);
    // deterministic: a second run on the original lump produces identical bytes
    let (out2, n2) = side_trees(&lump).unwrap();
    assert_eq!(n, n2);
    assert_eq!(out, out2);
    // verify every ent_dota_tree in the output is on its side's model
    let kv = kv3::read(crate::resource::data(&out, "DATA", 0).unwrap()).unwrap();
    if let Some(kv3::Value::Array { items, .. }) = kv.root.get("m_entityKeyValues").map(|n| &n.value) {
        for e in items {
            let Some(values) = e.get("keyValues3Data").and_then(|d| d.get("values")) else { continue };
            if values.get("classname").and_then(kv3::Node::as_str) != Some("ent_dota_tree") {
                continue;
            }
            let at: Vec<f64> = match values.get("origin").map(|n| &n.value) {
                Some(kv3::Value::Array { items, .. }) => items.iter().filter_map(|i| kv.number_of(i)).collect(),
                Some(kv3::Value::Str(t)) => t.split_whitespace().filter_map(|x| x.parse().ok()).collect(),
                _ => Vec::new(),
            };
            if at.len() < 2 {
                continue;
            }
            let dire = at[0] + at[1] > 0.0;
            let model = values.get("model").and_then(kv3::Node::as_str).unwrap_or("");
            if let Some(is_dire) = tree_model_is_dire(model) {
                assert_eq!(is_dire, dire, "tree at {:?} kept wrong side model {model}", at);
            }
        }
    }
    // both switches compose in either order
    let (both_a, _) = side_trees(&one_size_trees(&lump).unwrap().0).unwrap();
    let (both_b, _) = one_size_trees(&out).unwrap();
    assert_eq!(one_size_trees(&both_a).unwrap().1, 0);
    assert_eq!(side_trees(&both_a).unwrap().1, 0);
    assert_eq!(one_size_trees(&both_b).unwrap().1, 0);
    assert_eq!(side_trees(&both_b).unwrap().1, 0);
}

/// The winter map built on the real game (MM_TEST_MAP is maps/dota.vpk): every file at the
/// default map's name, no path of the winter map left in the world, snow in its zones.
#[test]
fn the_winter_map_with_snow() {
    let Ok(map) = std::env::var("MM_TEST_MAP") else { return };
    let maps = std::path::Path::new(&map).parent().unwrap();
    let default_map = Index::open(std::path::Path::new(&map)).unwrap();
    let winter = Index::open(&maps.join("dota_winter.vpk")).unwrap();
    let look = MapLook {
        terrain: Some("winter".into()),
        weather: Some(WEATHERS[0].into()),
        light: Some(0.5),
        one_size: false,
        trees_by_side: false,
        ..Default::default()
    };
    let (bytes, said) = build_map(&winter, &default_map, &look).unwrap();
    eprintln!("{said}");
    let tmp = std::env::temp_dir().join("mm-map-build-test.vpk");
    std::fs::write(&tmp, &bytes).unwrap();
    let built = Index::open(&tmp).unwrap();
    assert!(built.has("maps/dota.vmap_c"));
    assert!(built.paths().all(|p| !p.starts_with("maps/dota_winter")));
    // the grid Dota walks by and the heights, which the winter map itself does not carry
    assert!(!winter.has("maps/dota.gnv") && built.has("maps/dota.gnv") && built.has("maps/dota.vhcg"));
    let world = built.read("maps/dota/world.vwrld_c").unwrap().unwrap();
    assert!(crate::resource::references(&world).unwrap().iter().all(|r| !r.contains("dota_winter")));
    assert!(!String::from_utf8_lossy(&world).contains("maps/dota_winter/"));
    assert!(said.contains("weather in 4 zones"), "{said}");
    let _ = std::fs::remove_file(&tmp);
}

/// With Optimization taking the grass off, the built map's world-node bush model binds the
/// transparent material in place of the leaves it shares with cuttable oaks; a tree's own model,
/// outside the world nodes, keeps them.
#[test]
fn a_built_map_hides_the_bushes_itself() {
    use crate::map_optimize::SHARED_BUSH_MATERIAL;
    use crate::resource;
    let other = "materials/models/props_nature/bush_spring_01.vmat";
    let mut rerl = 8u32.to_le_bytes().to_vec();
    rerl.extend_from_slice(&0u32.to_le_bytes());
    let raw = resource::made(&[
        ("RERL", rerl),
        ("MDAT", resource::made_kv3(&[("m_material", SHARED_BUSH_MATERIAL), ("m_other", other)])),
    ]);
    let raw = resource::set_references(&raw, &[SHARED_BUSH_MATERIAL.to_string(), other.to_string()]).unwrap();
    let agg = "maps/dota/worldnodes/n0_lr0_agg_prop_tree_oak_leaves_05_0.vmdl_c";
    let out = hidden_bushes(agg, &raw).expect("the aggregate uses the shared leaves");
    assert_eq!(resource::references(&out).unwrap(), vec!["materials/dev/transparent.vmat", other]);
    assert_eq!(hidden_bushes("models/props_tree/tree_oak_01.vmdl_c", &raw), None);
    assert_eq!(hidden_bushes(agg, &out), None);
}
