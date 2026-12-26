//! The choices waiting in a hero's window of the item builder (renderer/views/item-drafts.ts): what
//! was chosen on one slot stays while the player goes to others, and the one button puts them all on
//! in one write (`cosmetics:pickMany`).

use std::collections::HashMap;

use serde_json::{Value, json};

use crate::item_choice::{Choice, option_of};
use crate::items_data::{ItemSet, ItemSlot, ItemsData};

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
        // an effect or a style with no item chosen goes on the one the player wears in Dota, else
        // on the stock one
        if choice.item.is_empty() && (!choice.effects.is_empty() || !choice.donor.is_empty() || choice.style > 0) {
            choice.item = slot.own_item().unwrap_or_default().to_string();
        }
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

    /// A set chosen: each of its pieces waits on its slot, as it is worn where it is on already.
    /// The pieces of the set chosen before go, unless the player put something else in their place.
    pub fn choose_set(&mut self, data: &ItemsData, set: &ItemSet, before: Option<&ItemSet>) {
        if let Some(old) = before {
            self.drop_set(old);
        }
        for (slot, item) in pieces(data, set) {
            self.change(slot, |c| {
                *c = if slot.picked.as_deref() == Some(item) {
                    Choice::live(slot)
                } else {
                    Choice { item: item.to_string(), ..Default::default() }
                }
            });
        }
    }

    /// A whole look to try on (item_looks::random_picks): its items wait on their slots, and what
    /// waited there before is forgotten.
    pub fn try_on(&mut self, data: &ItemsData, picks: &[Value]) {
        self.clear();
        for p in picks {
            let Some(slot) = data.slots.iter().find(|s| p["slot"] == s.slot.as_str()) else { continue };
            let item = p["itemId"].as_str().unwrap_or("");
            if slot.picked.as_deref() != Some(item) {
                self.change(slot, |c| *c = Choice { item: item.to_string(), ..Default::default() });
            }
        }
    }

    /// The hero as a preset has him: its picks with their effects, and the game's own on his other
    /// slots.
    pub fn try_preset(&mut self, data: &ItemsData, slots: &[usize], picks: &[Value]) {
        self.clear();
        let text = |p: &Value, key: &str| p[key].as_str().unwrap_or("").to_string();
        let pick_of = |slot: &ItemSlot| picks.iter().find(|p| p["slot"] == slot.slot.as_str());
        let named = |i: &usize| data.slots.get(*i);
        let elsewhere = data.slots.iter().filter(|s| pick_of(s).is_some());
        for slot in slots.iter().filter_map(named).filter(|s| pick_of(s).is_none()).chain(elsewhere) {
            let want = pick_of(slot).map_or_else(Choice::default, |p| {
                let (item, key) = (text(p, "itemId"), text(p, "effectId"));
                // the stock item with effects is the game's own card with something on it
                let item = if slot.empty_id() == Some(&item) && !key.is_empty() { String::new() } else { item };
                Choice::with_key(item, &key, text(p, "targetItemId"))
            });
            self.change(slot, |c| *c = want);
        }
    }

    /// The set's pieces wait no more; what was chosen instead of one still does.
    pub fn drop_set(&mut self, set: &ItemSet) {
        self.0.retain(|name, d| !set.wears.iter().any(|(slot, item)| slot == name && *item == d.choice.item));
    }

    /// Every piece of the set that has this style, in it; the others in their first.
    pub fn style_set(&mut self, data: &ItemsData, set: &ItemSet, style: usize) {
        for (slot, item) in pieces(data, set) {
            if self.of(slot).item == item {
                let has = option_of(slot, item).is_some_and(|o| style < o.styles.len());
                self.change(slot, |c| c.style = if has { style } else { 0 });
            }
        }
    }

    /// The names of the styles the set's richest piece has, and the one it waits or is on in.
    pub fn set_styles(&self, data: &ItemsData, set: &ItemSet) -> (Vec<String>, usize) {
        let mut most = (vec![], 0);
        for (slot, item) in pieces(data, set) {
            let choice = self.of(slot);
            let styles = option_of(slot, item).map_or(vec![], |o| o.styles);
            if choice.item == item && styles.len() > most.0.len().max(1) {
                most = (styles, choice.style);
            }
        }
        most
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
                let key = c.effect_key(slot);
                if let Some(stock) = slot.empty_id().filter(|_| c.item.is_empty() && !key.is_empty()) {
                    let name = format!("{}: {}", slot.label, crate::L!("Стандартный"));
                    return Some(json!({ "slot": slot.slot, "itemId": stock, "name": name, "effectId": key }));
                }
                if c.item.is_empty() {
                    return Some(json!({ "slot": slot.slot, "itemId": "" }));
                }
                let name = option_of(slot, &c.item)?.name;
                let mut pick =
                    json!({ "slot": slot.slot, "itemId": c.item, "name": name.as_ref(), "effectId": key });
                if !c.target.is_empty() {
                    pick["targetItemId"] = json!(c.target);
                }
                Some(pick)
            })
            .collect()
    }
}

