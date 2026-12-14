use super::*;

#[test]
fn materials_go_to_their_groups() {
    assert_eq!(material_group("materials/nature/card_grass_01.vmat"), Some("grass"));
    assert_eq!(material_group("materials/models/props_nature/plants001.vmat"), Some("grass"));
    assert_eq!(material_group("materials/models/props_nature/flowers_00.vmat"), Some("grass"));
    assert_eq!(material_group("materials/models/props_nature/grass_clump_cliffedge_green.vmat"), Some("grass"));
    // Dire/riverbank bushes use tree_oak_leaves_08 (0 trees); tree_oak_leaves_05 is shared with cuttable oaks
    assert_eq!(material_group("materials/models/props_tree/tree_oak_leaves_08.vmat"), Some("grass"));
    assert_eq!(material_group("materials/models/props_tree/tree_oak_leaves_05.vmat"), None);
    assert_eq!(material_group("materials/nature/card_flowers_01.vmat"), Some("critters"));
    assert_eq!(material_group("materials/models/props_wildlife/frog.vmat"), Some("critters"));
    // Roshan pit walls, crystals and rim sticks stay untouched on every step
    assert_eq!(material_group("materials/models/props_nature/cliff_wall003.vmat"), None);
    assert_eq!(material_group("materials/models/props_nature/cliff_wall003_snow.vmat"), None);
    assert_eq!(material_group("materials/models/props_rock/crystal_01_color.vmat"), None);
    assert_eq!(material_group("materials/models/props_debris/bad_sticks001.vmat"), None);
    // Pathing-blocking fences and camp frames stay untouched
    assert_eq!(material_group("materials/models/props_debris/wood_fence001_tintable.vmat"), None);
    assert_eq!(material_group("materials/models/props_structures/leanto_sticks_color.vmat"), None);
    assert_eq!(material_group("materials/models/props_structures/leanto_fur_color.vmat"), None);
    // non-pit rock and cliff materials stay until "rocks"
    assert_eq!(material_group("materials/models/props_nature/cliff_wall001.vmat"), Some("rocks"));
    assert_eq!(material_group("materials/models/props_nature/cliff_wall002.vmat"), Some("rocks"));
    assert_eq!(material_group("materials/models/props_nature/river_rocks001.vmat"), Some("rocks"));
    assert_eq!(material_group("materials/models/props_nature/campfire_rocks001.vmat"), Some("rocks"));
    assert_eq!(material_group("materials/models/props_nature/ground_rock001.vmat"), Some("rocks"));
    assert_eq!(material_group("materials/models/props_nature/boulder_01.vmat"), Some("rocks"));
    assert_eq!(material_group("materials/models/props_nature/stone_01.vmat"), Some("rocks"));
    assert_eq!(material_group("materials/models/props_rock/crystal_02.vmat"), Some("rocks"));
    assert_eq!(material_group("materials/models/props_rock/riveredge_rock001a.vmat"), Some("rocks"));
    assert_eq!(material_group("materials/models/props_rock/rock_01.vmat"), Some("rocks"));
    // small debris, neutral camp clutter (94% walkable), river gifts, bones, magic vapours,
    // team war banners, camp torches and dead fish go in "smallRocks"
    assert_eq!(material_group("materials/models/props_bones/bones_tintable_002.vmat"), Some("smallRocks"));
    assert_eq!(material_group("materials/models/props_debris/candles001.vmat"), Some("smallRocks"));
    assert_eq!(material_group("materials/models/props_debris/neutral_creep_camp001.vmat"), Some("smallRocks"));
    assert_eq!(material_group("materials/models/props_winter/present_color.vmat"), Some("smallRocks"));
    assert_eq!(material_group("materials/models/props_winter/present_color_red.vmat"), Some("smallRocks"));
    assert_eq!(
        material_group("materials/models/props_debris/water_creep_camp/water_creep_camp_torch.vmat"),
        Some("smallRocks")
    );
    assert_eq!(
        material_group("materials/models/props_debris/water_creep_camp/water_creep_camp_torch_dire.vmat"),
        Some("smallRocks")
    );
    assert_eq!(material_group("materials/models/props_magic/vapors_white_001.vmat"), Some("smallRocks"));
    assert_eq!(material_group("materials/models/props_teams/bannerbase_dire.vmat"), Some("smallRocks"));
    assert_eq!(material_group("materials/models/props_teams/bannerbase_radiant.vmat"), Some("smallRocks"));
    assert_eq!(material_group("materials/models/props_teams/team_banner_dire.vmat"), Some("smallRocks"));
    assert_eq!(material_group("materials/models/props_teams/team_banner_radiant.vmat"), Some("smallRocks"));
    assert_eq!(material_group("materials/models/props_teams/team_banner_dire_winter.vmat"), Some("smallRocks"));
    assert_eq!(material_group("materials/models/props_teams/team_diretide_banner_dire.vmat"), Some("smallRocks"));
    assert_eq!(material_group("materials/models/promotional/team_banner_artifact.vmat"), Some("smallRocks"));
    assert_eq!(material_group("materials/models/props_structures/dead_fish.vmat"), Some("smallRocks"));
    // ground team logos, guild banners, Roshan's Banner and ramp/pit torches stay untouched
    assert_eq!(material_group("materials/models/props_teams/team_logo_dire.vmat"), None);
    assert_eq!(material_group("materials/models/props_teams/team_logo_radiant.vmat"), None);
    assert_eq!(material_group("materials/models/props_teams/logo_plate_round_00.vmat"), None);
    assert_eq!(
        material_group("materials/models/props_teams/guilds/banner_guild_fabric0/banner_guild_fabric0.vmat"),
        None
    );
    assert_eq!(material_group("materials/models/props_gameplay/roshans_banner/roshans_banner.vmat"), None);
    assert_eq!(material_group("materials/models/props_structures/torch001.vmat"), None);
    assert_eq!(material_group("materials/models/props_structures/urn001.vmat"), None);
    assert_eq!(material_group("materials/models/props_structures/urn002.vmat"), None);
    assert_eq!(material_group("materials/overlays/blood001.vmat"), Some("stains"));
    assert_eq!(material_group("materials/models/effects/riverflow.vmat"), Some("river"));
    assert_eq!(material_group("materials/models/effects/waterfall_00.vmat"), Some("waterfalls"));
    assert_eq!(material_group("materials/blends/dire_lava.vmat"), Some("river"));
    assert_eq!(material_group("materials/models/effects/radiant_lightrays.vmat"), Some("rays"));
    assert_eq!(material_group("materials/models/props_tree/tree_oak_leaves_00.vmat"), None);
}

