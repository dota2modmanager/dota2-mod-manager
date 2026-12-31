//! What the client shows when the server, which knows of no item, picks the animation.

use super::*;

fn node(act: &[&str], name: &str, plays: &str) -> Node {
    let text = |s: &str| Node::new(Value::Str(s.to_string()));
    let object = |m: Vec<(&str, Node)>| {
        Node::new(Value::Object(Box::new(m.into_iter().map(|(k, v)| (k.into(), v)).collect())))
    };
    let acts = act.iter().map(|a| object(vec![("m_name", text(a))])).collect();
    object(vec![
        ("m_sName", text(name)),
        ("m_activityArray", Node::new(Value::Array { ty: 8, element: None, items: acts })),
        ("plays", text(plays)),
    ])
}

fn said(x: &Node) -> (String, String, Vec<String>) {
    let text = |k: &str| x.get(k).and_then(Node::as_str).unwrap_or("").to_string();
    (text("m_sName"), text("plays"), activities(x).unwrap().iter().map(|a| name_of(a).to_string()).collect())
}

/// Techies' arcana, 2026-12-25: whole in a local match, the plain poses on Valve's servers.
#[test]
fn a_plain_sequence_shows_what_the_arcanas_does_under_its_own_number() {
    let mut list = vec![
        node(&["ACT_DOTA_IDLE"], "idle_anim", "stand"),
        node(&["ACT_DOTA_IDLE", "injured"], "idle_injured_anim", "limp"),
        node(&["ACT_DOTA_CAST_ABILITY_2"], "cast_reactive_tazer", "cast"),
        node(&["ACT_DOTA_RUN_LEFT"], "run_left", "left"),
        node(&["ACT_DOTA_IDLE", "ARCANA"], "arcana_idle_anim", "boar"),
        node(&["ACT_DOTA_IDLE", "arcana", "injured"], "arcana_idle_injured_anim", "boar limp"),
        node(&["ACT_DOTA_CAST_ABILITY_2", "arcana"], "arcana_stasis_trap_anim", "old cast"),
        node(&["ACT_DOTA_CAST_ABILITY_2", "arcana"], "arcana_cast_reactive_tazer", "boar cast"),
    ];
    let before: Vec<_> = list.iter().map(said).collect();
    let made = show_with(&mut list, "arcana").0;
    assert_eq!(made.len(), 3);
    let after: Vec<_> = list.iter().map(said).collect();
    let shown: Vec<&str> = after.iter().map(|x| x.1.as_str()).collect();
    assert_eq!(shown[..4], ["boar", "boar limp", "boar cast", "left"]);
    // the names and what the server picks by are the game's, and the arcana's own are not touched
    for (a, b) in before.iter().zip(&after) {
        assert_eq!((&a.0, &a.2), (&b.0, &b.2));
    }
    assert_eq!(before[4..], after[4..]);
    assert!(show_with(&mut list, "other").0.is_empty());
    // the server's number and the client's activity stay on the same sequence (Earthshaker's totem, 2026-12-28)
    play_without(&mut list, "arcana", &made);
    assert_eq!(after, list.iter().map(said).collect::<Vec<_>>());
}

/// MM_TEST_PAK01: the game's pak01_dir.vpk. The table alone switches the arcana's motions on for the
/// client only, so the hero's body comes with it, and its plain idle is the arcana's.
#[test]
fn techies_body_comes_with_the_arcanas_motions_when_the_table_is_built() {
    let Ok(pak) = std::env::var("MM_TEST_PAK01") else { return };
    let pak = std::path::PathBuf::from(pak);
    let ix = Index::open(&pak).unwrap();
    let text = ix.read(crate::schema::SCHEMA_REL).unwrap().unwrap();
    let rec = serde_json::json!({
        "categoryId": "cosmetic", "slot": "item:techies:mount", "itemId": "6879", "name": "6879", "enabled": true
    });
    let mut log = Vec::new();
    let built = crate::schema_build::TableBuild::new()
        .build(&text, pak.parent().unwrap().parent().unwrap(), &[rec], &mut |_, _| {}, &mut |l| log.push(l))
        .unwrap();
    let at = "models/heroes/techies/techies.vmdl_c";
    let own = built.beneath.iter().find(|e| e.path().eq_ignore_ascii_case(at)).unwrap_or_else(|| panic!("{log:?}"));
    let idle = |file: &[u8], name: &str| {
        let kv = kv3::read(resource::data(file, "ASEQ", 0).unwrap()).unwrap();
        let Some(Value::Array { items, .. }) = kv.root.get("m_localS1SeqDescArray").map(|l| &l.value) else { panic!() };
        let x = items.iter().find(|x| x.get("m_sName").and_then(Node::as_str) == Some(name)).unwrap();
        let clips = x.get("m_fetch").and_then(|f| f.get("m_localReferenceArray")).unwrap();
        clips.items().iter().map(|c| kv.number_of(c).unwrap()).collect::<Vec<f64>>()
    };
    let stock = ix.read(at).unwrap().unwrap();
    assert_ne!(idle(&stock, "idle_anim"), idle(&stock, "arcana_idle_anim"));
    assert_eq!(idle(&own.data, "idle_anim"), idle(&stock, "arcana_idle_anim"));
}

