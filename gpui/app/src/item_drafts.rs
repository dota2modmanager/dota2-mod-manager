//! The choices waiting in a hero's window of the item builder (renderer/views/item-drafts.ts): what
//! was chosen on one slot stays while the player goes to others, and the one button puts them all on
//! in one write (`cosmetics:pickMany`).

use std::collections::HashMap;

use serde_json::{Value, json};

use crate::item_choice::{Choice, option_of};
use crate::items_data::{ItemSlot, ItemsData};

/// What a slot wears, as far as a waiting choice cares: the record that wears it, and all it wears.
type Worn = (Option<String>, Choice);

fn worn(slot: &ItemSlot) -> Worn {
    (slot.record_id.clone(), Choice::live(slot))
}

struct Draft {
    choice: Choice,
    /// what the slot wore when it was chosen
    base: Worn,
}

/// By the slot's own name: an index into ItemsData does not outlive a fresh reading of the items.
#[derive(Default)]
pub struct Drafts(HashMap<String, Draft>);

impl Drafts {
    /// What the slot's pane shows: the choice waiting, or what is on.
    pub fn of(&self, slot: &ItemSlot) -> Choice {
        self.0.get(&slot.slot).map_or_else(|| Choice::live(slot), |d| d.choice.clone())
    }

    /// Change the slot's choice; one that comes back to what is on waits no more.
    pub fn change(&mut self, slot: &ItemSlot, change: impl FnOnce(&mut Choice)) {
        let mut choice = self.of(slot);
        change(&mut choice);
        if choice.is_on(slot) {
            self.0.remove(&slot.slot);
        } else {
            self.0.insert(slot.slot.clone(), Draft { choice, base: worn(slot) });
        }
    }

    /// The item waiting on a slot, "" for the game's own.
    pub fn on(&self, slot: &ItemSlot) -> Option<&str> {
        self.0.get(&slot.slot).map(|d| d.choice.item.as_str())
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
                let c = &self.0.get(&slot.slot)?.choice;
                if c.item.is_empty() {
                    return Some(json!({ "slot": slot.slot, "itemId": "" }));
                }
                let name = option_of(slot, &c.item)?.name;
                let mut pick =
                    json!({ "slot": slot.slot, "itemId": c.item, "name": name.as_ref(), "effectId": c.effect_key(slot) });
                if !c.target.is_empty() {
                    pick["targetItemId"] = json!(c.target);
                }
                Some(pick)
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
    use crate::item_choice::tests::slot;

    fn data() -> ItemsData {
        ItemsData {
            slots: vec![slot("head", Some("1"), "fire"), slot("weapon", None, ""), slot("belt", None, "")],
            ..Default::default()
        }
    }

    #[test]
    fn every_slots_choice_waits_in_the_slots_order() {
        let (data, mut d) = (data(), Drafts::default());
        d.change(&data.slots[1], |c| {
            c.item = "2".into();
            c.toggle_effect("snow");
            c.target = "3".into();
        });
        d.change(&data.slots[0], |c| c.choose(&data.slots[0], ""));
        assert_eq!(
            d.waiting(&data, &[0, 1, 2]),
            vec![
                json!({ "slot": "item:axe:head", "itemId": "" }),
                json!({ "slot": "item:axe:weapon", "itemId": "2", "name": "Item 2", "effectId": "snow", "targetItemId": "3" }),
            ]
        );
        // another hero's slots are not asked about
        assert!(d.waiting(&data, &[2]).is_empty());
    }

    #[test]
    fn what_is_on_already_does_not_wait() {
        let (data, mut d) = (data(), Drafts::default());
        d.change(&data.slots[0], |c| c.toggle_effect("snow"));
        assert_eq!(d.waiting(&data, &[0]).len(), 1);
        d.change(&data.slots[0], |c| c.toggle_effect("snow"));
        d.change(&data.slots[1], |c| c.choose(&data.slots[1], ""));
        assert!(d.waiting(&data, &[0, 1, 2]).is_empty());
    }

    #[test]
    fn a_slot_that_changed_lets_its_choice_go() {
        let (mut data, mut d) = (data(), Drafts::default());
        d.change(&data.slots[0], |c| c.item = "2".into());
        d.change(&data.slots[1], |c| c.item = "2".into());
        data.slots[0] = slot("head", Some("2"), "fire");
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
