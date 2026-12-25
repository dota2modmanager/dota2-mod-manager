//! The animation a hero plays on the game's loadout screen, for the 3D preview
//! (issue #417).
//!
//! A hero's model lists its sequences in its ASEQ block, each with the activities it answers to:
//! the first is an ACT_ name, the rest are modifiers an item can switch on. The loadout plays the
//! sequence for ACT_DOTA_LOADOUT; the names differ per hero (Abaddon's loadout_anim, Juggernaut's
//! loadout_default_anim, Pudge's pudge_loadout), so they are read out of the model, not guessed.
//!
//! An item can bring its own: Pudge's Dragonclaw Hook plays pudge_loadout under "whalehook". The
//! sequence picked is the one whose modifiers are all among the items worn, with the most of them;
//! with none worn, the plain one with no modifier at all. ACT_DOTA_LOADOUT_STATUE is a still pose
//! for statues and is not the loadout.

use std::collections::{HashMap, HashSet};
use std::convert::Infallible;
use std::sync::{Arc, Mutex, OnceLock};

use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::kv::latin1;
use crate::kv3::{Block, Node};

/// A sequence's name and every activity it answers to, the ACT_ one and its modifiers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sequence {
    pub name: String,
    pub acts: Vec<String>,
    /// How often it is picked among those of the same activities.
    pub weight: f64,
}

fn weight(kv: &Block, acts: Option<&Node>) -> f64 {
    let of = items(acts).first().and_then(|a| a.get("m_nWeight")).and_then(|w| kv.number_of(w));
    of.filter(|w| *w > 0.0).unwrap_or(1.0)
}

fn text(n: Option<&Node>) -> String {
    n.and_then(Node::as_str).unwrap_or("").to_string()
}

fn items(n: Option<&Node>) -> &[Node] {
    n.map_or(&[], Node::items)
}

fn sequences_from_tree(kv: &Block) -> Vec<Sequence> {
    items(kv.root.get("m_localS1SeqDescArray"))
        .iter()
        .map(|d| Sequence {
            name: text(d.get("m_sName")),
            acts: items(d.get("m_activityArray")).iter().map(|a| text(a.get("m_name"))).filter(|a| !a.is_empty()).collect(),
            weight: weight(kv, d.get("m_activityArray")),
        })
        .filter(|s| !s.name.is_empty())
        .collect()
}

fn clip_sequences_from_tree(kv: &Block) -> Vec<Sequence> {
    items(kv.root.get("m_animArray"))
        .iter()
        .map(|a| Sequence {
            name: text(a.get("m_name")),
            acts: items(a.get("m_activityArray")).iter().map(|x| text(x.get("m_name"))).filter(|s| !s.is_empty()).collect(),
            weight: weight(kv, a.get("m_activityArray")),
        })
        .filter(|s| !s.name.is_empty() && !s.acts.is_empty())
        .collect()
}

/// The model's sequences, or none when the file has no sequence block or one this reader cannot take.
pub fn model_sequences(model: Option<&[u8]>) -> Vec<Sequence> {
    let read = || -> Option<Vec<Sequence>> {
        let model = model?;
        let kv = match crate::resource::data(model, "ASEQ", 0) {
            Ok(data) => crate::kv3::read(data).ok()?,
            Err(_) => crate::ntro::read_data(model).ok()?,
        };
        Some(sequences_from_tree(&kv))
    };
    read().unwrap_or_default()
}

/// The models whose clips a model plays besides its own, `models/....vmdl`: each of Tiny's sets is a
/// body without a clip that names his.
pub fn included_models(model: &[u8]) -> Vec<String> {
    let kv = crate::ntro::read_data(model).ok();
    let names = kv.as_ref().map_or(&[][..], |k| items(k.root.get("m_refAnimIncludeModels")));
    names.iter().map(|n| text(Some(n))).filter(|n| !n.is_empty()).collect()
}

