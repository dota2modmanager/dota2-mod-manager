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

#[test]
fn the_kept_answer_is_the_same_as_one_made_anew_and_only_for_its_own_question() {
    // a place of its own: the tests beside this one build items too, and take the shared one
    let place = Mutex::new(None);
    let asked = std::cell::Cell::new(0);
    let counting = |p: &str| {
        asked.set(asked.get() + 1);
        read(p)
    };
    let of = |game: &str, heroes: &[&str], taken: &[&str]| {
        let heroes: Vec<String> = heroes.iter().map(|h| h.to_string()).collect();
        let taken: HashSet<String> = taken.iter().map(|t| t.to_string()).collect();
        let made = kept_in(&place, game, TABLE.as_bytes(), &counting, &heroes, &taken).unwrap();
        made.entries.iter().map(|e| (e.path().to_lowercase(), e.data.to_vec())).collect::<HashMap<_, _>>()
    };
    let flame = "particles/econ/items/axe/paid_flame.vpcf_c";
    assert_eq!(of("one", &["axe"], &[flame]), files(&["axe"], &[flame]));
    let reads = asked.get();
    // the next pick fills other paths: nothing is read again, and what the last one filled is back
    assert_eq!(of("one", &["axe"], &[]), files(&["axe"], &[]));
    assert_eq!(asked.get(), reads);
    assert_eq!(of("one", &["lina"], &[]), files(&["lina"], &[]));
    let reads = asked.get();
    of("two", &["lina"], &[]);
    assert!(asked.get() > reads, "another build of the game is read anew");
}

/// F83DJD, 2026-12-27: a Tiny set worn in Dota stayed over the player's own look at every size,
/// since its items name his forms ("npc_dota_hero_tiny_variant_1") and not him.
#[test]
fn a_body_worn_at_one_size_gets_the_players_own_of_that_size() {
    let Some(game) = std::env::var_os("MM_TEST_GAME").map(std::path::PathBuf::from) else { return };
    let (text, _) = crate::schema::read_game_schema(&game).unwrap();
    let ix = crate::vpk_shared::shared_index(&game.join("dota").join("pak01_dir.vpk")).unwrap();
    let mine = |p: &str| match p {
        "models/heroes/tiny/tiny_01/tiny_01.vmdl_c" => Some(b"MINE 1".to_vec()),
        "models/heroes/tiny/tiny_02/tiny_02.vmdl_c" => Some(b"MINE 2".to_vec()),
        _ => ix.read(p).ok().flatten(),
    };
    // Scarlet Quarry, the first two sizes
    let ids = HashSet::from(["13553".to_string(), "13554".to_string()]);
    let made = worn_files(&text, &mine, &ids, &HashSet::new(), &HashSet::new()).unwrap();
    let file = |p: &str| made.iter().find(|e| e.path() == p).unwrap_or_else(|| panic!("no {p}")).data.to_vec();
    assert_eq!(file("models/items/tiny/scarlet_quarry/scarlet_quarry01.vmdl_c"), b"MINE 1");
    assert_eq!(file("models/items/tiny/scarlet_quarry/scarlet_quarry_02.vmdl_c"), b"MINE 2");
}

/// MM_GAME=<game folder> cargo test --release -p mm-core --lib stock_time_on_the_real_game -- --ignored --nocapture
#[test]
#[ignore]
fn stock_time_on_the_real_game() {
    let game = std::path::PathBuf::from(std::env::var("MM_GAME").unwrap());
    let (text, _) = crate::schema::read_game_schema(&game).unwrap();
    let ix = crate::vpk_shared::shared_index(&game.join("dota").join("pak01_dir.vpk")).unwrap();
    let heroes = crate::item_builder_everyone::heroes_in_table(&text);
    let read = |p: &str| ix.read(p).ok().flatten();
    for _ in 0..2 {
        let t = std::time::Instant::now();
        let made = stock_files(&text, &read, &heroes, &HashSet::new()).unwrap();
        let bytes: usize = made.entries.iter().map(|e| e.data.len()).sum();
        eprintln!("{} files, {} MB, in {:?}", made.entries.len(), bytes / 1_000_000, t.elapsed());
        let t = std::time::Instant::now();
        let pak = crate::vpk::build(&made.entries);
        eprintln!("the pak, {} MB, in {:?}", pak.len() / 1_000_000, t.elapsed());
        let t = std::time::Instant::now();
        crate::item_builder_everyone::stock_on_everyone(&text, &read, &heroes).unwrap();
        eprintln!("the models alone in {:?}", t.elapsed());
    }
}
