//! `modkit clips <ours.vmdl_c> --hero <hero> --out <dir>`: a hero's model with new animation clips.
//!
//! The clips are made by compiling the hero's model again from Source2Viewer's decompile with your
//! .dmx clips in place of Valve's (skills/dota2-modding/references/animations.md). That compile is
//! not Valve's model: the decompile has no morphs and changes things the game cares about. So only
//! the animation blocks (ANIM, ASEQ, AGRP) of your compile go into Valve's own model from pak01,
//! whose meshes, morphs, physics and the rest stay. Built for the Necrophos "Scream" set, where
//! each of the repairs below was a hero standing in its bind pose or turning its head backwards.

use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};
use std::path::Path;

use mm_core::kv3::{self, Block, Kv3Error, Node, Value};
use mm_core::{js, resource};
use serde_json::json;

use super::parts::Opts;
use crate::game::{pak01, read_file, read_game, write_file, RUN};
use crate::Out;

fn member<'a>(n: &'a Node, key: &str) -> Result<&'a Node, String> {
    n.get(key).ok_or_else(|| format!("no {key} in the model"))
}
fn member_mut<'a>(n: &'a mut Node, key: &str) -> Result<&'a mut Node, String> {
    n.get_mut(key).ok_or_else(|| format!("no {key} in the model"))
}
fn items_mut<'a>(n: &'a mut Node, key: &str) -> Result<&'a mut Vec<Node>, String> {
    match &mut member_mut(n, key)?.value {
        Value::Array { items, .. } => Ok(items),
        _ => Err(format!("{key} is not a list")),
    }
}
fn items<'a>(n: &'a Node, key: &str) -> Result<&'a [Node], String> {
    member(n, key).map(Node::items)
}
fn text<'a>(n: &'a Node, key: &str) -> &'a str {
    n.get(key).and_then(Node::as_str).unwrap_or("")
}
fn put(n: &mut Node, key: &str, v: Node) {
    if let Value::Object(m) = &mut n.value {
        m.insert(key.into(), v);
    }
}
fn number(kv: &Block, n: &Node) -> Result<i64, String> {
    kv.number_of(n).map(|v| v as i64).ok_or_else(|| "a number was expected in the model".into())
}
fn say(e: Kv3Error) -> String {
    e.to_string()
}
fn int32(v: i64) -> Node {
    Node::new(Value::Number { ty: 11, cell: None, type_at: None, raw: Some((v as i32).to_le_bytes().to_vec().into()) })
}
/// The strings of a list.
fn strings(list: &[Node]) -> Vec<String> {
    list.iter().map(|s| s.as_str().unwrap_or("").to_string()).collect()
}
/// A number's own bytes set to `v`, when it has bytes wide enough.
fn set_raw(n: &mut Node, v: i64) -> bool {
    let Value::Number { raw: Some(raw), .. } = &mut n.value else { return false };
    let width = raw.len().min(8);
    if width < 8 && v >= 1i64 << (width * 8 - 1) {
        return false;
    }
    raw[..width].copy_from_slice(&v.to_le_bytes()[..width]);
    true
}
/// Change a block's tree with the block itself at hand, which its numbers lie in.
fn with_root<T>(kv: &mut Block, change: impl FnOnce(&mut Block, &mut Node) -> Result<T, String>) -> Result<T, String> {
    let mut root = std::mem::replace(&mut kv.root, Node::new(Value::Other { ty: 1, value: None }));
    let done = change(kv, &mut root);
    kv.root = root;
    done
}
fn set_number(kv: &mut Block, n: &mut Node, v: i64) -> Result<bool, String> {
    kv.set_number(n, v as f64).map_err(say)
}

const SEQUENCES: &str = "m_localS1SeqDescArray";
const NAMES: &str = "m_localSequenceNameArray";
const MASKS: &str = "m_localBoneMaskArray";

