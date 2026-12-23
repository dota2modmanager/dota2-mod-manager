//! What a pick in an ability effects slot writes: the
//! stock item of the slot, with the marked modifiers of the item picked, and the files they need
//! under the plain paths. The item's model, and every modifier the slot does not take, stay out.

use serde::Serialize;
use serde_json::json;
use std::collections::HashSet;

use crate::i18n::t;
use crate::item_builder::{effect_key, item_visuals, set_visuals_block, without_file_swaps};
use crate::item_builder_ability_fx::{fx_target, fx_visuals, has_modifiers};
use crate::item_builder_assets::{item_assets, normalize_asset_path, AssetCopy, ItemAssets, SummonModels};
use crate::item_builder_slots::item_heroes;
use crate::item_builder_styles::{style_of, style_tokens, with_style};
use crate::schema::items_of;

/// Shaped as item_builder::Patch, with no model of its own.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FxPatch {
    pub id: String,
    #[serde(serialize_with = "as_latin1")]
    pub block: Vec<u8>,
    pub own: Option<String>,
    pub added: Vec<String>,
    pub unplaced: bool,
    #[serde(flatten)]
    pub assets: ItemAssets,
}

fn as_latin1<S: serde::Serializer>(b: &[u8], s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(&crate::kv::latin1(b))
}

/// The heroes and summons whose model the copies put under their path, and the stock models they
/// put another under: what item_builder::without_file_swaps takes out of the visuals.
pub fn copied(copies: &[AssetCopy]) -> (HashSet<String>, HashSet<String>) {
    let mut units = HashSet::new();
    let mut stock = HashSet::new();
    for c in copies {
        match c {
            AssetCopy::Hero { hero, .. } => {
                units.insert(hero.clone());
            }
            AssetCopy::Unit { unit, to, .. } => {
                units.insert(unit.clone());
                stock.insert(normalize_asset_path(to));
            }
            AssetCopy::Path { to, .. } => {
                stock.insert(normalize_asset_path(to));
            }
        }
    }
    (units, stock)
}

/// The block of ability effects slot `n` with what `item_id` gives it, in the style its key names.
/// An error when the item or the slot's stock item is not in the table, or the item gives the slot nothing.
pub fn ability_fx_patch(
    base: &[u8],
    item_id: &str,
    effect_ids: &[String],
    n: u64,
    summon: Option<&mut SummonModels>,
) -> Result<FxPatch, String> {
    let e = |e: crate::kv::KvError| e.to_string();
    let Some((start, _)) = crate::schema_merge::items_by_id(base).map_err(e)?.find(base, item_id).map_err(e)? else {
        return Err(t("items_game: предмет {0} не найден", &[json!(item_id)]));
    };
    let items = items_of(base).map_err(e)?;
    let Some(target) = fx_target(&items, n) else {
        return Err(t("items_game: default_item для предмета {0} не найден", &[json!(item_id)]));
    };
    let own = item_visuals(base, start).map_err(e)?.unwrap_or_else(|| b"\"visuals\"\r\n{\r\n}".to_vec());
    let in_style = |style: u64| fx_visuals(&with_style(&own, style)?.0, n);
    let mut visuals = in_style(style_of(&effect_key(effect_ids))).map_err(e)?;
    // Dark Artistry Hair gives its orbs and spells in its second style only, and the pick is
    // offered whatever the style: the first style that gives the slot something is worn then
    let styles = style_tokens(Some(&own)).map_err(e)?.len() as u64;
    for style in 0..styles {
        if has_modifiers(&visuals) {
            break;
        }
        visuals = in_style(style).map_err(e)?;
    }
    if !has_modifiers(&visuals) {
        return Err(t("У предмета {0} нет эффектов для этой способности", &[json!(item_id)]));
    }
    let assets = item_assets(base, &visuals, &item_heroes(base, start).map_err(e)?, summon).map_err(e)?;
    let (units, stock) = copied(&assets.asset_copies);
    visuals = without_file_swaps(&visuals, &units, &stock).map_err(e)?;
    let block = set_visuals_block(&base[target.start..target.end], &visuals).map_err(e)?;
    Ok(FxPatch { id: target.id.clone(), block, own: None, added: vec![], unplaced: false, assets })
}

#[cfg(test)]
mod style_tests {
    use super::*;

    const TABLE: &[u8] = br#""items_game"
{
    "items"
    {
        "9" { "name" "Effects 7" "prefab" "default_item" "item_slot" "ability_effects_7" "visuals" { } }
        "10" { "name" "Hair" "prefab" "wearable" "item_slot" "head"
            "used_by_heroes" { "npc_dota_hero_invoker" "1" }
            "visuals"
            {
                "styles" { "0" { "name" "first" } "1" { "name" "second" } }
                "asset_modifier0" { "type" "particle" "asset" "particles/plain_orb.vpcf" "modifier" "particles/orb.vpcf" "style" "1" "apply_when_equipped_in_ability_effects_slot" "7" }
                "asset_modifier1" { "type" "particle_create" "modifier" "particles/gem_glow.vpcf" "style" "1" "apply_when_equipped_in_ability_effects_slot" "7" }
            }
        }
    }
}
"#;

    #[test]
    fn an_effect_of_a_later_style_goes_in_whatever_style_is_picked() {
        for picked in [vec![], vec!["style-1".to_string()]] {
            let p = ability_fx_patch(TABLE, "10", &picked, 7, None).unwrap();
            assert_eq!(p.id, "9");
            assert!(String::from_utf8_lossy(&p.block).contains("particles/orb.vpcf"), "{picked:?}");
        }
        assert!(ability_fx_patch(TABLE, "10", &[], 3, None).is_err(), "no such slot");
    }

    /// The slot's stock item is every hero's: the glow of Winter Wyvern's Iceflight Edifice, written
    /// there with her Cold Embrace, was at the feet of all of them.
    #[test]
    fn an_effect_hung_on_the_wearer_stays_out_of_the_item_all_heroes_share() {
        let p = ability_fx_patch(TABLE, "10", &[], 7, None).unwrap();
        let block = String::from_utf8_lossy(&p.block).into_owned();
        assert!(!block.contains("particle_create") && !block.contains("gem_glow"), "{block}");
    }

    /// On the game's own files (MM_TEST_PAK01): no pick of any ability effects slot hangs an effect
    /// on every hero, and each still gives its ability something.
    #[test]
    fn no_ability_effect_of_the_game_goes_on_every_hero() {
        let Ok(pak) = std::env::var("MM_TEST_PAK01") else { return };
        let ix = crate::vpk::Index::open(std::path::Path::new(&pak)).unwrap();
        let text = ix.read(crate::schema::SCHEMA_REL).unwrap().unwrap();
        let mut picks = 0;
        for slot in crate::item_builder_slots::item_slots(&text).unwrap() {
            let Some(n) = slot.ability_fx else { continue };
            for o in &slot.options {
                let p = ability_fx_patch(&text, &o.id, &[], n, None).unwrap_or_else(|e| panic!("{}: {e}", o.name));
                assert!(!String::from_utf8_lossy(&p.block).contains("particle_create"), "{}", o.name);
                picks += 1;
            }
        }
        assert!(picks > 300, "{picks}");
    }
}
