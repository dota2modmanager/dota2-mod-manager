//! An item's sounds and voice, as a mod gives them to a hero who does not own the item.
//!
//! Which sound plays is the server's choice, made from what it knows the player owns; the client
//! only gets the name of the event to play, and plays what its own soundevents files say that event
//! is. So the mod rewrites those files: the plain event becomes a copy of the item's.
//! - a sound swap (`sound` in the item's visuals) is one event copied over another;
//! - a voice (`response_criteria`) is every plain line of the hero's response rules made a copy of
//!   an arcana line said in the same situation: the rule asking for the item's criterion whose
//!   other requirements are the plain rule's, or failing that the one of the same concept that asks
//!   for the fewest more. Lines the item has no situation for keep the plain voice.
//!
//! Two picks for one hero rewrite the same file, so every pick's changes go into one copy of it.

use std::collections::{HashMap, HashSet};

use indexmap::{IndexMap, IndexSet};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::kv3::{self, Block, Node, Value};
use crate::resource;
use crate::vpk::Index;

/// An event to play as another: the one the server names, and the one the player hears.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SoundSwap {
    pub sound: String,
    #[serde(rename = "as")]
    pub as_: String,
}

/// A response criterion an item sets for a hero ("customresponse" = "eartharc_cosmos"). A
/// persona's is `whole`, and so is an item's that is a voice: every plain line takes one of its lines.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VoiceCue {
    #[serde(default)]
    pub hero: String,
    pub key: String,
    pub value: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub whole: bool,
}

fn s<'a>(n: &'a Node, key: &str) -> &'a str {
    n.get(key).and_then(Node::as_str).unwrap_or("")
}

fn list<'a>(n: Option<&'a Node>, key: &str) -> &'a [Node] {
    n.and_then(|n| n.get(key)).map(Node::items).unwrap_or(&[])
}

/// A node out of one block, to put into another: a number read from a block points into that
/// block's buffers, so it takes its bytes along.
pub fn detached(kv: &Block, n: &Node) -> Node {
    let value = match &n.value {
        Value::Object(m) => Value::Object(m.iter().map(|(k, v)| (k.clone(), detached(kv, v))).collect::<IndexMap<_, _>>().into()),
        Value::Array { items, element, ty } => {
            Value::Array { items: items.iter().map(|x| detached(kv, x)).collect(), element: *element, ty: *ty }
        }
        Value::Number { ty, cell, raw, .. } => {
            let raw = raw.clone().or_else(|| {
                cell.map(|c| kv.buffers[c.buffer as usize][c.range()].to_vec().into())
            });
            Value::Number { ty: *ty, cell: None, type_at: None, raw }
        }
        other => other.clone(),
    };
    Node { value, flag: n.flag }
}

/// The rules file of a hero: response_rules_<name>, spelt with or without its underscores (drowranger).
fn rules_of(ix: &Index, hero: &str) -> Option<Node> {
    let lower = hero.to_lowercase();
    let name = lower.strip_prefix("npc_dota_hero_").unwrap_or(&lower);
    for n in [name.to_string(), name.replace('_', "")] {
        if let Ok(Some(file)) = ix.read(&format!("scripts/talker/response_rules_{n}.vrr_c")) {
            return kv3::read(resource::data_block(&file).ok()?).ok().map(|kv| kv.root);
        }
    }
    None
}

struct Group {
    item: bool,
    concept: String,
    rest: HashSet<String>,
    key: String,
    lines: Vec<String>,
}

