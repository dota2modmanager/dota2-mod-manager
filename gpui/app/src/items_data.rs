//! The item builder's answer (`cosmetics:slots`, renderer/catalog/types.ts CosmeticSlot and
//! CosmeticSet) read into what the Items page draws: heroes by attribute, each hero's slots and
//! their items, and the item sets.

use gpui::{rgb, Hsla, SharedString};
use serde_json::Value;

#[derive(Clone, Default)]
pub struct ItemOption {
    pub id: String,
    pub name: SharedString,
    pub rarity: Option<String>,
    /// the year it came out, "" when the game does not say
    pub year: String,
    /// its styles by name, none for an item with one look
    pub styles: Vec<String>,
    /// it has an effect of its own, which another item of the slot can wear
    pub fx: bool,
    /// it changes a sound of the hero's, or his voice
    pub sound: bool,
    /// it changes the hero's portrait or icon, which can be taken without its model
    pub pictures: bool,
    /// how the pick plays through the item table (arcana_notes.rs): "issues", "broken" or
    /// "untested", and the words
    pub note: Option<(String, String)>,
}

#[derive(Default)]
pub struct ItemSlot {
    pub slot: String,
    pub label: SharedString,
    /// the slot's glyph (Material Symbols), from the builder
    pub icon: String,
    pub options: Vec<ItemOption>,
    /// the item worn on it, and the library record that wears it
    pub picked: Option<String>,
    pub record_id: Option<String>,
    /// the record's effect key (item_choice.rs), and the item it is drawn instead of
    pub picked_effect: String,
    pub picked_target: String,
    /// the player's own item on it in Dota (`cosmetics:worn`)
    pub in_dota: Option<String>,
    /// the hero's own item on it
    pub target_id: Option<String>,
    /// a persona's slot: the one it is picked in (false), or one of the persona's own (true)
    pub persona: Option<bool>,
    /// an ability's effects, a slot without a model
    pub ability_fx: bool,
    /// the form of the hero its items dress (CosmeticSlot.form), 0 for the plain one
    pub form: u64,
    /// id and name of each effect it offers, None until `cosmetics:effects` said
    pub effects: Option<Vec<(String, String)>>,
}

impl ItemSlot {
    /// item-builder.ts emptyOption: the slot worn empty, its own stock item picked for it. Not for
    /// a persona's slot or an ability's effects, which have no model of their own to hide.
    pub fn empty_id(&self) -> Option<&str> {
        self.target_id.as_deref().filter(|_| self.persona.is_none() && !self.ability_fx)
    }

    /// The stock item is on with effects over it. Picked with none, it is the slot worn empty.
    pub fn stock_with_effects(&self) -> bool {
        self.empty_id().is_some() && self.picked.as_deref() == self.empty_id() && !self.picked_effect.is_empty()
    }

    /// The name of what is picked on it.
    pub fn picked_name(&self) -> Option<SharedString> {
        if self.stock_with_effects() {
            return Some(crate::L!("Стандартный").into());
        }
        crate::item_choice::option_of(self, self.picked.as_deref()?).map(|o| o.name)
    }
}

pub struct ItemHero {
    pub id: String,
    pub label: SharedString,
    pub attr: String,
    /// the slots on offer now, indices into ItemsData::slots, and all it has (`offer_slots`)
    pub slots: Vec<usize>,
    pub all: Vec<usize>,
}

#[derive(Clone, Default)]
pub struct ItemSet {
    pub id: String,
    pub name: SharedString,
    pub hero: String,
    /// pieces the builder can put on, of all of them
    pub fit: usize,
    pub pieces: usize,
    /// slot and item of each piece it can put on
    pub wears: Vec<(String, String)>,
    pub rarity: Option<String>,
    /// when it came out, "2019-05-01"; "" when the game does not say
    pub date: String,
    pub event: String,
    pub event_name: String,
    /// how many looks its richest piece has
    pub styles: usize,
}

impl ItemSet {
    pub fn year(&self) -> &str {
        self.date.get(..4).unwrap_or("")
    }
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
    /// the heroes' ids by their label's letters, made at the first lookup (`hero_id_of`)
    pub by_letters: std::cell::OnceCell<std::collections::HashMap<String, String>>,
}

impl ItemSlot {
    /// The player's own item on this slot, where an effect can go on it: seen while nothing is picked
    /// over it, and never the empty one.
    pub fn own_item(&self) -> Option<&str> {
        let id = self.in_dota.as_deref().filter(|id| self.picked.is_none() && self.empty_id() != Some(id))?;
        self.options.iter().any(|o| o.id == id).then_some(id)
    }
}

impl ItemsData {
    pub fn hero(&self, id: &str) -> Option<&ItemHero> {
        self.heroes.iter().find(|h| h.id == id)
    }

    pub fn worn(&self, hero: &ItemHero) -> usize {
        hero.slots.iter().filter(|&&i| self.slots[i].picked.is_some()).count()
    }