fn external_group_sequences(read: &dyn Fn(&str) -> Option<Vec<u8>>, model: &[u8]) -> Vec<Sequence> {
    let Ok(kv) = crate::ntro::read_data(model) else { return Vec::new() };
    let mut out = Vec::new();
    let mut seen_groups: HashSet<String> = HashSet::new();
    let mut groups: Vec<String> = items(kv.root.get("m_refAnimGroups"))
        .iter()
        .map(|n| text(Some(n)))
        .filter(|s| !s.is_empty())
        .collect();
    for seq_path in items(kv.root.get("m_refSequenceGroups")).iter().map(|n| text(Some(n))).filter(|s| !s.is_empty()) {
        if let Some(bytes) = read(&format!("{seq_path}_c")) {
            out.extend(model_sequences(Some(&bytes)));
        }
    }
    while let Some(path) = groups.pop() {
        if !seen_groups.insert(path.to_lowercase()) {
            continue;
        }
        let Some(bytes) = read(&format!("{path}_c")) else { continue };
        let Ok(g) = crate::ntro::read_data(&bytes) else { continue };
        let seq_path = text(g.root.get("m_directHSeqGroup"));
        if !seq_path.is_empty() {
            if let Some(sb) = read(&format!("{seq_path}_c")) {
                out.extend(model_sequences(Some(&sb)));
            }
        }
        for anim_path in items(g.root.get("m_localHAnimArray")).iter().map(|n| text(Some(n))).filter(|s| !s.is_empty()) {
            if let Some(ab) = read(&format!("{anim_path}_c")) {
                if let Ok(akv) = crate::ntro::read_data(&ab) {
                    out.extend(clip_sequences_from_tree(&akv));
                }
            }
        }
        for inc in items(g.root.get("m_includedGroupArray")).iter().map(|n| text(Some(n))).filter(|s| !s.is_empty()) {
            groups.push(inc);
        }
    }
    out
}

/// The sequences of the model, then those of its animation groups and included models.
pub fn all_sequences(read: &dyn Fn(&str) -> Option<Vec<u8>>, model: Option<&[u8]>) -> Vec<Sequence> {
    let ext = model.map(|m| external_group_sequences(read, m)).unwrap_or_default();
    let others = model.map(included_models).unwrap_or_default();
    let others = others.iter().flat_map(|m| model_sequences(read(&format!("{m}_c")).as_deref()));
    model_sequences(model).into_iter().chain(ext).chain(others).collect()
}

fn re(cell: &'static OnceLock<Regex>, pattern: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pattern).expect("a valid pattern"))
}

/// Every activity modifier any item switches on, in lower case, from items_game; found once per table.
pub fn item_modifiers(text: &[u8]) -> Arc<HashSet<String>> {
    static SLOT: crate::memo::Slot<HashSet<String>> = Mutex::new(None);
    let made = crate::memo::per_text(&SLOT, text, |text| Ok::<_, Infallible>(modifiers_in(text)));
    made.unwrap_or_else(|e| match e {})
}

/// The table is latin1, a byte a character, and is read as it lies: turned into text and that into
/// UTF-16, as JavaScript has it, its 50 MB took four times as much for a moment.
fn modifiers_in(text: &[u8]) -> HashSet<String> {
    static MOD: OnceLock<Regex> = OnceLock::new();
    let modifier = re(&MOD, r#"(?i)"modifier"\s+"([^"]+)""#);
    let needle = b"\"activity\"";
    let mut out = HashSet::new();
    let mut from = 0;
    while let Some(a) = memchr::memmem::find(&text[from..], needle).map(|i| from + i) {
        // the block around it: a table cut short gives what JavaScript's slice gave, up to its last character
        let end = memchr::memchr(b'}', &text[a..]).map_or(text.len().saturating_sub(1), |i| a + i);
        let start = memchr::memrchr(b'{', &text[..a]).unwrap_or(text.len().saturating_sub(1));
        let block = text.get(start..end).unwrap_or_default();
        if let Some(m) = modifier.captures(&latin1(block)).and_then(|c| c.get(1)) {
            out.insert(m.as_str().to_lowercase());
        }
        from = a + needle.len();
    }
    out
}

/// The kinds of motion the 3D preview's list goes by, in its order.
const MOTION_GROUPS: [&str; 7] = ["stance", "idle", "run", "attack", "ability", "emote", "other"];

fn starts_any(act: &str, prefix: &str, alts: &[&str]) -> bool {
    act.strip_prefix(prefix).is_some_and(|r| alts.iter().any(|a| r.starts_with(a)))
}

fn motion_group(act: &str) -> &'static str {
    if starts_any(act, "ACT_DOTA_", &["LOADOUT", "SPAWN"]) {
        "stance"
    } else if act.starts_with("ACT_DOTA_IDLE") {
        "idle"
    } else if starts_any(act, "ACT_DOTA_", &["RUN", "WALK"]) {
        "run"
    } else if act.starts_with("ACT_DOTA_ATTACK") {
        "attack"
    } else if starts_any(act, "ACT_DOTA_", &["CAST", "OVERRIDE_ABILITY", "GENERIC_CHANNEL", "CHANNEL"]) {
        "ability"
    } else if starts_any(act, "ACT_DOTA_", &["TAUNT", "VICTORY"]) {
        "emote"
    } else {
        "other"
    }
}