/// A sequence plays through a weight list (a bone mask), and the decompile loses which one: every
/// sequence comes back on the default list, every bone at full weight. A layer meant to move almost
/// nothing then moves everything. Seen on a hero whose idle adds a tail layer through a list that
/// gives every bone weight 0 (it drives only a morph): at full weight it put the whole body into the
/// layer clip's bind pose for a second and a half every few idles, the weapons on the ground. Valve's
/// lists go back in, and each sequence takes Valve's choice by name. Answers how many changed list.
pub fn restore_weight_lists(valve: &Block, ours: &mut Block) -> Result<usize, String> {
    let Some(masks) = valve.root.get(MASKS).map(|m| valve.detached(m)) else { return Ok(0) };
    if ours.root.get(MASKS).is_none() {
        return Ok(0);
    }
    let mut wants = HashMap::new();
    for s in items(&valve.root, SEQUENCES)? {
        wants.insert(text(s, "m_sName"), number(valve, member(s, "m_nLocalWeightlist")?)?);
    }
    with_root(ours, |kv, root| {
        put(root, MASKS, masks);
        let mut changed = 0;
        for s in items_mut(root, SEQUENCES)? {
            let Some(want) = wants.get(text(s, "m_sName")).copied() else { continue };
            let Some(list) = s.get_mut("m_nLocalWeightlist") else { continue };
            if number(kv, list)? != want {
                // 0 and 1 stored as a type alone hold nothing else: such a one gets bytes
                if !set_number(kv, list, want)? {
                    *list = int32(want);
                }
                changed += 1;
            }
        }
        Ok(changed)
    })
}

/// Valve's model can keep a clip apart from the sequence that plays it, under the sequence's name
/// with @@ in front (necrolyte: cast_ghost_shroud plays @@cast_ghost_shroud). The decompile drops the
/// @@, the compile then has one name for both, and every sequence after it moves up a number: online
/// the server asks for #31 and the hero plays what Valve calls #32. Such clips get their name back,
/// the name list becomes Valve's, and every reference follows its name to the new number. Answers
/// the clips renamed.
pub fn restore_names(
    aseq: &mut Block,
    anim: &mut Block,
    valve_names: &[String],
    our_names: &[String],
    valve_clips: &HashSet<String>,
) -> Result<Vec<String>, String> {
    let clips = items_mut(&mut anim.root, "m_animArray")?;
    let mut at: HashMap<String, usize> = clips.iter().enumerate().map(|(i, a)| (text(a, "m_name").to_string(), i)).collect();
    let mut renamed: Vec<(String, String)> = Vec::new();
    for name in valve_names {
        let bare = name.trim_start_matches('@');
        if our_names.contains(name) || bare == name || !valve_clips.contains(name) || valve_clips.contains(bare) {
            continue;
        }
        let (Some(&clip), false) = (at.get(bare), at.contains_key(name)) else { continue };
        put(&mut clips[clip], "m_name", Node::new(Value::Str(name.clone())));
        renamed.retain(|(b, _)| b != bare);
        renamed.push((bare.to_string(), name.clone()));
    }
    at.clear();
    let known = |n: &String| our_names.contains(n) || renamed.iter().any(|(_, r)| r == n);
    if renamed.is_empty() || !valve_names.iter().all(known) {
        return Ok(vec![]);
    }
    at.extend(valve_names.iter().enumerate().map(|(i, n)| (n.clone(), i)));
    // a fetch plays clips: a renamed one under its new name; a layer plays a sequence, which kept its name
    let moved = |old: i64, clip: bool| -> Result<Node, String> {
        let name = usize::try_from(old).ok().and_then(|i| our_names.get(i)).ok_or_else(|| format!("no sequence #{old}"))?;
        let name = renamed.iter().find(|(bare, _)| clip && bare == name).map_or(name, |(_, to)| to);
        at.get(name).map(|i| int32(*i as i64)).ok_or_else(|| format!("Valve's model has no {name}"))
    };
    with_root(aseq, |kv, root| {
        for s in items_mut(root, SEQUENCES)? {
            if let Value::Array { items, element, .. } = &mut member_mut(member_mut(s, "m_fetch")?, "m_localReferenceArray")?.value {
                for r in items.iter_mut() {
                    *r = moved(number(kv, r)?, true)?;
                }
                *element = None;
            }
            for l in items_mut(s, "m_autoLayerArray")? {
                let to = moved(number(kv, member(l, "m_nLocalReference")?)?, false)?;
                put(l, "m_nLocalReference", to);
            }
        }
        let names = items_mut(root, NAMES)?;
        let flag = names.first().map_or(0, |n| n.flag);
        *names = valve_names.iter().map(|n| Node { value: Value::Str(n.clone()), flag }).collect();
        Ok(())
    })?;
    Ok(renamed.into_iter().map(|(_, to)| to).collect())
}