    /// logic.ts withPersonas: a hero with a persona on shows the persona's slots alone, and one
    /// without shows its plain slots and the one to pick a persona in.
    pub fn offer_slots(&mut self) {
        for h in &mut self.heroes {
            let on = h.all.iter().any(|&i| self.slots[i].persona == Some(false) && self.slots[i].picked.is_some());
            h.slots = h.all.iter().copied().filter(|&i| if on { self.slots[i].persona.is_some() } else { self.slots[i].persona != Some(true) }).collect();
        }
    }

    /// A hero's sets: none with a persona on, whose own items are all it wears.
    pub fn sets_of(&self, hero: &str) -> impl Iterator<Item = &ItemSet> {
        let persona = self
            .hero(hero)
            .is_some_and(|h| h.all.iter().any(|&i| self.slots[i].persona == Some(false) && self.slots[i].picked.is_some()));
        self.sets.iter().filter(move |s| !persona && s.hero == hero)
    }

    /// logic.ts setIsOn: each piece the builder puts on is on, whatever effects it carries.
    pub fn set_is_on(&self, set: &ItemSet) -> bool {
        !set.wears.is_empty()
            && set.wears.iter().all(|(slot, item)| self.slots.iter().any(|s| &s.slot == slot && s.picked.as_ref() == Some(item)))
    }

    /// Whether the slots say exactly these looks are on, by their records and slots.
    pub fn says(&self, on: &[(String, String)]) -> bool {
        let gone = |s: &ItemSlot| s.record_id.as_deref().is_some_and(|r| !on.iter().any(|(id, _)| id == r));
        let missing = |(id, slot): &(String, String)| self.slots.iter().any(|s| &s.slot == slot && s.record_id.as_ref() != Some(id));
        !self.slots.iter().any(gone) && !on.iter().any(missing)
    }

    /// The record each slot's pick is drawn instead of, by the record's id (`mods:list`).
    pub fn note_targets(&mut self, targets: &std::collections::HashMap<String, String>) {
        for s in &mut self.slots {
            s.picked_target = s.record_id.as_ref().and_then(|id| targets.get(id)).cloned().unwrap_or_default();
        }
    }

    /// The answer of `cosmetics:worn`.
    pub fn note_worn(&mut self, worn: &std::collections::HashMap<String, String>) {
        for s in &mut self.slots {
            s.in_dota = worn.get(&s.slot).cloned();
        }
    }

    /// Effects read before, kept through a fresh reading of the slots, which comes without them.
    pub fn keep_effects(&mut self, old: &ItemsData) {
        for s in self.slots.iter_mut().filter(|s| s.effects.is_none()) {
            s.effects = old.slots.iter().find(|o| o.slot == s.slot).and_then(|o| o.effects.clone());
        }
    }

