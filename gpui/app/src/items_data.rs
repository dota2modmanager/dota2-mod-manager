//! The item builder's answer (`cosmetics:slots`, renderer/catalog/types.ts CosmeticSlot and
//! CosmeticSet) read into what the Items page draws: heroes by attribute, each hero's slots and
//! their items, and the item sets.

use gpui::{rgb, Hsla, SharedString};
use serde_json::Value;

#[derive(Clone)]
pub struct ItemOption {
    pub id: String,
    pub name: SharedString,
    pub rarity: Option<String>,
}

pub struct ItemSlot {
    pub slot: String,
    pub label: SharedString,
    /// the slot's glyph (Material Symbols), from the builder
    pub icon: String,
    pub options: Vec<ItemOption>,
    /// the item worn on it, and the library record that wears it
    pub picked: Option<String>,
    pub record_id: Option<String>,
}

pub struct ItemHero {
    pub id: String,
    pub label: SharedString,
    pub attr: String,
    /// indices into ItemsData::slots
    pub slots: Vec<usize>,
}

#[derive(Clone)]
pub struct ItemSet {
    pub id: String,
    pub name: SharedString,
    pub hero: String,
    /// pieces the builder can put on, of all of them
    pub fit: usize,
    pub pieces: usize,
    pub rarity: Option<String>,
}

#[derive(Default)]
pub struct ItemsData {
    pub slots: Vec<ItemSlot>,
    pub heroes: Vec<ItemHero>,
    /// the game's other looks (weather, terrain, couriers...), indices into `slots`
    pub world: Vec<usize>,
    pub sets: Vec<ItemSet>,
    /// `heroAttrs`: every hero the game knows, by id, to its attribute
    pub attrs: std::collections::HashMap<String, String>,
}

impl ItemsData {
    pub fn hero(&self, id: &str) -> Option<&ItemHero> {
        self.heroes.iter().find(|h| h.id == id)
    }

    pub fn worn(&self, hero: &ItemHero) -> usize {
        hero.slots.iter().filter(|&&i| self.slots[i].picked.is_some()).count()
    }
}

/// catalog/hero-ids.ts heroIdOf: the game's id for a hero the catalog names, by the letters of
/// the name (Natures Prophet is Nature's Prophet), the two the catalog spells its own way, and the
/// id the game would give a hero newer than the item table.
pub fn hero_id_of(name: &str, data: &ItemsData) -> Option<String> {
    let letters = |s: &str| s.to_lowercase().chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>();
    let key = letters(name);
    let alias = match key.as_str() {
        "centaur" => Some("centaurwarrunner"),
        "bexbogg" => Some("bex"),
        _ => None,
    };
    let by_label = |k: &str| data.heroes.iter().find(|h| letters(&h.label) == k).map(|h| h.id.clone());
    if let Some(id) = by_label(&key).or_else(|| alias.and_then(by_label)) {
        return Some(id);
    }
    if let Some(a) = alias.filter(|a| data.attrs.contains_key(*a)) {
        return Some(a.to_string());
    }
    let slug = name
        .to_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join("_");
    data.attrs.contains_key(&slug).then_some(slug)
}

/// The game's hero grid groups, in its order (item_builder_details.rs heroAttrs).
pub const ATTRIBUTES: [(&str, &str); 4] =
    [("str", "Strength"), ("agi", "Agility"), ("int", "Intelligence"), ("all", "Universal")];

