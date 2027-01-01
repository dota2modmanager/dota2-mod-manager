//! Shuffle as the window last heard it (renderer/catalog/shuffle/store.ts and rules.ts; mm-core
//! owner/owner_shuffle.rs keeps the lists): which looks are flagged, which categories and heroes
//! are really shuffling, and what is asked again when. Drawn by pages/shuffle.rs.
//!
//! Over all of it stands one setting the core keeps: whether a close of Dota rolls.
//!
//! The core is asked when something that can change the answer has happened, and at no other time:
//! once at the start, when a look goes on or off, when a preset is applied or a saved look deleted,
//! and while something shuffles, when what ReShuffle waits for changes.

use std::collections::{BTreeMap, HashSet};

use serde_json::Value;

use crate::chrome::ToastKind;
use crate::L;

/// A shuffle takes two looks: with one it would put the same look on every time.
pub const ENOUGH: usize = 2;

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Group {
    pub ids: Vec<String>,
    pub on: bool,
}

/// The lists by group: `slot:courier`, `hero:item:axe:`.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Groups(BTreeMap<String, Group>);

/// The group a category's list is kept under.
pub fn group_of(slot: &str) -> String {
    format!("slot:{slot}")
}

/// The group a hero's list of saved looks is kept under; `hero` is the prefix of its slots, "item:axe:".
pub fn hero_group_of(hero: &str) -> String {
    format!("hero:{hero}")
}

/// Whether a look of this slot can be flagged by itself: a hero's items are shuffled as saved looks.
pub fn can_shuffle(slot: &str) -> bool {
    slot != "items" && !slot.starts_with("item:")
}

/// What "Shuffle all" is beside the switch: nothing with too few looks there, and with every look in
/// the list already the way to empty it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum AllButton {
    Hidden,
    Fill,
    Clear,
}

impl Groups {
    pub fn from(v: &Value) -> Groups {
        let ids = |g: &Value| g["ids"].as_array().into_iter().flatten().filter_map(|i| i.as_str().map(str::to_string)).collect();
        Groups(v.as_object().into_iter().flatten().map(|(k, g)| (k.clone(), Group { ids: ids(g), on: g["on"] == true })).collect())
    }

    pub fn ids(&self, group: &str) -> &[String] {
        self.0.get(group).map_or(&[], |g| &g.ids)
    }

    pub fn has(&self, group: &str, id: &str) -> bool {
        self.ids(group).iter().any(|i| i == id)
    }

    /// Whether the group gets another look when Dota closes: its switch on, and enough looks.
    pub fn shuffling(&self, group: &str) -> bool {
        self.0.get(group).is_some_and(|g| g.on && g.ids.len() >= ENOUGH)
    }

    /// Whether anything at all is shuffling: the ReShuffle button is there only then.
    pub fn any_shuffling(&self) -> bool {
        self.0.keys().any(|g| self.shuffling(g))
    }

    pub fn all_button(&self, group: &str, every: &[String]) -> AllButton {
        if every.len() < ENOUGH {
            return AllButton::Hidden;
        }
        let listed: HashSet<&str> = self.ids(group).iter().map(String::as_str).collect();
        if every.iter().all(|id| listed.contains(id.as_str())) { AllButton::Clear } else { AllButton::Fill }
    }
}

/// What a `shuffle:changed` has the window read again.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Reread {
    /// other looks are on: the library and the items
    Looks,
    Lists,
    Nothing,
}

#[derive(Default)]
pub struct Shuffle {
    pub groups: Groups,
    /// a close of Dota changes nothing: only ReShuffle does
    pub by_button: bool,
    /// why ReShuffle cannot be pressed now, in the app's language
    pub refusal: Option<String>,
    /// what was pressed and has not answered yet, by button
    pub busy: HashSet<String>,
    heard: bool,
    reading: bool,
    again: bool,
    /// the looks that were on at the last read of the library
    worn: String,
}

/// The looks that are on, as one string: it changes exactly when a shuffle can have been switched off
/// by hand. The same things the core compares, so a hero's item with another effect counts.
fn worn_signature(list: &Value) -> String {
    let mut worn: Vec<String> = list["installed"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|r| r["categoryId"] == "cosmetic" && r["enabled"] != false)
        .map(|r| ["slot", "itemId", "effectId", "targetItemId"].map(|k| r[k].as_str().unwrap_or("")).join("|"))
        .collect();
    worn.sort();
    worn.join(";")
}

impl Shuffle {
    /// An answer of the core's taken in. True when the lists or the switches are other than they were.
    pub fn take(&mut self, v: &Value) -> bool {
        self.heard = true;
        self.refusal = v["refusal"].as_str().filter(|w| !w.is_empty()).map(str::to_string);
        let groups = Groups::from(&v["groups"]);
        let changed = groups != self.groups;
        self.groups = groups;
        self.by_button = v["onClose"] == false;
        changed
    }

    /// Reads go one at a time: answers come back in any order, and an old one last would leave the
    /// button grey after its build is over. False when one is under way, and another follows it.
    pub fn begin_read(&mut self) -> bool {
        self.again = self.reading;
        !std::mem::replace(&mut self.reading, true)
    }