    /// The answer of `cosmetics:effects`: slot by slot, the choice of none left out.
    pub fn read_effects(&mut self, v: &Value) {
        for s in &mut self.slots {
            if let Some(list) = v[s.slot.as_str()].as_array() {
                let pair = |e: &Value| Some((text(&e["id"])?, e["name"].as_str()?.to_string()));
                s.effects = Some(list.iter().filter_map(pair).collect());
            }
        }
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
    let labels = data.by_letters.get_or_init(|| {
        let mut m = std::collections::HashMap::new();
        for h in &data.heroes {
            m.entry(letters(&h.label)).or_insert_with(|| h.id.clone());
        }
        m
    });
    let by_label = |k: &str| labels.get(k).cloned();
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

fn option(o: &Value) -> Option<ItemOption> {
    let names = |v: &Value| v.as_array().into_iter().flatten().filter_map(|s| s.as_str().map(str::to_string)).collect::<Vec<_>>();
    Some(ItemOption {
        id: text(&o["id"])?,
        name: o["name"].as_str().unwrap_or("?").to_string().into(),
        rarity: o["rarity"].as_str().map(str::to_string),
        year: o["date"].as_str().and_then(|d| d.get(..4)).unwrap_or("").to_string(),
        styles: Some(names(&o["styles"])).filter(|s| s.len() > 1).unwrap_or_default(),
        fx: o["fx"] == true,
        sound: o["sound"] == true,
        pictures: o["pictures"] == true,
        note: text(&o["note"]["status"]).zip(text(&o["note"]["text"])),
    })
}

pub fn parse_items(v: &Value) -> ItemsData {
    let attrs = &v["heroAttrs"];
    let mut data = ItemsData {
        attrs: attrs
            .as_object()
            .map(|o| o.iter().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string()))).collect())
            .unwrap_or_default(),
        ..Default::default()
    };
    for s in v["slots"].as_array().into_iter().flatten() {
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
                ..Default::default()
            });
            continue;
        }
        let Some(hero) = s["heroIds"].get(0).and_then(Value::as_str) else { continue };
        let label = s["slotLabel"].as_str().unwrap_or("").to_string();
        let options = s["options"].as_array().into_iter().flatten().filter_map(option).collect();
        let ix = data.slots.len();
        data.slots.push(ItemSlot {
            slot: s["slot"].as_str().unwrap_or("").to_string(),
            label: label.into(),
            icon,
            options,
            picked: text(&s["picked"]),
            record_id: text(&s["recordId"]),
            picked_effect: text(&s["pickedEffect"]).unwrap_or_default(),
            picked_target: String::new(),
            in_dota: None,
            target_id: text(&s["targetId"]),
            persona: s["persona"].is_object().then(|| s["persona"]["part"] == true),
            ability_fx: s["abilityFx"].as_f64().is_some_and(|n| n != 0.),
            form: s["form"].as_u64().unwrap_or(0),
            effects: None,
        });
        match data.heroes.iter_mut().find(|h| h.id == hero) {
            Some(h) => h.all.push(ix),
            None => data.heroes.push(ItemHero {
                id: hero.to_string(),
                label: s["heroLabel"].as_str().unwrap_or(hero).to_string().into(),
                attr: attrs[hero].as_str().unwrap_or("all").to_string(),
                slots: vec![],
                all: vec![ix],
            }),
        }
    }
    data.offer_slots();
    data.heroes.sort_by(|a, b| a.label.cmp(&b.label));
    for st in v["sets"].as_array().into_iter().flatten() {
        let Some(hero) = st["heroIds"].get(0).and_then(Value::as_str) else { continue };
        let pieces = st["pieces"].as_array().map_or(0, Vec::len);
        let wears = st["pieces"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|p| p["fits"] == true)
            .filter_map(|p| Some((text(&p["slot"])?, text(&p["itemId"])?)))
            .collect();
        data.sets.push(ItemSet {
            id: text(&st["id"]).unwrap_or_default(),
            name: st["name"].as_str().unwrap_or("?").to_string().into(),
            hero: hero.to_string(),
            fit: st["fit"].as_u64().map_or(pieces, |n| n as usize),
            pieces,
            wears,
            rarity: st["rarity"].as_str().filter(|r| !r.is_empty()).map(str::to_string),
            date: st["date"].as_str().unwrap_or("").to_string(),
            event: st["event"].as_str().unwrap_or("").to_string(),
            event_name: st["eventName"].as_str().unwrap_or("").to_string(),
            styles: st["styles"].as_u64().unwrap_or(1) as usize,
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
        "seasonal" => 0xfff34f,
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
        let says = |on: &[(&str, &str)]| d.says(&on.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect::<Vec<_>>());
        assert!(says(&[("r1", "item:axe:head"), ("r9", "a slot not shown")]));
        assert!(!says(&[]), "taken off in My mods");
        assert!(!says(&[("r2", "item:axe:head")]), "another put on");
        assert!(!says(&[("r1", "item:axe:head"), ("r3", "item:axe:weapon")]));
        assert_eq!((d.sets[0].id.as_str(), d.sets[0].fit, d.sets[0].pieces), ("7", 1, 2));
    }

    #[test]
    fn a_persona_on_shows_its_own_slots_alone() {
        let slot = |name: &str, persona: Value, picked: Value| {
            json!({ "slot": format!("item:axe:{name}"), "kind": "item-effect", "heroIds": ["axe"], "persona": persona,
                "targetId": "4", "options": [{ "id": "1", "name": "One", "styles": ["A", "B"], "date": "2020-01-02" }], "picked": picked })
        };
        let read = |picked: Value| {
            parse_items(&json!({
                "slots": [slot("head", Value::Null, Value::Null), slot("persona", json!({ "part": false }), picked),
                    slot("head_p", json!({ "part": true }), Value::Null)],
                "sets": [{ "id": 1, "heroIds": ["axe"], "pieces": [{ "fits": true, "slot": "item:axe:head", "itemId": "1" }] }],
            }))
        };
        let (off, mut on) = (read(Value::Null), read(json!("1")));
        assert_eq!((off.hero("axe").unwrap().slots.clone(), off.sets_of("axe").count()), (vec![0, 1], 1));
        assert_eq!((on.hero("axe").unwrap().slots.clone(), on.sets_of("axe").count()), (vec![1, 2], 0));
        on.slots[1].picked = None;
        on.offer_slots();
        assert_eq!(on.hero("axe").unwrap().slots, vec![0, 1]);
        let o = &off.slots[0].options[0];
        assert_eq!((o.styles.len(), o.year.as_str(), off.slots[0].empty_id(), off.slots[1].empty_id()), (2, "2020", Some("4"), None));
        assert!(!off.set_is_on(&off.sets[0]));
    }

    #[test]
    fn effects_come_apart_and_outlive_a_fresh_reading() {
        let v = json!({ "slots": [{ "slot": "item:axe:head", "kind": "item-effect", "heroIds": ["axe"], "recordId": "r1" }] });
        let mut d = parse_items(&v);
        d.read_effects(&json!({ "item:axe:head": [{ "id": "", "name": "None" }, { "id": "fire", "name": "Fire" }] }));
        let mut again = parse_items(&v);
        again.keep_effects(&d);
        assert_eq!(again.slots[0].effects.as_ref().unwrap(), &vec![("fire".to_string(), "Fire".to_string())]);
        again.note_targets(&[("r1".to_string(), "55".to_string())].into());
        assert_eq!(again.slots[0].picked_target, "55");
    }
}
