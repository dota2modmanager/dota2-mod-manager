//! The control points an item gives its effects (`particle_control_point`: the blue of Sven's blade).
//! Without the item table the game starts an effect by the "preview" configuration in the effect's
//! own file, which has values of the effect's makers there (that blade came out white). The item's
//! values go into the file in their place.

use std::collections::HashMap;

use crate::hero_preview_picks::preview_control_points;
use crate::kv::{self, KvError};
use crate::kv3::{Node, Value};

/// A point's number and what it is set to.
pub type Point = (i64, [f64; 3]);

fn number(ty: u8, raw: Vec<u8>) -> Node {
    Node::new(Value::Number { ty, cell: None, type_at: None, raw: Some(raw.into()) })
}

fn driver((index, at): &Point) -> Node {
    let word = |v: &str| Node::new(Value::Str(v.into()));
    let at = at.iter().map(|v| number(5, v.to_le_bytes().to_vec())).collect();
    let members = [
        ("m_iControlPoint", number(11, (*index as i32).to_le_bytes().to_vec())),
        ("m_iAttachType", word("PATTACH_WORLDORIGIN")),
        ("m_vecOffset", Node::new(Value::Array { items: at, element: None, ty: 0 })),
        ("m_entityName", word("self")),
    ];
    let members: indexmap::IndexMap<String, Node> = members.into_iter().map(|(k, v)| (k.into(), v)).collect();
    Node::new(Value::Object(members.into()))
}

/// The points of an item's visuals (one style's), by the effect's compiled path.
pub fn points_of(visuals: &[u8]) -> Result<Vec<(String, Point)>, String> {
    if visuals.is_empty() {
        return Ok(vec![]);
    }
    Ok(preview_control_points(visuals)?.into_iter().map(|(at, index, value)| (format!("{at}_c"), (index, value))).collect())
}

/// The same points with their colours moved to the chosen one. Nothing in the table says which points are
/// colours: a colour is written in bytes and has more than one part, a switch ("1 0 0") or a size
/// ("100 0 0") has not.
pub fn painted(points: &[Point], target: [f64; 3]) -> Vec<Point> {
    let color = |v: &[f64; 3]| {
        let within = v.iter().all(|c| (0.0..=255.0).contains(c)) && v.iter().any(|c| *c >= 32.0);
        within && v.iter().filter(|c| **c > 0.0).count() > 1
    };
    let moved = |v: [f64; 3]| if color(&v) { crate::recolor::shade(v, target, None) } else { v };
    points.iter().map(|(index, v)| (*index, moved(*v))).collect()
}

/// An item's block for the item table, with the points of its painted effects moved as `painted` moves them:
/// the game takes a point from the table over the one in the effect's file. `colors` by the effect's
/// compiled path. None when nothing in it changes.
pub fn painted_block(block: &[u8], colors: &HashMap<String, [f64; 3]>) -> Result<Option<Vec<u8>>, String> {
    let err = |e: KvError| e.to_string();
    if memchr::memmem::find(block, b"particle_control_point").is_none() {
        return Ok(None);
    }
    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    for visuals in kv::children(block, kv::block_bounds(block, 0).map_err(err)?).map_err(err)? {
        let Some(body) = visuals.body.filter(|_| visuals.key.eq_ignore_ascii_case(b"visuals")) else { continue };
        for modifier in kv::children(block, body).map_err(err)? {
            let Some(body) = modifier.body else { continue };
            let fields = kv::children(block, body).map_err(err)?;
            let field = |key: &str| fields.iter().find(|f| f.key.eq_ignore_ascii_case(key.as_bytes()));
            let text = |key: &str| field(key).and_then(|f| f.value).map(kv::latin1).unwrap_or_default();
            if !text("type").eq_ignore_ascii_case("particle_control_point") {
                continue;
            }
            let effect = text("asset").replace('\\', "/").to_lowercase();
            let Some(color) = colors.get(&format!("{}_c", effect.trim_end_matches("_c"))) else { continue };
            let Some((place, value)) = field("cp_position").and_then(|f| Some((f, f.value?))) else { continue };
            let numbers: Vec<f64> = kv::latin1(value).split_whitespace().filter_map(|v| v.parse().ok()).collect();
            let Ok(at) = <[f64; 3]>::try_from(numbers) else { continue };
            let next = painted(&[(0, at)], *color)[0].1;
            if next != at {
                let [r, g, b] = next.map(|v| v.round());
                edits.push((place.start, place.end, format!("\"cp_position\" \"{r} {g} {b}\"")));
            }
        }
    }
    if edits.is_empty() {
        return Ok(None);
    }
    let mut out = block.to_vec();
    for (start, end, text) in edits.into_iter().rev() {
        out.splice(start..end, text.into_bytes());
    }
    Ok(Some(out))
}

