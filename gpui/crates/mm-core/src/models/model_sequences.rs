//! A model put under another model's path that numbers its sequences as that one does.
//!
//! Online the server picks a unit's animation in its own copy of the plain model and sends the
//! client a number: the place of the sequence among the described ones (ASEQ m_localS1SeqDescArray).
//! With the name list alone (m_localSequenceNameArray, which the sequences point into) in the plain
//! order, Razor in his arcana went on sliding in a frozen attack pose on Valve's servers
//! (2026-12-27). So the plain model's sequences come first in both, in the plain order, each
//! matched to the item's sequence of the same name (any case, with or without underscores) or of
//! the same activity, the one asking for the same modifiers first; the rest follow in their own
//! order, and every reference into the list moves with its entry. A plain name with nothing left to
//! stand for it gets a copy of the item's own sequence for that activity under the plain name; a
//! part with no activity holds its place with the item's bind pose. A model with no run or no idle
//! of its own still gets none.

use std::collections::{HashMap, HashSet};

use crate::kv3::{self, Block, Node, Value};
use crate::resource;

fn text(n: Option<&Node>) -> String {
    n.and_then(Node::as_str).unwrap_or("").to_string()
}

fn items(n: Option<&Node>) -> &[Node] {
    n.map(Node::items).unwrap_or(&[])
}

#[derive(Debug, Clone)]
struct Described {
    name: String,
    act: Option<String>,
    /// the activity modifiers it waits for, in lower case
    mods: Vec<String>,
    /// its place in m_localS1SeqDescArray
    at: usize,
    /// how often the game picks it among those of its activity
    weight: f64,
}

impl Described {
    /// How far it is from what the plain sequence with these modifiers plays: the modifiers it asks for
    /// that the plain one does not (Razor's melee swing for his plain one), then those it leaves out.
    fn distance(&self, plain: &[String]) -> (usize, usize) {
        let missing = |a: &[String], b: &[String]| a.iter().filter(|m| !b.contains(m)).count();
        (missing(&self.mods, plain), missing(plain, &self.mods))
    }

    /// Less is the better one to stand for a plain sequence. Of several as near, the one the game plays
    /// most: the server has one number for them all, and Skywrath Mage's arcana stood under it with its
    /// wings still, in the rare glide.
    fn closer(&self, other: &Self, plain: &[String]) -> std::cmp::Ordering {
        let of = |s: &Self| (s.name.starts_with('@'), s.distance(plain));
        of(self).cmp(&of(other)).then(other.weight.total_cmp(&self.weight))
    }
}

/// Each sequence's name and the activity it plays (the first ACT_ of its list), or None.
fn described(kv: &Block) -> Vec<Described> {
    items(kv.root.get("m_localS1SeqDescArray"))
        .iter()
        .enumerate()
        .map(|(at, d)| {
            let of = items(d.get("m_activityArray"));
            let acts: Vec<String> = of.iter().map(|a| text(a.get("m_name"))).collect();
            let played = of.iter().find(|a| text(a.get("m_name")).starts_with("ACT_"));
            Described {
                name: text(d.get("m_sName")),
                act: acts.iter().find(|n| n.starts_with("ACT_")).cloned(),
                mods: acts.iter().filter(|n| !n.starts_with("ACT_")).map(|n| n.to_lowercase()).collect(),
                at,
                weight: played.and_then(|a| a.get("m_nWeight")).and_then(|w| kv.number_of(w)).unwrap_or(1.0),
            }
        })
        .collect()
}

/// A number in a sequence that points into the name list: an entry of what it fetches, or the
/// reference of one of the layers it plays.
#[derive(Debug, Clone, Copy)]
enum Ptr {
    Fetch(usize),
    Layer(usize),
}

