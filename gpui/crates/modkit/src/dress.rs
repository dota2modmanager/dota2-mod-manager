//! `mm-ci dress <out.vpk> "<item or set>[@style][+effect]..." ...`: items of the game as the VPK the
//! app builds of them, out of the same code. `gpui/tools/live/dota/lab.py --item` puts it on a hero.
//!
//! By default the pak is the one of the picks without the item table: the game's files under the
//! paths of the plain look. `--table` makes the other one, the item table with the picks in the
//! plain items' places: there the game itself reads the item, so its look is what the first is held to.

use std::path::Path;

use mm_core::hero_pedestals::PedestalAsk;
use mm_core::item_builder_sets::{item_sets, ItemSet, SetPiece};
use mm_core::item_builder_slots::{item_slots, ItemSlot};
use mm_core::item_files_service::ItemFilesPak;
use mm_core::schema_build::TableBuild;
use mm_core::schema_merge::{merge, Patch};
use mm_core::{data, schema, vpk};
use serde_json::{json, Value};

use crate::game::{game_folder, index_of, resolve, write_file, RUN};
use crate::parts::parse_args;
use crate::Out;

/// What one word of the command asks for: a name or an id, the style, the effects.
#[derive(Debug, PartialEq)]
struct Asked<'a> {
    name: &'a str,
    style: u64,
    effects: Vec<&'a str>,
}

fn is_effect(id: &str) -> bool {
    let known = data::item_effects().iter().any(|e| e.id == id);
    let gem = id.strip_prefix("kinetic-").is_some_and(|n| !n.is_empty() && !n.contains(char::is_whitespace));
    known || gem || id.strip_prefix("unusual-").is_some_and(|n| n.parse::<u32>().is_ok())
}

/// `Name@2+fx`: a name may hold a "+" of its own, so only what is an effect is taken for one.
fn asked(word: &str) -> Asked<'_> {
    let (mut name, mut effects) = (word, Vec::new());
    while let Some((head, fx)) = name.rsplit_once('+').filter(|(_, fx)| is_effect(fx.trim())) {
        effects.insert(0, fx.trim());
        name = head;
    }
    let style = name.rsplit_once('@').and_then(|(head, n)| Some((head, n.trim().parse().ok()?)));
    let (name, style) = style.unwrap_or((name, 0));
    Asked { name: name.trim(), style, effects }
}

/// The slots and items a word names: an item by id or name, or every piece of a set, and only then
/// a persona or a piece of one; the names that hold the word, when nothing is called that.
fn named<'a>(word: &str, slots: &'a [ItemSlot], sets: &'a [ItemSet]) -> Result<Vec<(&'a str, &'a str)>, Vec<&'a str>> {
    let word = word.to_lowercase();
    let of = |persona: bool| slots.iter().filter(move |s| s.persona.is_some() == persona && s.ability_fx.is_none());
    let item = |persona: bool| {
        of(persona).find_map(|s| {
            let o = s.options.iter().find(|o| o.id == word || o.name.to_lowercase() == word)?;
            Some((s.slot.as_str(), o.id.as_str()))
        })
    };
    if let Some(item) = item(false) {
        return Ok(vec![item]);
    }
    if let Some(set) = sets.iter().find(|s| s.id == word || s.name.to_lowercase() == word) {
        let fits = set.pieces.iter().filter_map(|p| match p {
            SetPiece::Fits { slot, item_id, .. } => Some((slot.as_str(), item_id.as_str())),
            SetPiece::Left { .. } => None,
        });
        return Ok(fits.collect());
    }
    if let Some(item) = item(true) {
        return Ok(vec![item]);
    }
    let names = of(false)
        .chain(of(true))
        .flat_map(|s| s.options.iter().map(|o| o.name.as_str()))
        .chain(sets.iter().map(|s| s.name.as_str()));
    let mut near: Vec<&str> = names.filter(|n| n.to_lowercase().contains(&word)).collect();
    near.sort_unstable();
    near.dedup();
    Err(near)
}

/// The library record the app's window writes for a pick.
fn record(slot: &str, item: &str, want: &Asked) -> Value {
    let mut effects: Vec<String> = want.effects.iter().map(|e| e.to_string()).collect();
    if want.style > 0 {
        effects.push(format!("style-{}", want.style));
    }
    json!({
        "id": format!("dress:{slot}"), "name": format!("{slot} {item}"), "categoryId": "cosmetic", "files": [],
        "enabled": true, "slot": slot, "itemId": item, "effectId": effects.join(","),
    })
}