fn block(file: &[u8], name: &str) -> Result<Block, String> {
    kv3::read(resource::data(file, name, 0).map_err(|e| e.to_string())?).map_err(say)
}

/// The game path of the model a word names: a word with a slash is already a path and only gets
/// the compiled `_c` ending when it lacks it, so an arcana or an item can be opened; a word
/// without one stays a hero's name.
pub fn model_path(word: &str) -> String {
    if word.contains('/') {
        if word.ends_with(".vmdl") {
            format!("{word}_c")
        } else {
            word.to_string()
        }
    } else {
        format!("models/heroes/{word}/{word}.vmdl_c")
    }
}

/// `modkit model <hero|path> [--out model.json]`: what a model holds for whoever makes clips for
/// it. Bones in Valve's order (a clip's tracks go by bone number), and each sequence with the
/// activity that plays it and its modifiers (the decompile drops modifiers;
/// scripts/prepare_vmdl.py puts them back from this file).
pub fn model(opts: &Opts, out: Out) -> Result<u8, String> {
    let hero = opts.word(0).ok_or("usage: modkit model <hero|path> [--out model.json]")?;
    let (_, index) = pak01(opts.text("game"))?;
    let rel = model_path(hero);
    let file = read_game(&index, &rel)?.ok_or_else(|| format!("no {rel} in pak01"))?;
    let bones = strings(items(member(&block(&file, "DATA")?.root, "m_modelSkeleton")?, "m_boneName")?);
    let aseq = block(&file, "ASEQ")?;
    let names = strings(items(&aseq.root, NAMES)?);
    let descs = items(&aseq.root, SEQUENCES)?;
    let mut lines = Vec::new();
    let mut sequences = Vec::new();
    for s in descs {
        let name = text(s, "m_sName");
        let acts: Vec<&str> =
            s.get("m_activityArray").map(Node::items).unwrap_or(&[]).iter().map(|e| text(e, "m_name")).collect();
        let mut plays = Vec::new();
        for r in items(member(s, "m_fetch")?, "m_localReferenceArray")? {
            let at = number(&aseq, r)?;
            plays.push(usize::try_from(at).ok().and_then(|i| names.get(i)).cloned());
        }
        let looping = match s.get("m_flags").and_then(|f| f.get("m_bLooping")).map(|n| &n.value) {
            Some(Value::Other { ty, value }) => value.map_or(*ty == 13, |v| v != 0),
            _ => false,
        };
        let number = names.iter().position(|n| n == name).map_or(-1, |i| i as i64);
        let (activity, modifiers) = (acts.first().copied(), acts.get(1..).unwrap_or(&[]));
        let others = if plays.len() > 1 || plays.first().and_then(Option::as_deref) != Some(name) {
            let list: Vec<&str> = plays.iter().map(|p| p.as_deref().unwrap_or("")).collect();
            format!("  plays {}", list.join(", "))
        } else {
            String::new()
        };
        lines.push(format!("  #{number:>2} {name:<32} {:<34} {}{others}", activity.unwrap_or(""), modifiers.join(" ")));
        sequences.push(json!({ "number": number, "name": name, "activity": activity, "modifiers": modifiers, "plays": plays, "looping": looping }));
    }
    let clips_only: Vec<&String> = names.iter().filter(|n| !descs.iter().any(|s| text(s, "m_sName") == *n)).collect();
    let anim = block(&file, "ANIM")?;
    let clips: Vec<&str> = items(&anim.root, "m_animArray")?.iter().map(|a| text(a, "m_name")).collect();
    let all = json!({ "hero": hero, "bones": bones, "sequences": sequences, "clipsWithoutSequence": clips_only, "clips": clips });
    let all = js::stringify(&all, " ");
    if let Some(to) = opts.text("out") {
        write_file(Path::new(to), all.as_bytes())?;
    }
    if opts.has("json") {
        tell!(out, "{all}");
        return Ok(0);
    }
    tell!(
        out,
        "{rel}: {} bones, {} sequence numbers ({} sequences, {} clips played only through them)",
        bones.len(),
        names.len(),
        descs.len(),
        clips_only.len()
    );
    for l in lines {
        tell!(out, "{l}");
    }
    if let Some(to) = opts.text("out") {
        tell!(out, "written to {to}");
    }
    Ok(0)
}

