//! An announcer or a mega-kill voice of another item, heard in a match.
//!
//! The table gives the free announcer the item's block, but which announcer speaks is read from
//! what the player owns, so in a match the default one stayed. The client plays what its own
//! soundevents files say an event is (item_sounds.rs), so the default announcer's lines are made
//! copies of the item's lines said for the same thing: "announcer_kill_double_01" of the default,
//! "gaben_ann_kill_double_03" of the item. A line the item has nothing for stays the default's.

use std::collections::HashMap;

use crate::item_sounds::SoundSwap;
use crate::vpk::Index;

/// The kill lines, each by a word its event's name has: an item may call the fourth kill a quad.
const KILLS: [&[&str]; 14] = [
    &["double"],
    &["triple"],
    &["ultra", "quadkill"],
    &["rampage", "quintkill"],
    &["spree"],
    &["dominat"],
    &["mega"],
    &["unstop"],
    &["wicked"],
    &["monster"],
    &["godlike"],
    &["holy"],
    &["1stblood", "firstblood"],
    &["ownage"],
];

/// The default announcer of a slot: what its events begin with.
fn plain_of(slot: &str) -> Option<&'static str> {
    match slot {
        "announcer" => Some("announcer"),
        "mega_kills" => Some("announcer_killing_spree"),
        _ => None,
    }
}

fn file_of(voice: &str) -> String {
    format!("soundevents/voscripts/game_sounds_vo_{voice}.vsndevts_c")
}

/// The events of a voice's file that carry its name, without it: "announcer_kill_double_01".
fn lines(ix: &Index, voice: &str) -> Vec<String> {
    let read = || {
        let file = ix.read(&file_of(voice)).ok()??;
        let kv = crate::kv3::read(crate::resource::data_block(&file).ok()?).ok()?;
        let crate::kv3::Value::Object(events) = &kv.root.value else { return None };
        let start = format!("{voice}_");
        Some(events.keys().filter_map(|k| k.strip_prefix(&start)).map(String::from).collect())
    };
    read().unwrap_or_default()
}

/// What a line is said for: its name with no number at the end and no "announcer_" ahead.
fn said_for(line: &str) -> String {
    let low = line.to_lowercase();
    let bare = low.trim_end_matches(|c: char| c.is_ascii_digit()).trim_end_matches('_');
    bare.strip_prefix("announcer_").unwrap_or(bare).to_string()
}

/// Which kill a line is for: the last such word in it, as one item's lines all begin "killingspree".
fn kill_of(line: &str) -> Option<usize> {
    let low = line.to_lowercase();
    let at = |words: &[&str]| words.iter().filter_map(|w| low.rfind(w)).max();
    KILLS.iter().enumerate().filter_map(|(k, words)| Some((at(words)?, k))).max().map(|(_, k)| k)
}

/// Each plain line with the item's line said for the same thing, numbers taken in turn.
fn pairs(plain: &[String], own: &[String], kills: bool) -> Vec<(String, String)> {
    let mut by: HashMap<String, Vec<&String>> = HashMap::new();
    for line in own {
        if kills {
            if let Some(k) = kill_of(line) {
                by.entry(k.to_string()).or_default().push(line);
            }
            continue;
        }
        // "gaben_ann_roshan_fallen_rad" is said for "roshan_fallen_rad": every tail of the name
        let name = said_for(line);
        let tails = std::iter::once(0).chain(name.match_indices('_').map(|(i, _)| i + 1));
        for at in tails {
            by.entry(name[at..].to_string()).or_default().push(line);
        }
    }
    let mut turn: HashMap<String, usize> = HashMap::new();
    plain
        .iter()
        .filter_map(|line| {
            let what = if kills { kill_of(line)?.to_string() } else { said_for(line) };
            let theirs = by.get(&what)?;
            let n = turn.entry(what).or_default();
            *n += 1;
            Some((line.clone(), theirs[(*n - 1) % theirs.len()].clone()))
        })
        .collect()
}