fn pointers(desc: &Node) -> Vec<Ptr> {
    let mut out = Vec::new();
    if let Some(refs) = desc.get("m_fetch").and_then(|f| f.get("m_localReferenceArray")) {
        if let Value::Array { items, .. } = &refs.value {
            out.extend(
                items
                    .iter()
                    .enumerate()
                    .filter(|(_, r)| matches!(r.value, Value::Number { .. }))
                    .map(|(i, _)| Ptr::Fetch(i)),
            );
        }
    }
    for (j, layer) in items(desc.get("m_autoLayerArray")).iter().enumerate() {
        if matches!(layer.value, Value::Object(_))
            && matches!(layer.get("m_nLocalReference").map(|r| &r.value), Some(Value::Number { .. }))
        {
            out.push(Ptr::Layer(j));
        }
    }
    out
}

fn at_ptr(desc: &mut Node, p: Ptr) -> Option<&mut Node> {
    match p {
        Ptr::Fetch(i) => match &mut desc.get_mut("m_fetch")?.get_mut("m_localReferenceArray")?.value {
            Value::Array { items, .. } => items.get_mut(i),
            _ => None,
        },
        Ptr::Layer(j) => match &mut desc.get_mut("m_autoLayerArray")?.value {
            Value::Array { items, .. } => items.get_mut(j)?.get_mut("m_nLocalReference"),
            _ => None,
        },
    }
}

/// Put a new number at a pointer. A fetch list that takes one becomes untyped: a typed array writes
/// its items in its element's storage, and a 0 or 1 stored as a type has none.
fn set_ptr(desc: &mut Node, p: Ptr, n: Node) -> Option<()> {
    if let Ptr::Fetch(_) = p {
        if let Value::Array { element, .. } = &mut desc.get_mut("m_fetch")?.get_mut("m_localReferenceArray")?.value {
            *element = None;
        }
    }
    *at_ptr(desc, p)? = n;
    Some(())
}

/// A number written anew as an int32, for one stored as its type alone.
fn made_int(v: i64) -> Option<Node> {
    let v = i32::try_from(v).ok()?;
    Some(Node::new(Value::Number { ty: 11, cell: None, type_at: None, raw: Some(v.to_le_bytes().to_vec().into()) }))
}

/// `v` as a number of the same type and width as `like`, which a typed array's lane needs.
fn made_like(like: &Node, v: i64) -> Option<Node> {
    let Value::Number { ty, cell, raw, .. } = &like.value else { return made_int(v) };
    let width = cell.map(|c| c.width as usize).or(raw.as_ref().map(|r| r.len())).unwrap_or(0);
    if width == 0 {
        return made_int(v);
    }
    let bytes = match width {
        8 => v.to_le_bytes().to_vec(),
        w if w <= 6 => {
            // writeIntLE: a signed value that must fit in w bytes
            let bits = (w * 8) as u32;
            let (lo, hi) = (-(1i64 << (bits - 1)), (1i64 << (bits - 1)) - 1);
            if v < lo || v > hi {
                return None;
            }
            v.to_le_bytes()[..w].to_vec()
        }
        _ => return None,
    };
    Some(Node::new(Value::Number { ty: *ty, cell: None, type_at: None, raw: Some(bytes.into()) }))
}

/// The "<word>_" every one of these names starts with ("donkey_", "donkey_wings_"), or "".
fn name_prefix(names: &[String]) -> String {
    if names.is_empty() {
        return String::new();
    }
    let lower: Vec<String> = names.iter().map(|n| n.to_lowercase()).collect();
    let mut prefix = lower[0][..lower[0].rfind('_').map_or(0, |i| i + 1)].to_string();
    while !prefix.is_empty() && !lower.iter().all(|n| n.starts_with(&prefix)) {
        let search = &prefix[..prefix.len().saturating_sub(1)];
        let next = search.rfind('_').map_or(0, |i| i + 1);
        if next >= prefix.len() {
            return String::new();
        }
        prefix.truncate(next);
    }
    prefix
}