fn channels(agrp: &Block) -> Result<&[Node], String> {
    items(member(&agrp.root, "m_decodeKey")?, "m_dataChannelArray")
}
fn channel<'a>(agrp: &'a Block, class: &str) -> Result<Option<&'a Node>, String> {
    Ok(channels(agrp)?.iter().find(|c| text(c, "m_szChannelClass") == class))
}
/// The bones in the order the animation's tracks go by.
fn track_bones(agrp: &Block) -> Result<Vec<String>, String> {
    let bones = channel(agrp, "BoneChannel")?.ok_or("no BoneChannel in the model's animations")?;
    items(bones, "m_szElementNameArray").map(strings)
}
/// Where each clip is in a model's list, by its name (the last of a name), in the list's order.
fn clip_places(anim: &Block) -> Result<(Vec<String>, HashMap<String, usize>), String> {
    let mut order = Vec::new();
    let mut at = HashMap::new();
    for (i, a) in items(&anim.root, "m_animArray")?.iter().enumerate() {
        let name = text(a, "m_name").to_string();
        if at.insert(name.clone(), i).is_none() {
            order.push(name);
        }
    }
    Ok((order, at))
}

/// Each sequence that blends several poses by a pose parameter (the turns layer) comes out of the
/// decompile as one plain clip: it fetches as Valve's does, with Valve's flags (m_bMulti says it
/// blends; without it the head turned round while the hero ran). Answers how many.
fn restore_blends(valve: &Block, ours: &mut Block) -> Result<usize, String> {
    let mut fetched = 0;
    for s in items(&valve.root, SEQUENCES)? {
        let fetch = member(s, "m_fetch")?;
        let refs = items(fetch, "m_localReferenceArray")?.iter().map(|r| number(valve, r)).collect::<Result<Vec<_>, _>>()?;
        let name = text(s, "m_sName");
        let mine = items_mut(&mut ours.root, SEQUENCES)?.iter_mut().rfind(|m| text(m, "m_sName") == name);
        let Some(mine) = mine.filter(|_| refs.len() >= 2 && !refs.contains(&-1)) else { continue };
        put(mine, "m_fetch", valve.detached(fetch));
        put(mine, "m_flags", valve.detached(member(s, "m_flags")?));
        fetched += 1;
    }
    Ok(fetched)
}

