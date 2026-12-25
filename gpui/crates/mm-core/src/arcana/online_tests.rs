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
    assert!(show_with(&mut list, "arcana"));
    let after: Vec<_> = list.iter().map(said).collect();
    let shown: Vec<&str> = after.iter().map(|x| x.1.as_str()).collect();
    assert_eq!(shown[..4], ["boar", "boar limp", "boar cast", "left"]);
    // the names and what the server picks by are the game's, and the arcana's own are not touched
    for (a, b) in before.iter().zip(&after) {
        assert_eq!((&a.0, &a.2), (&b.0, &b.2));
    }
    assert_eq!(before[4..], after[4..]);
    assert!(!show_with(&mut list, "other"));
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
