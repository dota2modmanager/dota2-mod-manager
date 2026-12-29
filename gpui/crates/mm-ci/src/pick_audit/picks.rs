//! The picks the audit builds, as the library records the window writes for them: slot, item, and
//! the style as an effect "style-N".
//!
//! - every item of every slot the builder offers a hero, in each of its styles, alone;
//! - a persona's own items with the persona picked, as the window only offers them then;
//! - an arcana with a base, in each style a base is for, with each item of the hero for a slot whose
//!   stock path the base has a file at: a base goes on only with its arcana, and its files and the
//!   pick's meet there. Planetfall's Weapon and Bracers under Planetfall's base were the stock totem
//!   and bracers in game (2026-12-14);
//! - with `--sets`, instead of those: every set of the game worn whole, alone and with each arcana of
//!   its hero, where pieces that are right one by one meet.

use std::collections::HashSet;

use mm_core::arcana_notes::ArcanaBase;
use mm_core::item_builder_sets::{ItemSet, SetPiece};
use mm_core::item_builder_slots::{ItemSlot, SlotOption};
use serde_json::{json, Value};

/// An item in a slot, in one of its styles.
#[derive(Debug, Clone, PartialEq)]
pub struct Pick {
    pub slot: String,
    pub item: String,
    pub style: u64,
}

impl Pick {
    pub fn new(slot: &str, item: &str, style: u64) -> Pick {
        Pick { slot: slot.into(), item: item.into(), style }
    }
    /// The name its library record has.
    pub fn name(&self) -> String {
        format!("audit:{}:{}:{}", self.slot, self.item, self.style)
    }
    pub fn effects(&self) -> Vec<String> {
        if self.style > 0 { vec![format!("style-{}", self.style)] } else { vec![] }
    }
    /// A library record of the item builder, as the window writes it.
    pub fn record(&self) -> Value {
        let mut r = json!({
            "id": self.name(), "name": self.name(), "categoryId": "cosmetic", "files": [], "enabled": true,
            "slot": self.slot, "itemId": self.item,
        });
        if self.style > 0 {
            r["effectId"] = json!(format!("style-{}", self.style));
        }
        r
    }
}

/// One build to make and check.
#[derive(Debug, Clone)]
pub struct AuditPick {
    pub key: String,
    pub hero: String,
    /// what is worn together; the last of them names the build in the report
    pub picks: Vec<Pick>,
    /// the first of `picks` to check: the ones before it are what the rest is made with
    pub from: usize,
    pub context: Option<String>,
    pub combo: bool,
    /// the item's name, for the report
    pub name: String,
}

impl AuditPick {
    pub fn focus(&self) -> &Pick {
        &self.picks[self.picks.len() - 1]
    }
    /// A line of picks.txt, which tools/live/dota/shoot.py films: the hero and what he wears.
    pub fn line(&self) -> String {
        let worn: Vec<String> = self.picks.iter().map(|p| format!("{}@{}", p.item, p.style)).collect();
        format!("{}: {}  # {}", self.hero, worn.join(", "), self.name.replace(['\r', '\n', '#'], " "))
    }
}

/// The styles a pick is built in: each the builder offers, or the first alone.
fn styles_of(o: &SlotOption) -> Vec<u64> {
    let n = o.styles.as_ref().map_or(0, Vec::len) as u64;
    if n > 1 { (0..n).collect() } else { vec![0] }
}

/// What the picks are made from, and which of them to make.
pub struct Offer<'a> {
    pub slots: &'a [ItemSlot],
    pub bases: &'a [ArcanaBase],
    /// the compiled paths a base has files at, None when it cannot be made
    pub base_paths: &'a dyn Fn(&str) -> Option<HashSet<String>>,
    /// the compiled model path of a stock item
    pub stock_path: &'a dyn Fn(&str) -> Option<String>,
    pub hero: &'a dyn Fn(&str) -> bool,
    /// which items to build; the arcanas of a combination go in anyway
    pub item: &'a dyn Fn(&str) -> bool,
    /// the arcanas with each item over their base
    pub combos: bool,
}