/// A motion in that list: its sequence, its kind, its activity and modifiers for a label, and whether it ends.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Motion {
    pub name: String,
    pub group: &'static str,
    pub act: String,
    pub mods: Vec<String>,
    pub once: bool,
}

/// What goes on until something else starts: standing, moving, holding a spell, being held. A swing has an end.
fn lasts(act: &str) -> bool {
    starts_any(
        act,
        "ACT_DOTA_",
        &["IDLE", "RUN", "WALK", "LOADOUT", "CAPTURE", "DISABLED", "FLAIL", "GENERIC_CHANNEL", "CHANNEL"],
    )
}

/// What the body can be shown doing, by kind. A sequence with no activity is a layer of another
/// one ("@counter_helix") or the bind pose, and a statue's activity is the same motion again.
///
/// An item's modifier changes more than the loadout: Dragonclaw Hook's Pudge runs and swings by
/// "whalehook" too. So the game's own rule for the loadout goes for each motion: of the sequences
/// that differ only in the modifiers worn, those with the most of them stand for the rest. A
/// sequence that needs an item the hero does not wear is not one it can do.
/// `modifiers` are the worn items' activity modifiers; `of_items` every one some item switches on.
pub fn motion_list(seqs: &[Sequence], modifiers: &[String], of_items: &HashSet<String>) -> Vec<Motion> {
    let worn: HashSet<String> = modifiers.iter().map(|m| m.to_lowercase()).collect();
    let possible = |s: &Sequence| {
        s.acts
            .iter()
            .all(|a| a.starts_with("ACT_") || worn.contains(&a.to_lowercase()) || !of_items.contains(&a.to_lowercase()))
    };
    struct Listed<'a> {
        s: &'a Sequence,
        mods: Vec<String>,
        key: String,
        fits: usize,
    }
    let listed: Vec<Listed> = seqs
        .iter()
        .filter(|s| !s.acts.is_empty() && !s.acts[0].contains("_STATUE") && possible(s))
        .map(|s| {
            let mods: Vec<String> = s.acts[1..].iter().filter(|a| !a.starts_with("ACT_")).cloned().collect();
            let mut own: Vec<String> =
                mods.iter().filter(|m| !worn.contains(&m.to_lowercase())).map(|m| m.to_lowercase()).collect();
            own.sort_by(|a, b| crate::js::cmp_utf16(a, b));
            let key = std::iter::once(s.acts[0].clone()).chain(own.iter().cloned()).collect::<Vec<_>>().join(" ");
            let fits = mods.len() - own.len();
            Listed { s, mods, key, fits }
        })
        .collect();
    let mut best: HashMap<&str, usize> = HashMap::new();
    for m in &listed {
        let b = best.entry(&m.key).or_insert(0);
        *b = (*b).max(m.fits);
    }
    let out: Vec<Motion> = listed
        .iter()
        .filter(|m| best.get(m.key.as_str()) == Some(&m.fits))
        .map(|m| Motion {
            name: m.s.name.clone(),
            group: motion_group(&m.s.acts[0]),
            act: m.s.acts[0].clone(),
            mods: m.mods.clone(),
            once: !lasts(&m.s.acts[0]),
        })
        .collect();
    MOTION_GROUPS.iter().flat_map(|g| out.iter().filter(move |m| m.group == *g).cloned()).collect()
}

