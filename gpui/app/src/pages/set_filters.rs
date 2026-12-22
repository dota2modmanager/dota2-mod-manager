//! A hero's sets narrowed and sorted (renderer/catalog/builder/set-filters.ts, issue #526): by name,
//! newest, oldest or rarest, and by rarity, release year, event and having styles. The toolbar is
//! SetsPane.tsx SetsToolbar: a filter the hero's sets cannot use is not shown.

use std::collections::BTreeMap;

use gpui::{div, prelude::*, AnyElement, Context};
use serde_json::json;

use super::widgets::{btn, fchip, Btn, Choice, Size};
use crate::items_data::ItemSet;
use crate::kept::Kept;
use crate::{Shell, L};

/// kept.rs: the filters as they were left, for every hero.
const KEY: &str = "setFilters";

/// The game's rarities, commonest first (items_game "rarities", by value).
const RARITIES: [&str; 9] = ["common", "uncommon", "rare", "mythical", "legendary", "ancient", "immortal", "arcana", "seasonal"];

fn rank(rarity: &str) -> Option<usize> {
    RARITIES.iter().position(|r| *r == rarity)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SetFilters {
    /// "" by name, "new", "old" or "rare"
    sort: String,
    rarity: String,
    /// release years, "" for open
    from: String,
    to: String,
    /// an event's id: its name is the game's in the player's language, and changes with it
    event: String,
    /// only sets with more than one style
    styled: bool,
}

impl SetFilters {
    pub fn load(kept: &Kept) -> Self {
        let v = kept.value(KEY);
        let text = |k: &str| v[k].as_str().unwrap_or("").to_string();
        SetFilters {
            sort: text("sort"),
            rarity: text("rarity"),
            from: text("from"),
            to: text("to"),
            event: text("event"),
            styled: v["styled"] == true,
        }
    }

    fn save(&self, kept: &mut Kept) {
        kept.set(
            KEY,
            json!({ "sort": self.sort, "rarity": self.rarity, "from": self.from, "to": self.to, "event": self.event, "styled": self.styled }),
        );
    }

    /// Whether anything narrows the list; the order does not.
    fn active(&self) -> bool {
        self.styled || [&self.rarity, &self.from, &self.to, &self.event].iter().any(|f| !f.is_empty())
    }

    fn keeps(&self, s: &ItemSet) -> bool {
        let year = s.year();
        (self.rarity.is_empty() || s.rarity.as_deref() == Some(&self.rarity))
            && (self.from.is_empty() || (!year.is_empty() && year >= self.from.as_str()))
            && (self.to.is_empty() || (!year.is_empty() && year <= self.to.as_str()))
            && (self.event.is_empty() || s.event == self.event)
            && (!self.styled || s.styles > 1)
    }

    /// The sets the filters leave, in the order asked for.
    pub fn apply(&self, sets: Vec<ItemSet>) -> Vec<ItemSet> {
        let mut out: Vec<ItemSet> = sets.into_iter().filter(|s| self.keeps(s)).collect();
        out.sort_by_cached_key(|s| s.name.to_lowercase());
        match self.sort.as_str() {
            "new" => out.sort_by(|a, b| b.date.cmp(&a.date)),
            // a set the game gives no date goes last
            "old" => out.sort_by(|a, b| (a.date.is_empty(), &a.date).cmp(&(b.date.is_empty(), &b.date))),
            "rare" => out.sort_by_key(|s| std::cmp::Reverse(s.rarity.as_deref().and_then(rank))),
            _ => {}
        }
        out
    }
}

/// What the hero's sets have to choose from.
#[derive(Debug, Default, PartialEq)]
struct Facets {
    rarities: Vec<(String, String)>,
    years: Vec<String>,
    events: Vec<(String, String)>,
    styled: bool,
}

fn facets(sets: &[ItemSet]) -> Facets {
    let mut rarities = BTreeMap::new();
    let mut events = BTreeMap::new();
    for s in sets {
        if let Some(r) = &s.rarity {
            rarities.insert((rank(r), r.clone()), (r.clone(), super::items::rarity_name(r)));
        }
        if !s.event.is_empty() && !s.event_name.is_empty() {
            events.insert((s.event_name.clone(), s.event.clone()), ());
        }
    }
    let mut years: Vec<String> = sets.iter().map(|s| s.year().to_string()).filter(|y| !y.is_empty()).collect();
    years.sort();
    years.dedup();
    Facets {
        rarities: rarities.into_values().collect(),
        years,
        events: events.into_keys().map(|(name, id)| (id, name)).collect(),
        styled: sets.iter().any(|s| s.styles > 1),
    }
}

impl Shell {
    fn set_filter(&mut self, change: impl FnOnce(&mut SetFilters), cx: &mut Context<Self>) {
        change(&mut self.set_filters);
        self.set_filters.save(&mut self.kept);
        cx.notify();
    }

    /// The order stays: it hides nothing.
    pub(super) fn set_filters_reset(&mut self, cx: &mut Context<Self>) {
        self.set_filter(|f| *f = SetFilters { sort: std::mem::take(&mut f.sort), ..Default::default() }, cx);
    }

    /// `.set-toolbar`, over all of the hero's sets.
    pub(super) fn set_toolbar(&self, sets: &[ItemSet], cx: &mut Context<Self>) -> AnyElement {
        let f = &self.set_filters;
        let have = facets(sets);
        let of = |l: Vec<(String, String)>| -> Vec<Choice> { l.into_iter().map(|(value, label)| Choice { value, label }).collect() };
        let years = || of(have.years.iter().map(|y| (y.clone(), y.clone())).collect());
        let sorts = of([("", L!("По названию")), ("new", L!("Сначала новые")), ("old", L!("Сначала старые")), ("rare", L!("Сначала редкие"))]
            .map(|(v, l)| (v.to_string(), l))
            .to_vec());
        let mut out = vec![self.dropdown("setSort", "sort", &f.sort, None, None, sorts, |this, v, cx| this.set_filter(|f| f.sort = v, cx), cx)];
        if have.rarities.len() > 1 {
            let all = Some(L!("Редкость"));
            out.push(self.dropdown("setRarity", "diamond", &f.rarity, all, None, of(have.rarities.clone()), |this, v, cx| this.set_filter(|f| f.rarity = v, cx), cx));
        }
        if have.years.len() > 1 {
            out.push(self.dropdown("setFrom", "event", &f.from, Some(L!("С года")), None, years(), |this, v, cx| this.set_filter(|f| f.from = v, cx), cx));
            out.push(self.dropdown("setTo", "event", &f.to, Some(L!("По год")), None, years(), |this, v, cx| this.set_filter(|f| f.to = v, cx), cx));
        }
        if !have.events.is_empty() {
            let all = Some(L!("Событие"));
            out.push(self.dropdown("setEvent", "celebration", &f.event, all, None, of(have.events.clone()), |this, v, cx| this.set_filter(|f| f.event = v, cx), cx));
        }
        if have.styled {
            let chip = fchip("setStyled", Some("palette"), L!("Со стилями"), f.styled);
            out.push(chip.on_click(cx.listener(|this, _, _, cx| this.set_filter(|f| f.styled = !f.styled, cx))).into_any_element());
        }
        if f.active() {
            let reset = btn("setReset", Btn::Ghost, Size::Sm, Some("filter_alt_off"), L!("Сбросить"));
            out.push(reset.on_click(cx.listener(|this, _, _, cx| this.set_filters_reset(cx))).into_any_element());
        }
        div().flex().flex_wrap().items_center().gap_2().children(out).into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(name: &'static str, rarity: &str, date: &str, event: &str, styles: usize) -> ItemSet {
        ItemSet {
            name: name.into(),
            rarity: Some(rarity.to_string()).filter(|r| !r.is_empty()),
            date: date.into(),
            event: event.into(),
            event_name: if event.is_empty() { String::new() } else { format!("The {event}") },
            styles,
            ..Default::default()
        }
    }

    fn sets() -> Vec<ItemSet> {
        vec![set("beta", "rare", "2019-05-01", "ti9", 1), set("Alpha", "immortal", "2015-02-01", "", 3), set("gamma", "", "", "", 1)]
    }

    fn names(f: SetFilters) -> Vec<String> {
        f.apply(sets()).iter().map(|s| s.name.to_string()).collect()
    }

    #[test]
    fn the_four_orders() {
        let by = |s: &str| names(SetFilters { sort: s.into(), ..Default::default() });
        assert_eq!(by(""), ["Alpha", "beta", "gamma"]);
        assert_eq!(by("new"), ["beta", "Alpha", "gamma"]);
        assert_eq!(by("old"), ["Alpha", "beta", "gamma"], "no date goes last");
        assert_eq!(by("rare"), ["Alpha", "beta", "gamma"]);
    }

    #[test]
    fn each_filter_narrows_and_a_set_without_a_year_is_in_none() {
        assert_eq!(names(SetFilters { rarity: "rare".into(), ..Default::default() }), ["beta"]);
        assert_eq!(names(SetFilters { from: "2016".into(), ..Default::default() }), ["beta"]);
        assert_eq!(names(SetFilters { to: "2016".into(), ..Default::default() }), ["Alpha"]);
        assert_eq!(names(SetFilters { event: "ti9".into(), ..Default::default() }), ["beta"]);
        assert_eq!(names(SetFilters { styled: true, ..Default::default() }), ["Alpha"]);
    }

    #[test]
    fn only_what_the_sets_have_is_offered() {
        let f = facets(&sets());
        assert_eq!(f.rarities.iter().map(|r| r.0.as_str()).collect::<Vec<_>>(), ["rare", "immortal"]);
        assert_eq!(f.years, ["2015", "2019"]);
        assert_eq!(f.events, [("ti9".to_string(), "The ti9".to_string())]);
        assert!(f.styled);
        assert_eq!(facets(&[]), Facets::default());
    }

    #[test]
    fn the_filters_outlive_the_window_and_the_reset_keeps_the_order() {
        let mut kept = Kept::default();
        let f = SetFilters { sort: "new".into(), from: "2019".into(), styled: true, ..Default::default() };
        f.save(&mut kept);
        assert_eq!(SetFilters::load(&kept), f);
        assert!(f.active() && !SetFilters { sort: "new".into(), ..Default::default() }.active());
    }
}
