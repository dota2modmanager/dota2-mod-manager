//! Default ward and default courier on everyone: every paid ward takes the game's Default Ward
//! model, size and visuals, and every paid courier takes the game's Default Courier (donkey).
//!
//! The server sets a ward's or courier's model path from its own item table, so the client loads
//! whatever file sits at that path: we place the default model's bytes under every model path
//! each paid item names (all styles, ground and flying), and replace its `visuals` block with the
//! default item's so client-side scale, particles, healthbar offsets and skins drop off.

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use indexmap::IndexMap;
use regex::bytes::Regex;

use crate::item_builder_assets::compiled_asset_path;
use crate::item_builder_everyone::SchemaPatch;
use crate::kv::{block_bounds, each_child, latin1, KvError};
use crate::schema::{items_of, SchemaItem};
use crate::vpk::{entry_at, Bytes, Entry};

fn is_modifier_key(key: &[u8]) -> bool {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?i-u)^asset_modifier[0-9]*$").unwrap()).is_match(key)
}

fn is_slot(item: &SchemaItem, slot: &str) -> bool {
    item.prefab.eq_ignore_ascii_case(slot) || item.slot.eq_ignore_ascii_case(slot)
}

fn compiled(path: &str) -> String {
    compiled_asset_path(path).to_lowercase()
}

fn game_file(read: &dyn Fn(&str) -> Option<Vec<u8>>, at: &str) -> Option<Entry> {
    read(at).map(|d| entry_at(at, Bytes::from(d)))
}

/// The same bytes under another path: the pak writes them once.
fn under(path: &str, en: &Entry) -> Entry {
    Entry { data: en.data.clone(), crc: en.crc, preload: en.preload.clone(), ..entry_at(path, crate::vpk::empty()) }
}

fn is_js_space(b: u8) -> bool {
    matches!(b, b'\t' | b'\n' | 0x0b | 0x0c | b'\r' | b' ' | 0xa0)
}

fn trim_js(s: &[u8]) -> &[u8] {
    let a = s.iter().position(|&b| !is_js_space(b)).unwrap_or(s.len());
    let b = s.iter().rposition(|&b| !is_js_space(b)).map_or(a, |i| i + 1);
    &s[a..b]
}

struct Modifier {
    ty: String,
    asset: String,
    modifier: String,
}

/// The last `visuals` child block of an item, as its raw `"visuals" { ... }` slice.
fn visuals_slice(text: &[u8], item_start: usize) -> Result<Option<&[u8]>, KvError> {
    let mut found = None;
    each_child(text, block_bounds(text, item_start)?, |c| {
        if c.is_block() && c.key.eq_ignore_ascii_case(b"visuals") {
            found = Some(&text[c.start..c.end]);
        }
        true
    })?;
    Ok(found)
}

/// Every `asset_modifier*` block inside an item's `visuals` (across all styles).
fn visual_modifiers(text: &[u8], item_start: usize) -> Result<Vec<Modifier>, KvError> {
    let mut out = Vec::new();
    let mut err = None;
    each_child(text, block_bounds(text, item_start)?, |v| {
        let Some(vb) = v.body.filter(|_| v.key.eq_ignore_ascii_case(b"visuals")) else { return true };
        let r = each_child(text, vb, |c| {
            let Some(cb) = c.body.filter(|_| is_modifier_key(c.key)) else { return true };
            let (mut ty, mut asset, mut modifier) = (String::new(), String::new(), String::new());
            let inner = each_child(text, cb, |f| {
                if let Some(val) = f.value.filter(|_| !f.is_block()) {
                    if f.key.eq_ignore_ascii_case(b"type") {
                        ty = latin1(val);
                    } else if f.key.eq_ignore_ascii_case(b"asset") {
                        asset = latin1(val);
                    } else if f.key.eq_ignore_ascii_case(b"modifier") {
                        modifier = latin1(val);
                    }
                }
                true
            });
            if let Err(e) = inner {
                err = Some(e);
                return false;
            }
            out.push(Modifier { ty, asset, modifier });
            true
        });
        if let Err(e) = r {
            err = Some(e);
            return false;
        }
        true
    })?;
    if let Some(e) = err {
        return Err(e);
    }
    Ok(out)
}