/// An effect's file with these points set in each of its configurations.
pub fn with_points(file: &[u8], points: &[Point]) -> Result<Vec<u8>, String> {
    let data = crate::resource::data_block(file).map_err(|e| e.to_string())?;
    let mut kv = crate::kv3::read(data).map_err(|e| e.to_string())?;
    let set: Vec<Option<f64>> = points.iter().map(|(i, _)| Some(*i as f64)).collect();
    let mut drivers: Vec<Vec<Node>> = Vec::new();
    for config in kv.root.get("m_controlPointConfigurations").map(Node::items).unwrap_or(&[]) {
        let own = config.get("m_drivers").map(Node::items).unwrap_or(&[]);
        let kept = own.iter().filter(|d| !set.contains(&Some(d.get("m_iControlPoint").and_then(|n| kv.number_of(n)).unwrap_or(0.0))));
        drivers.push(kept.cloned().chain(points.iter().map(driver)).collect());
    }
    if drivers.is_empty() {
        return Err("the effect has no control point configuration".into());
    }
    if let Some(Node { value: Value::Array { items, .. }, .. }) = kv.root.get_mut("m_controlPointConfigurations") {
        for (config, items) in items.iter_mut().zip(drivers) {
            if let Value::Object(m) = &mut config.value {
                m.insert("m_drivers".into(), Node::new(Value::Array { items, element: None, ty: 0 }));
            }
        }
    }
    let next = crate::kv3::write(&kv).map_err(|e| e.to_string())?;
    crate::resource::replace(file, "DATA", 0, &next).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_says_the_painted_colours_of_an_effect() {
        let block = br#""1" { "visuals" {
            "asset_modifier1" { "type" "particle_control_point" "asset" "particles/A.vpcf" "control_point_number" "1" "cp_position" "58 118 255" }
            "asset_modifier2" { "type" "particle_control_point" "asset" "particles/a.vpcf" "control_point_number" "2" "cp_position" "1 0 0" }
            "asset_modifier3" { "type" "particle_control_point" "asset" "particles/b.vpcf" "control_point_number" "1" "cp_position" "58 118 255" }
        } }"#;
        let colors = HashMap::from([("particles/a.vpcf_c".to_string(), [255.0, 0.0, 0.0])]);
        let made = painted_block(block, &colors).unwrap().unwrap();
        let points = points_of(&made[kv::block_bounds(&made, 0).unwrap().0 + 1..]).unwrap();
        let [r, g, b] = points[0].1 .1;
        assert!(r > g && r > b, "red now: {:?}", points[0]);
        assert_eq!(points[1].1, (2, [1.0, 0.0, 0.0]), "a switch is no colour");
        assert_eq!(points[2].1, (1, [58.0, 118.0, 255.0]), "another effect keeps its own");
        assert_eq!(painted_block(block, &HashMap::new()).unwrap(), None);
    }
    use crate::kv3::Block;

    #[test]
    fn a_painted_effect_takes_the_colour_and_keeps_its_switches() {
        // Sven's Vigil Triumph in blue, with a switch and a size as other items write them
        let own = [(1, [58.0, 118.0, 255.0]), (2, [1.0, 0.0, 0.0]), (26, [100.0, 0.0, 0.0]), (26, [1.0, 1.5, 1.0])];
        let red = painted(&own, [255.0, 0.0, 0.0]);
        assert_eq!(red[1..], own[1..]);
        let (index, [r, g, b]) = red[0];
        assert_eq!((index, r, g == b), (1, 255.0, true));
        assert!(g < 80.0, "{g}");
    }

    fn list(items: Vec<Node>) -> Node {
        Node::new(Value::Array { items, element: None, ty: 0 })
    }

    fn map(members: Vec<(&str, Node)>) -> Node {
        let members: indexmap::IndexMap<String, Node> = members.into_iter().map(|(k, v)| (k.into(), v)).collect();
        Node::new(Value::Object(members.into()))
    }

    /// Each driver's point and offset in the first configuration.
    fn driven(file: &[u8]) -> Vec<(f64, Vec<f64>)> {
        let kv = crate::kv3::read(crate::resource::data_block(file).unwrap()).unwrap();
        let config = &kv.root.get("m_controlPointConfigurations").unwrap().items()[0];
        let number = |n: Option<&Node>| n.and_then(|n| kv.number_of(n)).unwrap_or(0.0);
        let drivers = config.get("m_drivers").unwrap().items().iter();
        drivers
            .map(|d| {
                let at = d.get("m_vecOffset").map(Node::items).unwrap_or(&[]);
                (number(d.get("m_iControlPoint")), at.iter().map(|v| number(Some(v))).collect())
            })
            .collect()
    }

    #[test]
    fn an_items_points_take_the_place_of_the_makers() {
        let own = map(vec![("m_entityName", Node::new(Value::Str("self".into())))]);
        let config = map(vec![
            ("m_name", Node::new(Value::Str("preview".into()))),
            ("m_drivers", list(vec![own, driver(&(1, [255.0; 3])), driver(&(2, [1.0, 0.0, 0.0]))])),
        ]);
        let root = map(vec![("m_controlPointConfigurations", list(vec![config]))]);
        let file = crate::resource::made(&[("DATA", crate::kv3::write(&Block::made(root)).unwrap())]);
        let visuals = br#""visuals" {
            "asset_modifier" { "type" "particle_control_point" "asset" "particles/a.vpcf" "control_point_number" "1" "cp_position" "58 118 255" "style" "0" }
            "asset_modifier" { "type" "particle_control_point" "asset" "particles/a.vpcf" "control_point_number" "2" "cp_position" "0 0 0" "style" "0" }
            "asset_modifier" { "type" "particle_control_point" "asset" "particles/a.vpcf" "control_point_number" "1" "cp_position" "9 9 9" "style" "1" }
        }"#;
        let points = points_of(visuals).unwrap();
        assert!(points.iter().all(|(at, _)| at == "particles/a.vpcf_c"));
        let points: Vec<Point> = points.into_iter().map(|(_, p)| p).collect();
        let made = with_points(&file, &points).unwrap();
        let wanted = vec![(0.0, vec![]), (1.0, vec![58.0, 118.0, 255.0]), (2.0, vec![0.0; 3])];
        assert_eq!(driven(&made), wanted);
        assert_eq!(driven(&with_points(&made, &points).unwrap()), wanted, "twice is as once");
        let bare = crate::resource::made(&[("DATA", crate::kv3::write(&Block::made(map(vec![]))).unwrap())]);
        assert!(with_points(&bare, &points).is_err());
    }

    /// On the game's own files (MM_TEST_PAK01): Sven's Vigil Triumph is blue in its first style and
    /// orange in its second, and the pak of the pick has the effect with that colour in it.
    #[test]
    fn vigil_triumph_brings_its_colour_without_the_table() {
        let Ok(pak) = std::env::var("MM_TEST_PAK01") else { return };
        let ix = crate::vpk::Index::open(std::path::Path::new(&pak)).unwrap();
        let read = |p: &str| ix.read(p).ok().flatten();
        let text = read(crate::schema::SCHEMA_REL).unwrap();
        let (start, end) = crate::schema::find_item(&text, "9449", None).unwrap().unwrap();
        let mut patch = crate::schema_build::TablePatch::worn_pick("9449", &text[start..end], false);
        let own = "models/items/sven/sven_ti7_immortal_sword/sven_ti7_immortal_sword.vmdl_c";
        patch.own = Some(own.into());
        patch.assets = Some(vec![crate::vpk::entry_at(own, read(own).unwrap().into())]);
        let made = crate::item_files::item_files(&[patch], &[], &read, None).unwrap();
        assert!(!made.left.iter().any(|l| l.what.iter().any(|w| w == "its effect points")), "{:?}", made.left);
        let at = "particles/econ/items/sven/sven_ti7_sword/sven_ti7_sword_ambient.vpcf_c";
        let effect = made.entries.iter().find(|en| en.path() == at).expect("the effect is in the pak");
        assert!(driven(&effect.data).contains(&(1.0, vec![58.0, 118.0, 255.0])));
        let second = crate::item_files::points_in_style(&text[start..end], 1).unwrap();
        assert!(second.contains(&(at.into(), (1, [255.0, 50.0, 10.0]))), "{second:?}");
    }
}
