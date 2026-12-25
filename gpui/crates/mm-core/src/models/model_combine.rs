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

/// The body with a set that names no material; None: not a model this reads, one with no list of
/// sets to add to, or one that has the set already.
pub fn with_own_materials(body: &[u8]) -> Result<Option<Vec<u8>>, String> {
    let e = |e: &dyn std::fmt::Display| e.to_string();
    let mut kv = kv3::read(resource::data_block(body).map_err(|x| e(&x))?).map_err(|x| e(&x))?;
    let Some(Node { value: Value::Array { items, .. }, .. }) = kv.root.get_mut("m_materialGroups") else {
        return Ok(None);
    };
    if items.iter().any(|g| named(g).is_some_and(|n| n.eq_ignore_ascii_case(SET))) {
        return Ok(None);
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
        assert!(with_own_materials(&list(vec![])).unwrap().is_none(), "no set to add beside");
    }
}
