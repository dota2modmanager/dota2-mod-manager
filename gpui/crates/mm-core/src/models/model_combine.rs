//! A match sews the hero and what it wears into one model, all but the items the table marks
//! `skip_model_combine`, and draws every sewn piece with the first material of the body, only its
//! four pictures the piece's own: whatever else its material does (a glow, a scroll, a colour of
//! its own, another shader) is lost. The game's own pieces are made for that, an item put under a
//! stock piece's path is not: Spectre's blue arcana got red hair, a glowing shoulder went flat.
//!
//! The body can name the material the others are drawn with in a material set of that name, and one
//! that names none leaves every piece its own (read in client.dll of 2026-12-23, seen in a match).

use crate::kv3::{self, Node, Value};
use crate::resource;

/// The set the game looks for.
const SET: &str = "ModelCombineMaterial";

fn named(set: &Node) -> Option<&str> {
    set.get("m_name").and_then(Node::as_str)
}

/// A set of the game's kind: its name, and the materials it draws with.
fn made_set(name: &str, materials: &[String]) -> Node {
    let text = |s: &str| Node::new(Value::Str(s.into()));
    // a material is a resource's name, and flagged as one
    let items = materials.iter().map(|m| Node { flag: 1, ..text(m) }).collect();
    let list = Node::new(Value::Array { items, element: None, ty: 8 });
    Node::new(Value::Object(Box::new([("m_name".to_string(), text(name)), ("m_materials".to_string(), list)].into())))
}

/// The body with a set that names no material; None: not a model this reads, one that draws with
/// nothing, or one that has the set already. A body in one look alone lists no set at all (a
/// persona's, Juggernaut's): the materials it draws with become its first.
pub fn with_own_materials(body: &[u8]) -> Result<Option<Vec<u8>>, String> {
    let e = |e: &dyn std::fmt::Display| e.to_string();
    let mut kv = kv3::read(resource::data_block(body).map_err(|x| e(&x))?).map_err(|x| e(&x))?;
    let drawn = crate::model_parts::materials_drawn(body)?;
    let Some(Node { value: Value::Array { items, .. }, .. }) = kv.root.get_mut("m_materialGroups") else {
        return Ok(None);
    };
    if items.iter().any(|g| named(g).is_some_and(|n| n.eq_ignore_ascii_case(SET))) {
        return Ok(None);
    }
    if items.is_empty() && !drawn.is_empty() {
        items.push(made_set("default", &drawn));
    }
    let Some(mut set) = items.first().cloned() else { return Ok(None) };
    match set.get_mut("m_name").map(|n| &mut n.value) {
        Some(Value::Str(name)) => *name = SET.into(),
        _ => return Ok(None),
    }
    match set.get_mut("m_materials").map(|n| &mut n.value) {
        Some(Value::Array { items, .. }) if !items.is_empty() => {
            for m in items.iter_mut() {
                let Value::Str(path) = &mut m.value else { return Ok(None) };
                path.clear();
            }
        }
        _ => return Ok(None),
    }
    items.push(set);
    let next = kv3::write(&kv).map_err(|x| e(&x))?;
    Ok(Some(resource::replace(body, "DATA", 0, &next).map_err(|x| e(&x))?))
}

/// The four pictures of its own a sewn piece keeps.
const KEPT: [&str; 4] = ["g_tColor", "g_tNormal", "g_tMasks1", "g_tMasks2"];