    /// Whether something happened since the read was asked for, and it has to be asked again.
    pub fn end_read(&mut self) -> bool {
        self.reading = false;
        std::mem::take(&mut self.again)
    }

    /// A change's own answer was taken: a read asked for before it may bring the lists from before.
    pub fn overtaken(&mut self) {
        self.again |= self.reading;
    }

    /// The library was read. Whether the looks on in it can have switched a shuffle off.
    pub fn looks_moved(&mut self, list: &Value) -> bool {
        let worn = worn_signature(list);
        let moved = worn != self.worn;
        self.worn = worn;
        moved && (!self.heard || !self.groups.0.is_empty())
    }

    /// Whether what ReShuffle waits for is worth asking about: with nothing shuffling there is no
    /// button, and nobody to tell that it can be pressed.
    pub fn follows(&self) -> bool {
        !self.heard || self.groups.any_shuffling()
    }

    pub fn told(&self, what: &Value) -> Reread {
        match what.as_str() {
            Some("lists") => Reread::Lists,
            Some("refusal") if self.follows() => Reread::Lists,
            Some("refusal") => Reread::Nothing,
            _ => Reread::Looks,
        }
    }

    /// The ReShuffle button of `group`, or with none the status bar's: not there, or whether it can
    /// be pressed.
    pub fn roll_button(&self, group: Option<&str>) -> Option<bool> {
        let there = group.map_or_else(|| self.groups.any_shuffling(), |g| self.groups.shuffling(g));
        there.then(|| self.refusal.is_none() && !self.busy.contains(&roll_key(group)))
    }

    /// The category the "Shuffled" filter holds, kept with the one it was pressed in: the next
    /// category opens with all its looks, and the filter goes with the last look of the list.
    pub fn filtered(&self, pressed_in: Option<&str>, slot: &str) -> bool {
        pressed_in == Some(slot) && !self.groups.ids(&group_of(slot)).is_empty()
    }
}

/// What a roll is busy under.
pub fn roll_key(group: Option<&str>) -> String {
    format!("roll:{}", group.unwrap_or(""))
}

/// What was asked of the core, for the word on how it went.
#[derive(Clone, Copy, PartialEq)]
pub enum Asked {
    Change,
    All,
    Roll,
}

