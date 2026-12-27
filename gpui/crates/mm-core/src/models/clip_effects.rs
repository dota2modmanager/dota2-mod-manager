//! Effects a model's clips start by themselves, taken out where they close Dota. Timbersaw's
//! Controlled Burn throws sparks sixteen times in every round of its idle clip. Now and then the game
//! lets go of one such effect while its own list still holds it, and falls when the match is left:
//! about one exit in ten, whether the item table is on or not. Marci's Brightfist Back, with a flower
//! four times a round, closed it every time the hero changed.

use crate::kv3::{self, Node, Value};
use crate::resource;

/// The effects that do it, by their file.
const FALLING: [&str; 2] = [
    "particles/econ/items/shredder/timber_controlled_burn/timber_cb_amb_sp.vpcf",
    "particles/econ/items/marci/marci_lotus_keeper/marci_lotus_back_ambient_flower.vpcf",
];

fn nodes(n: Option<&mut Node>) -> Option<&mut Vec<Node>> {
    match n.map(|n| &mut n.value) {
        Some(Value::Array { items, .. }) => Some(items),
        _ => None,
    }
}

/// The compiled model without the events that start an effect of `FALLING`; None when it has none.
pub fn without_falling(model: &[u8]) -> Result<Option<Vec<u8>>, String> {
    let e = |x: &dyn std::fmt::Display| x.to_string();
    let names = resource::references(model).unwrap_or_default();
    if !names.iter().any(|n| FALLING.contains(&n.as_str())) {
        return Ok(None);
    }
    let mut kv = kv3::read(resource::data(model, "ANIM", 0).map_err(|x| e(&x))?).map_err(|x| e(&x))?;
    let starts_one = |event: &Node| {
        let name = event.get("m_EventData").and_then(|d| d.get("name")).and_then(Node::as_str);
        name.is_some_and(|n| FALLING.contains(&n))
    };
    let mut cut = false;
    for clip in nodes(kv.root.get_mut("m_animArray")).into_iter().flatten() {
        if let Some(events) = nodes(clip.get_mut("m_eventArray")) {
            let had = events.len();
            events.retain(|event| !starts_one(event));
            cut |= events.len() < had;
        }
    }
    if !cut {
        return Ok(None);
    }
    let block = kv3::write(&kv).map_err(|x| e(&x))?;
    resource::replace(model, "ANIM", 0, &block).map(Some).map_err(|x| e(&x))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "needs MM_TEST_PAK01"]
    fn controlled_burn_keeps_its_clips_and_starts_no_sparks() {
        let pak = std::env::var("MM_TEST_PAK01").expect("MM_TEST_PAK01");
        let pak = crate::vpk::Index::open(std::path::Path::new(&pak)).unwrap();
        let read = |p: &str| pak.read(p).unwrap().unwrap();
        let model = read("models/items/shredder/controlled_burn/mesh/controlled_burn_model.vmdl_c");
        let events = |m: &[u8]| {
            let kv = kv3::read(resource::data(m, "ANIM", 0).unwrap()).unwrap();
            let clips = kv.root.get("m_animArray").unwrap().items();
            (clips.len(), clips.iter().map(|c| c.get("m_eventArray").map_or(0, |e| e.items().len())).sum::<usize>())
        };
        let calm = without_falling(&model).unwrap().expect("it has them");
        assert_eq!(events(&model).0, events(&calm).0, "every clip is there");
        assert_eq!(events(&model).1 - events(&calm).1, 16);
        assert_eq!(without_falling(&calm).unwrap(), None, "nothing is left to take out");
        let lotus = read("models/items/marci/marci_lotus_keeper_back/marci_lotus_keeper_back.vmdl_c");
        assert_eq!(events(&lotus).1 - events(&without_falling(&lotus).unwrap().expect("it has them")).1, 4);
        assert_eq!(without_falling(&read("models/heroes/shredder/shredder_hook.vmdl_c")).unwrap(), None);
    }
}