const LOADOUT: &str = "ACT_DOTA_LOADOUT";
const IDLE: &str = "ACT_DOTA_IDLE";
const SPAWN: &str = "ACT_DOTA_SPAWN";
const RARE_LOADOUT: &str = "ACT_DOTA_LOADOUT_RARE";

/// The idle for what is worn: of the clips the game picks from by its idle activity, the one that asks
/// for the most of `modifiers` and for nothing else. A clip only named "idle" comes after them, for it
/// may be the pose of a statue (Morphling, Lone Druid).
pub fn idle_sequence(seqs: &[Sequence], modifiers: &[String]) -> Option<String> {
    let own = |s: &Sequence| s.acts.iter().filter(|a| !a.starts_with("ACT_")).count();
    let fits = |s: &&Sequence| {
        let mut asks = s.acts.iter().filter(|a| !a.starts_with("ACT_"));
        s.acts.iter().any(|a| a == IDLE) && asks.all(|a| modifiers.iter().any(|m| m.eq_ignore_ascii_case(a)))
    };
    let best = seqs.iter().filter(fits).rev().max_by_key(|s| (own(s), s.name == "idle"));
    best.or_else(|| seqs.iter().find(|s| s.name == "idle")).map(|s| s.name.clone())
}

/// The loadout sequence for what the hero wears (the worn items' activity modifiers), or None
/// for a model that has none.
pub fn loadout_sequence(seqs: &[Sequence], modifiers: &[String]) -> Option<String> {
    let worn: HashSet<String> = modifiers.iter().map(|m| m.to_lowercase()).collect();
    // the page itself sets "loadout", so a clip that asks for it asks for nothing that is worn: Zeus with
    // his Lightning Weapon stands by "lightning loadout"
    let mods = |s: &Sequence| {
        let own = s.acts.iter().filter(|a| !a.starts_with("ACT_")).map(|a| a.to_lowercase());
        own.filter(|a| a != "loadout").collect::<Vec<_>>()
    };
    let mut loadouts: Vec<(String, Vec<String>)> =
        seqs.iter().filter(|s| s.acts.iter().any(|a| a == LOADOUT)).map(|s| (s.name.clone(), mods(s))).collect();
    // a body of its own (Crystal Maiden's arcana) writes its loadout as an idle with the "loadout" modifier
    if loadouts.is_empty() {
        loadouts = seqs
            .iter()
            .filter(|s| s.acts.iter().any(|a| a == IDLE) && s.acts.iter().any(|a| a.eq_ignore_ascii_case("loadout")))
            .map(|s| (s.name.clone(), mods(s)))
            .collect();
    }
    // a hero's debut film (Kez's kez_debut_anim_idle) is a loadout too, and walks off the stage:
    // it stands only for a hero with nothing else
    let debut = |n: &str| n.to_lowercase().contains("debut");
    if loadouts.iter().any(|(n, _)| !debut(n)) {
        loadouts.retain(|(n, _)| !debut(n));
    }
    let mut fits: Vec<&(String, Vec<String>)> =
        loadouts.iter().filter(|(_, m)| !m.is_empty() && m.iter().all(|x| worn.contains(x))).collect();
    fits.sort_by_key(|f| std::cmp::Reverse(f.1.len()));
    fits.first()
        .copied()
        .or_else(|| loadouts.iter().find(|(_, m)| m.is_empty()))
        .or(loadouts.first())
        .map(|(n, _)| n.clone())
}

/// A clip of the page, and how often it comes up among those it stands for.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Turn {
    pub name: String,
    pub weight: f64,
}

/// What a hero does on the page of the game, one after another: he comes in by one of `entrances`,
/// stands by `stands`, and between two of those there may be one of `rares`.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Turns {
    pub entrances: Vec<Turn>,
    pub stands: Vec<Turn>,
    pub rares: Vec<Turn>,
}

/// How often one of `rares` is played where a stand would be: the game's `rare_loadout_anim_chance`.
pub const RARE: f64 = 0.1;