/// The toast after an answer, if it needs one.
pub fn words(asked: Asked, r: &Result<Value, String>) -> Option<(String, ToastKind)> {
    let v = match r {
        Ok(v) => v,
        Err(e) => return Some((e.clone(), ToastKind::Error)),
    };
    if let Some(e) = v["error"].as_str().filter(|e| !e.is_empty()) {
        return Some((e.to_string(), ToastKind::Error));
    }
    // a cancelled one is told by the build bar, where it was cancelled
    if asked == Asked::Change || v["cancelled"] == true {
        return None;
    }
    if v["rolled"].as_u64().unwrap_or(0) > 0 {
        return Some((L!("Надеты другие образы"), ToastKind::Ok));
    }
    (asked == Asked::Roll).then(|| (L!("Менять нечего"), ToastKind::Info))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn state(v: Value) -> Shuffle {
        let mut s = Shuffle::default();
        s.take(&v);
        s
    }

    fn couriers(ids: &[&str], on: bool, refusal: Value) -> Shuffle {
        state(json!({ "groups": { "slot:courier": { "ids": ids, "on": on } }, "refusal": refusal }))
    }

    fn all(ids: &[&str]) -> Vec<String> {
        ids.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn a_heros_items_shuffle_as_saved_looks_only() {
        assert!(can_shuffle("courier") && can_shuffle("weather"));
        assert!(!can_shuffle("items") && !can_shuffle("item:axe:head"));
        assert_eq!((group_of("courier").as_str(), hero_group_of("item:axe:").as_str()), ("slot:courier", "hero:item:axe:"));
    }

    #[test]
    fn one_look_is_listed_and_does_not_shuffle() {
        let one = couriers(&["10"], true, Value::Null);
        assert_eq!(one.groups.ids("slot:courier").len(), 1);
        assert!(one.groups.has("slot:courier", "10") && !one.groups.has("slot:courier", "11") && !one.groups.has("slot:ward", "10"));
        assert!(!one.groups.shuffling("slot:courier") && !one.groups.any_shuffling());
        assert!(couriers(&["10", "11"], true, Value::Null).groups.any_shuffling());
        assert!(!couriers(&["10", "11"], false, Value::Null).groups.any_shuffling());
    }

    #[test]
    fn shuffle_all_turns_into_clear_with_every_look_in() {
        let g = couriers(&["10", "11", "gone"], true, Value::Null).groups;
        assert_eq!(g.all_button("slot:courier", &all(&["10"])), AllButton::Hidden);
        assert_eq!(g.all_button("slot:courier", &all(&["10", "11"])), AllButton::Clear);
        assert_eq!(g.all_button("slot:courier", &all(&["10", "11", "12"])), AllButton::Fill);
        assert_eq!(g.all_button("slot:ward", &all(&["10", "11"])), AllButton::Fill);
    }

    #[test]
    fn reshuffle_is_there_while_something_shuffles_and_grey_while_it_cannot_run() {
        assert_eq!(couriers(&["10", "11"], false, Value::Null).roll_button(None), None);
        let mut s = couriers(&["10", "11"], true, Value::Null);
        assert_eq!((s.roll_button(None), s.roll_button(Some("slot:courier")), s.roll_button(Some("slot:ward"))), (Some(true), Some(true), None));
        s.busy.insert(roll_key(Some("slot:courier")));
        assert_eq!((s.roll_button(None), s.roll_button(Some("slot:courier"))), (Some(true), Some(false)));
        let refused = couriers(&["10", "11"], true, json!("Dota is open"));
        assert_eq!((refused.roll_button(None), refused.roll_button(Some("slot:courier"))), (Some(false), Some(false)));
    }

    #[test]
    fn the_roll_at_a_close_is_on_unless_the_core_says_off() {
        assert!(state(json!({ "groups": {}, "onClose": false })).by_button);
        assert!(!couriers(&[], false, Value::Null).by_button);
    }

    #[test]
    fn an_event_reads_again_only_what_it_changed() {
        let on = couriers(&["10", "11"], true, Value::Null);
        assert_eq!((on.told(&Value::Null), on.told(&json!("lists")), on.told(&json!("refusal"))), (Reread::Looks, Reread::Lists, Reread::Lists));
        // no button to grey with nothing shuffling
        assert_eq!(couriers(&["10", "11"], false, Value::Null).told(&json!("refusal")), Reread::Nothing);
        assert_eq!(Shuffle::default().told(&json!("refusal")), Reread::Lists, "the first answer has not come yet");
    }

    #[test]
    fn a_look_gone_on_or_off_asks_again_once() {
        let library = |effect: &str, on: bool| {
            json!({ "installed": [
                { "categoryId": "cosmetic", "slot": "item:axe:head", "itemId": "1", "effectId": effect, "enabled": on },
                { "categoryId": "heroes", "slot": "", "enabled": true },
            ] })
        };
        let mut s = couriers(&["10"], false, Value::Null);
        assert!(s.looks_moved(&library("", true)));
        assert!(!s.looks_moved(&library("", true)), "the same looks read again");
        assert!(s.looks_moved(&library("fire", true)) && s.looks_moved(&library("fire", false)));
        let mut none = state(json!({ "groups": {}, "refusal": null }));
        assert!(!none.looks_moved(&library("", true)), "no list to switch off");
    }

    #[test]
    fn a_read_overtaken_is_asked_again() {
        let mut s = Shuffle::default();
        assert!(s.begin_read() && !s.begin_read() && !s.begin_read());
        assert!(s.end_read(), "asked for twice more while it ran, and one read answers both");
        assert!(s.begin_read() && !s.end_read());
        s.overtaken();
        assert!(s.begin_read());
        s.overtaken();
        assert!(s.end_read());
    }

    #[test]
    fn only_the_lists_redraw_the_presets() {
        let mut s = couriers(&["10", "11"], true, Value::Null);
        assert!(!s.take(&json!({ "groups": { "slot:courier": { "ids": ["10", "11"], "on": true } }, "refusal": "wait" })));
        assert_eq!(s.refusal.as_deref(), Some("wait"));
        assert!(s.take(&json!({ "groups": {}, "refusal": null })) && s.refusal.is_none());
    }

    #[test]
    fn the_filter_stays_with_its_category_and_goes_with_the_last_look() {
        let s = couriers(&["10"], false, Value::Null);
        assert!(s.filtered(Some("courier"), "courier") && !s.filtered(Some("courier"), "ward") && !s.filtered(None, "courier"));
        assert!(!couriers(&[], false, Value::Null).filtered(Some("courier"), "courier"));
    }

    #[test]
    fn each_answer_has_its_word() {
        let kind = |asked, v: Value| words(asked, &Ok(v)).map(|w| w.1);
        assert!(kind(Asked::Roll, json!({ "ok": true, "rolled": 2 })) == Some(ToastKind::Ok));
        assert!(kind(Asked::Roll, json!({ "ok": true, "rolled": 0 })) == Some(ToastKind::Info));
        assert!(kind(Asked::Roll, json!({ "ok": true, "rolled": 0, "cancelled": true })).is_none());
        assert!(kind(Asked::All, json!({ "ok": true, "rolled": 1 })) == Some(ToastKind::Ok));
        assert!(kind(Asked::All, json!({ "ok": true })).is_none(), "a look was on already: only the list changed");
        assert!(kind(Asked::Change, json!({ "ok": true })).is_none());
        assert!(words(Asked::Change, &Ok(json!({ "error": "no" }))) == Some(("no".into(), ToastKind::Error)));
        assert!(words(Asked::Roll, &Err("gone".into())) == Some(("gone".into(), ToastKind::Error)));
    }
}
