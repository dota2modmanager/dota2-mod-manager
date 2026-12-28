//! What is chosen on a slot of the item builder, and the rules around it
//! (renderer/catalog/builder/logic.ts): the item, the effects on top, another item's effect, the
//! item's style and the item it is drawn instead of. A record keeps the middle three in one
//! string, its effect key: 'fire,snow,from-7365,style-2'.

use crate::items_data::{ItemOption, ItemSlot};

/// A slot's choice, as its pane holds it (item-builder.ts SlotState).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Choice {
    /// the item, "" for the game's own
    pub item: String,
    pub effects: Vec<String>,
    /// the item of the slot whose effect the chosen one wears, "" for none
    pub donor: String,
    pub style: usize,
    /// the item it is drawn instead of, "" for the hero's default
    pub target: String,
    /// the hero's portrait and icons of the item alone, without its model
    pub pictures: bool,
}

fn number_after(token: &str, prefix: &str) -> Option<String> {
    token.strip_prefix(prefix).filter(|n| !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit())).map(str::to_string)
}

impl Choice {
    /// What the slot wears now.
    pub fn live(slot: &ItemSlot) -> Choice {
        let Some(item) = slot.picked.clone() else { return Choice::default() };
        // the stock item with effects is the game's own card with something on it
        let item = if slot.stock_with_effects() { String::new() } else { item };
        Choice::with_key(item, &slot.picked_effect, slot.picked_target.clone())
    }

    /// A choice out of its item, its effect key and what it is drawn instead of.
    pub fn with_key(item: String, key: &str, target: String) -> Choice {
        let mut c = Choice { item, target, ..Default::default() };
        for token in key.split(',').filter(|t| !t.is_empty()) {
            if let Some(n) = number_after(token, "style-") {
                c.style = n.parse().unwrap_or(0);
            } else if let Some(n) = number_after(token, "from-") {
                c.donor = n;
            } else if token == mm_core::PICTURES_ONLY {
                c.pictures = true;
            } else {
                c.effects.push(token.to_string());
            }
        }
        c
    }

    /// logic.ts effectKey: the effects in the order the slot offers them, the donor, the style. An
    /// effect the slot does not offer is dropped, unless what it offers has not been read yet.
    pub fn effect_key(&self, slot: &ItemSlot) -> String {
        let mut out: Vec<String> = match &slot.effects {
            Some(offered) => offered.iter().filter(|(id, _)| self.effects.contains(id)).map(|(id, _)| id.clone()).collect(),
            None => self.effects.clone(),
        };
        if self.pictures {
            out.push(mm_core::PICTURES_ONLY.into());
        }
        if !self.donor.is_empty() {
            out.push(format!("from-{}", self.donor));
        }
        if self.style > 0 {
            out.push(format!("style-{}", self.style));
        }
        out.join(",")
    }

    /// Another item on the slot (item-builder.ts choose): the effects stay with it, its style is
    /// its first, or the one it is on in.
    pub fn choose(&mut self, slot: &ItemSlot, id: &str) {
        let plain = id.is_empty() || slot.empty_id() == Some(id);
        self.item = id.to_string();
        self.pictures = false;
        if id.is_empty() || self.target == id {
            self.target.clear();
        }
        if plain {
            // the stock item takes no effects, nor does an empty slot
            self.effects.clear();
        }
        if plain || self.donor == id {
            self.donor.clear();
        }
        self.style = if slot.picked.as_deref() == Some(id) { Choice::live(slot).style } else { 0 };
    }

    /// An effect on or off; "" takes them all off.
    pub fn toggle_effect(&mut self, id: &str) {
        if id.is_empty() {
            self.effects.clear();
        } else if let Some(at) = self.effects.iter().position(|e| e == id) {
            self.effects.remove(at);
        } else {
            self.effects.push(id.to_string());
        }
    }

    /// Whether putting it on would change nothing.
    pub fn is_on(&self, slot: &ItemSlot) -> bool {
        let live = Choice::live(slot);
        self.item == live.item
            && self.target == live.target
            && self.effect_key(slot) == live.effect_key(slot)
    }

    /// The button's glyph and words for this one choice (logic.ts stagedItemAction).
    pub fn action(&self, slot: &ItemSlot) -> (&'static str, &'static str) {
        let live = Choice::live(slot);
        let key = |c: &Choice| Choice { style: 0, ..c.clone() }.effect_key(slot);
        if self.is_on(slot) {
            ("check", "Надето")
        } else if self.item.is_empty() && self.effect_key(slot).is_empty() {
            ("undo", "Вернуть стандартный")
        } else if self.item != live.item {
            ("checkroom", "Надеть")
        } else if self.target != live.target {
            ("swap_horiz", "Сохранить замену")
        } else if key(self) != key(&live) {
            ("auto_awesome", "Сохранить эффекты")
        } else {
            ("palette", "Сохранить стиль")
        }
    }
}

/// The slot's option by id, the empty slot's own among them.
pub fn option_of(slot: &ItemSlot, id: &str) -> Option<ItemOption> {
    if !id.is_empty() && slot.empty_id() == Some(id) {
        return Some(ItemOption { id: id.to_string(), name: crate::L!("Пусто").into(), ..Default::default() });
    }
    slot.options.iter().find(|o| o.id == id).cloned()
}

