//! A slot worn empty: the hero without his stock item there, asked for in Discord after 4.5.0
//! ("no hands", as another changer does it).
//!
//! The window offers the slot's own stock item as the "Empty" card, and a stock item picked for
//! its own slot has nothing else to mean: the build then puts the model that draws nothing (the
//! one the pedestal is hidden with, loadout_pedestal::EMPTY_MODEL) under the stock model's path,
//! and the item keeps no visuals, so no particle of it is left hanging in the air.

use serde_json::json;

use crate::i18n::t;
use crate::item_builder::{set_visuals_block, Patch};
use crate::item_builder_assets::{AssetCopy, ItemAssets};
use crate::item_builder_slots::item_heroes;
use crate::loadout_pedestal::EMPTY_MODEL;
use crate::schema::{item_fields, items_of};

/// The patch that empties the slot of stock item `item_id`; None when `item_id` is no stock item.
/// `target_id`: the paid item of the slot to draw nothing for instead, when the player wears one. A
/// stock item there is a persona's host, which is not what was asked to go.
pub fn empty_slot_patch(base: &[u8], item_id: &str, target_id: Option<&str>) -> Result<Option<Patch>, String> {
    let err = |e: crate::kv::KvError| e.to_string();
    let items = items_of(base).map_err(err)?;
    let Some(item) = items.iter().find(|i| i.id == item_id && i.prefab == "default_item") else {
        return Ok(None);
    };
    let worn = target_id.and_then(|id| items.iter().find(|i| i.id == id && i.prefab != "default_item"));
    let item = worn.unwrap_or(item);
    let fields = item_fields(base, item.start).map_err(err)?;
    let model = fields
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("model_player"))
        .map(|(_, v)| v.trim().to_string())
        .filter(|m| !m.is_empty())
        .ok_or_else(|| t("У предмета {0} нет своей модели: в этом слоте нечего снимать", &[json!(item.id)]))?;
    let block = set_visuals_block(&base[item.start..item.end], b"\"visuals\"\r\n{\r\n}").map_err(err)?;
    let copy = AssetCopy::Path { from: EMPTY_MODEL.to_string(), to: model, optional: None, skin: None, form: None };
    Ok(Some(Patch {
        id: item.id.clone(),
        block,
        own: None,
        added: vec![],
        unplaced: false,
        kinetic: vec![],
        heroes: item_heroes(base, item.start).map_err(err)?,
        assets: ItemAssets {
            asset_copies: vec![copy],
            sounds: vec![],
            voices: vec![],
            portraits: vec![],
            sprites: vec![],
        },
    }))
}

/// A stock item with no model, kept with no visuals: its effects off and nothing else changed.
/// A persona takes off the plain hero's stock items, the ambient among them, and an ambient has
/// no model for empty_slot_patch to empty.
pub fn effects_off_patch(base: &[u8], item_id: &str) -> Result<Patch, String> {
    let err = |e: crate::kv::KvError| e.to_string();
    let items = items_of(base).map_err(err)?;
    let Some(item) = items.iter().find(|i| i.id == item_id && i.prefab == "default_item") else {
        return Err(t("items_game: предмет {0} не найден", &[json!(item_id)]));
    };
    Ok(Patch {
        id: item.id.clone(),
        block: set_visuals_block(
            &base[item.start..item.end],
            b"\"visuals\"
{
}",
        )
        .map_err(err)?,
        own: None,
        added: vec![],
        unplaced: false,
        kinetic: vec![],
        heroes: item_heroes(base, item.start).map_err(err)?,
        assets: ItemAssets { asset_copies: vec![], sounds: vec![], voices: vec![], portraits: vec![], sprites: vec![] },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLE: &[u8] = b"\"items_game\"\r\n{\r\n\t\"items\"\r\n\t{\r\n\t\t\"100\"\r\n\t\t{\r\n\t\t\t\"name\"\t\t\"Axe Belt\"\r\n\t\t\t\"prefab\"\t\t\"default_item\"\r\n\t\t\t\"item_slot\"\t\t\"belt\"\r\n\t\t\t\"model_player\"\t\t\"models/heroes/axe/axe_belt.vmdl\"\r\n\t\t\t\"used_by_heroes\"\r\n\t\t\t{\r\n\t\t\t\t\"npc_dota_hero_axe\"\t\t\"1\"\r\n\t\t\t}\r\n\t\t\t\"visuals\"\r\n\t\t\t{\r\n\t\t\t\t\"asset_modifier\"\r\n\t\t\t\t{\r\n\t\t\t\t\t\"type\"\t\t\"particle_create\"\r\n\t\t\t\t\t\"modifier\"\t\t\"particles/a.vpcf\"\r\n\t\t\t\t}\r\n\t\t\t}\r\n\t\t}\r\n\t\t\"200\"\r\n\t\t{\r\n\t\t\t\"name\"\t\t\"Paid Belt\"\r\n\t\t\t\"prefab\"\t\t\"wearable\"\r\n\t\t\t\"item_slot\"\t\t\"belt\"\r\n\t\t}\r\n\t}\r\n}\r\n";

    #[test]
    fn a_stock_item_picked_for_its_own_slot_empties_it() {
        let p = empty_slot_patch(TABLE, "100", None).unwrap().expect("a stock item");
        assert_eq!(p.id, "100");
        assert_eq!(
            p.assets.asset_copies,
            [AssetCopy::Path {
                from: EMPTY_MODEL.into(),
                to: "models/heroes/axe/axe_belt.vmdl".into(),
                optional: None,
                skin: None,
                form: None
            }]
        );
        let block = String::from_utf8_lossy(&p.block);
        assert!(!block.contains("particles/a.vpcf"), "its own particle goes with it: {block}");
        assert!(block.contains("axe_belt.vmdl"), "the table keeps the path the file now stands at");
        assert_eq!(p.heroes, ["npc_dota_hero_axe"]);
    }

    const AMBIENT: &[u8] = b"\"items_game\"
{
	\"items\"
	{
		\"511\"
		{
			\"name\"		\"Pugna's Ambient Effects\"
			\"prefab\"		\"default_item\"
			\"item_slot\"		\"ambient_effects\"
			\"used_by_heroes\"
			{
				\"npc_dota_hero_pugna\"		\"1\"
			}
			\"visuals\"
			{
				\"asset_modifier\"
				{
					\"type\"		\"particle_create\"
					\"modifier\"		\"particles/units/heroes/hero_pugna/pugna_ambient.vpcf\"
				}
			}
		}
	}
}
";

    #[test]
    fn an_ambient_goes_off_with_no_file() {
        assert!(empty_slot_patch(AMBIENT, "511", None).is_err(), "no model to empty");
        let p = effects_off_patch(AMBIENT, "511").unwrap();
        let block = String::from_utf8_lossy(&p.block);
        assert!(!block.contains("pugna_ambient"), "{block}");
        assert!(block.contains("Pugna's Ambient Effects"), "the item stays: {block}");
        assert!(p.assets.asset_copies.is_empty());
        assert!(effects_off_patch(AMBIENT, "999").is_err());
    }

    #[test]
    fn a_paid_item_is_no_empty_slot() {
        assert!(empty_slot_patch(TABLE, "200", None).unwrap().is_none());
    }
}
