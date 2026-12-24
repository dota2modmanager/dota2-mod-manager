//! A Roshan look kept from the terrain's paint. Ten terrains swap plain Roshan's material for one of
//! their own (npc_material_override), and Dota finds what to swap by that material's name. Every
//! Roshan look has a part drawn with it, the Santa hat of Cosmic 2025 Roshan, and the whole body
//! came out in plain Roshan's winter skin. With a look on, no terrain in the table repaints Roshan.

use std::collections::HashSet;

use crate::item_builder_everyone::SchemaPatch;
use crate::kv::{block_bounds, each_child, latin1, Bounds, KvError};
use crate::schema::items_of;

const OVERRIDE: &str = "npc_material_override";
const PLAIN: &str = "materials/models/creeps/roshan/roshan_color.vmat";

/// The blocks right inside `within` whose key `fits`: where each starts, ends and has its body.
fn blocks(text: &[u8], within: Bounds, fits: &dyn Fn(&str) -> bool) -> Result<Vec<(usize, usize, Bounds)>, KvError> {
    let mut out = Vec::new();
    each_child(text, within, |c| {
        if let Some(body) = c.body.filter(|_| fits(&latin1(c.key).to_lowercase())) {
            out.push((c.start, c.end, body));
        }
        true
    })?;
    Ok(out)
}

/// An item's block without what repaints Roshan; None when nothing in it does.
fn unpainted(block: &[u8]) -> Result<Option<Vec<u8>>, KvError> {
    if memchr::memmem::find(block, OVERRIDE.as_bytes()).is_none() {
        return Ok(None);
    }
    let mut cuts = Vec::new();
    for (_, _, visuals) in blocks(block, block_bounds(block, 0)?, &|k| k == "visuals")? {
        for (start, end, body) in blocks(block, visuals, &|k| k.starts_with("asset_modifier"))? {
            let (mut swaps, mut roshan) = (false, false);
            each_child(block, body, |f| {
                let is = |key: &str, value: &str| {
                    f.key.eq_ignore_ascii_case(key.as_bytes())
                        && f.value.is_some_and(|v| v.eq_ignore_ascii_case(value.as_bytes()))
                };
                swaps |= is("type", OVERRIDE);
                roshan |= is("asset", PLAIN);
                true
            })?;
            if swaps && roshan {
                cuts.push((start, end));
            }
        }
    }
    if cuts.is_empty() {
        return Ok(None);
    }
    let mut out = block.to_vec();
    for (start, end) in cuts.into_iter().rev() {
        let lead = out[..start].iter().rposition(|c| !c.is_ascii_whitespace()).map_or(0, |i| i + 1);
        out.drain(lead..end);
    }
    Ok(Some(out))
}

/// With a Roshan look among the build's patches, the terrain's paint for Roshan taken out of them
/// and of every other terrain in the game's table. Without one nothing changes.
pub fn keep_look(text: &[u8], list: &mut Vec<SchemaPatch>) -> Result<(), String> {
    let err = |e: KvError| e.to_string();
    let items = items_of(text).map_err(err)?;
    let looks: HashSet<&str> =
        items.iter().filter(|i| i.prefab == "roshan" && !i.baseitem).map(|i| i.id.as_str()).collect();
    if !list.iter().any(|p| looks.contains(p.id.as_str())) {
        return Ok(());
    }
    for p in list.iter_mut() {
        if let Some(block) = unpainted(&p.block).map_err(err)? {
            p.block = block;
        }
    }
    let patched: HashSet<String> = list.iter().map(|p| p.id.clone()).collect();
    for i in items.iter().filter(|i| (i.prefab == "terrain" || i.slot == "terrain") && !patched.contains(&i.id)) {
        if let Some(block) = unpainted(&text[i.start..i.end]).map_err(err)? {
            list.push(SchemaPatch { id: i.id.clone(), block, assets: Vec::new(), source: "Roshan look".into() });
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::count_items;
    use crate::schema_merge::{base_item_patch, merge, Patch};

    const TABLE: &[u8] = br#""items_game"
{
	"items"
	{
		"590"
		{
			"name"		"Default Terrain"
			"prefab"		"terrain"
			"baseitem"		"1"
			"visuals" { }
		}
		"600"
		{
			"name"		"Winter Terrain"
			"prefab"		"terrain"
			"visuals"
			{
				"asset_modifier"
				{
					"type"		"npc_material_override"
					"asset"		"materials/creeps/melee.vmat"
					"modifier"		"materials/creeps/melee_winter.vmat"
				}
				"asset_modifier"
				{
					"type"		"npc_material_override"
					"asset"		"materials/models/creeps/roshan/roshan_color.vmat"
					"modifier"		"materials/models/creeps/roshan/roshan_color_winter.vmat"
				}
				"asset_modifier"
				{
					"type"		"map_override"
					"modifier"		"maps/dota_winter.vmap"
				}
			}
		}
		"801"
		{
			"name"		"Default Roshan"
			"prefab"		"roshan"
			"baseitem"		"1"
		}
		"900"
		{
			"name"		"Cosmic Roshan"
			"prefab"		"roshan"
			"visuals" { }
		}
	}
}"#;

    fn patch(id: &str, block: Vec<u8>) -> SchemaPatch {
        SchemaPatch { id: id.into(), block, assets: Vec::new(), source: "pick".into() }
    }

    fn look() -> SchemaPatch {
        patch("900", b"\"900\"\r\n{\r\n\"prefab\" \"roshan\"\r\n\"baseitem\" \"1\"\r\n}".to_vec())
    }

    fn block_of(list: &[SchemaPatch], id: &str) -> String {
        latin1(&list.iter().find(|p| p.id == id).unwrap().block)
    }

    #[test]
    fn a_roshan_look_is_not_repainted_by_the_terrain_worn_or_any_other() {
        // the terrain picked in the app is the default one dressed in its visuals
        let mut list = vec![patch("590", base_item_patch(TABLE, "590", "600").unwrap()), look()];
        keep_look(TABLE, &mut list).unwrap();
        for id in ["590", "600"] {
            let block = block_of(&list, id);
            assert!(!block.contains("roshan_color"), "{id}");
            assert!(block.contains("melee_winter.vmat") && block.contains("maps/dota_winter.vmap"), "{id}");
        }
        let patches: Vec<Patch> =
            list.iter().map(|p| Patch { id: p.id.clone(), block: p.block.clone(), source: p.source.clone() }).collect();
        let merged = merge(TABLE, &patches).unwrap();
        assert!(merged.conflicts.is_empty() && merged.missing.is_empty());
        assert_eq!(count_items(&merged.text).unwrap(), 4);
    }

    #[test]
    fn plain_roshan_keeps_the_terrain_s_colours() {
        let mut list = vec![patch("590", base_item_patch(TABLE, "590", "600").unwrap())];
        keep_look(TABLE, &mut list).unwrap();
        assert_eq!(list.len(), 1);
        assert!(block_of(&list, "590").contains("roshan_color_winter.vmat"));
    }
}