/// MM_TEST_PAK01. Report 2WDW3N: a kinetic gem on Juggernaut's belt brought his plain body with its
/// motions, over the one his arcana wears.
#[test]
fn a_kinetic_gem_leaves_the_arcanas_body_on() {
    let Ok(pak) = std::env::var("MM_TEST_PAK01") else { return };
    let pak = std::path::PathBuf::from(pak);
    let text = Index::open(&pak).unwrap().read(crate::schema::SCHEMA_REL).unwrap().unwrap();
    let rec = |slot: &str, id: &str, effect: &str| {
        serde_json::json!({
            "categoryId": "cosmetic", "slot": format!("item:juggernaut:{slot}"), "itemId": id, "name": id, "enabled": true,
            "effectId": effect
        })
    };
    let picks = [rec("hero_base", "9059", ""), rec("legs", "8985", "kinetic-odachi")];
    let mut log = Vec::new();
    let built = crate::schema_build::TableBuild::new()
        .build(&text, pak.parent().unwrap().parent().unwrap(), &picks, &mut |_, _| {}, &mut |l| log.push(l))
        .unwrap();
    let files = built.list.iter().flat_map(|p| p.assets.iter().flatten()).chain(&built.beneath);
    let bodies: Vec<_> = files.filter(|e| e.path().eq_ignore_ascii_case("models/heroes/juggernaut/juggernaut.vmdl_c")).collect();
    assert_eq!(bodies.len(), 1, "{log:?}");
    let drawn = crate::model_parts::materials_drawn(&bodies[0].data).unwrap();
    assert!(drawn[0].ends_with("juggernaut_arcana_torso.vmat"), "{drawn:?}");
}

/// MM_TEST_PAK01. Every modifier an item switches on, over every hero model: what the plain hero does
/// by itself he still does with the item on.
#[test]
fn no_item_leaves_a_hero_without_a_plain_motion() {
    let Ok(pak) = std::env::var("MM_TEST_PAK01") else { return };
    let ix = Index::open(std::path::Path::new(&pak)).unwrap();
    let text = ix.read(crate::schema::SCHEMA_REL).unwrap().unwrap();
    let switched = crate::models::model_loadout::item_modifiers(&text);
    let plain = |list: &[Node]| -> HashSet<String> {
        let own = list.iter().filter_map(activities).filter(|a| a.iter().all(|x| name_of(x).starts_with("ACT_")));
        own.flatten().map(|a| name_of(a).to_string()).collect()
    };
    let mut lost = Vec::new();
    let mut looked = 0;
    for path in ix.paths().filter(|p| p.starts_with("models/") && p.ends_with(".vmdl_c")) {
        let mut parts = path.trim_end_matches(".vmdl_c").rsplit('/');
        let (file, folder) = (parts.next().unwrap(), parts.next().unwrap());
        if !(path.starts_with("models/heroes/") && file == folder) {
            continue;
        }
        let data = ix.read(path).unwrap().unwrap();
        let Ok(aseq) = resource::data(&data, "ASEQ", 0) else { continue };
        let mut kv = kv3::read(aseq).unwrap();
        let Some(Value::Array { items, .. }) = kv.root.get_mut("m_localS1SeqDescArray").map(|l| &mut l.value) else {
            continue;
        };
        let mut words: Vec<String> = items.iter().filter_map(activities).flatten().map(|a| name_of(a).to_string()).collect();
        words.sort();
        words.dedup();
        for w in words.iter().filter(|w| switched.contains(&w.to_lowercase())) {
            let mut worn = items.clone();
            let shown = show_with(&mut worn, w).0;
            play_without(&mut worn, w, &shown);
            let (before, after) = (plain(items), plain(&worn));
            looked += 1;
            lost.extend(before.difference(&after).map(|a| format!("{file} {w} {a}")));
        }
    }
    assert!(looked > 100, "{looked}");
    assert!(lost.is_empty(), "{} of {looked}: {lost:#?}", lost.len());
}