/// A sequence that plays no activity, found by its name without the plain model's own prefix.
fn same_rest(names: &[String], used: &HashSet<usize>, name: &str, prefix: &str) -> Option<usize> {
    let at = if name.starts_with('@') { "@" } else { "" };
    let rest = name[at.len()..].to_lowercase();
    if prefix.is_empty() || !rest.starts_with(prefix) || rest == prefix {
        return None;
    }
    let tail = &rest[prefix.len()..];
    let free: Vec<(String, usize)> = names
        .iter()
        .enumerate()
        .map(|(i, n)| (n.to_lowercase(), i))
        .filter(|(n, i)| !used.contains(i) && n.starts_with('@') == !at.is_empty())
        .collect();
    let whole = free.iter().find(|(n, _)| n.get(at.len()..) == Some(tail));
    let end = format!("_{tail}");
    whole.or_else(|| free.iter().find(|(n, _)| n.ends_with(&end))).map(|(_, i)| *i)
}

/// Any sequence left over, for a plain one that plays no activity and has no namesake.
fn spare(names: &[String], used: &HashSet<usize>, name: &str, fits: &dyn Fn(&usize) -> bool) -> Option<usize> {
    let free: Vec<(usize, &String)> =
        names.iter().enumerate().filter(|(i, _)| !used.contains(i) && fits(i)).collect();
    free.iter().find(|(_, n)| n.starts_with('@') == name.starts_with('@')).or(free.first()).map(|(i, _)| *i)
}

fn is_bind_pose(name: &str) -> bool {
    let l = name.to_lowercase();
    l == "bindpose" || l == "bind_pose"
}

/// The item's sequence to copy for a plain one that has nothing left.
fn stand_in<'a>(seqs: &'a [Described], act: Option<&str>, mods: &[String]) -> Option<&'a Described> {
    let Some(act) = act.filter(|a| !a.is_empty()) else {
        // nothing asks for it by itself, so with no bind pose (Lifestealer's persona) any does
        return seqs.iter().find(|s| s.act.is_none() && is_bind_pose(&s.name)).or(seqs.first());
    };
    let by = |a: &str| seqs.iter().filter(|s| s.act.as_deref() == Some(a)).min_by(|a, b| a.closer(b, mods));
    let common = act.strip_suffix("_RARE").unwrap_or(act);
    by(act).or_else(|| by(common)).or_else(|| {
        if common == "ACT_DOTA_RUN" || common == "ACT_DOTA_IDLE" {
            None
        } else {
            by("ACT_DOTA_IDLE")
        }
    })
}

fn place_of(map: &HashMap<usize, usize>, old: f64) -> Option<usize> {
    (old >= 0.0 && old.fract() == 0.0).then(|| map.get(&(old as usize)).copied()).flatten()
}

fn at_ref(desc: &Node, p: Ptr) -> Option<&Node> {
    match p {
        Ptr::Fetch(i) => desc.get("m_fetch")?.get("m_localReferenceArray")?.items().get(i),
        Ptr::Layer(j) => desc.get("m_autoLayerArray")?.items().get(j)?.get("m_nLocalReference"),
    }
}

fn desc_list(root: &mut Node) -> Option<&mut Vec<Node>> {
    match &mut root.get_mut("m_localS1SeqDescArray")?.value {
        Value::Array { items, .. } => Some(items),
        _ => None,
    }
}

/// A stand-in with its tree and the old numbers of its references.
type Copy = (StandIn, Node, Vec<(Ptr, f64)>);

struct StandIn {
    place: usize,
    name: String,
    act: Option<String>,
    from: Described,
}

/// The name a stand-in goes in under: its own, or one with a tail when it is taken. The game reads
/// names without their case, and a model with "idle" and "Idle" closed it when the hero left the
/// match (the bug of Weaver's Golden Cyrridae, report KAQXE7).
fn free_name<'a>(name: &str, taken: impl Iterator<Item = &'a String>) -> String {
    let taken: HashSet<String> = taken.map(|n| n.to_lowercase()).collect();
    let mut out = name.to_string();
    let mut n = 1;
    while taken.contains(&out.to_lowercase()) {
        out = if n == 1 { format!("{name}_d2mm") } else { format!("{name}_d2mm{n}") };
        n += 1;
    }
    out
}