/// The shelves of the effects tab, in their order, with their words.
pub const SHELVES: [(&str, &str); 4] =
    [("kinetic", "Кинетические камни"), ("unusual", "Необычные"), ("seasonal", "Сезонные"), ("courier", "От курьеров")];

fn unusual_number(id: &str) -> Option<u32> {
    id.strip_prefix("unusual-")?.parse().ok()
}

/// logic.ts effectGroup: the game's numbers from 800 up are the seasonal ones.
pub fn effect_group(id: &str) -> &'static str {
    match id {
        _ if id.starts_with("kinetic-") => "kinetic",
        "frostbloom" | "snow" | "bubbles" => "seasonal",
        "sand-storm" | "ghost" => "courier",
        _ if unusual_number(id).is_some_and(|n| n >= 800) => "seasonal",
        _ => "unusual",
    }
}

/// A shelf's effects that the search leaves: the builder's own first, then the game's by name.
pub fn shelf(effects: &[(String, String)], group: &str, q: &str) -> Vec<(String, String)> {
    let q = q.trim().to_lowercase();
    let mut out: Vec<(String, String)> = effects
        .iter()
        .filter(|(id, name)| effect_group(id) == group && (q.is_empty() || name.to_lowercase().contains(&q)))
        .cloned()
        .collect();
    out.sort_by_key(|(id, name)| match unusual_number(id) {
        Some(_) => (1, name.to_lowercase()),
        None => (0, String::new()),
    });
    out
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn slot(name: &str, picked: Option<&str>, effect: &str) -> ItemSlot {
        let option = |id: &str| ItemOption { id: id.into(), name: format!("Item {id}").into(), ..Default::default() };
        let fx = |id: &str| (id.to_string(), id.to_string());
        ItemSlot {
            slot: format!("item:axe:{name}"),
            label: name.to_string().into(),
            options: vec![option("1"), option("2"), option("3")],
            picked: picked.map(str::to_string),
            picked_effect: effect.to_string(),
            record_id: picked.map(|p| format!("r{p}")),
            target_id: Some("9".into()),
            effects: Some(vec![fx("fire"), fx("snow"), fx("unusual-61")]),
            ..Default::default()
        }
    }

    #[test]
    fn a_records_key_reads_into_a_choice_and_back() {
        let s = slot("head", Some("1"), "fire,snow,from-7365,style-2");
        let c = Choice::live(&s);
        assert_eq!((c.donor.as_str(), c.style, c.effects.len()), ("7365", 2, 2));
        assert_eq!(c.effect_key(&s), "fire,snow,from-7365,style-2");
        assert!(c.is_on(&s));
    }

    #[test]
    fn an_arcanas_pictures_alone_are_in_the_key_and_go_with_the_item() {
        let s = slot("head", Some("1"), "pictures,style-1");
        let mut c = Choice::live(&s);
        assert!(c.pictures && c.effects.is_empty());
        assert_eq!(c.effect_key(&s), "pictures,style-1");
        c.choose(&s, "2");
        assert!(!c.pictures);
    }

    #[test]
    fn the_key_follows_the_slots_order_and_waits_for_what_it_offers() {
        let mut s = slot("head", None, "");
        let c = Choice { item: "1".into(), effects: vec!["snow".into(), "gone".into(), "fire".into()], ..Default::default() };
        assert_eq!(c.effect_key(&s), "fire,snow");
        s.effects = None;
        assert_eq!(c.effect_key(&s), "snow,gone,fire");
    }

    #[test]
    fn another_item_keeps_the_effects_and_the_empty_slot_takes_none() {
        let s = slot("head", Some("1"), "fire,from-2,style-1");
        let mut c = Choice::live(&s);
        c.choose(&s, "2");
        assert_eq!((c.effects.len(), c.donor.as_str(), c.style), (1, "", 0));
        c.choose(&s, "1");
        assert_eq!(c.style, 1);
        c.choose(&s, "9");
        assert!(c.effects.is_empty());
        assert_eq!(c.action(&s).1, "Надеть");
    }

    #[test]
    fn the_button_names_what_it_would_change() {
        let s = slot("head", Some("1"), "fire");
        let mut c = Choice::live(&s);
        assert_eq!(c.action(&s).1, "Надето");
        c.style = 1;
        assert_eq!(c.action(&s).1, "Сохранить стиль");
        c.toggle_effect("snow");
        assert_eq!(c.action(&s).1, "Сохранить эффекты");
        c.target = "3".into();
        assert_eq!(c.action(&s).1, "Сохранить замену");
        c.choose(&s, "");
        assert_eq!(c.action(&s).1, "Вернуть стандартный");
    }

    #[test]
    fn effects_go_on_their_shelves() {
        assert_eq!(effect_group("kinetic-4"), "kinetic");
        assert_eq!(effect_group("unusual-826"), "seasonal");
        assert_eq!(effect_group("unusual-61"), "unusual");
        assert_eq!(effect_group("ghost"), "courier");
        let fx = |id: &str, n: &str| (id.to_string(), n.to_string());
        let all = [fx("unusual-2", "Zeta"), fx("unusual-1", "Alpha"), fx("fire", "Trail")];
        let names: Vec<String> = shelf(&all, "unusual", "").into_iter().map(|e| e.1).collect();
        assert_eq!(names, ["Trail", "Alpha", "Zeta"]);
        assert_eq!(shelf(&all, "unusual", "zet").len(), 1);
    }
}