#[test]
fn particles_go_to_their_groups() {
    assert_eq!(map_particle_group("particles/addons_gameplay/lamp_flame_new.vpcf"), "fires");
    assert_eq!(map_particle_group("particles/addons_gameplay/lamp_flame_tintable.vpcf"), "fires");
    assert!(is_destruction("particles/dire_fx/dire_tower002_destruction.vpcf"));
    assert!(is_destruction("particles/radiant_fx2/radiant_tower002_dest_lvl1.vpcf"));
    assert!(!is_destruction("particles/dire_fx/bad_ancient_ambient.vpcf"));
    assert_eq!(map_particle_group("particles/world_creature_fx/fireflies.vpcf"), "rays");
    assert_eq!(map_particle_group("particles/dire_fx/dire_lfr_glow_13sec.vpcf"), "rays");
    assert_eq!(map_particle_group("particles/world_environmental_fx/radiant_ambient_dust.vpcf"), "mapFx");
    assert_eq!(pak_particle_group("particles/base_attacks/ranged_tower_bad.vpcf_c"), Some("towerFx"));
    assert_eq!(pak_particle_group("particles/econ/courier/x/y.vpcf_c"), Some("courierFx"));
    assert_eq!(pak_particle_group("particles/econ/events/ti10/a.vpcf_c"), Some("eventFx"));
    assert_eq!(pak_particle_group("particles/econ/events/ti10/a.vmat_c"), None);
    assert_eq!(pak_particle_group("particles/rain_fx/snow.vpcf_c"), Some("weather"));
    assert_eq!(pak_particle_group("particles/units/heroes/hero_axe/axe_beserkers_call.vpcf_c"), None);
}

#[test]
fn old_group_names_open_into_their_steps() {
    assert_eq!(expand(["plants", "trees"]), vec!["critters", "grass", "trees"]);
    assert_eq!(
        expand(["debris", "water", "lights"]),
        vec!["stains", "smallRocks", "rocks", "waterfalls", "river", "rays", "fires"]
    );
    // old records saved at the former last step ("stains", "rocks") still hide both steps
    assert_eq!(expand(["stains", "rocks"]), vec!["stains", "smallRocks", "rocks"]);
    // the new middle step keeps every rock
    assert_eq!(expand(["stains", "smallRocks"]), vec!["stains", "smallRocks"]);
    assert_eq!(expand(["grass", "grass", "nope"]), vec!["grass"]);
}

#[test]
fn a_tree_s_kind_leaves_out_its_variant() {
    assert_eq!(tree_kind("models/props_tree/dire_tree004b.vmdl_c"), "dire_tree");
    assert_eq!(tree_kind("models/props_tree/dire_tree007.vmdl"), "dire_tree");
    assert_eq!(tree_kind("models/props_tree/tree_oak_02.vmdl"), "tree_oak");
    assert_eq!(tree_kind("models/props_tree/tree_cine_02_low.vmdl"), "tree_cine_low");
    assert_eq!(tree_kind("models/props_tree/tree_gnarly001.vmdl"), "tree_gnarly");
}

#[test]
fn a_tree_is_a_standing_tree() {
    assert!(is_tree("models/props_tree/dire_tree001.vmdl"));
    assert!(!is_tree("models/props_tree/tree_stump_01.vmdl"));
    assert!(!is_tree("models/props_tree/dire_tree002_grow.vmdl"));
    assert!(!is_tree("models/props_structures/tower.vmdl"));
}