/// An item block with any `visuals` child replaced by `default_visuals` (or added when absent).
fn replace_visuals(block: &[u8], default_visuals: &[u8]) -> Result<Vec<u8>, KvError> {
    let mut spans: Vec<(usize, usize)> = Vec::new();
    each_child(block, block_bounds(block, 0)?, |c| {
        if c.is_block() && c.key.eq_ignore_ascii_case(b"visuals") {
            spans.push((c.start, c.end));
        }
        true
    })?;
    let mut stripped = block.to_vec();
    for (a, b) in spans.into_iter().rev() {
        stripped.drain(a..b);
    }
    let close = stripped.iter().rposition(|&b| b == b'}').unwrap_or(stripped.len());
    let mut head = &stripped[..close];
    while head.last().is_some_and(|&b| is_js_space(b)) {
        head = &head[..head.len() - 1];
    }
    let mut out = Vec::with_capacity(head.len() + default_visuals.len() + 16);
    out.extend_from_slice(head);
    out.extend_from_slice(b"\r\n\t\t\t");
    out.extend_from_slice(trim_js(default_visuals));
    out.extend_from_slice(b"\r\n\t\t");
    out.extend_from_slice(&stripped[close..]);
    Ok(out)
}

/// Every paid ward replaced with the game's Default Ward model and visuals.
pub fn stock_wards(text: &[u8], read: &dyn Fn(&str) -> Option<Vec<u8>>) -> Result<Vec<SchemaPatch>, KvError> {
    let items = items_of(text)?;
    let Some(default) = items.iter().find(|i| i.baseitem && is_slot(i, "ward")) else {
        return Ok(Vec::new());
    };
    let Some(default_visuals) = visuals_slice(text, default.start)? else {
        return Ok(Vec::new());
    };
    let mut default_paths: HashSet<String> = HashSet::new();
    let mut default_entries: HashMap<String, Entry> = HashMap::new();
    let mut by_asset: HashMap<String, String> = HashMap::new();
    let mut fallback: Option<String> = None;
    for m in visual_modifiers(text, default.start)? {
        if !m.ty.eq_ignore_ascii_case("entity_model") || m.modifier.is_empty() {
            continue;
        }
        let path = compiled(&m.modifier);
        if !default_entries.contains_key(&path) {
            let Some(en) = game_file(read, &path) else {
                return Ok(Vec::new());
            };
            default_entries.insert(path.clone(), en);
        }
        default_paths.insert(path.clone());
        if fallback.is_none() {
            fallback = Some(path.clone());
        }
        by_asset.entry(m.asset.to_lowercase()).or_insert(path);
    }
    let Some(fallback_path) = fallback else {
        return Ok(Vec::new());
    };
    let fallback_entry = &default_entries[&fallback_path];

    let source = format!("{}: stock on everyone", default.name);
    let mut out = Vec::new();
    for item in items.iter() {
        if item.baseitem || item.id == default.id || !is_slot(item, "ward") {
            continue;
        }
        let mut paths: IndexMap<String, &Entry> = IndexMap::new();
        for m in visual_modifiers(text, item.start)? {
            if !m.ty.eq_ignore_ascii_case("entity_model") || m.modifier.is_empty() {
                continue;
            }
            let path = compiled(&m.modifier);
            if default_paths.contains(&path) {
                continue;
            }
            let target =
                by_asset.get(&m.asset.to_lowercase()).and_then(|p| default_entries.get(p)).unwrap_or(fallback_entry);
            paths.entry(path).or_insert(target);
        }
        let assets = paths.into_iter().map(|(p, en)| under(&p, en)).collect();
        let block = replace_visuals(&text[item.start..item.end], default_visuals)?;
        out.push(SchemaPatch { id: item.id.clone(), block, assets, source: source.clone() });
    }
    Ok(out)
}

