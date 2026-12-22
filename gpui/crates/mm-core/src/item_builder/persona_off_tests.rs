//! A persona takes off every stock item of the plain hero, and the game shows none of their
//! effects on it. The build wore the persona's items over the stock ones but left the rest on: on
//! 2026-12-04 Pugna's Automaton in the Arsenal carried the plain hero's green flame over its head
//! and a glow in its hand (Pugna's Ambient Effects), Morphling's a cloud of water sparks, Lich's a
//! frost glow on its hands. An ambient has no model, so only its effects can go.

use serde_json::{json, Value};

use crate::item_builder_personas::persona_records;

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
        "157"
        {
            "name"  "Pugna's Belt"
            "prefab"  "default_item"
            "item_slot"  "belt"
            "model_player"  "models/heroes/pugna/pugna_belt.vmdl"
            "used_by_heroes" { "npc_dota_hero_pugna" "1" }
        }
        "511"
        {
            "name"  "Pugna's Ambient Effects"
            "prefab"  "default_item"
            "item_slot"  "ambient_effects"
            "used_by_heroes" { "npc_dota_hero_pugna" "1" }
            "visuals"
            {
                "asset_modifier"
                {
                    "type"  "particle_create"
                    "modifier"  "particles/units/heroes/hero_pugna/pugna_ambient.vpcf"
                }
            }
        }
        "852"
        {
            "name"  "Pugna's Persona"
            "prefab"  "default_item"
            "item_slot"  "persona_selector"
            "used_by_heroes" { "npc_dota_hero_pugna" "1" }
        }
        "911"
        {
            "name"  "Automaton Pugna's Claw"
            "prefab"  "default_item"
            "item_slot"  "arms_persona_1"
            "model_player"  "models/items/pugna/pugna_carnival/pugna_carnival_arms.vmdl"
            "used_by_heroes" { "npc_dota_hero_pugna" "1" }
        }
        "33977"
        {
            "name"  "Pugna Automaton Persona"
            "prefab"  "wearable"
            "item_slot"  "persona_selector"
            "used_by_heroes" { "npc_dota_hero_pugna" "1" }
            "visuals"
            {
                "asset_modifier"
                {
                    "type"  "persona"
                    "persona"  "1"
                }
            }
        }
    }
}
"#;

fn pick(slot: &str, item: &str) -> Value {
    json!({ "id": item, "categoryId": "cosmetic", "enabled": true, "slot": slot, "itemId": item, "files": [] })
}

#[test]
fn a_persona_takes_off_the_plain_heros_ambient() {
    let (out, left) = persona_records(&[pick("item:pugna:persona_selector", "33977")], TABLE).unwrap();
    assert!(left.is_empty(), "{left:?}");
    let off: Vec<&Value> = out.iter().filter(|r| r["persona"]["off"] == json!(true)).collect();
    assert_eq!(off.len(), 1, "{out:#?}");
    assert_eq!(off[0]["itemId"], "511");
    assert_eq!(off[0]["slot"], "item:pugna:ambient_effects");
    // the bracers host the claw, and the belt's model the persona's base empties as a file
    assert!(!out.iter().any(|r| r["persona"]["off"] == json!(true) && (r["itemId"] == "155" || r["itemId"] == "157")));
    assert!(out.iter().any(|r| r["itemId"] == "911" && r["persona"]["target"] == "155"), "{out:#?}");
}

#[test]
fn without_a_persona_the_ambient_stays() {
    let (out, _) = persona_records(&[pick("item:pugna:belt", "157")], TABLE).unwrap();
    assert!(!out.iter().any(|r| r.get("persona").is_some()), "{out:#?}");
}