#[test]
fn hide_model_material_retargets_only_named_material() {
    let other = "materials/models/props_nature/bush_spring_01.vmat";
    let model_name = "maps/dota/worldnodes/n0_lr0_agg_prop_tree_oak_leaves_05_0.vmdl";
    let mut rerl = 8u32.to_le_bytes().to_vec();
    rerl.extend_from_slice(&0u32.to_le_bytes());
    let raw = resource::made(&[
        ("RERL", rerl),
        ("DATA", resource::made_kv3(&[("m_name", model_name)])),
        ("MDAT", resource::made_kv3(&[("m_material", SHARED_BUSH_MATERIAL), ("m_other", other)])),
    ]);
    let raw = resource::set_references(&raw, &[SHARED_BUSH_MATERIAL.to_string(), other.to_string()]).unwrap();
    let out = hide_model_material(&raw, SHARED_BUSH_MATERIAL);
    assert_eq!(resource::references(&out).unwrap(), vec![TRANSPARENT_MAT, other]);
    let data_kv = kv3::read(resource::data(&out, "DATA", 0).unwrap()).unwrap();
    assert_eq!(data_kv.root.get("m_name").and_then(kv3::Node::as_str), Some(model_name));
    let mdat_kv = kv3::read(resource::data(&out, "MDAT", 0).unwrap()).unwrap();
    assert_eq!(mdat_kv.root.get("m_material").and_then(kv3::Node::as_str), Some(TRANSPARENT_MAT));
    assert_eq!(mdat_kv.root.get("m_other").and_then(kv3::Node::as_str), Some(other));
}

#[test]
fn decor_pak_writes_bytes_fill_verbatim() {
    let dir = std::env::temp_dir().join(format!("mm-opt-bytes-{}", uuid::Uuid::new_v4().simple()));
    std::fs::create_dir_all(&dir).unwrap();
    let pak_path = dir.join("pak01_dir.vpk");
    std::fs::write(
        &pak_path,
        crate::vpk::build(&[crate::vpk::entry_at(crate::map_decor::BLANK, b"blank".as_slice().into())]),
    )
    .unwrap();
    let pak = Index::open(&pak_path).unwrap();
    let mut pl: Plan = GROUPS.iter().map(|g| (*g, Vec::new())).collect();
    let target = "maps/dota/worldnodes/n0_lr0_agg_prop_tree_oak_leaves_05_0.vmdl_c";
    pl["grass"].push((target.to_string(), Fill::Bytes(b"rewritten-bush".as_slice().into())));
    let out_path = dir.join("decor_dir.vpk");
    let built = crate::map_decor::decor_pak(&pak, &pl, &["grass"], &[], &Default::default()).unwrap();
    std::fs::write(&out_path, built).unwrap();
    let out = Index::open(&out_path).unwrap();
    assert_eq!(out.read(target).unwrap().as_deref(), Some(b"rewritten-bush".as_slice()));
    let _ = std::fs::remove_dir_all(&dir);
}

/// The game's own particles made silent, when the game is on this computer.
#[test]
fn a_game_particle_made_silent_reads_back_empty() {
    let Ok(dir) = std::env::var("MM_TEST_PAK01") else { return };
    let pak = Index::open(std::path::Path::new(&dir)).expect("pak01");
    for p in ["particles/rain_fx/autumn_terrain.vpcf_c", "particles/base_attacks/ranged_tower_bad.vpcf_c"] {
        let file = pak.read(p).unwrap().unwrap();
        let out = silent_particle(&file).expect(p);
        let kv = kv3::read(resource::data(&out, "DATA", 0).unwrap()).unwrap();
        for key in ["m_Renderers", "m_Emitters", "m_Children"] {
            assert!(kv.root.get(key).is_none_or(|n| n.items().is_empty()), "{p} {key}");
        }
    }
}

/// Conservative rock vs. small-debris split on the real map VPK, when `MM_TEST_MAP` points at
/// `dota.vpk`: non-pit rock/cliff materials stay in `rocks` (none in `grass` or `smallRocks`),
/// Roshan pit walls/crystals/ruins stay `None`, and debris/bones/magic/banners/dead_fish go to
/// `smallRocks`.
#[test]
fn real_map_keeps_every_rock_out_of_grass_and_small_rocks() {
    let Ok(path) = std::env::var("MM_TEST_MAP") else { return };
    let map = Index::open(std::path::Path::new(&path)).expect("map");
    let material_re = BytesRegex::new(r"(?-u)materials/[A-Za-z0-9_/.-]+?\.vmat").expect("a fixed pattern");
    let mut mats = BTreeSet::new();
    for p in map.paths().map(str::to_string).collect::<Vec<_>>() {
        if let Ok(Some(bytes)) = map.read(&p) {
            mats.extend(material_re.find_iter(&bytes).map(|m| String::from_utf8_lossy(m.as_bytes()).to_lowercase()));
        }
    }
    for m in [
        "materials/models/props_nature/cliff_wall001.vmat",
        "materials/models/props_nature/cliff_wall002.vmat",
        "materials/models/props_nature/river_rocks001.vmat",
        "materials/models/props_nature/campfire_rocks001.vmat",
        "materials/models/props_nature/ground_rock001.vmat",
        "materials/models/props_rock/riveredge_rock001a.vmat",
        "materials/models/props_rock/riveredge_rocks_small.vmat",
    ] {
        assert!(mats.contains(m), "expected map material: {m}");
        assert_eq!(material_group(m), Some("rocks"), "expected rocks: {m}");
    }
    for m in [
        "materials/models/props_nature/cliff_wall003.vmat",
        "materials/models/props_rock/crystal_01_color.vmat",
        "materials/models/props_debris/bad_sticks001.vmat",
    ] {
        assert!(mats.contains(m), "expected pit material on map: {m}");
        assert_eq!(material_group(m), None, "pit material must never be hidden: {m}");
    }
    for m in
        ["materials/models/props_debris/neutral_creep_camp001.vmat", "materials/models/props_winter/present_color.vmat"]
    {
        assert!(mats.contains(m), "expected walkable clutter material on map: {m}");
        assert_eq!(material_group(m), Some("smallRocks"), "expected smallRocks: {m}");
    }
    for m in [
        "materials/models/props_debris/wood_fence001_tintable.vmat",
        "materials/models/props_structures/leanto_sticks_color.vmat",
    ] {
        assert!(mats.contains(m), "expected blocking prop material on map: {m}");
        assert_eq!(material_group(m), None, "blocking prop must never be hidden: {m}");
    }
    let rock_word = re(r"(cliff|rock|boulder|stone)");
    let small: Vec<&String> = mats.iter().filter(|m| material_group(m) == Some("smallRocks")).collect();
    assert!(!small.is_empty(), "expected debris/bones/magic in smallRocks");
    for m in &mats {
        let g = material_group(m);
        if g == Some("grass") {
            assert!(!is_nature_rock(m), "nature rock leaked into grass: {m}");
            assert!(
                !rock_word.is_match(m) || m == "materials/models/props_nature/grass_clump_cliffedge_green.vmat",
                "rock material leaked into grass: {m}"
            );
        }
        if g == Some("smallRocks") {
            assert!(!m.starts_with("materials/models/props_rock/"), "props_rock leaked into smallRocks: {m}");
            assert!(!is_nature_rock(m), "nature rock leaked into smallRocks: {m}");
        }
        if is_roshan_pit(m) {
            assert_eq!(g, None, "Roshan pit material must not be hidden: {m}");
        }
    }
}