/// The poses a blend plays are Valve's own, segment for segment: the decompile hands them over as
/// differences from the bind pose and the compiler makes whole poses of them. Answers how many
/// clips took Valve's.
fn restore_poses(valve: &Block, ours: &mut Block, from_valve: &dyn Fn(&str) -> bool) -> Result<usize, String> {
    let (_, places) = clip_places(ours)?;
    let valve_segments = items(&valve.root, "m_segmentArray")?;
    let mut unique = number(ours, member(&ours.root, "m_nMaxUniqueFrameIndex")?)?;
    let mut moved: HashMap<i64, i64> = HashMap::new();
    let mut poses = 0;
    with_root(ours, |kv, root| {
        for a in items(&valve.root, "m_animArray")? {
            let name = text(a, "m_name");
            let Some(&mine) = places.get(name).filter(|_| from_valve(name)) else { continue };
            let mut data = valve.detached(member(a, "m_pData")?);
            for frame in items_mut(&mut data, "m_frameblockArray")? {
                let Value::Array { items: list, element, .. } = &mut member_mut(frame, "m_segmentIndexArray")?.value else {
                    continue;
                };
                for r in list.iter_mut() {
                    let from = number(valve, r)?;
                    if let Entry::Vacant(place) = moved.entry(from) {
                        let segment = usize::try_from(from).ok().and_then(|i| valve_segments.get(i));
                        let mut segment = valve.detached(segment.ok_or_else(|| format!("no segment #{from} in Valve's model"))?);
                        unique += 1;
                        if !set_raw(member_mut(&mut segment, "m_nUniqueFrameIndex")?, unique) {
                            put(&mut segment, "m_nUniqueFrameIndex", int32(unique));
                        }
                        let ours = items_mut(root, "m_segmentArray")?;
                        ours.push(segment);
                        place.insert(ours.len() as i64 - 1);
                    }
                    let to = moved[&from];
                    if !set_raw(r, to) {
                        *element = None;
                        *r = int32(to);
                    }
                }
            }
            let mine = &mut items_mut(root, "m_animArray")?[mine];
            put(mine, "m_pData", data);
            put(mine, "m_movementArray", valve.detached(member(a, "m_movementArray")?));
            poses += 1;
        }
        set_number(kv, member_mut(root, "m_nMaxUniqueFrameIndex")?, unique)?;
        Ok(poses)
    })
}

