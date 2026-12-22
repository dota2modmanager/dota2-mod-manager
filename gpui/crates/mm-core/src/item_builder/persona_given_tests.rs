//! A persona's slot with nothing picked wears the game's own item for it, put over the plain
//! hero's stock item that hosts the slot (item_builder_personas::persona_records). That item is a
//! default_item too, and on 2026-12-04 the build read it as the "Empty" card: Pugna's Automaton
//! came out with its claws, horns, weapon and gears blanked and their particles gone.

use super::*;
use crate::loadout_pedestal::EMPTY_MODEL;

const TABLE: &[u8] = br#""items_game"
{
    "items"
    {
        "155"
        {
            "name"  "Pugna's Bracers"
            "prefab"  "default_item"
            "item_slot"  "arms"
            "model_player"  "models/heroes/pugna/pugna_bracers.vmdl"
            "used_by_heroes" { "npc_dota_hero_pugna" "1" }
        }
        "911"
        {
            "name"  "Automaton Pugna's Claw"
            "prefab"  "default_item"
            "item_slot"  "arms_persona_1"
            "model_player"  "models/items/pugna/pugna_carnival/pugna_carnival_arms.vmdl"
            "used_by_heroes" { "npc_dota_hero_pugna" "1" }
            "visuals"
            {
                "asset_modifier"
                {
                    "type"  "particle_create"
                    "modifier"  "particles/econ/items/pugna/pugna_dark_carnival/pugna_dark_carnival_claw_zap.vpcf"
                }
            }
        }
    }
}
"#;

fn copies(p: &Patch) -> Vec<(String, String)> {
    p.assets
        .asset_copies
        .iter()
        .filter_map(|c| match c {
            AssetCopy::Path { from, to, .. } => Some((from.clone(), to.clone())),
            _ => None,
        })
        .collect()
}

#[test]
fn a_personas_own_item_is_worn_over_its_host() {
    let p = worn_item_patch(TABLE, "911", &[], Some("155"), None, None).unwrap();
    assert_eq!(p.id, "155");
    assert_eq!(
        copies(&p),
        [(
            "models/items/pugna/pugna_carnival/pugna_carnival_arms.vmdl".to_string(),
            "models/heroes/pugna/pugna_bracers.vmdl".to_string()
        )]
    );
    let block = String::from_utf8_lossy(&p.block);
    assert!(block.contains("pugna_dark_carnival_claw_zap.vpcf"), "its particle stays: {block}");
}

#[test]
fn the_same_item_picked_for_its_slot_still_empties_it() {
    let p = item_effect_patch(TABLE, "911", &[], Some("155"), None, None).unwrap();
    assert_eq!(p.id, "911");
    assert_eq!(
        copies(&p),
        [(EMPTY_MODEL.to_string(), "models/items/pugna/pugna_carnival/pugna_carnival_arms.vmdl".to_string())]
    );
}