/// Real-map plan check against `dota.vpk` + `pak01-props.vpk`: neither Roshan pit loses any
/// wall, crystal, rim rock or structure in any group, while the new bush, war-banner,
/// water-camp brazier/torch and dead-fish rules populate `grass` and `smallRocks`.
#[test]
fn real_map_keeps_roshan_pits_and_hides_marked_clutter() {
    let (Ok(map_path), Ok(pak_path)) = (std::env::var("MM_TEST_MAP"), std::env::var("MM_TEST_PAK01_PROPS")) else {
        return;
    };
    let map = Index::open(std::path::Path::new(&map_path)).expect("map");
    let pak = Index::open(std::path::Path::new(&pak_path)).expect("pak01-props");
    let plan = plan(&map, &pak).expect("plan");

    let all_planned: BTreeSet<&str> = plan.values().flatten().map(|(p, _)| p.as_str()).collect();
    let in_group = |g: &str, p: &str| plan[g].iter().any(|(x, _)| x == p);

    // No Roshan pit material or structural aggregate model in any group (including `rocks`)
    for pit_asset in [
        "materials/models/props_nature/cliff_wall003.vmat_c",
        "materials/models/props_rock/crystal_01_color.vmat_c",
        "materials/models/props_debris/bad_sticks001.vmat_c",
        "materials/models/props_structures/temple_stairs001.vmat_c",
        "materials/models/props_structures/torch001.vmat_c",
        "materials/models/props_structures/universal_vines001.vmat_c",
        "materials/models/props_structures/waterfall_bridge_statue002_tintable.vmat_c",
        "maps/dota/worldnodes/n0_lr0_agg_prop_cliff_wall003_0.vmdl_c",
        "maps/dota/worldnodes/n0_lr0_agg_prop_crystal_01_color_0.vmdl_c",
        "maps/dota/worldnodes/n0_lr0_agg_prop_bad_sticks001_0.vmdl_c",
        "maps/dota/worldnodes/n0_lr0_agg_prop_temple_stairs001_0.vmdl_c",
        "maps/dota/worldnodes/n0_lr0_agg_prop_torch001_0.vmdl_c",
        "maps/dota/worldnodes/n0_lr0_agg_prop_universal_vines001_0.vmdl_c",
        "maps/dota/worldnodes/n0_lr0_agg_prop_waterfall_bridge_statue002_tintable_0.vmdl_c",
    ] {
        assert!(!all_planned.contains(pit_asset), "pit asset must not appear in any group: {pit_asset}");
    }

    // Cross-check the world node: nothing placed within 700 units of either Roshan pit is in `rocks`
    let vwnod = map.read("maps/dota/worldnodes/n0.vwnod_c").expect("read vwnod").expect("n0.vwnod_c");
    let kv = kv3::read(resource::data(&vwnod, "DATA", 0).expect("DATA")).expect("kv3");
    let pit_pts = [[-3192.0_f64, 2712.0], [-3194.28, 2394.62], [2991.28, -3142.03], [2830.50, -2740.01]];
    let near_pit = |x: f64, y: f64| pit_pts.iter().any(|p| ((x - p[0]).powi(2) + (y - p[1]).powi(2)).sqrt() <= 700.0);
    let extract_xy = |tf: &kv3::Node| -> Option<[f64; 2]> {
        let items = tf.items();
        if items.len() == 3 && !items[0].items().is_empty() {
            Some([kv.number_of(items[0].items().get(3)?)?, kv.number_of(items[1].items().get(3)?)?])
        } else if items.len() >= 12 {
            Some([kv.number_of(&items[3])?, kv.number_of(&items[7])?])
        } else {
            None
        }
    };
    let mat_re = BytesRegex::new(r"(?-u)materials/[A-Za-z0-9_/.-]+?\.vmat").expect("a fixed pattern");
    let mut pit_models = BTreeSet::new();
    for o in kv.root.get("m_sceneObjects").map(|n| n.items()).unwrap_or(&[]) {
        let Some(m) = o.get("m_renderableModel").and_then(kv3::Node::as_str) else { continue };
        if let Some([x, y]) = o.get("m_vTransform").and_then(extract_xy) {
            if near_pit(x, y) {
                pit_models.insert(m.to_lowercase());
            }
        }
    }
    for o in kv.root.get("m_aggregateSceneObjects").map(|n| n.items()).unwrap_or(&[]) {
        let Some(m) = o.get("m_renderableModel").and_then(kv3::Node::as_str) else { continue };
        let fts = o.get("m_fragmentTransforms").map(|n| n.items()).unwrap_or(&[]);
        if fts.iter().filter_map(extract_xy).any(|[x, y]| near_pit(x, y)) {
            pit_models.insert(m.to_lowercase());
        }
    }
    assert!(!pit_models.is_empty(), "expected pit models near Roshan centers");
    for model in &pit_models {
        if model.starts_with("models/props_tree/") {
            continue;
        }
        let path_c = format!("{model}_c");
        // Radiant bushes grow near the Bot pit just like Dire bushes (`tree_oak_leaves_08`) and
        // grass/flowers; `grass` hides their aggregate model while every pit structure/rock stays out
        assert!(
            !all_planned.contains(path_c.as_str()) || in_group("grass", &path_c),
            "non-grass pit model must not be swapped in plan: {path_c}"
        );
        assert!(
            !in_group("rocks", &path_c) && !in_group("smallRocks", &path_c),
            "pit model must not be in rocks or smallRocks: {path_c}"
        );
        let bytes = map.read(&path_c).ok().flatten().or_else(|| pak.read(&path_c).ok().flatten());
        if let Some(data) = bytes {
            for hit in mat_re.find_iter(&data) {
                let mat_c = format!("{}_c", String::from_utf8_lossy(hit.as_bytes()).to_lowercase());
                assert!(!in_group("rocks", &mat_c), "pit model {model} uses material in rocks: {mat_c}");
            }
        }
    }

    // New clutter rules populate `grass` and `smallRocks`, while keeping cuttable trees and non-banners safe
    assert!(!plan["grass"].is_empty() && !plan["smallRocks"].is_empty() && !plan["rocks"].is_empty());
    assert!(in_group("grass", "materials/models/props_tree/tree_oak_leaves_08.vmat_c"));
    assert!(in_group("grass", "materials/models/props_nature/grass_clump_cliffedge_green.vmat_c"));
    assert!(
        !all_planned.contains("materials/models/props_tree/tree_oak_leaves_05.vmat_c"),
        "tree_oak_leaves_05 is shared with cuttable oak trees and must not be hidden"
    );
    for small_mat in [
        "materials/models/props_debris/neutral_creep_camp001.vmat_c",
        "materials/models/props_winter/present_color.vmat_c",
        "materials/models/props_structures/dead_fish.vmat_c",
        "materials/models/props_teams/bannerbase_dire.vmat_c",
        "materials/models/props_teams/team_banner_dire.vmat_c",
        "materials/models/props_teams/bannerbase_radiant.vmat_c",
        "materials/models/props_teams/team_banner_radiant.vmat_c",
        "materials/models/props_debris/water_creep_camp/water_creep_camp_torch.vmat_c",
        "materials/models/props_debris/water_creep_camp/water_creep_camp_torch_dire.vmat_c",
    ] {
        assert!(in_group("smallRocks", small_mat), "expected in smallRocks: {small_mat}");
    }
    for keep_mat in [
        "materials/models/props_teams/team_logo_dire.vmat_c",
        "materials/models/props_teams/team_logo_radiant.vmat_c",
        "materials/models/props_teams/logo_plate_round_00.vmat_c",
        "materials/models/props_structures/urn001.vmat_c",
        "materials/models/props_structures/urn002.vmat_c",
        "materials/models/props_structures/urn002b.vmat_c",
    ] {
        assert!(!all_planned.contains(keep_mat), "must stay untouched: {keep_mat}");
    }
    for rock_mat in [
        "materials/models/props_nature/cliff_wall001.vmat_c",
        "materials/models/props_nature/cliff_wall002.vmat_c",
        "materials/models/props_nature/campfire_rocks001.vmat_c",
        "materials/models/props_nature/river_rocks001.vmat_c",
        "materials/models/props_rock/crystal_02.vmat_c",
    ] {
        assert!(in_group("rocks", rock_mat), "expected non-pit rock in rocks: {rock_mat}");
    }
}