impl Turns {
    /// The clips of a model whose stance, by what is worn, is `stand`.
    pub fn of(seqs: &[Sequence], modifiers: &[String], stand: Option<&str>) -> Turns {
        let worn: HashSet<String> = modifiers.iter().map(|m| m.to_lowercase()).collect();
        let mods = |s: &Sequence| {
            let own = s.acts.iter().skip(1).map(|a| a.to_lowercase()).filter(|a| a != "loadout");
            own.collect::<std::collections::BTreeSet<_>>()
        };
        let turn = |s: &Sequence| Turn { name: s.name.clone(), weight: s.weight };
        // the sequences of an activity that ask for the most of what is worn, and for nothing else
        let of = |act: &str, marked: bool| {
            let fits = |s: &&Sequence| {
                s.acts.first().is_some_and(|a| a == act)
                    && (!marked || s.acts.iter().any(|a| a.eq_ignore_ascii_case("loadout")))
                    && mods(s).iter().all(|m| worn.contains(m))
            };
            let all: Vec<_> = seqs.iter().filter(fits).collect();
            let most = all.iter().map(|s| mods(s).len()).max();
            all.into_iter().filter(|s| Some(mods(s).len()) == most).map(turn).collect::<Vec<_>>()
        };
        let stance = stand.and_then(|name| seqs.iter().find(|s| s.name == name));
        let alike = |s: &&Sequence| stance.is_some_and(|x| x.acts.first() == s.acts.first() && mods(x) == mods(s));
        Turns {
            entrances: of(SPAWN, true),
            stands: seqs.iter().filter(alike).map(turn).collect(),
            rares: of(RARE_LOADOUT, false),
        }
    }

    /// The likeliest of a list, the first of several.
    pub fn first(of: &[Turn]) -> Option<&str> {
        of.iter().fold(None, |b: Option<&Turn>, t| b.filter(|b| b.weight >= t.weight).or(Some(t))).map(|t| &*t.name)
    }
}

/// One of the list by its weights, `dice` from 0 to 1, one not included.
pub fn drawn<T>(of: &[T], weight: impl Fn(&T) -> f64, dice: f64) -> Option<&T> {
    let mut left = dice * of.iter().map(&weight).sum::<f64>();
    let found = of.iter().find(|t| {
        left -= weight(t);
        left < 0.0
    });
    found.or(of.last())
}

/// What a wearable does on its own while the hero stands: its loadout, else its idle, else a clip
/// named for standing. About a third of the worn models in the game have one (a cape, a tail, a
/// mount's head); the rest are bones that follow the body and nothing else.
pub fn wearable_clip(seqs: &[Sequence]) -> Option<String> {
    static BIND: OnceLock<Regex> = OnceLock::new();
    static STAND: OnceLock<Regex> = OnceLock::new();
    let plain: Vec<Sequence> =
        seqs.iter().filter(|s| !re(&BIND, r"(?i)bind_?pose|^@").is_match(&s.name)).cloned().collect();
    loadout_sequence(&plain, &[])
        .or_else(|| idle_sequence(&plain, &[]))
        .or_else(|| plain.iter().find(|s| re(&STAND, r"(?i)idle|loadout").is_match(&s.name)).map(|s| s.name.clone()))
}