/// Every pick to build.
pub fn audit_picks(o: &Offer) -> Vec<AuditPick> {
    let mut out = Vec::new();
    let is_part = |s: &ItemSlot| s.persona.as_ref().is_some_and(|p| p.part);
    let has = |s: &ItemSlot, h: &str| s.hero_ids.iter().any(|x| x == h);
    for s in o.slots {
        if !s.hero_ids.iter().any(|h| (o.hero)(h)) {
            continue;
        }
        let hero = &s.hero_ids[0];
        // a persona's own slot is offered with the persona on: its first persona with a base
        let mut persona = None;
        if is_part(s) {
            let selector = o.slots.iter().find(|x| x.persona.is_some() && !is_part(x) && has(x, hero));
            let with_base = |i: &SlotOption| o.bases.iter().any(|b| b.persona == Some(true) && b.item == i.id);
            persona = selector.and_then(|x| Some((x, x.options.iter().find(|i| with_base(i))?)));
            if persona.is_none() {
                continue;
            }
        }
        for i in s.options.iter().filter(|i| (o.item)(&i.id)) {
            for style in styles_of(i) {
                let focus = Pick::new(&s.slot, &i.id, style);
                let mut key = format!("{}:{}:{style}", s.slot, i.id);
                let mut picks = vec![focus];
                if let Some((selector, p)) = persona {
                    key += &format!("+{}", p.id);
                    picks.insert(0, Pick::new(&selector.slot, &p.id, 0));
                }
                let context = persona.map(|(_, p)| format!("{} on", p.name));
                let from = picks.len() - 1;
                out.push(AuditPick { key, hero: hero.clone(), picks, from, context, combo: false, name: i.name.clone() });
            }
        }
    }
    if !o.combos {
        return out;
    }
    for b in o.bases.iter().filter(|b| b.persona != Some(true) && (o.hero)(&b.hero)) {
        let at = o.slots.iter().find(|s| has(s, &b.hero) && s.options.iter().any(|i| i.id == b.item));
        let (Some(at), Some(paths)) = (at, (o.base_paths)(&b.id)) else { continue };
        let Some(arcana) = at.options.iter().find(|i| i.id == b.item) else { continue };
        for style in b.styles.clone().unwrap_or_else(|| styles_of(arcana)) {
            for s in o.slots {
                if std::ptr::eq(s, at) || s.persona.is_some() || s.ability_fx.is_some() || !has(s, &b.hero) {
                    continue;
                }
                let under = (o.stock_path)(&s.target_id).is_some_and(|p| paths.contains(&p));
                for i in s.options.iter().filter(|i| (o.item)(&i.id) && (under || b.parts.contains(&i.id))) {
                    // in its first style, and in the arcana's where it has as many: an arcana's
                    // pieces come in its styles
                    let mut styles = vec![0];
                    if style > 0 && i.styles.as_ref().is_some_and(|all| all.len() as u64 > style) {
                        styles.push(style);
                    }
                    for st in styles {
                        let of_style = if style > 0 { format!(" style {style}") } else { String::new() };
                        out.push(AuditPick {
                            key: format!("{}:{style}:{}:{}:{st}", b.id, s.slot, i.id),
                            hero: b.hero.clone(),
                            picks: vec![Pick::new(&at.slot, &b.item, style), Pick::new(&s.slot, &i.id, st)],
                            from: 1,
                            context: Some(format!("{}{of_style} (base {})", arcana.name, b.id)),
                            combo: true,
                            name: i.name.clone(),
                        });
                    }
                }
            }
        }
    }
    out
}

/// Every set worn whole, in each style its pieces share a number of, alone and with each arcana of
/// its hero in each of the arcana's styles. A piece in the arcana's own slot gives way to it.
pub fn audit_sets(o: &Offer, sets: &[ItemSet]) -> Vec<AuditPick> {
    let mut out = Vec::new();
    for set in sets {
        let Some(hero) = set.hero_ids.iter().find(|h| (o.hero)(h)) else { continue };
        for style in 0..set.styles as u64 {
            let mut pieces = Vec::new();
            for p in &set.pieces {
                if let SetPiece::Fits { slot, item_id, styles, .. } = p {
                    let own = if styles.is_some_and(|n| style < n as u64) { style } else { 0 };
                    pieces.push(Pick::new(slot, item_id, own));
                }
            }
            if !pieces.iter().any(|p| (o.item)(&p.item)) {
                continue;
            }
            let mut wear = |with: Option<(Pick, &str)>| {
                let mut key = format!("set:{}:{style}", set.id);
                let mut picks = pieces.clone();
                let context = with.map(|(arcana, name)| {
                    key += &format!("+{}:{}", arcana.item, arcana.style);
                    picks.retain(|p| p.slot != arcana.slot);
                    let said = format!("{name} style {}", arcana.style);
                    picks.insert(0, arcana);
                    said
                });
                let from = usize::from(context.is_some());
                if picks.len() > from {
                    out.push(AuditPick { key, hero: hero.clone(), picks, from, combo: context.is_some(), context, name: set.name.clone() });
                }
            };
            wear(None);
            let mut seen = HashSet::new();
            for b in o.bases.iter().filter(|b| o.combos && b.persona != Some(true) && &b.hero == hero) {
                let at = o.slots.iter().find(|s| s.hero_ids.contains(hero) && s.options.iter().any(|i| i.id == b.item));
                let Some((at, arcana)) = at.and_then(|s| Some((s, s.options.iter().find(|i| i.id == b.item)?))) else { continue };
                if pieces.iter().any(|p| p.item == b.item) {
                    continue;
                }
                for st in b.styles.clone().unwrap_or_else(|| styles_of(arcana)) {
                    if seen.insert((b.item.clone(), st)) {
                        wear(Some((Pick::new(&at.slot, &b.item, st), &arcana.name)));
                    }
                }
            }
        }
    }
    out
}