pub fn run(args: &[String], out: Out) -> Result<u8, String> {
    let opts = parse_args(args, &["table"]);
    let (Some(file), true) = (opts.word(0), opts.words.len() > 1) else {
        mm_core::say!("usage: {RUN} dress <out.vpk> \"<item, set or id>[@style][+effect]...\" [more] [--table] [--game \"<...>/dota 2 beta/game\"]");
        mm_core::say!("effects: unusual-<number>, kinetic-<gem>, or:");
        for e in data::item_effects() {
            mm_core::say!("  {:<24} {}", e.id, e.name);
        }
        return Ok(2);
    };
    let game = game_folder(opts.text("game"))?;
    let (text, _) = schema::read_game_schema(Path::new(&game))?;
    let slots = item_slots(&text).map_err(|e| e.to_string())?;
    let sets = item_sets(&text, &slots).map_err(|e| e.to_string())?;
    let mut records = Vec::new();
    let world = schema::items_of(&text).map_err(|e| e.to_string())?;
    for word in &opts.words[1..] {
        let want = asked(word);
        // a look of the world, which only the table can put on: a HUD, a courier, a ward
        let of_hero = ["default_item", "wearable", "bundle"];
        if let Some(i) = world.iter().find(|i| {
            !i.baseitem
                && !of_hero.contains(&i.prefab.as_str())
                && i.has_visuals
                && (i.id == want.name || i.name == want.name)
        }) {
            tell!(out, "{}: a look of the world; item-plan {} lists what is left to copy by hand", i.name, i.id);
            records.push(record(if i.slot.is_empty() { &i.prefab } else { &i.slot }, &i.id, &want));
            continue;
        }
        match named(want.name, &slots, &sets) {
            Ok(items) => records.extend(items.into_iter().map(|(slot, item)| record(slot, item, &want))),
            Err(near) => {
                tell!(out, "no item or set is called \"{}\"", want.name);
                for n in near.iter().take(40) {
                    tell!(out, "  {n}");
                }
                return Ok(1);
            }
        }
    }
    let mut said = Vec::new();
    let mut built =
        TableBuild::new().build(&text, Path::new(&game), &records, &mut |_, _| {}, &mut |l| said.push(l))?;
    for l in &said {
        tell!(out, "{l}");
    }
    let entries = if opts.has("table") {
        let index = index_of(&game)?;
        schema::unplaced_in_table::put_in_bodies(&mut built, &text, &|p| index.read(p).ok().flatten())?;
        let patches: Vec<Patch> = built
            .list
            .iter()
            .map(|p| Patch { id: p.id.clone(), block: p.block.clone(), source: p.source.clone() })
            .collect();
        let table = merge(&text, &patches).map_err(|e| e.to_string())?.text;
        let mut all = vec![vpk::entry_at(schema::SCHEMA_REL, table.into())];
        all.extend(table_entries(built.list.iter().map(|p| p.assets.as_deref().unwrap_or(&[])), &built.beneath));
        all
    } else {
        let index = index_of(&game)?;
        let read = |p: &str| index.read(p).ok().flatten();
        let (mut pak, asked) = (ItemFilesPak::default(), PedestalAsk::default());
        let mut said = Vec::new();
        pak.build(&built, &read, records.len(), &asked, &[], &|_| Ok(vec![]), &|_| Ok(vec![]), &mut |l| said.push(l))?;
        let (entries, left) = pak.take();
        for l in said.into_iter().chain(left.iter().map(|l| format!("left out: {l:?}"))) {
            tell!(out, "{l}");
        }
        entries
    };
    if entries.is_empty() {
        return Err(
            "nothing to put in the mod: these work through the item table alone; copy what item-plan lists".into()
        );
    }
    write_file(Path::new(&resolve(file)), &vpk::build(&entries))?;
    tell!(out, "{} items, {} files: {file}", records.len(), entries.len());
    Ok(0)
}

/// The table's pak as the app lays it: the first file of a path wins, every pick's ahead of the bases'.
pub fn table_entries<'a>(
    assets: impl IntoIterator<Item = &'a [vpk::Entry]>,
    beneath: &'a [vpk::Entry],
) -> Vec<vpk::Entry> {
    let mut seen = std::collections::HashSet::new();
    let all = assets.into_iter().chain([beneath]).flatten();
    all.filter(|e| seen.insert(e.path().to_lowercase())).cloned().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use mm_core::item_builder_slots::{PersonaOf, SlotOption};

    #[test]
    fn a_word_gives_the_name_the_style_and_only_known_effects() {
        assert_eq!(asked("Blade"), Asked { name: "Blade", style: 0, effects: vec![] });
        assert_eq!(asked("Blade@2+unusual-7"), Asked { name: "Blade", style: 2, effects: vec!["unusual-7"] });
        assert_eq!(asked("Blade+kinetic-odachi"), Asked { name: "Blade", style: 0, effects: vec!["kinetic-odachi"] });
        assert_eq!(asked("Salt + Light"), Asked { name: "Salt + Light", style: 0, effects: vec![] });
        assert_eq!(asked("me@home"), Asked { name: "me@home", style: 0, effects: vec![] });
    }

    #[test]
    fn a_persona_and_its_piece_are_found_after_the_plain_items() {
        let slot = |slot: &str, part: Option<bool>, items: &[(&str, &str)]| ItemSlot {
            slot: slot.into(),
            options: items
                .iter()
                .map(|(id, name)| SlotOption { id: (*id).into(), name: (*name).into(), ..Default::default() })
                .collect(),
            persona: part.map(|part| PersonaOf { hero: "pudge".into(), part }),
            ..Default::default()
        };
        let slots = [
            slot("item:pudge:persona_selector", Some(false), &[("13786", "The Toy Butcher")]),
            slot("item:pudge:weapon_persona_1", Some(true), &[("13788", "Cleaver"), ("7", "Hook")]),
            slot("item:pudge:weapon", None, &[("7000", "Hook")]),
        ];
        assert_eq!(named("13786", &slots, &[]), Ok(vec![("item:pudge:persona_selector", "13786")]));
        assert_eq!(named("cleaver", &slots, &[]), Ok(vec![("item:pudge:weapon_persona_1", "13788")]));
        assert_eq!(named("Hook", &slots, &[]), Ok(vec![("item:pudge:weapon", "7000")]), "the plain one of two");
        assert_eq!(named("butcher", &slots, &[]), Err(vec!["The Toy Butcher"]));
    }
}