/// Whether a model has a run of its own: a unit the server animates, not a piece one wears.
pub fn walks(model: &[u8]) -> bool {
    let kv = resource::data(model, "ASEQ", 0).ok().and_then(|d| kv3::read(d).ok());
    kv.is_some_and(|kv| described(&kv).iter().any(|s| s.act.as_deref() == Some("ACT_DOTA_RUN")))
}

/// `model` with its sequences numbered as `plain` numbers its own, or None where that cannot be
/// done: a plain run or idle with nothing to play it, a list either has not got, or sequences of
/// kinds whose references this does not move (multi, synth, command).
pub fn numbered_as(model: &[u8], plain: &[u8]) -> Option<Vec<u8>> {
    for f in [model, plain] {
        if !resource::blocks(f).ok()?.iter().any(|b| b.name == "ASEQ") {
            return None;
        }
    }
    let theirs = kv3::read(resource::data(plain, "ASEQ", 0).ok()?).ok()?;
    let mut kv: Block = kv3::read(resource::data(model, "ASEQ", 0).ok()?).ok()?;
    let is_list = |n: Option<&Node>| matches!(n.map(|n| &n.value), Some(Value::Array { .. }));
    if !is_list(kv.root.get("m_localSequenceNameArray")) || !is_list(theirs.root.get("m_localSequenceNameArray")) {
        return None;
    }
    for key in ["m_localMultiSeqDescArray", "m_localSynthAnimDescArray", "m_localCmdSeqDescArray"] {
        if !items(kv.root.get(key)).is_empty() {
            return None;
        }
    }
    let names: Vec<String> = items(kv.root.get("m_localSequenceNameArray")).iter().map(|n| text(Some(n))).collect();
    let wanted: Vec<String> =
        items(theirs.root.get("m_localSequenceNameArray")).iter().map(|n| text(Some(n))).collect();
    let order_of = |kv: &Block| -> Vec<String> { described(kv).into_iter().map(|s| s.name).collect() };
    let plain_descs = order_of(&theirs);
    let acts_of = |kv: &Block| -> Vec<Option<String>> { described(kv).into_iter().map(|s| s.act).collect() };
    if names == wanted && order_of(&kv) == plain_descs && acts_of(&kv) == acts_of(&theirs) {
        return Some(model.to_vec());
    }

    // a name described twice plays what its last description does, in the place of its first. The list
    // writes "bindpose" and "lookframe" where the description has "bindPose" and "lookFrame"
    let mut plain_acts: HashMap<String, (Option<String>, Vec<String>)> = HashMap::new();
    let mut plain_order: Vec<String> = Vec::new();
    for s in described(&theirs) {
        let key = s.name.to_lowercase();
        if !plain_acts.contains_key(&key) {
            plain_order.push(s.name);
        }
        plain_acts.insert(key, (s.act, s.mods));
    }
    let act_of = |name: &str| plain_acts.get(&name.to_lowercase()).and_then(|p| p.0.clone());
    let seqs = described(&kv);
    let mut used: HashSet<usize> = HashSet::new();
    let mut stand_ins: Vec<StandIn> = Vec::new();
    let mut order: Vec<Option<usize>> = Vec::new();
    // "bindPose" is "bind_pose" in half of Invoker's spirits, and it plays no activity to find it by
    let loose = |n: &str| -> String {
        n.to_lowercase().chars().filter(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == '@').collect()
    };
    let index_of = |n: &str| names.iter().position(|x| x == n);
    let acted: Vec<String> = plain_order.iter().filter(|n| act_of(n).is_some()).cloned().collect();
    let prefix = name_prefix(&acted);
    for name in &wanted {
        let act = act_of(name);
        // one the server can send by number needs a described one to stand for it
        let fits = |i: &usize| !plain_acts.contains_key(&name.to_lowercase()) || seqs.iter().any(|s| s.name.eq_ignore_ascii_case(&names[*i]));
        let mods = plain_acts.get(&name.to_lowercase()).map(|p| p.1.as_slice()).unwrap_or_default();
        let mut at = index_of(name).filter(|i| !used.contains(i));
        if at.is_none() {
            let ln = loose(name);
            at = names.iter().enumerate().position(|(i, n)| !used.contains(&i) && loose(n) == ln);
        }
        at = at.filter(fits);
        // the name alone does not say what it plays: "spawn" of Shadow Fiend's arcana is a statue's still
        // pose, his entrance is "spawn_anim", and he came into a match frozen half out of the lava
        let played_by_another = |i: &usize| {
            let own = |s: &&Described| s.name.eq_ignore_ascii_case(&names[*i]);
            let free = |s: &Described| index_of(&s.name).is_some_and(|i| !used.contains(&i));
            act.is_some()
                && seqs.iter().rfind(own).is_some_and(|s| s.act.is_some() && s.act != act)
                && seqs.iter().any(|s| s.act == act && s.distance(mods).0 == 0 && free(s))
        };
        at = at.filter(|i| !played_by_another(i));
        if at.is_none() {
            // a sequence of its own name before one played through another ("@forge_spirit_runx")
            let free = |s: &&Described| index_of(&s.name).is_none_or(|i| !used.contains(&i));
            let pick = act.as_ref().and_then(|a| {
                seqs.iter().filter(|s| s.act.as_ref() == Some(a)).filter(free).min_by(|a, b| a.closer(b, mods))
            });
            // the plain hero has three swings and the arcana one: a copy of that one, not the swing it
            // keeps for the enemy next to it
            let pick = pick.filter(|p| {
                let asks = p.distance(mods).0;
                asks == 0 || stand_in(&seqs, act.as_deref(), mods).is_none_or(|s| s.distance(mods).0 >= asks)
            });
            at = pick.and_then(|p| index_of(&p.name));
        }
        if at.is_none() {
            at = same_rest(&names, &used, name, &prefix).filter(fits);
        }
        if at.is_none() && act.is_none() {
            at = spare(&names, &used, name, &fits);
        }
        match at {
            Some(i) => {
                used.insert(i);
                order.push(Some(i));
            }
            None => {
                let from = stand_in(&seqs, act.as_deref(), mods)?.clone();
                let written = free_name(name, names.iter().chain(stand_ins.iter().map(|s| &s.name)));
                stand_ins.push(StandIn { place: order.len(), name: written, act, from });
                order.push(None);
            }
        }
    }
    for i in 0..names.len() {
        if !used.contains(&i) {
            order.push(Some(i));
        }
    }
    let place_map: HashMap<usize, usize> =
        order.iter().enumerate().filter_map(|(place, old)| old.map(|o| (o, place))).collect();

    let mut root = std::mem::replace(&mut kv.root, Node::new(Value::Other { ty: 1, value: None }));
    // the copies' references, read before any original is renumbered: they share its cells
    let mut copies: Vec<Copy> = Vec::new();
    for s in stand_ins {
        let desc = items(root.get("m_localS1SeqDescArray")).get(s.from.at)?.clone();
        let refs: Vec<(Ptr, f64)> = pointers(&desc)
            .into_iter()
            .map(|p| (p, at_ref(&desc, p).and_then(|n| kv.number_of(n)).unwrap_or(f64::NAN)))
            .collect();
        copies.push((s, desc, refs));
    }
    if let Some(descs) = desc_list(&mut root) {
        for s in &seqs {
            let desc = descs.get_mut(s.at)?;
            for p in pointers(desc) {
                let node = at_ptr(desc, p)?;
                let old = kv.number_of(node)?;
                if old < 0.0 {
                    continue;
                }
                let place = place_of(&place_map, old)?;
                if place as f64 != old && !kv.set_number(node, place as f64).ok()? {
                    set_ptr(desc, p, made_int(place as i64)?)?;
                }
            }
        }
    }
    if !copies.is_empty() && desc_list(&mut root).is_none() {
        return None;
    }
    let mut copy_names: HashMap<usize, String> = HashMap::new();
    for (s, mut desc, refs) in copies {
        // below zero it points at nothing
        for (p, old) in refs.into_iter().filter(|(_, old)| old.is_nan() || *old >= 0.0) {
            let place = place_of(&place_map, old)?;
            let like = at_ref(&desc, p)?.clone();
            set_ptr(&mut desc, p, made_like(&like, place as i64)?)?;
        }
        let Value::Object(members) = &mut desc.value else { return None };
        members.insert("m_sName".into(), Node::new(Value::Str(s.name.clone())));
        // played for the plain activity: a courier's idle standing in for the donkey's rare one is
        // its rare one now, as the donkey's was
        if let Some(act) = s.act.as_ref().filter(|a| Some(*a) != s.from.act.as_ref()) {
            if let Some(Node { value: Value::Array { items: acts, .. }, .. }) = members.get_mut("m_activityArray") {
                for a in acts.iter_mut() {
                    if !text(a.get("m_name")).starts_with("ACT_") {
                        continue;
                    }
                    if let Value::Object(m) = &mut a.value {
                        m.insert("m_name".into(), Node::new(Value::Str(act.clone())));
                        break;
                    }
                }
            }
        }
        desc_list(&mut root)?.push(desc);
        copy_names.insert(s.place, s.name);
    }
    if let Some(Node { value: Value::Array { items: list, .. }, .. }) = root.get_mut("m_localSequenceNameArray") {
        let old = std::mem::take(list);
        *list = order
            .iter()
            .enumerate()
            .map(|(place, i)| match i {
                Some(i) => old[*i].clone(),
                None => Node::new(Value::Str(copy_names.get(&place).cloned().unwrap_or_default())),
            })
            .collect();
    }
    let shown: Vec<String> = items(root.get("m_localSequenceNameArray")).iter().map(|n| text(Some(n))).collect();
    let mut left: Vec<Option<Node>> = desc_list(&mut root)?.drain(..).map(Some).collect();
    let mut next: Vec<Node> = Vec::new();
    for name in &plain_descs {
        let Some(at) = wanted.iter().position(|w| w.eq_ignore_ascii_case(name)) else {
            // Earthshaker's first one has no name and no place in the list: it only moves the rest by one
            let mut blank = left.iter().flatten().chain(&next).next()?.clone();
            let Value::Object(members) = &mut blank.value else { return None };
            members.insert("m_sName".into(), Node::new(Value::Str(name.clone())));
            members.insert("m_activityArray".into(), Node::new(Value::Array { ty: 8, element: None, items: vec![] }));
            next.push(blank);
            continue;
        };
        let ours = shown.get(at)?;
        let of = |d: &Node| text(d.get("m_sName")).eq_ignore_ascii_case(ours);
        let desc = match left.iter_mut().find(|d| d.as_ref().is_some_and(of)) {
            Some(d) => d.take()?,
            // a plain name described twice
            None => next.iter().find(|d| of(d))?.clone(),
        };
        next.push(desc);
    }
    next.extend(left.into_iter().flatten());
    *desc_list(&mut root)? = next;
    kv.root = root;
    resource::replace(model, "ASEQ", 0, &kv3::write(&kv).ok()?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stand_in_never_shares_a_name_that_differs_by_case() {
        let taken = ["idle", "run", "run_d2mm"].map(String::from);
        assert_eq!(free_name("Idle", taken.iter()), "Idle_d2mm");
        assert_eq!(free_name("RUN", taken.iter()), "RUN_d2mm2");
        assert_eq!(free_name("die", taken.iter()), "die");
    }

    /// A model of these sequences (name, activities, what it fetches), described in this order, and its
    /// name list.
    fn model(list: &[&str], descs: &[(&str, &[&str], usize)]) -> Vec<u8> {
        let str = |s: &str| Node::new(Value::Str(s.to_string()));
        let list_of = |items: Vec<Node>| Node::new(Value::Array { ty: 8, element: None, items });
        let object = |m: Vec<(&str, Node)>| {
            Node::new(Value::Object(Box::new(m.into_iter().map(|(k, v)| (k.into(), v)).collect())))
        };
        let desc = |(name, acts, fetch): &(&str, &[&str], usize)| {
            object(vec![
                ("m_sName", str(name)),
                ("m_activityArray", list_of(acts.iter().map(|a| object(vec![("m_name", str(a))])).collect())),
                ("m_fetch", object(vec![("m_localReferenceArray", list_of(vec![made_int(*fetch as i64).unwrap()]))])),
            ])
        };
        let kv = Block::made(object(vec![
            ("m_localSequenceNameArray", list_of(list.iter().map(|n| str(n)).collect())),
            ("m_localS1SeqDescArray", list_of(descs.iter().map(desc).collect())),
        ]));
        resource::made(&[("ASEQ", kv3::write(&kv).unwrap())])
    }

    /// Each described sequence in its order: its activities, and the name of the clip it plays.
    fn played(file: &[u8]) -> Vec<(String, String)> {
        let kv = kv3::read(resource::data(file, "ASEQ", 0).unwrap()).unwrap();
        let names: Vec<String> = items(kv.root.get("m_localSequenceNameArray")).iter().map(|n| text(Some(n))).collect();
        items(kv.root.get("m_localS1SeqDescArray"))
            .iter()
            .map(|d| {
                let acts: Vec<String> = items(d.get("m_activityArray")).iter().map(|a| text(a.get("m_name"))).collect();
                let clip = at_ref(d, Ptr::Fetch(0)).and_then(|n| kv.number_of(n)).unwrap();
                (acts.join(" "), names[clip as usize].clone())
            })
            .collect()
    }

    /// Razor in his arcana, 2026-12-27: on Valve's servers he slid in a frozen attack pose, since the
    /// number the server sends is a place among the described sequences and only the names were moved.
    #[test]
    fn a_body_describes_its_sequences_where_the_server_looks_for_them() {
        let plain = model(
            &["@run", "bindpose", "idle", "@@run", "run", "attack", "attack2"],
            &[
                ("", &[], 0),
                ("bindPose", &[], 1),
                ("idle", &["ACT_DOTA_IDLE"], 2),
                ("run", &["ACT_DOTA_RUN"], 0),
                ("attack", &["ACT_DOTA_ATTACK"], 5),
                ("attack2", &["ACT_DOTA_ATTACK"], 6),
            ],
        );
        let arcana = model(
            &["bind_pose", "arc_melee", "arc_far", "@far", "@arc_run", "arc_run", "arc_idle"],
            &[
                ("bind_pose", &[], 0),
                ("arc_melee", &["ACT_DOTA_ATTACK", "arcana_melee"], 1),
                ("arc_far", &["ACT_DOTA_ATTACK"], 3),
                ("@far", &[], 3),
                ("arc_run", &["ACT_DOTA_RUN"], 4),
                ("arc_idle", &["ACT_DOTA_IDLE"], 6),
            ],
        );
        let out = played(&numbered_as(&arcana, &plain).unwrap());
        let of = |act: &str, clip: &str| (act.to_string(), clip.to_string());
        assert_eq!(out[2], of("ACT_DOTA_IDLE", "arc_idle"));
        assert_eq!(out[3], of("ACT_DOTA_RUN", "@arc_run"));
        // both of the plain swings are the far one: the melee one waits for its word
        assert_eq!(out[4], of("ACT_DOTA_ATTACK", "@far"));
        assert_eq!(out[5], of("ACT_DOTA_ATTACK", "@far"));
        assert!(out[6..].contains(&of("ACT_DOTA_ATTACK arcana_melee", "arc_melee")), "{out:?}");
    }

    /// On the game's own files (MM_TEST_PAK01). Reported 2026-12-28: Skywrath Mage in his arcana stood
    /// with still wings. Of his three idles the slow flap is the one the game plays most.
    #[test]
    fn skywraths_arcana_flaps_where_he_stands() {
        let Ok(pak) = std::env::var("MM_TEST_PAK01") else { return };
        let ix = crate::vpk::Index::open(std::path::Path::new(&pak)).unwrap();
        let read = |p: &str| ix.read(p).unwrap().unwrap();
        let plain = read("models/heroes/skywrath_mage/skywrath_mage.vmdl_c");
        let arcana = read("models/items/skywrath_mage/skywrath_arcana/skywrath_arcana.vmdl_c");
        let of = |file: &[u8]| described(&kv3::read(resource::data(file, "ASEQ", 0).unwrap()).unwrap());
        let ours = of(&numbered_as(&arcana, &plain).unwrap());
        let most = [("ACT_DOTA_IDLE", "skywrath_arcana_idle_slow_flap"), ("ACT_DOTA_RUN", "skywrath_arcana_run")];
        for (act, clip) in most {
            let at = of(&plain).iter().position(|s| s.act.as_deref() == Some(act) && s.mods.is_empty()).unwrap();
            assert_eq!(ours[at].name, clip);
        }
    }

    /// On the game's own files (MM_TEST_PAK01). Reported 2026-12-29: Shadow Fiend's arcana came into a
    /// match small, with a piece of lava under it. Its "spawn" is a statue's pose, his is his entrance.
    #[test]
    fn a_name_the_two_share_is_not_enough_to_stand_for_one_another() {
        let Ok(pak) = std::env::var("MM_TEST_PAK01") else { return };
        let ix = crate::vpk::Index::open(std::path::Path::new(&pak)).unwrap();
        let read = |p: &str| ix.read(p).unwrap().unwrap();
        let plain = read("models/heroes/shadow_fiend/shadow_fiend.vmdl_c");
        let arcana = read("models/heroes/shadow_fiend/shadow_fiend_arcana.vmdl_c");
        let of = |file: &[u8]| described(&kv3::read(resource::data(file, "ASEQ", 0).unwrap()).unwrap());
        let ours = of(&numbered_as(&arcana, &plain).unwrap());
        let entrance = |s: &Described| s.act.as_deref() == Some("ACT_DOTA_SPAWN") && s.mods.is_empty();
        let at = of(&plain).iter().position(entrance).unwrap();
        assert_eq!((ours[at].name.as_str(), ours[at].act.as_deref()), ("spawn_anim", Some("ACT_DOTA_SPAWN")));
    }

    #[test]
    #[ignore = "needs MM_TEST_PAK01"]
    fn weavers_golden_bug_has_one_clip_of_each_name() {
        let pak = std::env::var("MM_TEST_PAK01").expect("MM_TEST_PAK01");
        let pak = crate::vpk::Index::open(std::path::Path::new(&pak)).unwrap();
        let read = |p: &str| pak.read(p).unwrap().unwrap();
        let bug = read("models/items/weaver/weaver_immortal_head_ti7/weaver_bug_ti7.vmdl_c");
        let out = numbered_as(&bug, &read("models/heroes/weaver/weaver_bug.vmdl_c")).unwrap();
        let kv = kv3::read(resource::data(&out, "ASEQ", 0).unwrap()).unwrap();
        let mut names: Vec<String> =
            items(kv.root.get("m_localSequenceNameArray")).iter().map(|n| text(Some(n)).to_lowercase()).collect();
        let all = names.len();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), all, "{names:?}");
    }
}