/// The swaps that make the default announcer of `slot` speak as this item; none for another slot.
pub fn announcer_swaps(ix: &Index, table: &[u8], slot: &str, item: &str) -> Vec<SoundSwap> {
    let Some(plain) = plain_of(slot) else { return vec![] };
    let Ok(Some(visuals)) = crate::item_visuals::item_visuals(table, item) else { return vec![] };
    let voice = visuals.modifiers.iter().filter(|m| m.ty == "announcer").find_map(|m| {
        let file = m.modifier.rsplit('/').next()?.strip_suffix(".vsndevts")?;
        file.strip_prefix("game_sounds_vo_").filter(|v| *v != plain).map(str::to_lowercase)
    });
    let Some(voice) = voice else { return vec![] };
    pairs(&lines(ix, plain), &lines(ix, &voice), slot == "mega_kills")
        .into_iter()
        .map(|(a, b)| SoundSwap { sound: format!("{plain}_{a}"), as_: format!("{voice}_{b}") })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(names: &[&str]) -> Vec<String> {
        names.iter().map(|n| n.to_string()).collect()
    }

    #[test]
    fn a_line_takes_the_items_line_said_for_the_same_thing() {
        let plain = all(&["announcer_twr_fall_rad_mid_01", "announcer_twr_fall_rad_mid_02", "announcer_welcome_01", "ann_battlecup_champ_01"]);
        let own = all(&["mk_ann_twr_fall_rad_mid_05", "mk_ann_fall_rad_mid_01", "mk_ann_welcome_01", "mk_ann_welcome_02"]);
        assert_eq!(
            pairs(&plain, &own, false),
            [
                ("announcer_twr_fall_rad_mid_01".to_string(), "mk_ann_twr_fall_rad_mid_05".to_string()),
                ("announcer_twr_fall_rad_mid_02".to_string(), "mk_ann_twr_fall_rad_mid_05".to_string()),
                ("announcer_welcome_01".to_string(), "mk_ann_welcome_01".to_string()),
            ]
        );
    }

    #[test]
    fn a_kill_is_known_by_its_word() {
        let plain = all(&["announcer_kill_mega_01", "announcer_1stblood_01", "announcer_kill_ultra_01", "announcer_kill_holy_01"]);
        let own = all(&["handy_killingspree_megakill_02", "announcer_firstblood_01", "announcer_quadkill_03", "announcer_teamwipe"]);
        let got: Vec<String> = pairs(&plain, &own, true).into_iter().map(|p| p.1).collect();
        assert_eq!(got, ["handy_killingspree_megakill_02", "announcer_firstblood_01", "announcer_quadkill_03"]);
    }

    /// On the game's own files (MM_TEST_PAK01): every announcer and mega-kill voice the game
    /// sells is heard, and the default's file comes out with the item's sounds in it.
    #[test]
    fn every_announcer_of_the_game_is_heard() {
        let Ok(pak) = std::env::var("MM_TEST_PAK01") else { return };
        let ix = Index::open(std::path::Path::new(&pak)).unwrap();
        let table = ix.read("scripts/items/items_game.txt").unwrap().unwrap();
        let mut few = Vec::new();
        for slot in ["announcer", "mega_kills"] {
            let items = crate::schema::items_of(&table).unwrap();
            for i in items.iter().filter(|i| i.slot == slot && !i.baseitem) {
                let n = announcer_swaps(&ix, &table, slot, &i.id).len();
                if n < if slot == "announcer" { 80 } else { 5 } {
                    few.push(format!("{slot} {} {n}", i.id));
                }
            }
        }
        // three announcers name their lines in a way of their own
        assert!(few.len() <= 3, "{few:?}");

        // and a whole build of that one pick brings the file
        let item = |i: &&crate::schema::SchemaItem| i.slot == "mega_kills" && i.name.contains("Juggernaut");
        let items = crate::schema::items_of(&table).unwrap();
        let id = &items.iter().find(item).unwrap().id;
        let pick = serde_json::json!({ "name": "Kills", "categoryId": "cosmetic", "slot": "mega_kills", "itemId": id });
        let game = std::path::Path::new(&pak).ancestors().nth(2).unwrap();
        let mut build = crate::schema_build::TableBuild::new();
        let built = build.build(&table, game, &[pick], &mut |_, _| {}, &mut |l| panic!("{l}")).unwrap();
        // with the item table off too, in the pak of files
        let read = |p: &str| ix.read(p).ok().flatten();
        let files =
            crate::item_files::item_files(&built.list, &built.beneath, &read, Some(&built.files_shared)).unwrap();
        assert!(files.entries.iter().any(|e| e.path() == file_of("announcer_killing_spree")));
        assert!(files.left.is_empty());
        let made = built.list[0].assets.as_ref().unwrap();
        assert_eq!(made.len(), 1);
        assert_eq!(made[0].path(), file_of("announcer_killing_spree"));
        let kv = crate::kv3::read(crate::resource::data_block(&made[0].data).unwrap()).unwrap();
        let event = kv.root.get("announcer_killing_spree_announcer_kill_double_01").unwrap();
        let sound = event.get("vsnd_files").and_then(crate::kv3::Node::as_str).unwrap();
        assert_eq!(sound, "sounds/vo/announcer_dlc_juggernaut_killing_spree/announcer_kill_double_01.vsnd");
    }
}