/// The plain lines of a hero, each with the item's lines for the same situation (see the top of the
/// file): the game says the plain one, and the player hears any of its own. The plain lines of a
/// situation share out the item's, so none is lost where the item has more (Earthshaker has one line
/// for a great Echo Slam and Planetfall 28). A plain line already given some keeps them: a line can
/// be in several rules.
pub fn voice_swaps(rules: &Node, key: &str, value: &str, whole: bool) -> Vec<(String, Vec<String>)> {
    let criteria = list(Some(rules), "m_Requirements");
    let key = key.to_lowercase();
    let named = |expr: &str| -> HashSet<&str> {
        criteria
            .iter()
            .filter(|c| s(c, "m_matchKey").to_lowercase() == key && s(c, "m_matchExpr") == expr)
            .map(|c| s(c, "m_name"))
            .collect()
    };
    let is = named(value);
    let is_not = named(&format!("!={value}"));
    if is.is_empty() {
        return vec![];
    }
    // for a persona, every other criterion on the item's key is another item's (Invoker's plain
    // lines ask that he is not the "happy" Acolyte as well), and says nothing of the situation
    let keyed: HashSet<&str> = if whole {
        criteria.iter().filter(|c| s(c, "m_matchKey").to_lowercase() == key).map(|c| s(c, "m_name")).collect()
    } else {
        HashSet::new()
    };
    let groups: Vec<Group> = list(Some(rules), "m_ResponseGroups")
        .iter()
        .map(|g| {
            let req: Vec<&str> =
                list(g.get("m_pEmbeddedRule"), "m_Requirements").iter().map(|r| r.as_str().unwrap_or("")).collect();
            let mut rest: Vec<&str> =
                req.iter().copied().filter(|r| !is.contains(r) && !is_not.contains(r) && !keyed.contains(r)).collect();
            let set = rest.iter().map(|r| r.to_string()).collect();
            rest.sort_unstable();
            Group {
                item: req.iter().any(|r| is.contains(r)),
                concept: req.first().copied().unwrap_or("").to_string(),
                rest: set,
                key: rest.join("|"),
                lines: list(Some(g), "m_responses")
                    .iter()
                    .filter(|r| s(r, "m_type") == "SPEAK")
                    .map(|r| s(r, "m_value").to_string())
                    .filter(|l| !l.is_empty())
                    .collect(),
            }
        })
        .filter(|g| !g.lines.is_empty())
        .collect();
    let own: Vec<&Group> = groups.iter().filter(|g| g.item).collect();
    let mut out: IndexMap<String, Vec<String>> = IndexMap::new();
    for plain in groups.iter().filter(|g| !g.item) {
        let twin = own
            .iter()
            .find(|g| g.key == plain.key)
            .or_else(|| {
                own.iter()
                    .filter(|g| g.concept == plain.concept && plain.rest.is_subset(&g.rest))
                    .min_by_key(|g| g.rest.len())
            })
            // or, for a persona, one that asks less than the plain rule: the Acolyte's lines have no 5% chance on them
            .or_else(|| {
                let fewer = own.iter().filter(|g| whole && g.concept == plain.concept && g.rest.is_subset(&plain.rest));
                // the first of the most, as a stable sort by size, largest first, would pick
                fewer.fold(
                    None,
                    |best: Option<&&Group>, g| {
                        if best.is_some_and(|b| b.rest.len() >= g.rest.len()) {
                            best
                        } else {
                            Some(g)
                        }
                    },
                )
            });
        let Some(twin) = twin else { continue };
        for (i, line) in plain.lines.iter().enumerate() {
            if !out.contains_key(line) {
                let first = i % twin.lines.len();
                out.insert(line.clone(), twin.lines.iter().skip(first).step_by(plain.lines.len()).cloned().collect());
            }
        }
    }
    out.into_iter().collect()
}

/// A sound the game plays where the hero has no line to say, and the lines an item's voice says there:
/// the voice, the sound, and the situation those lines are for. Echo Slam has lines for no hero hit, for
/// two and for more, and a sound of its own for one.
const UNSAID: [(&str, &str, &str); 1] = [("eartharc_cosmos", "Hero_EarthShaker.EchoSlam.Single", "IsMegaEchoSlam")];

/// The lines a voice has for a situation, asked for with nothing more.
fn lines_for(rules: &Node, value: &str, situation: &str) -> Vec<String> {
    let voice: Vec<&str> = list(Some(rules), "m_Requirements")
        .iter()
        .filter(|c| s(c, "m_matchExpr") == value)
        .map(|c| s(c, "m_name"))
        .collect();
    let mut of: Vec<(usize, Vec<String>)> = list(Some(rules), "m_ResponseGroups")
        .iter()
        .filter_map(|g| {
            let asks: Vec<&str> =
                list(g.get("m_pEmbeddedRule"), "m_Requirements").iter().filter_map(Node::as_str).collect();
            let fits = asks.contains(&situation) && asks.iter().any(|a| voice.contains(a));
            let said = list(Some(g), "m_responses").iter().filter(|r| s(r, "m_type") == "SPEAK");
            fits.then(|| (asks.len(), said.map(|r| s(r, "m_value").to_string()).collect()))
        })
        .collect();
    of.sort_by_key(|(asks, _)| *asks);
    of.into_iter().next().map(|(_, lines)| lines).unwrap_or_default()
}

