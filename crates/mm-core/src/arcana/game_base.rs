//! A persona's base made from the user's own game files, for a persona nobody rebuilt by hand.
//!
//! A base rebuilt by hand (arcana_bases.rs) puts the persona at the plain hero's paths: Valve's
//! persona model under the hero's model path with its morph texture beside it, an empty model at
//! each of the hero's stock wearables, and the persona's particles under the plain ones they
//! replace. Taken apart, the hand-made body is Valve's persona model compiled again with three
//! names changed: its own, and the folder its morph texture sits in, which is named after the
//! model. Its meshes, bones, sequences and materials are Valve's, in Valve's order. So the same
//! base is made here with no compiler: the compiled model is read out of pak01, every path it
//! names under its own name is moved to the plain one (in RERL, ids with them, and in every KV3
//! block), and the files that moved are copied to their new names.
//!
//! It is made at each build from the user's own pak01: nothing of Valve's is shipped or kept, and
//! a patch that changes the persona changes the base with it. A recompile through Workshop Tools
//! (tools/resource_compiler.rs) is not needed for this and would lose things: ModelDoc reorders
//! the bones, regenerates the morphs and showed a mesh Valve keeps hidden (LOD mask 0).

use crate::arcana_notes::ArcanaBase;
use crate::i18n::t;
use crate::item_builder_assets::{
    compiled_asset_path, hero_model_bytes, hero_model_path, normalize_asset_path, unit_models,
};
use crate::item_builder_slots::is_persona_slot;
use crate::item_visuals::{item_visuals, AssetModifier};
use crate::loadout_pedestal::EMPTY_MODEL;
use crate::schema::items_of;
use crate::vpk::{entry_at, Entry};

/// `path` with its start `from` (a path with no extension) put as `to`, when it starts there:
/// the name itself with any extension, or anything in the folder of that name.
pub fn moved_to(path: &str, from: &str, to: &str) -> Option<String> {
    let rest = path.get(from.len()..)?;
    let at = path.get(..from.len())?;
    (at.eq_ignore_ascii_case(from) && (rest.is_empty() || rest.starts_with('/') || rest.starts_with('.')))
        .then(|| format!("{to}{rest}"))
}

fn without_extension(p: &str) -> &str {
    match p.rfind('.') {
        Some(i) if !p[i..].contains('/') => &p[..i],
        _ => p,
    }
}

/// Whether a modifier is worn in `style`: one that names no style is worn in every one.
fn in_style(of: &Option<String>, style: u64) -> bool {
    of.as_deref().is_none_or(|s| s.is_empty() || s.parse::<u64>().ok() == Some(style))
}

/// The plain model of a unit of npc_units.txt: its own, or the one every unit named after it
/// shares (Pugna's ward is one unit; Lich's spire is one).
fn unit_model(read: &dyn Fn(&str) -> Option<Vec<u8>>, unit: &str) -> Option<String> {
    let units = unit_models(&read("scripts/npc/npc_units.txt")?);
    let unit = unit.to_lowercase();
    let named: Vec<&String> = match units.get(&unit) {
        Some(m) => m.iter().collect(),
        None => units.iter().filter(|(n, _)| n.starts_with(&unit)).filter_map(|(_, m)| m.as_ref()).collect(),
    };
    let mut models: Vec<String> =
        named.into_iter().filter(|m| !m.is_empty()).map(|m| normalize_asset_path(m)).collect();
    models.dedup();
    (models.len() == 1).then(|| models.remove(0))
}

type Put<'a> = dyn FnMut(String, Vec<u8>) + 'a;

/// A compiled model `from` put at `to` the way the game would read it there: its own name and the
/// folder named after it moved in every block, and the files it names in that folder (its morph
/// textures) copied to the new one as they are. `activities`: what the hero's body is made to play.
fn moved_model(
    read: &dyn Fn(&str) -> Option<Vec<u8>>,
    from: &str,
    to: &str,
    activities: &[String],
    put: &mut Put,
) -> Result<(), String> {
    let data = read(&compiled_asset_path(from)).ok_or_else(|| t("Не найден {0}", &[serde_json::json!(from)]))?;
    let data = if activities.is_empty() { data } else { hero_model_bytes(data, activities) };
    let (a, b) = (without_extension(from).to_string(), without_extension(to).to_string());
    let rename = |s: &str| moved_to(s, &a, &b);
    let moved = crate::resource::renamed(&data, &rename);
    for name in crate::resource::references(&data).unwrap_or_default() {
        let Some(next) = rename(&name) else { continue };
        if name.eq_ignore_ascii_case(from) {
            continue;
        }
        if let Some(file) = read(&compiled_asset_path(&name)) {
            put(compiled_asset_path(&next), file);
        }
    }
    put(compiled_asset_path(to), moved);
    Ok(())
}