/// The material a match would draw a sewn piece with: the body's, with the piece's own pictures. For
/// the pieces the game does sew in, once the body leaves every piece its own (with_own_materials):
/// Monkey King's stock armour is teal under the second style of his arcana, and stayed gold. None
/// where the two are not of the hero shader, or a picture has no place in the body's. A piece cut out
/// by its picture's transparency keeps its own material in the game where the body is not cut so:
/// under the body's, the torn hem of Juggernaut's belt closed up.
pub fn drawn_as(body: &[u8], piece: &[u8]) -> Option<Vec<u8>> {
    let (b, p) = (crate::loadout_material::read_loadout_material(Some(body))?, crate::loadout_material::read_loadout_material(Some(piece))?);
    if ![&b, &p].iter().all(|m| m.shader.eq_ignore_ascii_case("hero.vfx")) {
        return None;
    }
    let cut = |m: &crate::loadout_material::NativeMaterial| m.ints.get("F_ALPHA_TEST").is_some_and(|v| *v != 0.0);
    if cut(&p) && !cut(&b) {
        return None;
    }
    let mut to = std::collections::HashMap::new();
    for name in KEPT {
        match (b.textures.get(name), p.textures.get(name)) {
            // one picture in two places of the body's cannot become two
            (Some(from), Some(own)) => {
                if to.insert(from.to_lowercase(), own.clone()).is_some_and(|o| o != *own) {
                    return None;
                }
            }
            (None, None) => {}
            _ => return None,
        }
    }
    let kept = |n: &str| b.textures.iter().any(|(k, v)| !KEPT.contains(&k.as_str()) && v.eq_ignore_ascii_case(n));
    if to.keys().any(|n| kept(n)) {
        return None;
    }
    let mut out = resource::renamed(body, &|n| to.get(&n.to_lowercase()).cloned());
    // an older material is a C struct: it names a picture by its id alone
    if resource::blocks(&out).ok()?.iter().any(|b| b.name == "NTRO") {
        let ids: Vec<([u8; 8], [u8; 8])> = resource::references(body)
            .ok()?
            .iter()
            .filter_map(|n| Some((resource::resource_id(n).to_le_bytes(), resource::resource_id(to.get(&n.to_lowercase())?).to_le_bytes())))
            .collect();
        let mut data = resource::data(&out, "DATA", 0).ok()?.to_vec();
        for word in data.as_chunks_mut::<8>().0 {
            if let Some((_, new)) = ids.iter().find(|(old, _)| *old == *word) {
                word.copy_from_slice(new);
            }
        }
        out = resource::replace(&out, "DATA", 0, &data).ok()?;
    }
    let now = crate::loadout_material::read_loadout_material(Some(&out))?;
    KEPT.iter().all(|k| now.textures.get(*k) == p.textures.get(*k)).then_some(out)
}

#[cfg(test)]
mod tests {
    use indexmap::IndexMap;

    use super::*;

    fn node(v: Value) -> Node {
        Node::new(v)
    }
    fn text(s: &str) -> Node {
        node(Value::Str(s.into()))
    }
    fn object(members: Vec<(&str, Node)>) -> Node {
        let map: IndexMap<String, Node> = members.into_iter().map(|(k, v)| (k.to_string(), v)).collect();
        node(Value::Object(map.into()))
    }

    fn sets(model: &[u8]) -> Vec<(String, Vec<String>)> {
        let kv = kv3::read(resource::data_block(model).unwrap()).unwrap();
        let of = |g: &Node| g.get("m_materials").unwrap().items().iter().map(|m| m.as_str().unwrap().to_string()).collect();
        let list = kv.root.get("m_materialGroups").unwrap().items();
        list.iter().map(|g| (named(g).unwrap().to_string(), of(g))).collect()
    }

    /// On the game's own files (MM_TEST_PAK01): Monkey King's stock armour goes by the material of his
    /// arcana's second style, with its own pictures.
    #[test]
    fn a_sewn_piece_goes_by_the_bodys_material() {
        let Ok(pak) = std::env::var("MM_TEST_PAK01") else { return };
        let ix = crate::vpk::Index::open(std::path::Path::new(&pak)).unwrap();
        let file = |n: &str| ix.read(&format!("materials/models/heroes/monkey_king/{n}.vmat_c")).ok().flatten().unwrap();
        let read = |f: &[u8]| crate::loadout_material::read_loadout_material(Some(f)).unwrap();
        let (body, armour) = (file("monkey_king_arcana_style1"), file("monkey_king_armor"));
        let made = read(&drawn_as(&body, &armour).unwrap());
        let (body, armour) = (read(&body), read(&armour));
        for k in KEPT {
            assert_eq!(made.textures.get(k), armour.textures.get(k), "{k}");
        }
        assert_eq!((&made.floats, &made.vectors), (&body.floats, &body.vectors));
        assert_eq!(made.textures.get("g_tFresnelWarp"), body.textures.get("g_tFresnelWarp"));
    }