/// `lines` as one event that plays any of them.
fn any_of(lines: &[String], events: &HashMap<String, Node>) -> Option<Node> {
    let of: Vec<&Node> = lines.iter().filter_map(|l| events.get(l)).collect();
    let mut one = (*of.first()?).clone();
    if of.len() == 1 {
        return Some(one);
    }
    let files = of.iter().filter_map(|e| e.get("vsnd_files"));
    let files: Vec<Node> = files
        .flat_map(|f| if matches!(f.value, Value::Array { .. }) { f.items().to_vec() } else { vec![f.clone()] })
        .collect();
    let Value::Object(m) = &mut one.value else { return None };
    m.insert("vsnd_files".into(), Node::new(Value::Array { ty: 8, element: None, items: files }));
    Some(one)
}

/// The soundevents files that make these swaps and voices, each rewritten once with all of them,
/// as (path, bytes). An event the game no longer has is passed over: items_game names a few dozen.
pub fn sound_entries(ix: &Index, swaps: &[SoundSwap], cues: &[VoiceCue]) -> Vec<(String, Vec<u8>)> {
    if swaps.is_empty() && cues.is_empty() {
        return vec![];
    }
    let mut said: Vec<(String, Vec<String>)> = Vec::new();
    let mut unsaid: Vec<(&str, Vec<String>)> = Vec::new();
    for cue in cues {
        if let Some(rules) = rules_of(ix, &cue.hero) {
            for (voice, sound, situation) in UNSAID.iter().filter(|(voice, ..)| *voice == cue.value) {
                unsaid.push((sound, lines_for(&rules, voice, situation)));
            }
            said.extend(voice_swaps(&rules, &cue.key, &cue.value, cue.whole));
        }
    }
    // every event, by the files that have it. An event can be in more than one (Earthshaker's spawn
    // lines are in his voice file and in the hero picker's), and the one that plays is not ours to
    // guess, so each copy is rewritten.
    let events: Vec<&str> =
        ix.paths().filter(|p| p.starts_with("soundevents/") && p.ends_with(".vsndevts_c")).collect();
    let read: Vec<Option<(String, Vec<u8>, Block)>> = events
        .par_iter()
        .map(|p| {
            let file = ix.read(p).ok()??;
            let kv = kv3::read(resource::data_block(&file).ok()?).ok()?;
            Some((p.to_string(), file, kv))
        })
        .collect();
    let mut files: HashMap<String, (Vec<u8>, Block)> = HashMap::new();
    let mut homes: HashMap<String, Vec<String>> = HashMap::new();
    for (p, file, kv) in read.into_iter().flatten() {
        if let Value::Object(m) = &kv.root.value {
            for k in m.keys() {
                homes.entry(k.clone()).or_default().push(p.clone());
            }
        }
        files.insert(p, (file, kv));
    }
    // the item's events as the game has them, before any swap here writes over one of them
    let mut original: HashMap<String, Node> = HashMap::new();
    let voiced = said.iter().flat_map(|(_, lines)| lines).chain(unsaid.iter().flat_map(|(_, lines)| lines));
    for as_ in swaps.iter().map(|swap| &swap.as_).chain(voiced) {
        if original.contains_key(as_) {
            continue;
        }
        if let Some(from) = homes.get(as_).and_then(|h| h.first()) {
            let (_, kv) = &files[from];
            if let Some(n) = kv.root.get(as_) {
                original.insert(as_.clone(), detached(kv, n));
            }
        }
    }
    let mut changed: IndexSet<String> = IndexSet::new();
    let swapped = swaps.iter().filter(|s| s.sound != s.as_).map(|s| (&s.sound, original.get(&s.as_).cloned()));
    let spoken = said.iter().filter(|(sound, lines)| *lines != [sound.clone()]);
    for (sound, event) in swapped.chain(spoken.map(|(sound, lines)| (sound, any_of(lines, &original)))) {
        let Some(event) = event else { continue };
        for at in homes.get(sound).into_iter().flatten() {
            if let Some((_, kv)) = files.get_mut(at) {
                if let Value::Object(m) = &mut kv.root.value {
                    m.insert(sound.clone(), event.clone());
                }
                changed.insert(at.clone());
            }
        }
    }
    for (sound, lines) in &unsaid {
        let Some(any) = any_of(lines, &original) else { continue };
        let name = format!("ModManager.{sound}");
        for at in homes.get(*sound).into_iter().flatten() {
            let Some((_, kv)) = files.get_mut(at) else { continue };
            let Some(event) = kv.root.get(sound) else { continue };
            // 1.0, as the switch of a layer is written
            let Some(on) = event.get("volume").map(|n| detached(kv, n)) else { continue };
            let Value::Object(m) = &mut kv.root.value else { continue };
            m.insert(name.clone(), any.clone());
            if let Some(Value::Object(e)) = m.get_mut(*sound).map(|e| &mut e.value) {
                e.insert("soundevent_layer2".into(), Node::new(Value::Str(name.clone())));
                e.insert("soundevent_layer2_on".into(), on);
            }
            changed.insert(at.clone());
        }
    }
    changed
        .into_iter()
        .filter_map(|p| {
            let (file, kv) = &files[&p];
            let bytes = resource::replace(file, "DATA", 0, &kv3::write(kv).ok()?).ok()?;
            Some((p, bytes))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// On the game's own files (MM_TEST_PAK01): a persona and a bought voice speak in place of
    /// nearly every line of the hero, where Axe's automaton had two lines in five and Spectre's
    /// voices none at all.
    #[test]
    fn a_persona_and_a_bought_voice_speak_for_the_whole_hero() {
        let Ok(pak) = std::env::var("MM_TEST_PAK01") else { return };
        let ix = Index::open(std::path::Path::new(&pak)).unwrap();
        let table = ix.read("scripts/items/items_game.txt").unwrap().unwrap();
        let items = crate::schema::items_of(&table).unwrap();
        let lines = |name: &str| {
            let start = items.iter().find(|i| i.name == name).unwrap().start;
            let cues = crate::item_builder::item_voices(&table, start).unwrap();
            cues.iter().map(|c| voice_swaps(&rules_of(&ix, &c.hero).unwrap(), &c.key, &c.value, c.whole).len()).sum()
        };
        for (name, at_least) in [
            ("Axe Automaton Persona", 600),
            ("The Toy Butcher", 1000),
            ("Mercurial's Call", 1000),
            ("Phantom Advent - Voice", 350),
            ("The Good Old Days", 750),
        ] {
            let n: usize = lines(name);
            assert!(n >= at_least, "{name}: {n}");
        }
    }

    /// On the game's own files (MM_TEST_PAK01). Reported 2026-12-28: Earthshaker in Planetfall says nothing
    /// when Echo Slam hits a hero. The game has no line for one hero hit, but a sound of its own.
    #[test]
    fn planetfall_speaks_when_echo_slam_hits_one_hero() {
        let Ok(pak) = std::env::var("MM_TEST_PAK01") else { return };
        let ix = Index::open(std::path::Path::new(&pak)).unwrap();
        let cue = VoiceCue {
            hero: "npc_dota_hero_earthshaker".into(),
            key: "customresponse".into(),
            value: "eartharc_cosmos".into(),
            whole: false,
        };
        let out = sound_entries(&ix, &[], &[cue]);
        let (_, file) = out.iter().find(|(p, _)| p.ends_with("/game_sounds_earthshaker.vsndevts_c")).unwrap();
        let kv = kv3::read(resource::data_block(file).unwrap()).unwrap();
        let layer = s(kv.root.get("Hero_EarthShaker.EchoSlam.Single").unwrap(), "soundevent_layer2");
        let files = list(kv.root.get(layer), "vsnd_files");
        assert!(files.len() >= 20, "{}", files.len());
        assert!(files.iter().all(|f| f.as_str().unwrap().contains("/earth_arcana_")));
        // and the one plain line for a great slam is any of them too
        let (_, file) = out.iter().find(|(p, _)| p.ends_with("/game_sounds_vo_earthshaker.vsndevts_c")).unwrap();
        let kv = kv3::read(resource::data_block(file).unwrap()).unwrap();
        assert_eq!(list(kv.root.get("earthshaker_erth_ability_echo_03"), "vsnd_files").len(), files.len());
    }
}