/// Every paid courier replaced with the game's Default Courier (donkey) models and visuals.
///
/// Every courier's `courier` / `courier_flying` modifiers tag their team with `asset` ("radiant" or
/// "dire"). A path used only for `dire` maps to the dire donkey; a path used for `radiant` or
/// shared by both teams (regardless of modifier order) maps to the radiant donkey.
pub fn stock_couriers(text: &[u8], read: &dyn Fn(&str) -> Option<Vec<u8>>) -> Result<Vec<SchemaPatch>, KvError> {
    let items = items_of(text)?;
    let Some(default) = items.iter().find(|i| i.baseitem && is_slot(i, "courier")) else {
        return Ok(Vec::new());
    };
    let Some(default_visuals) = visuals_slice(text, default.start)? else {
        return Ok(Vec::new());
    };
    let mut default_paths: HashSet<String> = HashSet::new();
    let mut default_entries: HashMap<String, Entry> = HashMap::new();
    // (flying, dire) -> compiled default donkey path
    let mut by_kind: HashMap<(bool, bool), String> = HashMap::new();
    for m in visual_modifiers(text, default.start)? {
        let flying = if m.ty.eq_ignore_ascii_case("courier") {
            false
        } else if m.ty.eq_ignore_ascii_case("courier_flying") {
            true
        } else {
            continue;
        };
        if m.modifier.is_empty() {
            continue;
        }
        let dire = m.asset.eq_ignore_ascii_case("dire");
        let path = compiled(&m.modifier);
        if !default_entries.contains_key(&path) {
            let Some(en) = game_file(read, &path) else {
                return Ok(Vec::new());
            };
            default_entries.insert(path.clone(), en);
        }
        default_paths.insert(path.clone());
        by_kind.entry((flying, dire)).or_insert(path);
    }
    if !by_kind.contains_key(&(false, false)) {
        return Ok(Vec::new());
    }
    let pick_default = |flying: bool, dire: bool| -> &Entry {
        let path = by_kind
            .get(&(flying, dire))
            .or_else(|| by_kind.get(&(flying, false)))
            .or_else(|| by_kind.get(&(false, false)))
            .expect("radiant ground donkey checked above");
        &default_entries[path]
    };

    let source = format!("{}: stock on everyone", default.name);
    let mut out = Vec::new();
    for item in items.iter() {
        if item.baseitem || item.id == default.id || !is_slot(item, "courier") {
            continue;
        }
        // path -> (flying, dire_only): a path shared by radiant and dire stays radiant even when dire appears first
        let mut paths: IndexMap<String, (bool, bool)> = IndexMap::new();
        for m in visual_modifiers(text, item.start)? {
            let flying = if m.ty.eq_ignore_ascii_case("courier") {
                false
            } else if m.ty.eq_ignore_ascii_case("courier_flying") {
                true
            } else {
                continue;
            };
            if m.modifier.is_empty() {
                continue;
            }
            let path = compiled(&m.modifier);
            if default_paths.contains(&path) {
                continue;
            }
            let dire = m.asset.eq_ignore_ascii_case("dire");
            paths.entry(path).and_modify(|e| e.1 &= dire).or_insert((flying, dire));
        }
        let assets = paths.into_iter().map(|(p, (flying, dire))| under(&p, pick_default(flying, dire))).collect();
        let block = replace_visuals(&text[item.start..item.end], default_visuals)?;
        out.push(SchemaPatch { id: item.id.clone(), block, assets, source: source.clone() });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLE: &[u8] = br#""items_game"
{
	"items"
	{
		"596"
		{
			"name"		"Default Ward"
			"prefab"		"ward"
			"baseitem"		"1"
			"visuals"
			{
				"asset_modifier0"
				{
					"type"		"entity_model"
					"asset"		"npc_dota_observer_wards"
					"modifier"		"models/props_gameplay/default_ward.vmdl"
				}
				"asset_modifier1"
				{
					"type"		"entity_model"
					"asset"		"npc_dota_sentry_wards"
					"modifier"		"models/props_gameplay/default_ward.vmdl"
				}
			}
		}
		"11384"
		{
			"name"		"Styled Paid Ward"
			"prefab"		"ward"
			"visuals"
			{
				"asset_modifier0"
				{
					"type"		"entity_model"
					"asset"		"npc_dota_observer_wards"
					"modifier"		"models/items/wards/paid/paid_s0.vmdl"
					"style"		"0"
				}
				"asset_modifier1"
				{
					"type"		"entity_model"
					"asset"		"npc_dota_sentry_wards"
					"modifier"		"models/items/wards/paid/paid_s0.vmdl"
					"style"		"0"
				}
				"asset_modifier2"
				{
					"type"		"entity_model"
					"asset"		"npc_dota_observer_wards"
					"modifier"		"models/items/wards/paid/paid_s1.vmdl"
					"style"		"1"
				}
				"asset_modifier3"
				{
					"type"		"entity_model"
					"asset"		"npc_dota_sentry_wards"
					"modifier"		"models/items/wards/paid/paid_s1_sentry.vmdl"
					"style"		"1"
				}
				"asset_modifier4"
				{
					"type"		"entity_scale"
					"asset"		"npc_dota_observer_wards"
					"scale_size"		"1.350000"
				}
				"asset_modifier5"
				{
					"type"		"particle_create"
					"modifier"		"particles/econ/wards/paid/ambient.vpcf"
					"style"		"1"
				}
				"asset_modifier6"
				{
					"type"		"entity_healthbar_offset"
					"asset"		"npc_dota_observer_wards"
					"offset"		"40"
				}
			}
		}
		"595"
		{
			"name"		"Default Courier"
			"prefab"		"courier"
			"baseitem"		"1"
			"visuals"
			{
				"asset_modifier0"
				{
					"type"		"courier"
					"modifier"		"models/props_gameplay/donkey.vmdl"
					"asset"		"radiant"
				}
				"asset_modifier1"
				{
					"type"		"courier"
					"modifier"		"models/props_gameplay/donkey_dire.vmdl"
					"asset"		"dire"
				}
				"asset_modifier2"
				{
					"type"		"courier_flying"
					"modifier"		"models/props_gameplay/donkey_wings.vmdl"
					"asset"		"radiant"
				}
				"asset_modifier3"
				{
					"type"		"courier_flying"
					"modifier"		"models/props_gameplay/donkey_dire_wings.vmdl"
					"asset"		"dire"
				}
			}
		}
		"10200"
		{
			"name"		"Team Split Courier"
			"prefab"		"courier"
			"visuals"
			{
				"asset_modifier0"
				{
					"type"		"courier"
					"asset"		"radiant"
					"modifier"		"models/items/courier/split/rad.vmdl"
				}
				"asset_modifier1"
				{
					"type"		"courier"
					"asset"		"dire"
					"modifier"		"models/items/courier/split/dire.vmdl"
				}
				"asset_modifier2"
				{
					"type"		"courier_flying"
					"asset"		"radiant"
					"modifier"		"models/items/courier/split/rad_fly.vmdl"
				}
				"asset_modifier3"
				{
					"type"		"courier_flying"
					"asset"		"dire"
					"modifier"		"models/items/courier/split/dire_fly.vmdl"
				}
				"asset_modifier4"
				{
					"type"		"particle_create"
					"modifier"		"particles/econ/courier/split/fx.vpcf"
				}
			}
		}
		"10024"
		{
			"name"		"Shared Path Courier Dire First"
			"prefab"		"courier"
			"visuals"
			{
				"asset_modifier0"
				{
					"type"		"courier"
					"asset"		"dire"
					"modifier"		"models/items/courier/shared/one.vmdl"
				}
				"asset_modifier1"
				{
					"type"		"courier"
					"asset"		"radiant"
					"modifier"		"models/items/courier/shared/one.vmdl"
				}
				"asset_modifier2"
				{
					"type"		"courier_flying"
					"asset"		"dire"
					"modifier"		"models/items/courier/shared/one_fly.vmdl"
				}
				"asset_modifier3"
				{
					"type"		"courier_flying"
					"asset"		"radiant"
					"modifier"		"models/items/courier/shared/one_fly.vmdl"
				}
			}
		}
		"10019"
		{
			"name"		"Reskinned Default Donkey"
			"prefab"		"courier"
			"visuals"
			{
				"asset_modifier0"
				{
					"type"		"courier"
					"asset"		"radiant"
					"modifier"		"models/props_gameplay/donkey.vmdl"
				}
				"asset_modifier1"
				{
					"type"		"courier"
					"asset"		"dire"
					"modifier"		"models/props_gameplay/donkey.vmdl"
				}
				"skin"		"1"
			}
		}
		"12148"
		{
			"name"		"Mystery Courier No Visuals"
			"prefab"		"misc"
			"item_slot"		"courier"
		}
	}
}
"#;

    fn fake_read(p: &str) -> Option<Vec<u8>> {
        match p {
            "models/props_gameplay/default_ward.vmdl_c" => Some(b"DEFAULT-WARD".to_vec()),
            "models/props_gameplay/donkey.vmdl_c" => Some(b"DONKEY-RAD".to_vec()),
            "models/props_gameplay/donkey_dire.vmdl_c" => Some(b"DONKEY-DIRE".to_vec()),
            "models/props_gameplay/donkey_wings.vmdl_c" => Some(b"DONKEY-RAD-FLY".to_vec()),
            "models/props_gameplay/donkey_dire_wings.vmdl_c" => Some(b"DONKEY-DIRE-FLY".to_vec()),
            _ => None,
        }
    }

    #[test]
    fn stock_wards_covers_all_styles_and_strips_table_visuals() {
        let patches = stock_wards(TABLE, &fake_read).unwrap();
        assert_eq!(patches.len(), 1);
        let p = &patches[0];
        assert_eq!(p.id, "11384");
        let paths: Vec<String> = p.assets.iter().map(Entry::path).collect();
        assert_eq!(
            paths,
            [
                "models/items/wards/paid/paid_s0.vmdl_c",
                "models/items/wards/paid/paid_s1.vmdl_c",
                "models/items/wards/paid/paid_s1_sentry.vmdl_c",
            ]
        );
        for en in &p.assets {
            assert_eq!(en.data.as_ref(), b"DEFAULT-WARD");
        }
        let block = String::from_utf8_lossy(&p.block);
        assert!(!block.contains("entity_scale"));
        assert!(!block.contains("particle_create"));
        assert!(!block.contains("entity_healthbar_offset"));
        let default_start = items_of(TABLE).unwrap().iter().find(|i| i.id == "596").unwrap().start;
        let want_visuals = trim_js(visuals_slice(TABLE, default_start).unwrap().unwrap());
        let got_visuals = trim_js(visuals_slice(&p.block, 0).unwrap().unwrap());
        assert_eq!(got_visuals, want_visuals);
    }

    #[test]
    fn stock_couriers_maps_teams_handles_shared_paths_and_adds_missing_visuals() {
        let patches = stock_couriers(TABLE, &fake_read).unwrap();
        let ids: Vec<&str> = patches.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, ["10200", "10024", "10019", "12148"]);

        let by_path = |p: &SchemaPatch| -> HashMap<String, Vec<u8>> {
            p.assets.iter().map(|e| (e.path(), e.data.to_vec())).collect()
        };

        let split = by_path(&patches[0]);
        assert_eq!(split.len(), 4);
        assert_eq!(split["models/items/courier/split/rad.vmdl_c"], b"DONKEY-RAD");
        assert_eq!(split["models/items/courier/split/dire.vmdl_c"], b"DONKEY-DIRE");
        assert_eq!(split["models/items/courier/split/rad_fly.vmdl_c"], b"DONKEY-RAD-FLY");
        assert_eq!(split["models/items/courier/split/dire_fly.vmdl_c"], b"DONKEY-DIRE-FLY");
        assert!(!String::from_utf8_lossy(&patches[0].block).contains("particle_create"));

        // Shared path stays radiant even when dire appears before radiant in the table
        let shared = by_path(&patches[1]);
        assert_eq!(shared.len(), 2);
        assert_eq!(shared["models/items/courier/shared/one.vmdl_c"], b"DONKEY-RAD");
        assert_eq!(shared["models/items/courier/shared/one_fly.vmdl_c"], b"DONKEY-RAD-FLY");

        // Default donkey path is skipped, while skin "1" is still stripped via the block patch
        assert!(patches[2].assets.is_empty());
        assert!(!String::from_utf8_lossy(&patches[2].block).contains("\"skin\""));

        // Item without visuals gets the default courier's visuals
        let default_start = items_of(TABLE).unwrap().iter().find(|i| i.id == "595").unwrap().start;
        let want_visuals = trim_js(visuals_slice(TABLE, default_start).unwrap().unwrap());
        let got_visuals = trim_js(visuals_slice(&patches[3].block, 0).unwrap().unwrap());
        assert_eq!(got_visuals, want_visuals);
    }

    #[test]
    fn missing_default_model_returns_no_patches() {
        let none = |_: &str| None;
        assert!(stock_wards(TABLE, &none).unwrap().is_empty());
        assert!(stock_couriers(TABLE, &none).unwrap().is_empty());

        let no_dire_fly = |p: &str| (p != "models/props_gameplay/donkey_dire_wings.vmdl_c").then(|| fake_read(p))?;
        assert!(stock_couriers(TABLE, &no_dire_fly).unwrap().is_empty());
    }

    /// Run against the game's real items_game.txt:
    /// `cargo test -p mm-core stock_props_on_the_real_table -- --ignored --nocapture`
    /// (reads `MM_ITEMS_GAME`, else `out/game-ro/items_game.txt`).
    #[test]
    #[ignore]
    fn stock_props_on_the_real_table() {
        use std::path::{Path, PathBuf};

        let candidates = [
            std::env::var("MM_ITEMS_GAME").ok().map(PathBuf::from),
            Some(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../out/game-ro/items_game.txt")),
            Some(PathBuf::from("out/game-ro/items_game.txt")),
        ];
        let Some(path) = candidates.into_iter().flatten().find(|p| p.is_file()) else {
            return;
        };
        let text = std::fs::read(&path).unwrap();
        let wards = stock_wards(&text, &fake_read).unwrap();
        let couriers = stock_couriers(&text, &fake_read).unwrap();

        let ward_paths: HashSet<String> = wards.iter().flat_map(|p| p.assets.iter().map(Entry::path)).collect();
        let courier_paths: HashSet<String> = couriers.iter().flat_map(|p| p.assets.iter().map(Entry::path)).collect();
        eprintln!(
            "real table: {} wards ({} paths), {} couriers ({} paths)",
            wards.len(),
            ward_paths.len(),
            couriers.len(),
            courier_paths.len()
        );

        assert_eq!(wards.len(), 85);
        assert!(couriers.len() >= 217);
        assert!(!wards.iter().any(|p| p.id == "596"));
        assert!(!couriers.iter().any(|p| p.id == "595"));

        for p in wards.iter().chain(&couriers) {
            let s = String::from_utf8_lossy(&p.block);
            assert!(!s.contains("entity_scale"), "item {} kept entity_scale", p.id);
            assert!(!s.contains("particle_create"), "item {} kept particle_create", p.id);
            assert!(!s.contains("entity_healthbar_offset"), "item {} kept entity_healthbar_offset", p.id);
        }

        // Every non-default paid ward/courier model path in the table is covered
        let items = items_of(&text).unwrap();
        let default_paths = HashSet::from([
            "models/props_gameplay/default_ward.vmdl_c",
            "models/props_gameplay/donkey.vmdl_c",
            "models/props_gameplay/donkey_dire.vmdl_c",
            "models/props_gameplay/donkey_wings.vmdl_c",
            "models/props_gameplay/donkey_dire_wings.vmdl_c",
        ]);
        for item in items.iter() {
            if item.baseitem {
                continue;
            }
            if is_slot(item, "ward") {
                for m in visual_modifiers(&text, item.start).unwrap() {
                    if m.ty.eq_ignore_ascii_case("entity_model") && !m.modifier.is_empty() {
                        let c = compiled(&m.modifier);
                        if !default_paths.contains(c.as_str()) {
                            assert!(ward_paths.contains(&c), "ward {} missing {c}", item.id);
                        }
                    }
                }
            }
            if is_slot(item, "courier") {
                for m in visual_modifiers(&text, item.start).unwrap() {
                    if (m.ty.eq_ignore_ascii_case("courier") || m.ty.eq_ignore_ascii_case("courier_flying"))
                        && !m.modifier.is_empty()
                    {
                        let c = compiled(&m.modifier);
                        if !default_paths.contains(c.as_str()) {
                            assert!(courier_paths.contains(&c), "courier {} missing {c}", item.id);
                        }
                    }
                }
            }
        }

        // Every patched block merges and validates cleanly against the real 52 MB table
        let patches: Vec<crate::schema_merge::Patch> = wards
            .iter()
            .chain(&couriers)
            .map(|p| crate::schema_merge::Patch { id: p.id.clone(), block: p.block.clone(), source: p.source.clone() })
            .collect();
        let merged = crate::schema_merge::merge(&text, &patches).unwrap();
        assert!(merged.missing.is_empty(), "missing ids: {:?}", merged.missing);
        assert!(merged.conflicts.is_empty(), "conflicts: {:?}", merged.conflicts);
        crate::schema_merge::validate(&merged.text, Some(&text)).unwrap();
    }
}