/// Real-map check against `dota.vpk` + `pak01-props.vpk`: Radiant bushes (`tree_oak_leaves_05`
/// aggregate) are hidden in `grass` by retargeting the aggregate model's material to
/// `dev/transparent`, while every cuttable `ent_dota_tree` model and all of its materials stay
/// untouched in `grass`, `smallRocks` and `rocks`.
#[test]
fn real_map_hides_radiant_bushes_and_keeps_every_cuttable_tree() {
    let (Ok(map_path), Ok(pak_path)) = (std::env::var("MM_TEST_MAP"), std::env::var("MM_TEST_PAK01_PROPS")) else {
        return;
    };
    let map = Index::open(std::path::Path::new(&map_path)).expect("map");
    let pak = Index::open(std::path::Path::new(&pak_path)).expect("pak01-props");
    let plan = plan(&map, &pak).expect("plan");

    let bush_agg = "maps/dota/worldnodes/n0_lr0_agg_prop_tree_oak_leaves_05_0.vmdl_c";
    let Some((_, Fill::Bytes(rewritten))) = plan["grass"].iter().find(|(p, _)| p == bush_agg) else {
        panic!("expected rewritten Radiant bush aggregate {bush_agg} in grass");
    };
    assert_eq!(resource::references(rewritten).expect("RERL"), vec![TRANSPARENT_MAT]);
    let mdat = kv3::read(resource::data(rewritten, "MDAT", 0).expect("MDAT")).expect("MDAT kv3");
    let draw_calls = mdat.root.get("m_sceneObjects").unwrap().items()[0].get("m_drawCalls").unwrap().items();
    assert_eq!(draw_calls.len(), 4, "must keep all 4 aggregate draw calls");
    for dc in draw_calls {
        assert_eq!(dc.get("m_material").and_then(kv3::Node::as_str), Some(TRANSPARENT_MAT));
    }
    let data_kv = kv3::read(resource::data(rewritten, "DATA", 0).expect("DATA")).expect("DATA kv3");
    assert_eq!(
        data_kv.root.get("m_name").and_then(kv3::Node::as_str),
        Some("maps/dota/worldnodes/n0_lr0_agg_prop_tree_oak_leaves_05_0.vmdl")
    );
    assert!(
        !plan
            .values()
            .flatten()
            .any(|(p, _)| p == "maps/dota/worldnodes/n0_lr0_agg_prop_tree_oak_leaves_blank_0.vmdl_c"),
        "out-of-bounds blank oak trees must stay untouched"
    );

    // Every cuttable ent_dota_tree model and every material it uses stays untouched in grass/smallRocks/rocks
    let tree_models = tree_entity_models(&map);
    assert!(!tree_models.is_empty(), "expected ent_dota_tree models in dota.vpk");
    assert!(tree_models.contains("models/props_tree/tree_oak_01.vmdl"));
    assert!(tree_models.contains("models/props_tree/tree_oak_01b.vmdl"));

    let mat_re = BytesRegex::new(r"(?-u)materials/[A-Za-z0-9_/.-]+?\.vmat").expect("a fixed pattern");
    let mut tree_mats = BTreeSet::new();
    for m in &tree_models {
        let path_c = format!("{m}_c");
        let bytes = pak.read(&path_c).expect("read tree").expect("tree model in pak01-props");
        for hit in mat_re.find_iter(&bytes) {
            tree_mats.insert(format!("{}_c", String::from_utf8_lossy(hit.as_bytes()).to_lowercase()));
        }
    }
    assert!(
        tree_mats.contains("materials/models/props_tree/tree_oak_leaves_05.vmat_c"),
        "expected skin-5 oak leaf material among ent_dota_tree materials"
    );

    for step in ["grass", "smallRocks", "rocks"] {
        for (p, _) in &plan[step] {
            let plain = p.strip_suffix("_c").unwrap_or(p);
            assert!(!tree_models.contains(plain), "ent_dota_tree model {p} leaked into {step}");
            assert!(!tree_mats.contains(p), "ent_dota_tree material {p} leaked into {step}");
        }
    }

    // End-to-end decor_pak build for `grass`: bush aggregate lands in the built VPK, no tree asset does
    let dir = std::env::temp_dir().join(format!("mm-opt-bush-pak-{}", uuid::Uuid::new_v4().simple()));
    std::fs::create_dir_all(&dir).unwrap();
    let stub_pak_path = dir.join("stub_dir.vpk");
    std::fs::write(
        &stub_pak_path,
        crate::vpk::build(&[crate::vpk::entry_at(crate::map_decor::BLANK, b"blank".as_slice().into())]),
    )
    .unwrap();
    let stub_pak = Index::open(&stub_pak_path).unwrap();
    let built_bytes = crate::map_decor::decor_pak(&stub_pak, &plan, &["grass"], &[], &Default::default()).unwrap();
    let out_path = dir.join("grass_dir.vpk");
    std::fs::write(&out_path, built_bytes).unwrap();
    let built = Index::open(&out_path).unwrap();
    let packed = built.read(bush_agg).unwrap().expect("bush aggregate in built grass VPK");
    assert_eq!(resource::references(&packed).unwrap(), vec![TRANSPARENT_MAT]);
    assert!(!built.has("materials/models/props_tree/tree_oak_leaves_05.vmat_c"));
    for m in &tree_models {
        assert!(!built.has(&format!("{m}_c")), "tree model must not be in grass VPK: {m}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Every group of the real map built into one pak, when the game is on this computer.
#[test]
fn the_real_map_plans_every_group_and_builds() {
    let Ok(dir) = std::env::var("MM_TEST_PAK01") else { return };
    let pak = Index::open(std::path::Path::new(&dir)).expect("pak01");
    let map = std::path::Path::new(&dir).parent().unwrap().join("maps").join("dota.vpk");
    let plan = plan(&Index::open(&map).expect("map"), &pak).expect("plan");
    for (g, l) in &plan {
        eprintln!("{g}: {} {:?}", l.len(), l.iter().take(3).map(|x| &x.0).collect::<Vec<_>>());
    }
    assert!(GROUPS.iter().all(|g| plan.contains_key(g)));
    assert!(!plan["grass"].is_empty() && !plan["towerFx"].is_empty() && !plan["trees"].is_empty());
    assert!(!plan["treesSimple"].is_empty() && plan["treesSimple"].len() < plan["trees"].len() + 1);
    let groups: Vec<&str> = GROUPS.to_vec();
    let vpk = crate::map_decor::decor_pak(&pak, &plan, &groups, &[], &Default::default()).expect("pak");
    let map = Index::open(&map).expect("map");
    for (g, s) in samples(&map, &pak, &plan).expect("samples") {
        eprintln!("sample {g}: {:?}", s);
    }
    eprintln!("pak: {} bytes", vpk.len());
}

/// The game's own terrain blend made darker reads back with its tints times the factor.
#[test]
fn a_ground_material_comes_out_darker() {
    let Ok(dir) = std::env::var("MM_TEST_PAK01") else { return };
    let pak = crate::vpk::Index::open(std::path::Path::new(&dir)).unwrap();
    let file = pak.read("materials/blends/mod_radiant_000.vmat_c").unwrap().unwrap();
    let tints = |f: &[u8]| -> Vec<f64> {
        let kv = crate::kv3::read(crate::resource::data(f, "DATA", 0).unwrap()).unwrap();
        let mut out = vec![];
        for p in kv.root.get("m_vectorParams").unwrap().items() {
            if p.get("m_name").and_then(crate::kv3::Node::as_str).is_some_and(|n| n.starts_with("g_vColorTint")) {
                for x in p.get("m_value").unwrap().items().iter().take(3) {
                    out.push(kv.number_of(x).unwrap());
                }
            }
        }
        out
    };
    let before = tints(&file);
    let after = tints(&darken_material(&file, 0.5).unwrap());
    assert!(!before.is_empty());
    for (a, b) in before.iter().zip(&after) {
        assert!((a * 0.5 - b).abs() < 1e-6, "{a} -> {b}");
    }
}

#[test]
fn walkability_rule_protects_blocking_and_promotes_walkable_clutter() {
    let blocking_ground = WalkStats { in_bounds: 11, walkable: 3, all_3x3: 1, ground_total: 11, ground_walkable: 3 };
    let overhead = WalkStats { in_bounds: 70, walkable: 13, all_3x3: 3, ground_total: 0, ground_walkable: 0 };
    let walkable_clutter = WalkStats { in_bounds: 6, walkable: 6, all_3x3: 6, ground_total: 6, ground_walkable: 6 };
    let cliff_edge = WalkStats { in_bounds: 17, walkable: 10, all_3x3: 0, ground_total: 15, ground_walkable: 10 };

    assert!(blocking_ground.blocks_pathing());
    assert!(!blocking_ground.is_walkable_clutter());
    assert!(!overhead.blocks_pathing());
    assert!(!walkable_clutter.blocks_pathing());
    assert!(walkable_clutter.is_walkable_clutter());
    assert!(!cliff_edge.is_walkable_clutter());

    let mut walk = MapWalk::default();
    let custom_blocking = "materials/models/props_debris/custom_barrier.vmat";
    let custom_overhead = "materials/models/props_debris/dire_chain001_tint.vmat";
    let seasonal_prop = "materials/models/props_frostivus/snow_pile.vmat";
    let seasonal_foliage = "materials/models/props_foliage/fern01.vmat";
    let protected_prop = "materials/models/props_frostivus/shop_gift.vmat";
    let landmark = "materials/models/props_structures/ancient_giant_skeleton.vmat";
    let pit_sticks = "materials/models/props_debris/bad_sticks001.vmat";
    let outpost_water = "materials/models/effects/waterfall_00.vmat";

    walk.stats.insert(custom_blocking.into(), blocking_ground);
    walk.stats.insert(custom_overhead.into(), overhead);
    walk.stats.insert(seasonal_prop.into(), walkable_clutter);
    walk.stats.insert(seasonal_foliage.into(), walkable_clutter);
    walk.stats.insert(protected_prop.into(), walkable_clutter);
    walk.stats.insert(landmark.into(), walkable_clutter);
    walk.stats.insert(pit_sticks.into(), walkable_clutter);
    walk.protected_mats.insert(protected_prop.into());
    walk.protected_mats.insert(outpost_water.into());

    assert_eq!(resolved_material_group(custom_blocking, Some(&walk)), None);
    assert_eq!(resolved_material_group(custom_overhead, Some(&walk)), Some("smallRocks"));
    assert_eq!(resolved_material_group(seasonal_prop, Some(&walk)), Some("smallRocks"));
    assert_eq!(resolved_material_group(seasonal_foliage, Some(&walk)), Some("grass"));
    assert_eq!(resolved_material_group(protected_prop, Some(&walk)), None);
    assert_eq!(resolved_material_group(landmark, Some(&walk)), None);
    assert_eq!(resolved_material_group(pit_sticks, Some(&walk)), None);
    // Entity protection guards grass/smallRocks only, leaving the waterfalls step intact
    assert_eq!(resolved_material_group(outpost_water, Some(&walk)), Some("waterfalls"));
}

/// Real-map walkability check against `dota.vpk` + `pak01-props.vpk`: walkable clutter marked on
/// the screenshots (Dire camp props, skull poles, lantern posts, river gift boxes, Radiant bushes)
/// is hidden in `smallRocks`/`grass`, while pathing-blocking props (camp lean-to frames, Radiant
/// jungle fences, urns, walls, statues) and entity-protected assets stay untouched.
#[test]
fn real_map_walkability_hides_marked_clutter_and_keeps_blocking_props() {
    let (Ok(map_path), Ok(pak_path)) = (std::env::var("MM_TEST_MAP"), std::env::var("MM_TEST_PAK01_PROPS")) else {
        return;
    };
    let map = Index::open(std::path::Path::new(&map_path)).expect("map");
    let pak = Index::open(std::path::Path::new(&pak_path)).expect("pak01-props");
    let walk = map_walkability(&map, &pak).expect("maps/dota.gnv must parse");
    let plan = plan(&map, &pak).expect("plan");

    let all_planned: BTreeSet<&str> = plan.values().flatten().map(|(p, _)| p.as_str()).collect();
    let in_group = |g: &str, p: &str| plan[g].iter().any(|(x, _)| x == p);
    let mat_re = BytesRegex::new(r"(?-u)materials/[A-Za-z0-9_/.-]+?\.vmat").expect("a fixed pattern");

    // Walkable marked clutter: every material on the camp clutter and gift-box models lands in
    // smallRocks as a pak01 material override (not baked inside maps/dota.vpk)
    let camp_st = walk.stats.get("materials/models/props_debris/neutral_creep_camp001.vmat").expect("camp stats");
    assert!(camp_st.ground_total > 100 && camp_st.ground_walkable * 100 >= camp_st.ground_total * 90);
    assert!(!camp_st.blocks_pathing());

    let gift_st = walk.stats.get("materials/models/props_winter/present_color.vmat").expect("present stats");
    assert_eq!((gift_st.in_bounds, gift_st.walkable, gift_st.all_3x3), (6, 6, 6));
    assert!(!gift_st.blocks_pathing());

    for model_c in [
        "maps/dota/worldnodes/n0_lr0_agg_prop_present_color_0.vmdl_c",
        "maps/dota/worldnodes/n0_lr0_agg_prop_neutral_creep_camp001_0.vmdl_c",
        "models/props_debris/neutral_creep_camp001b.vmdl_c",
        "models/props_debris/neutral_creep_camp001e.vmdl_c",
        "models/props_debris/neutral_creep_camp001h.vmdl_c",
    ] {
        let bytes = map.read(model_c).ok().flatten().or_else(|| pak.read(model_c).ok().flatten()).expect(model_c);
        let mats: BTreeSet<String> =
            mat_re.find_iter(&bytes).map(|h| String::from_utf8_lossy(h.as_bytes()).to_lowercase()).collect();
        assert!(!mats.is_empty(), "expected materials on {model_c}");
        for m in mats {
            let p = format!("{m}_c");
            assert!(in_group("smallRocks", &p), "{model_c} material missing from smallRocks: {p}");
            assert!(!map.has(&p), "{p} must live in pak01 rather than maps/dota.vpk");
        }
    }

    // Overhead chains remain hidden in smallRocks (ground_total == 0)
    let chain_st = walk.stats.get("materials/models/props_debris/dire_chain001_tint.vmat").expect("chain stats");
    assert_eq!(chain_st.ground_total, 0);
    assert!(in_group("smallRocks", "materials/models/props_debris/dire_chain001_tint.vmat_c"));

    // Pathing-blocking camp frames and jungle fences stay untouched in every group
    let leanto_st = walk.stats.get("materials/models/props_structures/leanto_sticks_color.vmat").expect("leanto stats");
    assert!(leanto_st.ground_total > 0 && leanto_st.ground_walkable == 0 && leanto_st.blocks_pathing());
    let fence_st = walk.stats.get("materials/models/props_debris/wood_fence001_tintable.vmat").expect("fence stats");
    assert!(fence_st.ground_total > 0 && fence_st.blocks_pathing());

    for blocking in [
        "materials/models/props_structures/leanto_sticks_color.vmat_c",
        "materials/models/props_structures/leanto_fur_color.vmat_c",
        "materials/models/props_debris/wood_fence001_tintable.vmat_c",
        "materials/models/props_debris/bad_sticks001.vmat_c",
        "materials/models/props_structures/urn001.vmat_c",
        "materials/models/props_structures/urn002.vmat_c",
        "materials/models/props_structures/urn002b.vmat_c",
        "materials/models/props_structures/torch001.vmat_c",
        "materials/models/props_tree/tree_gnarly001.vmat_c",
        "materials/models/props_structures/stone_wall001.vmat_c",
        "materials/models/props_structures/stone_wall002.vmat_c",
        "materials/models/props_structures/stone_wall003.vmat_c",
        "materials/models/props_structures/statue001.vmat_c",
        "materials/models/props_structures/universal_vines001.vmat_c",
    ] {
        assert!(!all_planned.contains(blocking), "blocking prop must stay untouched: {blocking}");
    }

    // Global invariants: no blocking ground prop in smallRocks, no protected-entity material in grass/smallRocks
    for (p, fill) in &plan["smallRocks"] {
        if *fill != Fill::Material {
            continue;
        }
        let m = p.strip_suffix("_c").unwrap_or(p);
        assert!(
            walk.stats.get(m).is_none_or(|st| !st.blocks_pathing()),
            "pathing-blocking material leaked into smallRocks: {m} ({:?})",
            walk.stats.get(m)
        );
    }
    for step in ["grass", "smallRocks"] {
        for (p, fill) in &plan[step] {
            if *fill != Fill::Material {
                continue;
            }
            let m = p.strip_suffix("_c").unwrap_or(p);
            assert!(!walk.protected_mats.contains(m), "protected entity material leaked into {step}: {m}");
        }
    }
}