fn text(v: &Value) -> Option<String> {
    match v {
        Value::String(s) if !s.is_empty() => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

pub fn parse_items(v: &Value) -> ItemsData {
    let attrs = &v["heroAttrs"];
    let mut data = ItemsData::default();
    data.attrs = attrs
        .as_object()
        .map(|o| o.iter().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string()))).collect())
        .unwrap_or_default();
    for s in v["slots"].as_array().into_iter().flatten() {
        let option = |o: &Value| {
            Some(ItemOption {
                id: text(&o["id"])?,
                name: o["name"].as_str().unwrap_or("?").to_string().into(),
                rarity: o["rarity"].as_str().map(str::to_string),
            })
        };
        // the game's other looks (weather, couriers...): the rail's "Виды из игры"
        let slot = s["slot"].as_str().unwrap_or("");
        let (meta_label, meta_icon) = crate::words::cosmetic_meta(slot);
        let icon = s["icon"].as_str().filter(|i| !i.is_empty()).unwrap_or(meta_icon).to_string();
        if s["kind"] != "item-effect" {
            data.world.push(data.slots.len());
            data.slots.push(ItemSlot {
                slot: slot.to_string(),
                label: s["label"].as_str().filter(|l| !l.is_empty()).map_or(meta_label, str::to_string).into(),
                icon,
                options: s["options"].as_array().into_iter().flatten().filter_map(option).collect(),
                picked: text(&s["picked"]),
                record_id: text(&s["recordId"]),
            });
            continue;
        }
        let Some(hero) = s["heroIds"].get(0).and_then(Value::as_str) else { continue };
        let label = s["slotLabel"].as_str().unwrap_or("").to_string();
        let options = s["options"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|o| {
                Some(ItemOption {
                    id: text(&o["id"])?,
                    name: o["name"].as_str().unwrap_or("?").to_string().into(),
                    rarity: o["rarity"].as_str().map(str::to_string),
                })
            })
            .collect();
        let ix = data.slots.len();
        data.slots.push(ItemSlot {
            slot: s["slot"].as_str().unwrap_or("").to_string(),
            label: label.into(),
            icon,
            options,
            picked: text(&s["picked"]),
            record_id: text(&s["recordId"]),
        });
        match data.heroes.iter_mut().find(|h| h.id == hero) {
            Some(h) => h.slots.push(ix),
            None => data.heroes.push(ItemHero {
                id: hero.to_string(),
                label: s["heroLabel"].as_str().unwrap_or(hero).to_string().into(),
                attr: attrs[hero].as_str().unwrap_or("all").to_string(),
                slots: vec![ix],
            }),
        }
    }
    data.heroes.sort_by(|a, b| a.label.cmp(&b.label));
    for st in v["sets"].as_array().into_iter().flatten() {
        let Some(hero) = st["heroIds"].get(0).and_then(Value::as_str) else { continue };
        let pieces = st["pieces"].as_array().map_or(0, Vec::len);
        data.sets.push(ItemSet {
            id: text(&st["id"]).unwrap_or_default(),
            name: st["name"].as_str().unwrap_or("?").to_string().into(),
            hero: hero.to_string(),
            fit: st["fit"].as_u64().map_or(pieces, |n| n as usize),
            pieces,
            rarity: st["rarity"].as_str().map(str::to_string),
        });
    }
    data
}

/// The game's colour for a rarity key.
pub fn rarity_color(rarity: Option<&str>) -> Option<Hsla> {
    let hex = match rarity? {
        "common" => 0xb0c3d9,
        "uncommon" => 0x5e98d9,
        "rare" => 0x4b69ff,
        "mythical" => 0x8847ff,
        "legendary" => 0xd32ce6,
        "immortal" => 0xe4ae39,
        "arcana" => 0xade55c,
        "ancient" => 0xeb4b4b,
        _ => return None,
    };
    Some(rgb(hex).into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn heroes_gather_their_slots_and_the_world_slots_stand_apart() {
        let v = json!({
            "heroAttrs": { "axe": "str" },
            "slots": [
                { "slot": "weather", "options": [{ "id": "1", "name": "Ash" }] },
                { "slot": "item:axe:head", "kind": "item-effect", "heroIds": ["axe"], "heroLabel": "Axe",
                  "slotLabel": "Head", "options": [{ "id": "12968", "name": "Helm" }], "picked": "12968", "recordId": "r1" },
                { "slot": "item:axe:weapon", "kind": "item-effect", "heroIds": ["axe"], "heroLabel": "Axe",
                  "slotLabel": "Weapon", "options": [], "picked": null, "recordId": null },
            ],
            "sets": [{ "id": 7, "name": "Set", "heroIds": ["axe"], "fit": 1, "pieces": [{}, {}] }],
        });
        let d = parse_items(&v);
        assert_eq!(d.slots.len(), 3);
        assert_eq!(d.world, vec![0]);
        let axe = d.hero("axe").unwrap();
        assert_eq!((axe.attr.as_str(), axe.slots.len(), d.worn(axe)), ("str", 2, 1));
        assert_eq!(d.slots[1].record_id.as_deref(), Some("r1"));
        assert_eq!((d.sets[0].id.as_str(), d.sets[0].fit, d.sets[0].pieces), ("7", 1, 2));
    }
}
