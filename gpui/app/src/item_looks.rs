//! A hero's saved looks (renderer/views/item-looks.ts), kept in the settings under `itemLooks`
//! as the Electron app keeps them, and the random ones (renderer/catalog/builder/random-look.ts).

use serde_json::{Value, json};

use crate::item_choice::option_of;
use crate::items_data::{ItemSet, ItemsData};

/// What the hero wears now, pick by pick (wornPicks).
pub fn worn_picks(data: &ItemsData, slots: &[usize]) -> Vec<Value> {
    slots
        .iter()
        .filter_map(|&i| {
            let s = data.slots.get(i)?;
            let item = s.picked.as_ref()?;
            let name = option_of(s, item).map_or(item.clone(), |o| o.name.to_string());
            let mut p = json!({ "slot": s.slot, "itemId": item, "name": name });
            if !s.picked_effect.is_empty() {
                p["effectId"] = json!(s.picked_effect);
            }
            if !s.picked_target.is_empty() {
                p["targetItemId"] = json!(s.picked_target);
            }
            Some(p)
        })
        .collect()
}

fn same_pick(a: &Value, b: &Value) -> bool {
    ["slot", "itemId", "effectId", "targetItemId"].iter().all(|k| a[*k].as_str().unwrap_or("") == b[*k].as_str().unwrap_or(""))
}

/// The hero wears exactly this look: its picks, and nothing else of the builder's.
pub fn look_is_on(look: &Value, worn: &[Value]) -> bool {
    let picks = look["picks"].as_array().map(Vec::as_slice).unwrap_or_default();
    !picks.is_empty() && picks.len() == worn.len() && picks.iter().all(|p| worn.iter().any(|w| same_pick(p, w)))
}

/// The id a new look gets: `look-` and the time in base 36.
pub fn look_id(mut ms: u64) -> String {
    let mut out = vec![];
    while ms > 0 || out.is_empty() {
        out.push(char::from_digit((ms % 36) as u32, 36).unwrap_or('0'));
        ms /= 36;
    }
    format!("look-{}", out.iter().rev().collect::<String>())
}

#[derive(Clone, Copy, PartialEq)]
pub enum RandomMode {
    Fill,
    All,
    Top,
}

/// Dice for the random looks: 0 to 1, one not included (xorshift, seeded by the clock).
pub fn dice() -> impl FnMut() -> f64 {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64);
    let mut x = now | 1;
    move || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        (x >> 11) as f64 / (1u64 << 53) as f64
    }
}

fn draw<T: Copy>(list: &[T], rand: &mut impl FnMut() -> f64) -> Option<T> {
    (!list.is_empty()).then(|| list[((rand() * list.len() as f64) as usize).min(list.len() - 1)])
}

/// randomPicks: the look to wear whole, what stays and what is new, or None when the mode has
/// nothing to change. Only a slot that dresses the body takes part, and with `noted` (the item
/// table is patched) an item known to be broken is never drawn.
pub fn random_picks(
    data: &ItemsData,
    slots: &[usize],
    mode: RandomMode,
    noted: bool,
    rand: &mut impl FnMut() -> f64,
) -> Option<Vec<Value>> {
    let (mut out, mut changed) = (vec![], false);
    for &i in slots {
        let Some(s) = data.slots.get(i) else { continue };
        let now = worn_picks(data, &[i]).pop();
        let takes = s.empty_id().is_some() && (mode != RandomMode::Fill || now.is_none());
        let mut pool: Vec<usize> = (0..s.options.len())
            .filter(|&o| {
                let o = &s.options[o];
                takes
                    && !(noted && o.note.as_ref().is_some_and(|n| n.0 == "broken"))
                    && (mode != RandomMode::Top || matches!(o.rarity.as_deref(), Some("arcana" | "immortal")))
            })
            .collect();
        // a different item than the one on, when the slot has another to give
        if pool.len() > 1 {
            pool.retain(|&o| s.picked.as_ref() != Some(&s.options[o].id));
        }
        if let Some(o) = draw(&pool, rand).map(|o| &s.options[o]) {
            out.push(json!({ "slot": s.slot, "itemId": o.id, "name": o.name.as_ref() }));
            changed = true;
        } else if let Some(now) = now {
            out.push(now);
        }
    }
    changed.then_some(out)
}