    /// On the game's own files (MM_TEST_PAK01): the hem of the Belt of the Bladeform Aesthete is torn.
    #[test]
    fn a_piece_with_a_torn_edge_keeps_its_material() {
        let Ok(pak) = std::env::var("MM_TEST_PAK01") else { return };
        let ix = crate::vpk::Index::open(std::path::Path::new(&pak)).unwrap();
        let file = |n: &str| ix.read(&format!("materials/models/{n}.vmat_c")).ok().flatten().unwrap();
        let body = file("heroes/juggernaut/juggernaut_torso");
        let belt = file("items/juggernaut/armor_for_the_favorite_legs/armor_for_the_favorite_legs");
        assert!(drawn_as(&body, &belt).is_none());
        // his arcana's body is cut out itself, and the game draws the plain legs by it
        let arcana = file("items/juggernaut/arcana/juggernaut_arcana_torso");
        assert!(drawn_as(&arcana, &file("heroes/juggernaut/juggernaut_pants")).is_some());
    }

    /// Reported 2026-12-25: a blue Spectre arcana was red in a match, and only there.
    #[test]
    fn a_body_leaves_the_pieces_sewn_to_it_their_materials() {
        let list = |items: Vec<Node>| {
            let mut root = kv3::read(&resource::made_kv3(&[("m_name", "models/hero.vmdl")])).unwrap().root;
            let Value::Object(map) = &mut root.value else { panic!() };
            map.insert("m_materialGroups".into(), node(Value::Array { items, element: None, ty: 8 }));
            resource::made(&[("DATA", kv3::write(&kv3::Block::made(root)).unwrap())])
        };
        let plain = object(vec![
            ("m_name", text("default")),
            ("m_materials", node(Value::Array { items: vec![text("materials/a.vmat"), text("materials/b.vmat")], element: None, ty: 8 })),
        ]);
        let made = with_own_materials(&list(vec![plain])).unwrap().unwrap();
        let want = |name: &str, a: &str, b: &str| (name.to_string(), vec![a.to_string(), b.to_string()]);
        assert_eq!(sets(&made), [want("default", "materials/a.vmat", "materials/b.vmat"), want(SET, "", "")]);
        assert!(with_own_materials(&made).unwrap().is_none(), "added once");
        assert!(with_own_materials(&list(vec![])).unwrap().is_none(), "it draws with nothing");
    }

    /// On the game's own files (MM_TEST_PAK01): the Oracle Automaton's cloak was lined with red and
    /// Bristlebot's boiler glowed blue, for their bodies list no set to put this one beside.
    #[test]
    fn a_body_that_lists_no_set_gets_its_own_first() {
        let Ok(pak) = std::env::var("MM_TEST_PAK01") else { return };
        let ix = crate::vpk::Index::open(std::path::Path::new(&pak)).unwrap();
        for at in ["oracle/oracle_carnival/oracle_carnival_base_body", "bristleback/bristlebot/bristlebot"] {
            let body = ix.read(&format!("models/items/{at}.vmdl_c")).unwrap().unwrap();
            let drawn = crate::model_parts::materials_drawn(&body).unwrap();
            assert!(sets(&body).is_empty() && !drawn.is_empty(), "{at}");
            let made = with_own_materials(&body).unwrap().unwrap();
            let blank = vec![String::new(); drawn.len()];
            assert_eq!(sets(&made), [("default".to_string(), drawn), (SET.to_string(), blank)]);
        }
    }
}
