use super::*;

const TABLE: &str = r#""items_game"
{
	"items"
	{
		"100"
		{
			"name"		"Axe's Weapon"
			"prefab"		"default_item"
			"item_slot"		"weapon"
			"model_player"		"models/heroes/axe/axe_weapon.vmdl"
			"used_by_heroes"	{ "npc_dota_hero_axe"	"1" }
			"visuals"
			{
				"asset_modifier0"	{ "type"	"particle_create"	"modifier"	"particles/units/heroes/hero_axe/axe_glow.vpcf" }
			}
		}
		"200"
		{
			"name"		"Paid Axe Blade"
			"prefab"		"wearable"
			"item_slot"		"weapon"
			"model_player"		"models/items/axe/paid_blade.vmdl"
			"used_by_heroes"	{ "npc_dota_hero_axe"	"1" }
			"visuals"
			{
				"asset_modifier0"	{ "type"	"particle_create"	"modifier"	"particles/econ/items/axe/paid_flame.vpcf" }
				"asset_modifier1"	{ "type"	"particle_create"	"modifier"	"particles/units/heroes/hero_axe/axe_glow.vpcf" }
				"asset_modifier2"	{ "type"	"particle"	"asset"	"particles/units/heroes/hero_axe/axe_glow.vpcf"	"modifier"	"particles/units/heroes/hero_axe/axe_glow_workshop.vpcf" }
				"asset_modifier3"	{ "type"	"particle"	"asset"	"particles/units/heroes/hero_axe/axe_spin.vpcf"	"modifier"	"particles/error/null.vpcf" }
				"asset_modifier4"	{ "type"	"particle_snapshot"	"asset"	"particles/models/heroes/axe/blade.vsnap"	"modifier"	"particles/models/items/axe/paid_blade.vsnap" }
			}
		}
		"300"
		{
			"name"		"Paid Lina Hair"
			"prefab"		"wearable"
			"item_slot"		"head"
			"used_by_heroes"	{ "npc_dota_hero_lina"	"1" }
			"visuals"
			{
				"asset_modifier0"	{ "type"	"particle_create"	"modifier"	"particles/econ/items/lina/hair_fire.vpcf" }
			}
		}
	}
}
"#;

fn read(p: &str) -> Option<Vec<u8>> {
    match p {
        "particles/dev/empty_particle.vpcf_c" => Some(b"EMPTY".to_vec()),
        "particles/units/heroes/hero_axe/axe_glow.vpcf_c" => Some(b"GLOW".to_vec()),
        "particles/models/heroes/axe/blade.vsnap_c" => Some(b"SNAP".to_vec()),
        _ => None,
    }
}

fn files(heroes: &[&str], taken: &[&str]) -> HashMap<String, Vec<u8>> {
    let heroes: Vec<String> = heroes.iter().map(|h| h.to_string()).collect();
    let taken: HashSet<String> = taken.iter().map(|t| t.to_string()).collect();
    let made = stock_files(TABLE.as_bytes(), &read, &heroes, &taken).unwrap();
    made.entries.iter().map(|e| (e.path().to_lowercase(), e.data.to_vec())).collect()
}

#[test]
fn a_paid_items_own_effects_go_and_its_swaps_take_the_defaults() {
    let got = files(&["axe"], &[]);
    assert_eq!(got["particles/econ/items/axe/paid_flame.vpcf_c"], b"EMPTY");
    assert_eq!(got["particles/units/heroes/hero_axe/axe_glow_workshop.vpcf_c"], b"GLOW");
    assert_eq!(got["particles/models/items/axe/paid_blade.vsnap_c"], b"SNAP");
}

#[test]
fn the_games_own_paths_are_never_written() {
    let got = files(&["axe"], &[]);
    // the default weapon makes this glow too, and null is shared by every item
    assert!(!got.contains_key("particles/units/heroes/hero_axe/axe_glow.vpcf_c"));
    assert!(!got.contains_key("particles/error/null.vpcf_c"));
    assert!(!got.keys().any(|p| p.starts_with("particles/units/heroes/hero_axe/axe_spin")));
}

#[test]
fn only_the_asked_heroes_and_not_what_the_picks_fill() {
    let got = files(&["axe"], &["particles/econ/items/axe/paid_flame.vpcf_c"]);
    assert!(!got.contains_key("particles/econ/items/axe/paid_flame.vpcf_c"));
    assert!(!got.contains_key("particles/econ/items/lina/hair_fire.vpcf_c"));
    let lina = files(&["lina"], &[]);
    assert_eq!(lina["particles/econ/items/lina/hair_fire.vpcf_c"], b"EMPTY");
    assert!(!lina.keys().any(|p| p.contains("/axe/")));
    assert!(files(&[], &[]).is_empty());
}