/// randomSet: a set that goes on whole, other than the one worn.
pub fn random_set(data: &ItemsData, hero: &str, rand: &mut impl FnMut() -> f64) -> Option<ItemSet> {
    let mut whole: Vec<&ItemSet> = data.sets_of(hero).filter(|s| s.pieces > 0 && s.wears.len() == s.pieces).collect();
    if whole.len() > 1 {
        whole.retain(|s| !data.set_is_on(s));
    }
    draw(&whole, rand).cloned()
}

/// logic.ts namesHero: a catalog mod's name carries the hero's, by words without punctuation.
pub fn names_hero(name: &str, hero: &str) -> bool {
    let words = |s: &str| {
        let s = s.to_lowercase().replace(['\'', '’'], "");
        let w: Vec<&str> = s.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).collect();
        format!(" {} ", w.join(" "))
    };
    let h = words(hero);
    !h.trim().is_empty() && words(name).contains(&h)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item_choice::tests::slot;

    fn data() -> ItemsData {
        let mut d = ItemsData {
            slots: vec![slot("head", Some("1"), "fire"), slot("weapon", None, ""), slot("belt", None, "")],
            ..Default::default()
        };
        d.slots[1].options[0].rarity = Some("arcana".into());
        d.slots[1].options[1].note = Some(("broken".into(), "x".into()));
        d.slots[2].ability_fx = true;
        d
    }

    #[test]
    fn a_look_is_on_only_with_the_same_effects_and_nothing_more() {
        let d = data();
        let worn = worn_picks(&d, &[0, 1, 2]);
        assert_eq!(worn, vec![json!({ "slot": "item:axe:head", "itemId": "1", "name": "Item 1", "effectId": "fire" })]);
        assert!(look_is_on(&json!({ "picks": worn }), &worn));
        assert!(!look_is_on(&json!({ "picks": [{ "slot": "item:axe:head", "itemId": "1" }] }), &worn));
        assert!(!look_is_on(&json!({ "picks": [] }), &[]));
    }

    #[test]
    fn filling_keeps_what_is_on_and_skips_what_is_broken_or_bodiless() {
        let d = data();
        for at in [0., 0.5, 0.99] {
            let picks = random_picks(&d, &[0, 1, 2], RandomMode::Fill, true, &mut || at).unwrap();
            assert_eq!(picks.len(), 2);
            assert_eq!(picks[0]["effectId"], "fire");
            assert_ne!(picks[1]["itemId"], "2");
        }
        assert!(random_picks(&d, &[0], RandomMode::Fill, true, &mut || 0.).is_none());
    }

    #[test]
    fn a_shake_gives_another_item_and_the_top_only_arcanas() {
        let d = data();
        let all = random_picks(&d, &[0], RandomMode::All, true, &mut || 0.).unwrap();
        assert_ne!(all[0]["itemId"], "1");
        let top = random_picks(&d, &[0, 1], RandomMode::Top, true, &mut || 0.9).unwrap();
        assert_eq!((top[0]["itemId"].as_str(), top[1]["itemId"].as_str()), (Some("1"), Some("1")));
    }

    #[test]
    fn a_mod_names_its_hero_by_words() {
        assert!(names_hero("Natures Prophet Allfather", "Nature's Prophet"));
        assert!(names_hero("Anti Mage X", "Anti-Mage"));
        assert!(!names_hero("Axel", "Axe"));
    }

    #[test]
    fn an_id_is_the_time_in_base_36() {
        assert_eq!(look_id(36), "look-10");
    }
}