/// Blood Chaser on Axe, 2026-12-27: its only stand is the injured one, which took the activity off the
/// plain stand, and he ran on the spot for ever.
#[test]
fn a_motion_the_item_has_for_the_injured_only_leaves_the_plain_one_alone() {
    let mut list = vec![
        node(&["ACT_DOTA_IDLE"], "idle", "stand"),
        node(&["ACT_DOTA_RUN"], "run_anim", "run"),
        node(&["ACT_DOTA_IDLE", "injured", "blood_chaser"], "idle_injured_blood_chaser", "limp"),
        node(&["ACT_DOTA_RUN", "blood_chaser"], "runN_blood_chaser_anim", "drag"),
    ];
    assert!(play_without(&mut list, "blood_chaser", &HashSet::new()));
    let acts: Vec<Vec<String>> = list.iter().map(|x| said(x).2).collect();
    assert_eq!(acts[0], ["ACT_DOTA_IDLE"]);
    assert!(acts[1].is_empty());
    assert_eq!(acts[2], ["ACT_DOTA_IDLE", "injured"]);
    assert_eq!(acts[3], ["ACT_DOTA_RUN"]);
}

/// MM_TEST_PAK01. Terrorblade's demon form is an item, and the hero himself while it lasts: with the
/// item's own numbers he stood in an attack and died casting on Valve's servers (2026-12-28).
#[test]
fn terrorblades_demon_forms_play_the_stock_ones_activity_under_each_number() {
    let Ok(pak) = std::env::var("MM_TEST_PAK01") else { return };
    let pak = std::path::PathBuf::from(pak);
    let ix = Index::open(&pak).unwrap();
    let text = ix.read(crate::schema::SCHEMA_REL).unwrap().unwrap();
    let at = "models/heroes/terrorblade/demon.vmdl_c";
    let acts = |file: &[u8]| -> Vec<Option<Played>> {
        let kv = kv3::read(resource::data(file, "ASEQ", 0).unwrap()).unwrap();
        kv.root.get("m_localS1SeqDescArray").unwrap().items().iter().map(plays).collect()
    };
    let stock = acts(&ix.read(at).unwrap().unwrap());
    let slots = crate::item_builder_slots::item_slots(&text).unwrap();
    let slot = slots.iter().find(|s| s.options.iter().any(|o| o.id == "26446")).unwrap();
    let mut seen = 0;
    for id in ["14339", "26446", "31410", "7033", "7404", "8276", "9501"] {
        let rec = serde_json::json!({
            "categoryId": "cosmetic", "slot": slot.slot, "itemId": id, "name": id, "enabled": true
        });
        let mut log = Vec::new();
        let built = crate::schema_build::TableBuild::new()
            .build(&text, pak.parent().unwrap().parent().unwrap(), &[rec], &mut |_, _| {}, &mut |l| log.push(l))
            .unwrap();
        let files = built.list.iter().flat_map(|p| p.assets.iter().flatten());
        let own = files.into_iter().find(|e| e.path() == at).unwrap_or_else(|| panic!("{id}: {log:?}"));
        let own = acts(&own.data);
        for (n, want) in stock.iter().enumerate() {
            let Some((act, _)) = want else { continue };
            assert_eq!(own[n].as_ref().map(|p| &p.0), Some(act), "{id}, number {n}");
        }
        seen += 1;
    }
    assert_eq!(seen, 7);
}

/// Legion Commander's Blades of Voth Domosh, reported 2026-12-29: standing, her second sword lay on
/// the ground. On the game's own files (MM_TEST_PAK01).
#[test]
fn a_clip_named_as_its_sequence_moves_as_the_arcana_does() {
    let Ok(pak) = std::env::var("MM_TEST_PAK01") else { return };
    let ix = crate::vpk::Index::open(std::path::Path::new(&pak)).unwrap();
    let body = ix.read("models/heroes/legion_commander/legion_commander.vmdl_c").unwrap().unwrap();
    let pose = |model: &[u8], clip: &str| {
        let motions = crate::source2::animation::Animations::read(model).unwrap();
        let clip = motions.clip(clip).unwrap();
        let hand = motions.bones.iter().position(|b| b.name.eq_ignore_ascii_case("Offhand0_JNT")).unwrap();
        motions.frame(clip, 0)[hand].position
    };
    let (plain, dual) = ("legion_commander_idle_anim", "dualwield_legion_commander_idle_anim");
    assert_ne!(pose(&body, plain), pose(&body, dual));
    let made = as_model(&body, Some("dualwield")).unwrap();
    assert_eq!(pose(&made, plain), pose(&body, dual));
    assert_eq!(pose(&made, dual), pose(&body, dual));
}