/// The activity modifiers an item's visuals switch on: Dragonclaw Hook's "whalehook".
pub fn item_activities(block: &str) -> Vec<String> {
    static ASSET: OnceLock<Regex> = OnceLock::new();
    static TYPE: OnceLock<Regex> = OnceLock::new();
    static STYLE: OnceLock<Regex> = OnceLock::new();
    static MOD: OnceLock<Regex> = OnceLock::new();
    let mut out = Vec::new();
    for m in re(&ASSET, r#"(?i)"asset_modifier[0-9]*"\s*\{([^{}]*)\}"#).captures_iter(block) {
        let body = &m[1];
        if !re(&TYPE, r#"(?i)"type"\s+"activity""#).is_match(body) {
            continue;
        }
        let style = re(&STYLE, r#"(?i)"style"\s+"([0-9]+)""#).captures(body).map(|c| c[1].to_string());
        let modifier = re(&MOD, r#"(?i)"modifier"\s+"([^"]+)""#).captures(body).map(|c| c[1].to_string());
        if let Some(md) = modifier {
            if style.as_deref().is_none_or(|s| s == "0") {
                out.push(md);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seq(name: &str, acts: &[&str]) -> Sequence {
        Sequence { name: name.into(), acts: acts.iter().map(|a| a.to_string()).collect(), weight: 1.0 }
    }

    #[test]
    fn he_comes_in_and_stands_as_on_the_page_of_the_game() {
        let mut seqs = [
            seq("spawn", &[SPAWN]),
            seq("roar", &[LOADOUT]),
            seq("stand", &[LOADOUT]),
            seq("front", &[LOADOUT, "front_page"]),
            seq("look", &[RARE_LOADOUT]),
            seq("aeons_look", &[RARE_LOADOUT, "aeons"]),
            seq("aeons_in", &[SPAWN, "loadout", "aeons"]),
            seq("in", &[SPAWN, "loadout"]),
            seq("alt_in", &[SPAWN, "loadout"]),
        ];
        seqs[2].weight = 5.0;
        let names = |of: &[Turn]| of.iter().map(|t| t.name.clone()).collect::<Vec<_>>();
        let plain = Turns::of(&seqs, &[], Some("roar"));
        assert_eq!(names(&plain.entrances), ["in", "alt_in"], "the spawn of a match is not it");
        assert_eq!(names(&plain.stands), ["roar", "stand"]);
        assert_eq!(names(&plain.rares), ["look"]);
        assert_eq!((Turns::first(&plain.stands), Turns::first(&plain.entrances)), (Some("stand"), Some("in")));
        let worn = Turns::of(&seqs, &["Aeons".into()], Some("roar"));
        assert_eq!((names(&worn.entrances), names(&worn.rares)), (vec!["aeons_in".into()], vec!["aeons_look".into()]));
        let at = |dice| drawn(&plain.stands, |t| t.weight, dice).map(|t| &*t.name);
        assert_eq!((at(0.1), at(0.2), at(0.99)), (Some("roar"), Some("stand"), Some("stand")));
    }

    #[test]
    fn the_idle_is_the_game_s_and_not_the_pose_of_a_statue() {
        let statue = "ACT_DOTA_IDLE_STATUE";
        let seqs = [seq("idle_anim", &[IDLE]), seq("tears_idle", &[IDLE, "tears"]), seq("idle", &[statue])];
        assert_eq!(idle_sequence(&seqs, &[]).as_deref(), Some("idle_anim"));
        assert_eq!(idle_sequence(&seqs, &["Tears".into()]).as_deref(), Some("tears_idle"));
        assert_eq!(idle_sequence(&seqs[2..], &[]).as_deref(), Some("idle"));
        let two = [seq("other", &[IDLE]), seq("idle", &[IDLE]), seq("hurt", &[IDLE, "injured"])];
        assert_eq!(idle_sequence(&two, &[]).as_deref(), Some("idle"));
    }

    #[test]
    fn a_stance_that_also_asks_for_the_page_is_the_worn_item_s() {
        let seqs = [seq("main", &[LOADOUT]), seq("lightning", &[LOADOUT, "lightning", "loadout"])];
        assert_eq!(loadout_sequence(&seqs, &["lightning".into()]).as_deref(), Some("lightning"));
        assert_eq!(loadout_sequence(&seqs, &[]).as_deref(), Some("main"));
    }

    #[test]
    fn a_debut_film_is_not_the_stance() {
        let seqs = [seq("kez_debut_anim_idle", &[LOADOUT]), seq("idle_loadout_postgame", &[LOADOUT])];
        assert_eq!(loadout_sequence(&seqs, &[]).as_deref(), Some("idle_loadout_postgame"));
        // nor when the worn weapon's modifier names it
        let worn = [seq("kez_debut_anim_idle", &[LOADOUT, "katana"]), seq("idle_loadout_postgame", &[LOADOUT])];
        assert_eq!(loadout_sequence(&worn, &["katana".into()]).as_deref(), Some("idle_loadout_postgame"));
        // a hero with nothing else still stands in it
        assert_eq!(loadout_sequence(&seqs[..1], &[]).as_deref(), Some("kez_debut_anim_idle"));
    }
}
