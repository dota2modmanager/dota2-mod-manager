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
use crate::item_builder_assets::{compiled_asset_path, hero_model_bytes, hero_model_path, normalize_asset_path};
use crate::item_builder_slots::is_persona_slot;
use crate::item_visuals::item_visuals;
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

/// A style the base is made for: the first, which is what a pick with no style wears.
fn first_style(style: &Option<String>) -> bool {
    style.as_deref().is_none_or(|s| s.is_empty() || s == "0")
}

/// The files of a base the table marks `game`, made from pak01. `text`: items_game; `read`: a file
/// of pak01 by its path. An error says what of the game was not found.
pub fn game_base_entries(
    base: &ArcanaBase,
    text: &[u8],
    read: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> Result<Vec<Entry>, String> {
    let hero = format!("npc_dota_hero_{}", base.hero);
    let visuals = item_visuals(text, &base.item)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| t("Нет предмета {0} в таблице игры", &[serde_json::json!(base.item)]))?;
    let mods = &visuals.modifiers;
    let persona = mods
        .iter()
        .find(|m| m.ty == "entity_model" && m.asset.eq_ignore_ascii_case(&hero) && first_style(&m.style))
        .map(|m| normalize_asset_path(&m.modifier))
        .ok_or_else(|| t("Персона {0} не меняет модель героя", &[serde_json::json!(base.item)]))?;
    let plain = normalize_asset_path(&hero_model_path(read, &hero)?);
    let mut out: Vec<Entry> = Vec::new();
    let put = |path: String, data: Vec<u8>, out: &mut Vec<Entry>| {
        if !out.iter().any(|e| e.path().eq_ignore_ascii_case(&path)) {
            out.push(entry_at(&path, data.into()));
        }
    };

    // the body: Valve's persona model with its own name and its folder moved to the plain hero's
    let body = read(&compiled_asset_path(&persona)).ok_or_else(|| t("Не найден {0}", &[serde_json::json!(persona)]))?;
    let activities: Vec<String> = mods.iter().filter(|m| m.ty == "activity").map(|m| m.modifier.clone()).collect();
    let body = hero_model_bytes(body, &activities);
    let (from, to) = (without_extension(&persona).to_string(), without_extension(&plain).to_string());
    let rename = |s: &str| moved_to(s, &from, &to);
    let moved = crate::resource::renamed(&body, &rename);
    // the files it names in its own folder (the morph texture) go to the new folder as they are
    for name in crate::resource::references(&body).unwrap_or_default() {
        let Some(next) = rename(&name) else { continue };
        if name.eq_ignore_ascii_case(&persona) {
            continue;
        }
        if let Some(data) = read(&compiled_asset_path(&name)) {
            put(compiled_asset_path(&next), data, &mut out);
        }
    }
    put(compiled_asset_path(&plain), moved, &mut out);

    // the plain hero's wearables drawn as nothing: the persona's body has them on it
    let empty =
        read(&compiled_asset_path(EMPTY_MODEL)).ok_or_else(|| t("Не найден {0}", &[serde_json::json!(EMPTY_MODEL)]))?;
    for item in items_of(text).map_err(|e| e.to_string())?.iter() {
        if item.prefab != "default_item" || item.model.is_empty() || is_persona_slot(&item.slot) {
            continue;
        }
        let heroes = crate::item_builder_slots::item_heroes(text, item.start).map_err(|e| e.to_string())?;
        let model = normalize_asset_path(&item.model);
        if heroes.contains(&hero) && !model.eq_ignore_ascii_case(&plain) {
            put(compiled_asset_path(&model), empty.clone(), &mut out);
        }
    }

    // the persona's particles under the plain ones they replace; their children keep their paths
    for m in mods.iter().filter(|m| m.ty == "particle" && first_style(&m.style)) {
        if m.asset.is_empty() || m.modifier.is_empty() {
            continue;
        }
        if let Some(data) = read(&compiled_asset_path(&m.modifier)) {
            put(compiled_asset_path(&m.asset), data, &mut out);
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
            ("models/items/a/persona/persona.vmdl_c", body),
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
                "models/heroes/a/a_head.vmdl_c",
                "particles/a/plain.vpcf_c",
            ],
            "the stock persona slot and another hero's wearable are left alone"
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