pub fn clips(opts: &Opts, out: Out) -> Result<u8, String> {
    let (Some(ours), Some(hero), Some(dir)) = (opts.word(0), opts.text("hero"), opts.text("out")) else {
        return Err("usage: modkit clips <compiled ours.vmdl_c> --hero <hero> --out <dir>".into());
    };
    let (_, index) = pak01(opts.text("game"))?;
    let rel = format!("models/heroes/{hero}/{hero}.vmdl_c");
    let file = read_game(&index, &rel)?.ok_or_else(|| format!("no {rel} in pak01"))?;
    let ours = read_file(Path::new(ours))?;

    // 0. a clip's tracks go by their place in the animation's bone channel: the compile must list the
    //    bones there as Valve's does, or Valve's poses copied in below move the wrong bones
    let (valve_agrp, mut agrp) = (block(&file, "AGRP")?, block(&ours, "AGRP")?);
    let (valve_bones, our_bones) = (track_bones(&valve_agrp)?, track_bones(&agrp)?);
    let none = "undefined".to_string();
    if valve_bones != our_bones {
        let at = valve_bones.iter().enumerate().position(|(i, b)| our_bones.get(i) != Some(b));
        let (early, theirs) = match at {
            Some(i) => (our_bones.get(i).unwrap_or(&none), &valve_bones[i]),
            None => (&our_bones[valve_bones.len()], &none),
        };
        let fix = if valve_bones.contains(early) {
            format!("Add \"{early}\" to \"move_last\" in prepare_vmdl.py's config and compile again.")
        } else {
            "The skeletons differ: compile from the hero's own decompiled vmdl.".to_string()
        };
        let at = at.unwrap_or(valve_bones.len());
        return Err(format!("animated bone #{at} is {early} in your compile and {theirs} in Valve's. {fix}"));
    }

    // 1. the server picks a sequence by its number in its own model: same names, same order
    let (valve_seq, mut aseq) = (block(&file, "ASEQ")?, block(&ours, "ASEQ")?);
    let (valve_anim, mut anim) = (block(&file, "ANIM")?, block(&ours, "ANIM")?);
    let valve_names = strings(items(&valve_seq.root, NAMES)?);
    let our_names = strings(items(&aseq.root, NAMES)?);
    let valve_clips: HashSet<String> = clip_places(&valve_anim)?.0.into_iter().collect();
    let restored = restore_names(&mut aseq, &mut anim, &valve_names, &our_names, &valve_clips)?;
    let now = strings(items(&aseq.root, NAMES)?);
    if now != valve_names {
        let at = (0..).find(|&i| valve_names.get(i) != now.get(i)).unwrap_or(0);
        return Err(format!(
            "sequences differ from Valve's at #{at} ({} / {}); {} vs {}. Swap clips, never add or reorder; put bindPose first in the vmdl's AnimationList.",
            valve_names.get(at).unwrap_or(&none),
            now.get(at).unwrap_or(&none),
            now.len(),
            valve_names.len()
        ));
    }

    // 2. the decompile has no morphs: Valve's morph channel goes back into the decode key, or the
    //    game has nothing to drive the face with and draws the hero as a flat glow
    let morph = channel(&valve_agrp, "MorphChannel")?.map(|c| valve_agrp.detached(c));
    let with_morph = morph.is_some();
    if let Some(morph) = morph.filter(|_| matches!(channel(&agrp, "MorphChannel"), Ok(None))) {
        let count = number(&valve_agrp, member(member(&valve_agrp.root, "m_decodeKey")?, "m_nChannelElements")?)?;
        with_root(&mut agrp, |kv, root| {
            let key = member_mut(root, "m_decodeKey")?;
            items_mut(key, "m_dataChannelArray")?.push(morph);
            set_number(kv, member_mut(key, "m_nChannelElements")?, count)
        })?;
    }

    // 3. blends fetch as Valve's do, and each sequence plays through Valve's weight list
    let fetched = restore_blends(&valve_seq, &mut aseq)?;
    let weighted = restore_weight_lists(&valve_seq, &mut aseq)?;

    // 4. --valve-clips a,b: clips whose names hold any of these words are Valve's; by default the look poses
    let words: Option<Vec<&str>> =
        opts.text("valve-clips").map(|w| w.split(',').filter(|w| !w.is_empty()).collect());
    let poses = restore_poses(&valve_anim, &mut anim, &|name| match &words {
        Some(words) => words.iter().any(|w| name.contains(w)),
        None => name.starts_with('@') && name.contains("_lookFrame_"),
    })?;

    // 5. the compiler also makes a clip of each blend's source (turns, immosh_turns) that Valve's model
    //    has not got: one pose, the full turn, which the walk then played. It gets the middle pose.
    let mut extra = Vec::new();
    let (order, places) = clip_places(&anim)?;
    for name in order.iter().filter(|n| !valve_clips.contains(*n)) {
        let still = match places.get(&format!("@{name}_lookFrame_1")) {
            Some(&i) => Some(anim.detached(member(&items(&anim.root, "m_animArray")?[i], "m_pData")?)),
            None => None,
        };
        match still {
            Some(pose) => put(&mut items_mut(&mut anim.root, "m_animArray")?[places[name]], "m_pData", pose),
            None => extra.push(name.as_str()),
        }
    }

    let mut made = file;
    for (name, kv) in [("ANIM", &anim), ("ASEQ", &aseq), ("AGRP", &agrp)] {
        made = resource::replace(&made, name, 0, &kv3::write(kv).map_err(say)?).map_err(|e| e.to_string())?;
    }
    let to = js::path_join(&[dir, &rel]);
    write_file(Path::new(&to), &made)?;
    if !restored.is_empty() {
        tell!(out, "clips renamed back to Valve's names: {}", restored.join(", "));
    }
    let weights = if weighted > 0 { format!(", {weighted} weight list(s) as Valve's") } else { String::new() };
    let morphs = if with_morph { ", morph channel restored" } else { "" };
    tell!(
        out,
        "{rel}: {} sequences in Valve's order, {fetched} blends fetched as Valve's, {poses} pose clips from Valve's{weights}{morphs}",
        valve_names.len()
    );
    if !extra.is_empty() {
        tell!(out, "clips Valve's model has not got (unused by the game): {}", extra.join(", "));
    }
    tell!(out, "written to {to}. Run {RUN} doctor on the packed mod, then watch the run and the idle in the game.");
    Ok(0)
}
