//! The choices waiting in a hero's window of the item builder (renderer/views/item-drafts.ts): what
//! was chosen on one slot stays while the player goes to others, and the one button puts them all on
//! in one write (`cosmetics:pickMany`).

use std::collections::HashMap;

use serde_json::{json, Value};

use crate::items_data::{ItemSlot, ItemsData};

/// What a slot wears, as far as a waiting choice cares: the item, and the record that wears it.
type Worn = (Option<String>, Option<String>);

fn worn(slot: &ItemSlot) -> Worn {
    (slot.picked.clone(), slot.record_id.clone())
}

struct Draft {
    /// the item chosen, "" for the game's own back
    item: String,
    /// what the slot wore when it was chosen
    base: Worn,
}

/// By the slot's own name: an index into ItemsData does not outlive a fresh reading of the items.
#[derive(Default)]
pub struct Drafts(HashMap<String, Draft>);

impl Drafts {
    pub fn choose(&mut self, slot: &ItemSlot, item: String) {
        if item == slot.picked.as_deref().unwrap_or("") {
            // what is on already: nothing waits
            self.0.remove(&slot.slot);
        } else {
            self.0.insert(slot.slot.clone(), Draft { item, base: worn(slot) });
        }
    }

    /// The item waiting on a slot, "" for the game's own.
    pub fn on(&self, slot: &ItemSlot) -> Option<&str> {
        self.0.get(&slot.slot).map(|d| d.item.as_str())
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }

    /// Let go of the choices whose slot changed another way (they went on, a set, a take-off).
    pub fn settle(&mut self, data: &ItemsData) {
        self.0.retain(|name, d| data.slots.iter().any(|s| &s.slot == name && worn(s) == d.base));
    }

    /// The choices waiting on these slots, in the slots' order, as `cosmetics:pickMany` takes them.
    pub fn waiting(&self, data: &ItemsData, slots: &[usize]) -> Vec<Value> {
        slots
            .iter()
            .filter_map(|&i| {
                let slot = data.slots.get(i)?;
                let item = self.on(slot)?;
                let name = slot.options.iter().find(|o| o.id == item).map_or("", |o| o.name.as_ref());
                Some(json!({ "slot": slot.slot, "itemId": item, "name": name }))
            })
            .collect()
    }
}

/// The prefix of a hero's slots, "item:axe:", out of one of them.
pub fn hero_prefix(slot: &str) -> &str {
    slot.rfind(':').map_or("", |i| &slot[..=i])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::items_data::ItemOption;

    fn slot(name: &str, picked: Option<&str>) -> ItemSlot {
        let option = |id: &str| ItemOption { id: id.into(), name: format!("Item {id}").into(), rarity: None };
        ItemSlot {
            slot: format!("item:axe:{name}"),
            label: name.to_string().into(),
            icon: String::new(),
            options: vec![option("1"), option("2")],
            picked: picked.map(str::to_string),
            record_id: picked.map(|p| format!("r{p}")),
        }
    }

    fn data() -> ItemsData {
        ItemsData { slots: vec![slot("head", Some("1")), slot("weapon", None), slot("belt", None)], ..Default::default() }
    }

    #[test]
    fn every_slots_choice_waits_in_the_slots_order() {
        let (data, mut d) = (data(), Drafts::default());
        d.choose(&data.slots[1], "2".into());
        d.choose(&data.slots[0], String::new());
        assert_eq!(
            d.waiting(&data, &[0, 1, 2]),
            vec![
                json!({ "slot": "item:axe:head", "itemId": "", "name": "" }),
                json!({ "slot": "item:axe:weapon", "itemId": "2", "name": "Item 2" }),
            ]
        );
        // another hero's slots are not asked about
        assert!(d.waiting(&data, &[2]).is_empty());
    }

    #[test]
    fn what_is_on_already_does_not_wait() {
        let (data, mut d) = (data(), Drafts::default());
        d.choose(&data.slots[0], "2".into());
        d.choose(&data.slots[0], "1".into());
        d.choose(&data.slots[1], String::new());
        assert!(d.waiting(&data, &[0, 1, 2]).is_empty());
    }

    #[test]
    fn a_slot_that_changed_lets_its_choice_go() {
        let (mut data, mut d) = (data(), Drafts::default());
        d.choose(&data.slots[0], "2".into());
        d.choose(&data.slots[1], "2".into());
        data.slots[0] = slot("head", Some("2"));
        d.settle(&data);
        assert_eq!(d.on(&data.slots[0]), None);
        assert_eq!(d.on(&data.slots[1]), Some("2"));
    }

    #[test]
    fn the_heros_prefix_is_the_slot_without_its_last_part() {
        assert_eq!(hero_prefix("item:axe:head"), "item:axe:");
        assert_eq!(hero_prefix("weather"), "");
    }
}