/// The files of a base the table marks `game`, made from pak01 for the style its row names (the
/// first when it names none). `text`: items_game; `read`: a file of pak01 by its path. An error
/// says what of the game was not found.
pub fn game_base_entries(
    base: &ArcanaBase,
    text: &[u8],
    read: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> Result<Vec<Entry>, String> {
    let hero = format!("npc_dota_hero_{}", base.hero);
    let style = base.styles.as_ref().and_then(|s| s.first().copied()).unwrap_or(0);
    let visuals = item_visuals(text, &base.item)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| t("Нет предмета {0} в таблице игры", &[serde_json::json!(base.item)]))?;
    let mods: Vec<&AssetModifier> = visuals.modifiers.iter().filter(|m| in_style(&m.style, style)).collect();
    // a body the style names outranks one worn in every style
    let bodies = || mods.iter().filter(|m| m.ty == "entity_model" && m.asset.eq_ignore_ascii_case(&hero));
    let persona = bodies()
        .find(|m| m.style.as_deref().is_some_and(|s| !s.is_empty()))
        .or_else(|| bodies().next())
        .map(|m| normalize_asset_path(&m.modifier))
        .ok_or_else(|| t("Персона {0} не меняет модель героя", &[serde_json::json!(base.item)]))?;
    let plain = normalize_asset_path(&hero_model_path(read, &hero)?);
    let mut out: Vec<Entry> = Vec::new();
    // the first file at a path stays: the persona's own models go in before the empty ones
    let mut put = |path: String, data: Vec<u8>| {
        if !out.iter().any(|e| e.path().eq_ignore_ascii_case(&path)) {
            out.push(entry_at(&path, data.into()));
        }
    };

    // the body: Valve's persona model with its own name and its folder moved to the plain hero's
    let activities: Vec<String> = mods.iter().filter(|m| m.ty == "activity").map(|m| m.modifier.clone()).collect();
    moved_model(read, &persona, &plain, &activities, &mut put)?;

    let items = items_of(text).map_err(|e| e.to_string())?;
    // the stock models in the slots an arcana's set fills: its pieces go there, not the stock
    // model refitted to its body
    let filled: Vec<String> = if base.persona == Some(true) {
        Vec::new()
    } else {
        let slots: Vec<&str> = items
            .iter()
            .filter(|i| base.parts.contains(&i.id) && !i.slot.is_empty())
            .map(|i| i.slot.as_str())
            .collect();
        items
            .iter()
            .filter(|i| i.prefab == "default_item" && !i.model.is_empty() && slots.contains(&i.slot.as_str()))
            .map(|i| normalize_asset_path(&i.model))
            .collect()
    };

    // a style's own models of the persona's pieces (Lifestealer's _alt arms) where the first style's
    // are, and an arcana's refits of the items worn with it
    for m in mods.iter().filter(|m| m.ty == "model" && !m.asset.is_empty() && !m.modifier.is_empty()) {
        let (from, to) = (normalize_asset_path(&m.modifier), normalize_asset_path(&m.asset));
        if filled.iter().any(|f| f.eq_ignore_ascii_case(&to)) {
            continue;
        }
        if read(&compiled_asset_path(&from)).is_some() {
            moved_model(read, &from, &to, &[], &mut put)?;
        }
    }

    // the persona's units (Pugna's ward) where the plain unit's model is, and the forms it turns
    // into where the plain form's is, from the persona and the items it gives its own slots
    let mut given: Vec<AssetModifier> = Vec::new();
    for item in items.iter().filter(|_| base.persona == Some(true)) {
        if item.prefab != "default_item" || !is_persona_slot(&item.slot) || !item.has_visuals {
            continue;
        }
        let heroes = crate::item_builder_slots::item_heroes(text, item.start).map_err(|e| e.to_string())?;
        if !heroes.contains(&hero) {
            continue;
        }
        if let Ok(Some(v)) = item_visuals(text, &item.id) {
            given.extend(v.modifiers.into_iter().filter(|m| in_style(&m.style, style)));
        }
    }
    for m in mods.iter().copied().chain(given.iter()) {
        // a form the hero turns into (Davion's dragon) where the plain form's model is
        if m.ty == "hero_model_change" && !m.asset.is_empty() && !m.modifier.is_empty() {
            let (from, to) = (normalize_asset_path(&m.modifier), normalize_asset_path(&m.asset));
            if !from.eq_ignore_ascii_case(&to) && read(&compiled_asset_path(&from)).is_some() {
                moved_model(read, &from, &to, &[], &mut put)?;
            }
            continue;
        }
        if m.ty != "entity_model" || m.asset.is_empty() || m.asset.eq_ignore_ascii_case(&hero) || m.modifier.is_empty()
        {
            continue;
        }
        let Some(unit) = unit_model(read, &m.asset) else { continue };
        let from = normalize_asset_path(&m.modifier);
        if !unit.eq_ignore_ascii_case(&from) && read(&compiled_asset_path(&from)).is_some() {
            moved_model(read, &from, &unit, &[], &mut put)?;
        }
    }

    // the plain hero's wearables drawn as nothing: the persona's body has them on it. An arcana's
    // body does not, and its set's pieces go where the stock ones are, which a base's file would
    // take from them (without_base_files)
    let empty =
        read(&compiled_asset_path(EMPTY_MODEL)).ok_or_else(|| t("Не найден {0}", &[serde_json::json!(EMPTY_MODEL)]))?;
    for item in items.iter().filter(|_| base.persona == Some(true)) {
        if item.prefab != "default_item" || item.model.is_empty() || is_persona_slot(&item.slot) {
            continue;
        }
        let heroes = crate::item_builder_slots::item_heroes(text, item.start).map_err(|e| e.to_string())?;
        let model = normalize_asset_path(&item.model);
        if heroes.contains(&hero) && !model.eq_ignore_ascii_case(&plain) {
            put(compiled_asset_path(&model), empty.clone());
        }
    }

    // the persona's particles under the plain ones they replace; their children keep their paths
    for m in mods.iter().filter(|m| m.ty == "particle") {
        if m.asset.is_empty() || m.modifier.is_empty() {
            continue;
        }
        if let Some(data) = read(&compiled_asset_path(&m.modifier)) {
            put(compiled_asset_path(&m.asset), data);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moves_the_name_and_its_folder_only() {
        let (from, to) = ("models/items/a/persona_base", "models/heroes/a/a");
        assert_eq!(moved_to("models/items/a/persona_base.vmdl", from, to).as_deref(), Some("models/heroes/a/a.vmdl"));
        assert_eq!(
            moved_to("Models/Items/A/Persona_Base/x_vmorf.vtex", from, to).as_deref(),
            Some("models/heroes/a/a/x_vmorf.vtex")
        );
        // a sibling whose name only starts the same is another file
        assert_eq!(moved_to("models/items/a/persona_base_death.vmdl", from, to), None);
        assert_eq!(moved_to("materials/models/items/a/persona_base.vmat", from, to), None);
        assert_eq!(moved_to("models", from, to), None);
    }

    const ITEMS: &str = r#""items_game"
{
    "items"
    {
        "1"
        {
            "name" "Plain head"
            "prefab" "default_item"
            "item_slot" "head"
            "model_player" "models/heroes/a/a_head.vmdl"
            "used_by_heroes" { "npc_dota_hero_a" "1" }
        }
        "2"
        {
            "name" "Plain persona slot"
            "prefab" "default_item"
            "item_slot" "persona_selector"
            "model_player" "models/heroes/a/persona_stub.vmdl"
            "used_by_heroes" { "npc_dota_hero_a" "1" }
        }
        "3"
        {
            "name" "Another hero's head"
            "prefab" "default_item"
            "item_slot" "head"
            "model_player" "models/heroes/b/b_head.vmdl"
            "used_by_heroes" { "npc_dota_hero_b" "1" }
        }
        "100"
        {
            "name" "Persona"
            "prefab" "wearable"
            "item_slot" "persona_selector"
            "used_by_heroes" { "npc_dota_hero_a" "1" }
            "visuals"
            {
                "asset_modifier0" { "type" "entity_model" "asset" "npc_dota_hero_a" "modifier" "models/items/a/persona/persona.vmdl" }
                "asset_modifier1" { "type" "particle" "asset" "particles/a/plain.vpcf" "modifier" "particles/a/persona.vpcf" }
                "asset_modifier2" { "type" "entity_model" "asset" "npc_dota_hero_a" "modifier" "models/items/a/persona/persona_alt.vmdl" "style" "1" }
                "asset_modifier3" { "type" "model" "asset" "models/items/a/persona/arms.vmdl" "modifier" "models/items/a/persona/arms_alt.vmdl" "style" "1" }
            }
        }
        "200"
        {
            "name" "Arcana"
            "prefab" "wearable"
            "item_slot" "hero_base"
            "used_by_heroes" { "npc_dota_hero_a" "1" }
            "visuals"
            {
                "asset_modifier0" { "type" "entity_model" "asset" "npc_dota_hero_a" "modifier" "models/items/a/persona/persona.vmdl" }
                "asset_modifier1" { "type" "model" "asset" "models/heroes/a/a_head.vmdl" "modifier" "models/items/a/arcana/head_refit.vmdl" }
            }
        }
        "201"
        {
            "name" "Arcana's head"
            "prefab" "wearable"
            "item_slot" "head"
            "model_player" "models/items/a/arcana/head.vmdl"
            "used_by_heroes" { "npc_dota_hero_a" "1" }
        }
        "101"
        {
            "name" "Persona ward"
            "prefab" "default_item"
            "item_slot" "ability3_persona_1"
            "used_by_heroes" { "npc_dota_hero_a" "1" }
            "visuals"
            {
                "asset_modifier0" { "type" "entity_model" "asset" "npc_dota_a_ward" "modifier" "models/items/a/persona/ward.vmdl" }
            }
        }
        "102"
        {
            "name" "Persona dragon form"
            "prefab" "default_item"
            "item_slot" "shapeshift_persona_1"
            "used_by_heroes" { "npc_dota_hero_a" "1" }
            "visuals"
            {
                "asset_modifier0" { "type" "hero_model_change" "asset" "models/heroes/a/a_dragon.vmdl" "modifier" "models/items/a/persona/dragon.vmdl" }
            }
        }
    }
}
"#;

    fn base() -> ArcanaBase {
        ArcanaBase {
            id: "persona_a".into(),
            hero: "a".into(),
            item: "100".into(),
            styles: None,
            requires: None,
            parts: vec!["100".into()],
            persona: Some(true),
            game: Some(true),
        }
    }

    /// A compiled model that names nothing but itself.
    fn named(name: &str) -> Vec<u8> {
        let rerl = [8u32.to_le_bytes(), 0u32.to_le_bytes()].concat();
        crate::resource::made(&[("RERL", rerl), ("DATA", crate::resource::made_kv3(&[("m_name", name)]))])
    }

    fn m_name(data: &[u8]) -> Option<String> {
        let kv = crate::kv3::read(crate::resource::data_block(data).unwrap()).unwrap();
        kv.root.get("m_name").and_then(|n| n.as_str()).map(str::to_string)
    }

    fn pak() -> std::collections::HashMap<String, Vec<u8>> {
        let rerl = {
            let mut b = 8u32.to_le_bytes().to_vec();
            b.extend_from_slice(&0u32.to_le_bytes());
            b
        };
        let body = crate::resource::made(&[
            ("RERL", rerl),
            ("DATA", crate::resource::made_kv3(&[("m_name", "models/items/a/persona/persona.vmdl")])),
        ]);
        let body =
            crate::resource::set_references(&body, &["models/items/a/persona/persona/m_vmorf.vtex".into()]).unwrap();
        [
            (
                "scripts/npc/heroes/npc_dota_hero_a.txt",
                b"\"npc_dota_hero_a\"
{
	\"Model\" \"models/heroes/a/a.vmdl\"
}
"
                .to_vec(),
            ),
            (
                "scripts/npc/npc_units.txt",
                b"\"DOTAUnits\"
{
	\"npc_dota_a_ward_1\" { \"Model\" \"models/heroes/a/a_ward.vmdl\" }
	\"npc_dota_a_ward_2\" { \"Model\" \"models/heroes/a/a_ward.vmdl\" }
}
"
                .to_vec(),
            ),
            ("models/items/a/persona/persona.vmdl_c", body),
            ("models/items/a/persona/persona_alt.vmdl_c", named("models/items/a/persona/persona_alt.vmdl")),
            ("models/items/a/persona/arms_alt.vmdl_c", named("models/items/a/persona/arms_alt.vmdl")),
            ("models/items/a/persona/ward.vmdl_c", named("models/items/a/persona/ward.vmdl")),
            ("models/items/a/persona/dragon.vmdl_c", named("models/items/a/persona/dragon.vmdl")),
            ("models/items/a/arcana/head_refit.vmdl_c", named("models/items/a/arcana/head_refit.vmdl")),
            ("models/items/a/persona/persona/m_vmorf.vtex_c", b"morph".to_vec()),
            ("models/development/invisiblebox.vmdl_c", b"empty".to_vec()),
            ("particles/a/persona.vpcf_c", b"fx".to_vec()),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect()
    }

    #[test]
    fn a_persona_made_from_the_game_puts_its_body_at_the_heros_paths() {
        let pak = pak();
        let read = |p: &str| pak.get(p).cloned();
        let out = game_base_entries(&base(), ITEMS.as_bytes(), &read).unwrap();
        let mut paths: Vec<String> = out.iter().map(|e| e.path()).collect();
        paths.sort();
        assert_eq!(
            paths,
            [
                "models/heroes/a/a.vmdl_c",
                "models/heroes/a/a/m_vmorf.vtex_c",
                "models/heroes/a/a_dragon.vmdl_c",
                "models/heroes/a/a_head.vmdl_c",
                "models/heroes/a/a_ward.vmdl_c",
                "particles/a/plain.vpcf_c",
            ],
            "the stock persona slot, another hero's wearable and the other style are left alone"
        );
        let get = |p: &str| out.iter().find(|e| e.path() == p).unwrap().data.to_vec();
        let body = get("models/heroes/a/a.vmdl_c");
        assert_eq!(crate::resource::references(&body).unwrap(), ["models/heroes/a/a/m_vmorf.vtex"]);
        let kv = crate::kv3::read(crate::resource::data_block(&body).unwrap()).unwrap();
        assert_eq!(kv.root.get("m_name").and_then(|n| n.as_str()), Some("models/heroes/a/a.vmdl"));
        assert_eq!(get("models/heroes/a/a/m_vmorf.vtex_c"), b"morph");
        assert_eq!(get("models/heroes/a/a_head.vmdl_c"), b"empty");
        assert_eq!(get("particles/a/plain.vpcf_c"), b"fx");
    }

    #[test]
    fn an_arcana_leaves_the_stock_wearables_to_its_set() {
        let pak = pak();
        let read = |p: &str| pak.get(p).cloned();
        let arcana = |parts: &[&str]| ArcanaBase {
            id: "arcana_a".into(),
            item: "200".into(),
            parts: parts.iter().map(|p| p.to_string()).collect(),
            persona: None,
            ..base()
        };
        let paths = |b: &ArcanaBase| {
            let mut p: Vec<String> =
                game_base_entries(b, ITEMS.as_bytes(), &read).unwrap().iter().map(|e| e.path()).collect();
            p.sort();
            p
        };
        // the set's head goes where the stock head is, so the base leaves that path to it, and
        // the persona's ward and dragon are not the arcana's
        assert_eq!(paths(&arcana(&["200", "201"])), ["models/heroes/a/a.vmdl_c", "models/heroes/a/a/m_vmorf.vtex_c"]);
        // with no head in the set the stock head is worn, refitted to the arcana's body
        let out = game_base_entries(&arcana(&["200"]), ITEMS.as_bytes(), &read).unwrap();
        let head = out.iter().find(|e| e.path() == "models/heroes/a/a_head.vmdl_c").unwrap();
        assert_eq!(m_name(&head.data).as_deref(), Some("models/heroes/a/a_head.vmdl"));
    }

    #[test]
    fn the_persona_ward_is_drawn_where_the_plain_ward_is() {
        let pak = pak();
        let read = |p: &str| pak.get(p).cloned();
        let out = game_base_entries(&base(), ITEMS.as_bytes(), &read).unwrap();
        let ward = out.iter().find(|e| e.path() == "models/heroes/a/a_ward.vmdl_c").unwrap();
        assert_eq!(m_name(&ward.data).as_deref(), Some("models/heroes/a/a_ward.vmdl"));
    }

    #[test]
    fn the_persona_dragon_is_drawn_where_the_plain_dragon_is() {
        let pak = pak();
        let read = |p: &str| pak.get(p).cloned();
        let out = game_base_entries(&base(), ITEMS.as_bytes(), &read).unwrap();
        let dragon = out.iter().find(|e| e.path() == "models/heroes/a/a_dragon.vmdl_c").unwrap();
        assert_eq!(m_name(&dragon.data).as_deref(), Some("models/heroes/a/a_dragon.vmdl"));
    }

    #[test]
    fn a_style_gets_its_own_body_and_pieces() {
        let pak = pak();
        let read = |p: &str| pak.get(p).cloned();
        let alt = ArcanaBase { styles: Some(vec![1]), ..base() };
        let out = game_base_entries(&alt, ITEMS.as_bytes(), &read).unwrap();
        let get = |p: &str| out.iter().find(|e| e.path() == p).map(|e| e.data.to_vec());
        assert_eq!(m_name(&get("models/heroes/a/a.vmdl_c").unwrap()).as_deref(), Some("models/heroes/a/a.vmdl"));
        assert!(
            crate::resource::references(&get("models/heroes/a/a.vmdl_c").unwrap()).unwrap().is_empty(),
            "style 1 moves persona_alt, which names no morph texture"
        );
        let arms = get("models/items/a/persona/arms.vmdl_c").expect("the style's arms where the first style's are");
        assert_eq!(m_name(&arms).as_deref(), Some("models/items/a/persona/arms.vmdl"));
        assert!(get("models/heroes/a/a/m_vmorf.vtex_c").is_none(), "the first style's morph texture stays out");
    }

    #[test]
    fn a_base_says_what_of_the_game_it_did_not_find() {
        let mut pak = pak();
        pak.remove("models/items/a/persona/persona.vmdl_c");
        let read = |p: &str| pak.get(p).cloned();
        let e = game_base_entries(&base(), ITEMS.as_bytes(), &read).unwrap_err();
        assert!(e.contains("models/items/a/persona/persona.vmdl"), "{e}");
        let missing = ArcanaBase { item: "999".into(), ..base() };
        assert!(game_base_entries(&missing, ITEMS.as_bytes(), &read).unwrap_err().contains("999"));
    }

    /// MM_PAK01: the game's pak01_dir.vpk. Every base the table makes from the game is made, and
    /// its hero gets the persona slot in the builder. Run after a patch.
    #[test]
    #[ignore]
    fn every_game_base_is_made_from_the_real_game() {
        let ix = crate::vpk::Index::open(std::path::Path::new(&std::env::var("MM_PAK01").unwrap())).unwrap();
        let read = |p: &str| ix.read(p).ok().flatten().map(|b| b.to_vec());
        let text = read("scripts/items/items_game.txt").unwrap();
        let slots = crate::item_builder_slots::persona_slots(&text).unwrap();
        for base in crate::data::arcana_bases().iter().filter(|b| b.game == Some(true)) {
            let out = game_base_entries(base, &text, &read).unwrap_or_else(|e| panic!("{}: {e}", base.id));
            let body = format!("{}_c", hero_model_path(&read, &format!("npc_dota_hero_{}", base.hero)).unwrap());
            assert!(out.iter().any(|e| e.path() == normalize_asset_path(&body)), "{}: no body", base.id);
            assert!(
                slots.iter().any(|s| s.persona.as_ref().is_some_and(|p| p.hero == base.hero && !p.part)
                    && s.options.iter().any(|o| o.id == base.item)),
                "{}: no persona slot with item {}",
                base.id,
                base.item
            );
        }
    }

    #[test]
    fn the_extension_only_comes_off_the_file() {
        assert_eq!(without_extension("models/heroes/a/a.vmdl"), "models/heroes/a/a");
        assert_eq!(without_extension("models/he.roes/a/a"), "models/he.roes/a/a");
    }
}