/// The set's pieces, each with its slot.
fn pieces<'a>(data: &'a ItemsData, set: &'a ItemSet) -> impl Iterator<Item = (&'a ItemSlot, &'a str)> {
    set.wears.iter().filter_map(|(slot, item)| Some((data.slots.iter().find(|s| &s.slot == slot)?, item.as_str())))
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
    fn a_presets_hero_is_tried_on_whole() {
        let (data, mut d) = (data(), Drafts::default());
        d.try_preset(&data, &[0, 1, 2], &[json!({ "slot": "item:axe:weapon", "itemId": "2", "effectId": "snow,style-1", "name": "x" })]);
        let of = |i: usize| d.of(&data.slots[i]);
        assert_eq!((of(1).item.as_str(), of(1).style, of(1).effects), ("2", 1, vec!["snow".to_string()]));
        assert_eq!(of(0).item, "", "what he wears now and the preset does not have comes off");
        assert_eq!(d.on(&data.slots[2]), None);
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
    fn an_effect_goes_on_the_item_worn_in_dota() {
        let (mut data, mut d) = (data(), Drafts::default());
        data.slots[1].in_dota = Some("2".into());
        d.change(&data.slots[1], |c| c.toggle_effect("snow"));
        assert_eq!(
            d.waiting(&data, &[1]),
            vec![json!({ "slot": "item:axe:weapon", "itemId": "2", "name": "Item 2", "effectId": "snow" })]
        );
        // a pick over it is what the slot wears then
        data.slots[1].picked = Some("3".into());
        assert_eq!(data.slots[1].own_item(), None);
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

    fn set(wears: &[(&str, &str)]) -> ItemSet {
        ItemSet { wears: wears.iter().map(|(s, i)| (format!("item:axe:{s}"), i.to_string())).collect(), ..Default::default() }
    }

    #[test]
    fn a_set_waits_piece_by_piece_and_another_takes_its_place() {
        let (data, mut d) = (data(), Drafts::default());
        let red = set(&[("head", "1"), ("weapon", "2"), ("belt", "2")]);
        d.choose_set(&data, &red, None);
        // the piece worn already keeps its effect and does not wait
        assert_eq!(d.on(&data.slots[0]), None);
        assert_eq!((d.on(&data.slots[1]), d.on(&data.slots[2])), (Some("2"), Some("2")));
        // a piece swapped for another item stays when the set gives way to the next one
        d.change(&data.slots[2], |c| c.choose(&data.slots[2], "3"));
        d.choose_set(&data, &set(&[("head", "2")]), Some(&red));
        assert_eq!((d.on(&data.slots[0]), d.on(&data.slots[1]), d.on(&data.slots[2])), (Some("2"), None, Some("3")));
    }

    #[test]
    fn a_look_tried_on_replaces_the_one_before_and_leaves_what_is_on() {
        let (data, mut d) = (data(), Drafts::default());
        d.change(&data.slots[2], |c| c.item = "3".into());
        d.try_on(&data, &[json!({ "slot": "item:axe:head", "itemId": "1" }), json!({ "slot": "item:axe:weapon", "itemId": "2" })]);
        assert_eq!((d.on(&data.slots[0]), d.on(&data.slots[1]), d.on(&data.slots[2])), (None, Some("2"), None));
    }

    #[test]
    fn a_sets_style_goes_to_the_pieces_that_have_it() {
        let (mut data, mut d) = (data(), Drafts::default());
        data.slots[1].options[1].styles = vec!["Plain".into(), "Gold".into()];
        let red = set(&[("weapon", "2"), ("belt", "2")]);
        d.choose_set(&data, &red, None);
        d.style_set(&data, &red, 1);
        assert_eq!((d.of(&data.slots[1]).style, d.of(&data.slots[2]).style), (1, 0));
        assert_eq!(d.set_styles(&data, &red), (vec!["Plain".to_string(), "Gold".into()], 1));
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
