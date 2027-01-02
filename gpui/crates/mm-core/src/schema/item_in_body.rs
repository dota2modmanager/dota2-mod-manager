//! A pick with an effect the person added, sewn into the hero's body (item_files.rs): the item's
//! mesh goes inside the body model (model_merge.rs), boxes made from the item's own vertices go in
//! the body as a hitbox set of that pick alone (model_hitboxes.rs), the added effect is copied to
//! spread over those boxes (particle_surface.rs, a scope per pick) and the body lists it among its
//! own particles. The item's points (attachments) go into the body under names of its own
//! (`mm_<token>_<name>`) and its particles are copied to look for them there: by the old names they
//! found the body's point of that name, and an arm's effect sat in the head. The item's stock path
//! is left with nothing to draw, so the item is not worn twice. A pick
//! the game would sew into the hero itself goes this way too where its own effects sit on its skeleton
//! or it moves by itself: the game leaves that skeleton behind. The others stay under their stock path.

use crate::kv3::{Node, Value};
use crate::model_hitboxes::SurfaceBox;
use std::collections::{HashMap, HashSet};

use crate::particle_snapshot::Moved;
use crate::particle_surface::{item_scope, scoped_system, Rework};
use crate::source2::model::{after, turned};

/// What a sewn item's points are renamed with: `mm_<token>_`.
pub fn point_prefix(token: &str) -> String {
    format!("mm_{token}_")
}

/// What sewing one pick in made: the body, the item's stock path emptied, and the effect's copies.
#[derive(Debug, Clone, PartialEq)]
pub struct Sewn {
    pub body: Vec<u8>,
    pub empty_item: Vec<u8>,
    pub files: Vec<(String, Vec<u8>)>,
}

/// Whether a model moves by itself: a clip of its own other than its bind pose, or cloth. Such a
/// wearable keeps its own model, its clips and its simulation, as dota-studio keeps an animated one
/// on its own runtime, and its effect is built on it there; inside the body it would stand still.
/// A model this cannot read counts as one that moves.
pub fn moves_by_itself(model: &[u8]) -> bool {
    let clips = match crate::mod_doctor::clips_of(model) {
        Ok(c) => c,
        Err(_) => return true,
    };
    clips.iter().any(|c| !c.name.eq_ignore_ascii_case("bind_pose") || !c.acts.is_empty())
        || crate::model_cloth::has_cloth(model)
}

/// Whether an added effect is a courier's (Ethereal Flame, Trail of Burning Doom, Touch of Frost:
/// its system is under particles/econ/courier/). A courier wears it on its whole body, and so does
/// the hero: it goes on the body's own particle list (and its mount's), as dota-studio puts every
/// such effect on the hero, and not on the item it was picked with.
pub fn on_hero(system: &str) -> bool {
    system.replace('\\', "/").to_lowercase().starts_with("particles/econ/courier/")
}

/// Whether an item's block (its table entry) says it has to stay a wearable of its own: an arcana,
/// or an item that changes the hero's motions (`activity`), its model or a summon's
/// (`entity_model`, `hero_model_change`), a persona, or swaps the particles of the attack and the
/// abilities (`particle`). Sewn into the body such an item broke in a match (a headless body, an
/// arm's effect in the head) while the lobby showed it whole.
pub fn stays_apart(block: &[u8]) -> bool {
    static RE: std::sync::OnceLock<regex::bytes::Regex> = std::sync::OnceLock::new();
    let re = RE.get_or_init(|| {
        regex::bytes::Regex::new(
            r#"(?i-u)"item_rarity"\s+"arcana"|"type"\s+"(activity|entity_model|hero_model_change|persona|particle)""#,
        )
        .unwrap()
    });
    re.is_match(block)
}

/// Whether an effect sits on the skeleton of the item it is worn with: it looks for a point among the
/// wearables, or bends a picture of the model by its bones. A match sews the item into the hero and
/// leaves the item's own skeleton standing where it was made, so Razor's sword shone at his feet. The
/// table keeps such an item out of the sewing; under a stock path nothing does.
pub fn rides_its_bones(system: &str, read: &dyn Fn(&str) -> Option<Vec<u8>>) -> bool {
    let bent = |root: &Node| {
        list(root, "m_Operators").iter().any(|o| {
            ["C_OP_SnapshotSkinToBones", "C_OP_SnapshotRigidSkinToBones"].contains(&text(o.get("_class")).as_str())
        })
    };
    in_tree(system, read, &|root| hangs_on(root, "self_with_wearables") || bent(root))
}

/// Whether an effect hangs on a point of the hero who wears the item. Listed in the item's model it
/// loses the hero once a match sews the item into him: he is no parent any more but the model itself,
/// and the sparks of Phantom Assassin's Hell's Guide flew at her feet. One that names no point but the
/// hero himself shows until he is hidden, and never again: Zeus lost his arcana's cloud to a banish.
pub fn hangs_on_wearer(system: &str, read: &dyn Fn(&str) -> Option<Vec<u8>>) -> bool {
    let on_him = |root: &Node| {
        let mut drivers = list(root, "m_controlPointConfigurations").into_iter().flat_map(|c| list(&c, "m_drivers"));
        drivers.any(|d| text(d.get("m_entityName")) == "parent")
    };
    let root = read(&format!("{}_c", system.to_lowercase()))
        .and_then(|f| crate::kv3::read(crate::resource::data(&f, "DATA", 0).ok()?).ok());
    root.is_some_and(|kv| on_him(&kv.root)) || in_tree(system, read, &|root| hangs_on(root, "parent"))
}

/// Whether an effect hangs on a point of the item itself, or looks for one among the wearables.
pub fn hangs_on_item(system: &str, read: &dyn Fn(&str) -> Option<Vec<u8>>) -> bool {
    in_tree(system, read, &|root| hangs_on(root, "self") || hangs_on(root, "self_with_wearables"))
}

fn text(n: Option<&Node>) -> String {
    n.and_then(Node::as_str).unwrap_or("").to_string()
}

fn list(n: &Node, key: &str) -> Vec<Node> {
    n.get(key).map(|l| l.items().to_vec()).unwrap_or_default()
}

/// Whether a system takes a control point from a named point of `entity`.
fn hangs_on(root: &Node, entity: &str) -> bool {
    let on = |d: &Node| text(d.get("m_entityName")) == entity && !text(d.get("m_attachmentName")).is_empty();
    list(root, "m_controlPointConfigurations").iter().any(|c| list(c, "m_drivers").iter().any(on))
}

/// Whether `of` holds for a system or one of its children.
fn in_tree(system: &str, read: &dyn Fn(&str) -> Option<Vec<u8>>, of: &dyn Fn(&Node) -> bool) -> bool {
    let mut left = vec![system.to_lowercase()];
    let mut seen: HashSet<String> = HashSet::new();
    while let Some(at) = left.pop() {
        let at = at.strip_suffix("_c").unwrap_or(&at).to_string();
        if seen.len() > 60 || !seen.insert(at.clone()) {
            continue;
        }
        let Some(file) = read(&format!("{at}_c")) else { continue };
        let Some(kv) = crate::resource::data(&file, "DATA", 0).ok().and_then(|d| crate::kv3::read(d).ok()) else { continue };
        if of(&kv.root) {
            return true;
        }
        left.extend(list(&kv.root, "m_Children").iter().map(|c| text(c.get("m_ChildRef")).to_lowercase()).filter(|r| !r.is_empty()));
    }
    false
}

/// Whether a model has morphs of its own (MRPH): their controllers are the model's, and the body's
/// would not drive them. A model this cannot read counts as one that has.
fn has_morphs(model: &[u8]) -> bool {
    crate::resource::blocks(model).map_or(true, |b| b.iter().any(|b| b.name == "MRPH"))
}

/// Whether a model has no mesh at all: Pangolier's parrot is drawn by the item's effect alone. One
/// made with nothing in it has no list of meshes (CTRL) either: the cape Crystal Maiden's arcana
/// wears under Roost of the Winter Raven. A model this cannot read counts as one that has.
fn no_meshes(model: &[u8]) -> bool {
    let Ok(blocks) = crate::resource::blocks(model) else { return false };
    let list = |block: &str, key: &str| {
        if block == "CTRL" && !blocks.iter().any(|b| b.name == block) {
            return Some(0);
        }
        let part = crate::kv3::read(crate::resource::data(model, block, 0).ok()?).ok()?;
        Some(part.root.get(key).map_or(0, |m| m.items().len()))
    };
    list("CTRL", "embedded_meshes") == Some(0) && list("DATA", "m_refMeshes") == Some(0)
}

/// The token a pick's scope goes by: its stock item and the path it is worn under, as 8 hex digits.
pub fn pick_token(id: &str, own: &str) -> String {
    format!("{:08x}", crc32fast::hash(format!("{id}\0{}", own.to_lowercase()).as_bytes()))
}

/// The bones the item and the body share, with the place of each in the item's bind pose and in the
/// body's.
fn shared_bones(body: &[u8], item: &[u8]) -> Vec<(String, [f32; 3], [f32; 3])> {
    let on_body: std::collections::HashMap<_, _> = crate::source2::model::bind_places(body).into_iter().collect();
    let its = crate::source2::model::bind_places(item).into_iter();
    its.filter_map(|(name, at)| on_body.get(&name).map(|to| (name, at, *to))).collect()
}

/// How the item's bones stand to the same bones of the body in their bind poses, where one turn and
/// one shift fit them all: Spectre's arcana body is 35 units above her items, and Mirana's faces
/// another way than her mounts. The game bends a snapshot by the bones of the model that plays the
/// effect, so in the body its points have to go along.
fn moved_bind(shared: &[(String, [f32; 3], [f32; 3])]) -> Option<Moved> {
    let fits = |turns: u8| {
        let mut by: Option<[f32; 3]> = None;
        for (_, at, to) in shared {
            let from = Moved::turned(turns, *at);
            let here = [0, 1, 2].map(|k| to[k] - from[k]);
            match by {
                Some(b) if (0..3).any(|k| (b[k] - here[k]).abs() > 0.5) => return None,
                Some(_) => {}
                None => by = Some(here),
            }
        }
        by.map(|by| Moved { turns, by })
    };
    (0..4).find_map(fits).filter(|m| m.turns != 0 || m.by.iter().any(|v| v.abs() > 0.5))
}

/// `item` with the bones it adds to `body` hung so that they stand in the body where they stand in
/// the item, or None where none has to be. A bone hangs on one both have, and Tinker's Arcanic
/// Resonance Beam keeps his shoulder lying on its side: hung on the body's own shoulder, the gun lay
/// under his feet. The game never shows that, the item's clips say where the bone goes; so a bone is
/// only hung anew where that brings it nearer to its place in the item's idle.
fn hung_as_worn(body: &[u8], item: &[u8]) -> Result<Option<Vec<u8>>, String> {
    use crate::source2::{animation::Animations, model::bind_bones};
    let e = |e: String| format!("{IDLE}: {e}");
    let clips = crate::mod_doctor::clips_of(item)?;
    let Some(idle) = clips.iter().find(|c| c.mods.is_empty() && c.acts.iter().any(|a| a == IDLE)) else {
        return Ok(None);
    };
    let motions = Animations::read(item).map_err(e)?;
    let Some(clip) = motions.clip(&idle.name).filter(|c| !c.delta) else { return Ok(None) };
    let idle: HashMap<String, [f32; 3]> =
        motions.bones.iter().zip(motions.frame(clip, 0)).map(|(b, s)| (b.name.to_lowercase(), s.position)).collect();
    let on_body: HashMap<String, _> = bind_bones(body).into_iter().map(|b| (b.bone.name.to_lowercase(), b)).collect();
    let its = bind_bones(item);
    let far = |a: [f32; 3], b: [f32; 3]| (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f32>().sqrt();
    let mut anew = Vec::new();
    let mut hosts: HashMap<String, ([f32; 3], [f32; 4])> = HashMap::new();
    for (i, b) in its.iter().enumerate() {
        let name = b.bone.name.to_lowercase();
        let parent = b.bone.parent.and_then(|p| its.get(p)).and_then(|p| on_body.get(&p.bone.name.to_lowercase()));
        let (Some(parent), Some(worn)) = (parent.filter(|_| !on_body.contains_key(&name)), idle.get(&name)) else {
            continue;
        };
        let back = [-parent.turn[0], -parent.turn[1], -parent.turn[2], parent.turn[3]];
        let place = turned(back, [0, 1, 2].map(|k| b.place[k] - parent.place[k]));
        if far(place, *worn) + 10.0 < far(b.bone.position, *worn) {
            anew.push((i, place, after(back, b.turn)));
            hosts.insert(parent.bone.name.to_lowercase(), (parent.place, parent.turn));
        }
    }
    if anew.is_empty() {
        return Ok(None);
    }
    let e = |e: crate::kv3::Kv3Error| e.to_string();
    let mut kv = crate::kv3::read(crate::resource::data(item, "DATA", 0).map_err(|e| e.to_string())?).map_err(e)?;
    let mut root = std::mem::replace(&mut kv.root, Node::new(Value::Blob(0)));
    for (i, place, turn) in anew {
        for (key, new) in [("m_bonePosParent", &place[..]), ("m_boneRotParent", &turn[..])] {
            let list = root.get_mut("m_modelSkeleton").and_then(|s| s.get_mut(key)).and_then(items_mut);
            let Some(own) = list.and_then(|l| l.get_mut(i)).and_then(items_mut) else { return Ok(None) };
            for (n, v) in own.iter_mut().zip(new) {
                if !kv.set_number(n, f64::from(*v)).map_err(e)? {
                    return Ok(None);
                }
            }
        }
    }
    kv.root = root;
    let data = kv.encode().map_err(e)?;
    let out = crate::resource::replace(item, "DATA", 0, &data).map_err(|e| e.to_string())?;
    with_binds(out, &hosts).map(Some)
}

/// The meshes of a model with `bones` (by lowercased name) bound at these places. A mesh keeps the
/// bind pose of its own bones, and the game puts a bone no clip moves where the mesh has it to its
/// parent: with the skeleton alone hung anew, Tinker's gun still lay under his feet.
fn with_binds(model: Vec<u8>, bones: &HashMap<String, ([f32; 3], [f32; 4])>) -> Result<Vec<u8>, String> {
    let e = |e: crate::kv3::Kv3Error| e.to_string();
    let count = crate::resource::blocks(&model).map_err(|e| e.to_string())?.iter().filter(|b| b.name == "MDAT").count();
    let mut out = model;
    for k in 0..count {
        let mut kv = crate::kv3::read(crate::resource::data(&out, "MDAT", k).map_err(|e| e.to_string())?).map_err(e)?;
        let mut root = std::mem::replace(&mut kv.root, Node::new(Value::Blob(0)));
        for bone in root.get_mut("m_skeleton").and_then(|s| s.get_mut("m_bones")).and_then(items_mut).into_iter().flatten() {
            let Some((place, turn)) = bones.get(&text(bone.get("m_boneName")).to_lowercase()) else { continue };
            let back = [-turn[0], -turn[1], -turn[2], turn[3]];
            let axes = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]].map(|a| turned(back, a));
            let shift = turned(back, place.map(|v| -v));
            let rows = (0..3).flat_map(|r| [axes[0][r], axes[1][r], axes[2][r], shift[r]]);
            let Some(own) = bone.get_mut("m_invBindPose").and_then(items_mut) else { continue };
            for (n, v) in own.iter_mut().zip(rows) {
                if !kv.set_number(n, f64::from(v)).map_err(e)? {
                    return Err("a bind pose that takes no number".into());
                }
            }
        }
        kv.root = root;
        out = crate::resource::replace(&out, "MDAT", k, &kv.encode().map_err(e)?).map_err(|e| e.to_string())?;
    }
    Ok(out)
}

/// The body and the files that `over_item` made.
pub type Over = (Vec<u8>, Vec<(String, Vec<u8>)>);

/// `systems`, effects the person added, spread over an item that keeps its own model, and played by
/// the hero's body. Dota finds no boxes on a worn item, and there an effect spread over them falls
/// into a single point (Sniper's Muh Keen Gun and Frostbloom, 2027-01-01); on the body it does find
/// them. None where the item has no surface or hangs on no bone of the body.
pub fn over_item(
    body: &[u8],
    item: &[u8],
    systems: &[String],
    token: &str,
    read: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> Result<Option<Over>, String> {
    let Ok(boxes) = crate::model_hitboxes::surface_boxes(item) else { return Ok(None) };
    let boxes = on_bones_of(body, item, boxes);
    if boxes.is_empty() {
        return Ok(None);
    }
    let scope = item_scope(token);
    let (mut roots, mut files) = (Vec::new(), Vec::new());
    for s in systems {
        match crate::particle_surface::surface_system_in(&mut |p: &str| read(p), s, &scope)? {
            Some((root, made)) => {
                files.extend(made);
                roots.push(root);
            }
            // it hangs on the item's own points, not on its surface
            None => return Ok(None),
        }
    }
    let Some(boxed) = crate::model_hitboxes::with_hitbox_set(body, &scope.set, &boxes) else { return Ok(None) };
    let refs: Vec<&str> = roots.iter().map(String::as_str).collect();
    Ok(crate::model_particles::with_more_particles(&boxed, &refs).map(|b| (b, files)))
}

/// An item's boxes on the bones it shares with the body: one on a bone of the item's alone (the
/// drum of a gun) goes to the nearest bone above it that the body has.
fn on_bones_of(body: &[u8], item: &[u8], boxes: Vec<SurfaceBox>) -> Vec<SurfaceBox> {
    use crate::source2::model::bind_bones;
    let on_body: HashMap<String, String> =
        bind_bones(body).into_iter().map(|b| (b.bone.name.to_lowercase(), b.bone.name)).collect();
    let its = bind_bones(item);
    let mut out = Vec::new();
    for b in boxes {
        let Some(own) = its.iter().position(|i| i.bone.name.eq_ignore_ascii_case(&b.bone)) else { continue };
        let mut at = own;
        let shared = loop {
            if let Some(name) = on_body.get(&its[at].bone.name.to_lowercase()) {
                break Some(name.clone());
            }
            match its[at].bone.parent.filter(|p| *p < its.len() && *p != at) {
                Some(p) => at = p,
                None => break None,
            }
        };
        let Some(bone) = shared else { continue };
        if at == own {
            out.push(SurfaceBox { bone, ..b });
            continue;
        }
        let (from, to) = (&its[own], &its[at]);
        let back = [-to.turn[0], -to.turn[1], -to.turn[2], to.turn[3]];
        let (mut min, mut max) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for corner in 0..8 {
            let c = [0, 1, 2].map(|k| if corner >> k & 1 == 0 { b.min[k] } else { b.max[k] } as f32);
            let world = turned(from.turn, c);
            let c = turned(back, [0, 1, 2].map(|k| world[k] + from.place[k] - to.place[k]));
            for k in 0..3 {
                min[k] = min[k].min(f64::from(c[k]));
                max[k] = max[k].max(f64::from(c[k]));
            }
        }
        out.push(SurfaceBox { bone, min, max });
    }
    out
}

/// The activity a hero stands in.
const IDLE: &str = "ACT_DOTA_IDLE";

fn items_mut(n: &mut Node) -> Option<&mut Vec<Node>> {
    match &mut n.value {
        Value::Array { items, .. } => Some(items),
        _ => None,
    }
}

/// `item` (worn in material set `skin`) sewn into `body`, with `systems` its effects, of which the
/// ones in `added` (lowercased) spread over the item. None where a model cannot be read or joined,
/// or the item has no vertices of its own: the pick then keeps its effect on itself. So does an item
/// that moves by itself (a mount that flaps its wings, a cape), with its clips on its own model,
/// and one with morphs. The caller asks `stays_apart` of the item's block first.
pub fn sewn_into_body(
    body: &[u8],
    item: &[u8],
    skin: f64,
    systems: &[String],
    added: &HashSet<String>,
    token: &str,
    read: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> Result<Option<Sewn>, String> {
    if moves_by_itself(item) || has_morphs(item) || no_meshes(item) {
        return Ok(None);
    }
    sewn_anyway(body, item, skin, systems, added, token, read)
}

/// `sewn_into_body` for an item with no model of its own to stay on: one that moves by itself stands
/// still in the body, which is better than going without its effects. One with no mesh brings the
/// body its effects alone.
pub fn sewn_anyway(
    body: &[u8],
    item: &[u8],
    skin: f64,
    systems: &[String],
    added: &HashSet<String>,
    token: &str,
    read: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> Result<Option<Sewn>, String> {
    // a set the model has not got leaves it in its own, as the game shows it
    let worn = if skin != 0.0 && !skin.is_nan() {
        crate::model_skin::with_skin(item, skin as usize).unwrap_or_else(|| item.to_vec())
    } else {
        item.to_vec()
    };
    let boxes = match crate::model_hitboxes::surface_boxes(&worn) {
        Ok(b) if !b.is_empty() => Some(b),
        // only an effect the person added spreads over them
        _ if added.is_empty() => None,
        _ => return Ok(None),
    };
    let scope = item_scope(token);
    // the item's points under names of its own: the body's point of the same name would win
    let prefix = point_prefix(token);
    let bare = no_meshes(item);
    let own_points = if bare { None } else { crate::model_attachments::namespaced(&worn, &prefix) };
    let (worn, renamed) = own_points.unwrap_or((worn, HashSet::new()));
    let places = shared_bones(body, item);
    let moved = moved_bind(&places);
    let worn = hung_as_worn(body, &worn)?.unwrap_or(worn);
    let mut files = Vec::new();
    // the item's own ambients go with it: its key values do not come along into the body
    let mut all: Vec<String> =
        crate::model_particles::model_particle_entries(Some(&worn)).into_iter().map(|l| l.path).collect();
    for s in systems {
        if !all.iter().any(|a| a.eq_ignore_ascii_case(s)) {
            all.push(s.clone());
        }
    }
    let mut roots: Vec<String> = Vec::new();
    for s in &all {
        let rework = Rework {
            spread: added.contains(&s.to_lowercase()),
            body: Some((renamed.clone(), prefix.clone())),
            moved,
            places: places.clone(),
        };
        let mut r = |p: &str| read(p);
        let copy = scoped_system(&mut r, s, &scope, &rework)?;
        let root = match copy {
            Some((root, made)) => {
                files.extend(made);
                root
            }
            None => s.clone(),
        };
        if !roots.contains(&root) {
            roots.push(root);
        }
    }
    let joined =
        if bare { Some(body.to_vec()) } else { crate::model_merge::merged_model(body, &worn).ok().flatten() };
    let Some(joined) = joined else { return Ok(None) };
    let boxed = match boxes {
        Some(boxes) => crate::model_hitboxes::with_hitbox_set(&joined, &scope.set, &boxes),
        None => Some(joined),
    };
    let Some(boxed) = boxed else { return Ok(None) };
    let refs: Vec<&str> = roots.iter().map(String::as_str).collect();
    let Some(body) = crate::model_particles::with_more_particles(&boxed, &refs) else { return Ok(None) };
    let empty_item = if bare { Some(item.to_vec()) } else { crate::model_bodygroups::without_meshes(item)? };
    let Some(empty_item) = empty_item else { return Ok(None) };
    Ok(Some(Sewn { body, empty_item, files }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// On the game's own files (MM_TEST_PAK01): the sparks of Hell's Guide hang on a point of Phantom
    /// Assassin's, the flames of Winterblight on points of the blade.
    #[test]
    fn an_effect_on_the_wearer_is_told_from_one_on_the_item() {
        let Ok(pak) = std::env::var("MM_TEST_PAK01") else { return };
        let ix = crate::vpk::Index::open(std::path::Path::new(&pak)).unwrap();
        let read = |p: &str| ix.read(p).ok().flatten();
        let guide = "particles/econ/items/phantom_assassin/phantom_assassin_weapon_hells_guide/phantom_assassin_hells_guide_ambient.vpcf";
        assert!(hangs_on_wearer(guide, &read) && !rides_its_bones(guide, &read));
        // Zeus's cloud names the hero and no point of his
        let cloud = "particles/econ/items/zeus/arcana_chariot/zeus_arcana_chariot.vpcf";
        assert!(hangs_on_wearer(cloud, &read) && !rides_its_bones(cloud, &read));
        let table = read(crate::schema::SCHEMA_REL).unwrap();
        let (start, end) = crate::schema::find_item(&table, "7211", None).unwrap().unwrap();
        let blade = crate::particle_spec::showcase_particles(&table[start..end], 0.0);
        assert!(blade.iter().any(|s| rides_its_bones(s, &read)), "{blade:?}");
    }

    /// On the game's own files (MM_TEST_PAK01): Pangolier's parrot has no mesh, its effect draws the
    /// bird, and the pick went without both.
    #[test]
    fn an_item_with_no_mesh_brings_its_effect() {
        let Ok(pak) = std::env::var("MM_TEST_PAK01") else { return };
        let ix = crate::vpk::Index::open(std::path::Path::new(&pak)).unwrap();
        let read = |p: &str| ix.read(p).ok().flatten();
        let body = read("models/heroes/pangolier/pangolier.vmdl_c").unwrap();
        let off_hand = "ti9_cache_pango_navigator_off_hand";
        let parrot = read(&format!("models/items/pangolier/{off_hand}/{off_hand}.vmdl_c")).unwrap();
        assert!(no_meshes(&parrot) && !no_meshes(&body));
        let effect = "particles/econ/items/pangolier/pangolier_ti9_cache/pangolier_ti9_cache_offhand_ambient.vpcf";
        let sewn = sewn_anyway(&body, &parrot, 0.0, &[effect.into()], &HashSet::new(), "ab12", &read).unwrap().unwrap();
        assert_eq!(meshes(&sewn.body), meshes(&body));
        let listed = crate::model_particles::model_particle_entries(Some(&sewn.body));
        assert!(listed.iter().any(|l| l.path.ends_with("/pangolier_ti9_cache_offhand_ambient.vpcf")), "{listed:?}");
    }

    /// On the game's own files (MM_TEST_PAK01). Reported 2026-12-28: Razor's arcana sword shone at his feet.
    #[test]
    fn an_effect_on_its_items_skeleton_is_told_apart() {
        let Ok(pak) = std::env::var("MM_TEST_PAK01") else { return };
        let ix = crate::vpk::Index::open(std::path::Path::new(&pak)).unwrap();
        let read = |p: &str| ix.read(p).ok().flatten();
        let of = |n: &str| rides_its_bones(&format!("particles/econ/items/razor/razor_arcana/{n}.vpcf"), &read);
        assert!(of("razor_arcana_weapon_ambient_control_points"), "its points are the sword's");
        assert!(of("razor_arcana_shield_ambient"), "its point is the shield's");
        assert!(!of("razor_arcana_base_ambient_game"), "the cloud hangs on the hero");
    }

    /// On the game's own files (MM_TEST_PAK01): Mirana's body faces another way than her mounts, and
    /// the glow of the horns of the Sacred Grove's Guardian sat on the rider.
    #[test]
    fn a_snapshot_turns_with_a_body_that_faces_another_way() {
        let Ok(pak) = std::env::var("MM_TEST_PAK01") else { return };
        let ix = crate::vpk::Index::open(std::path::Path::new(&pak)).unwrap();
        let read = |p: &str| ix.read(p).ok().flatten();
        let grove = "mirana_spirit_of_the_sacred_grove_mount";
        let body = read("models/heroes/mirana/mirana.vmdl_c").unwrap();
        let mount = read(&format!("models/items/mirana/{grove}/{grove}.vmdl_c")).unwrap();
        let to = moved_bind(&shared_bones(&body, &mount)).unwrap();
        assert!(to.turns == 1 && to.by.iter().all(|v| v.abs() < 0.5), "{to:?}");
        let horn = read(&format!("particles/models/items/mirana/{grove}/{grove}_horn_l_fx.vsnap_c")).unwrap();
        let points = |file: &[u8]| {
            let data = serde_json::Value::Object(crate::particle_spec::data_tree(Some(file)).unwrap());
            let list = crate::particle_snapshot::snapshot_points(file, &data).unwrap();
            list.iter().map(|p| [0, 1].map(|k| p["position"][k].as_f64().unwrap())).collect::<Vec<_>>()
        };
        let moved = crate::particle_snapshot::moved(&horn, to).unwrap();
        for (was, now) in points(&horn).into_iter().zip(points(&moved)) {
            assert!((now[0] + was[1]).abs() < 0.5 && (now[1] - was[0]).abs() < 0.5, "{was:?} {now:?}");
        }
    }

    /// On the game's own files (MM_TEST_PAK01): the glow of this hat hung high over Pugna's head.
    #[test]
    fn a_snapshot_made_on_the_body_stays_where_it_is() {
        let Ok(pak) = std::env::var("MM_TEST_PAK01") else { return };
        let ix = crate::vpk::Index::open(std::path::Path::new(&pak)).unwrap();
        let read = |p: &str| ix.read(p).ok().flatten().unwrap();
        let hat = "items/pugna/nether_lords_hat/nether_lords_hat";
        let places = shared_bones(&read("models/heroes/pugna/pugna.vmdl_c"), &read(&format!("models/{hat}.vmdl_c")));
        let glow = read(&format!("particles/models/{hat}/nether_lord_hat_particlemesh.vsnap_c"));
        assert!(moved_bind(&places).is_some());
        assert!(crate::particle_snapshot::stands_by_second(&glow, &places));
        let of = |p: &str| read(&format!("models/items/spectre/spectre_arcana/{p}.vmdl_c"));
        let places = shared_bones(&of("spectre_arcana_base"), &of("spectre_arcana_weapon"));
        let blade = "spectre_arcana_weapon/spectre_arcana_weapon_trace_core_fx.vsnap_c";
        let core = read(&format!("particles/models/items/spectre/spectre_arcana/{blade}"));
        assert!(!crate::particle_snapshot::stands_by_second(&core, &places), "made on the blade itself");
        let at = |x: f32| [("horn".to_string(), [0.0; 3], [x, 0.0, 0.0])];
        assert!(!crate::particle_snapshot::stands_by_second(&glow, &at(20.0)), "no point has that bone");
    }

    /// On the game's own files (MM_TEST_PAK01). Reported 2026-12-30: the gun of Tinker's Arcanic
    /// Resonance Beam lay under his feet.
    #[test]
    fn a_gun_hangs_on_the_bodys_shoulder_where_it_hangs_on_its_own() {
        let Ok(pak) = std::env::var("MM_TEST_PAK01") else { return };
        let ix = crate::vpk::Index::open(std::path::Path::new(&pak)).unwrap();
        let read = |p: &str| ix.read(p).ok().flatten();
        let gun = "tinker_ti10_immortal_laser";
        let body = read("models/heroes/tinker/tinker.vmdl_c").unwrap();
        let item = read(&format!("models/items/tinker/{gun}/{gun}.vmdl_c")).unwrap();
        let place = |model: &[u8], bone: &str| {
            crate::source2::model::bind_places(model).into_iter().find(|(n, _)| n == bone).unwrap().1
        };
        let sewn = sewn_anyway(&body, &item, 0.0, &[], &HashSet::new(), "ab12", &read).unwrap().unwrap();
        for bone in ["weapon_r_shoulder1", "weapon_r_magnet", "weapon_r_pincer2"] {
            let (own, now) = (place(&item, bone), place(&sewn.body, bone));
            assert!((0..3).all(|k| (own[k] - now[k]).abs() < 0.5), "{bone}: {own:?} {now:?}");
        }
    }

    /// On the game's own files (MM_TEST_PAK01): the fire of Spectre's arcana blade burnt beside it.
    #[test]
    fn a_snapshot_goes_along_with_a_body_that_stands_higher() {
        let Ok(pak) = std::env::var("MM_TEST_PAK01") else { return };
        let ix = crate::vpk::Index::open(std::path::Path::new(&pak)).unwrap();
        let read = |p: &str| ix.read(p).ok().flatten();
        let of = |p: &str| read(&format!("models/items/spectre/spectre_arcana/{p}.vmdl_c")).unwrap();
        let (body, blade) = (of("spectre_arcana_base"), of("spectre_arcana_weapon"));
        let Moved { turns, by } = moved_bind(&shared_bones(&body, &blade)).unwrap();
        assert_eq!(turns, 0);
        assert!(by[0].abs() < 0.1 && by[1].abs() < 0.1 && (by[2] - 35.0).abs() < 0.1, "{by:?}");
        assert_eq!(moved_bind(&shared_bones(&blade, &blade)), None, "a body of the same height moves nothing");
        let system = "particles/econ/items/spectre/spectre_arcana/spectre_arcana_weapon_ambient.vpcf".to_string();
        let sewn = sewn_anyway(&body, &blade, 0.0, &[system], &HashSet::new(), "ab12", &read).unwrap().unwrap();
        let core = "models/items/spectre/spectre_arcana/spectre_arcana_weapon/spectre_arcana_weapon_trace_core_fx.vsnap";
        let copy = &sewn.files.iter().find(|(p, _)| *p == format!("particles/mm_fx/ab12/{core}_c")).unwrap().1;
        let height = |file: &[u8]| {
            let data = serde_json::Value::Object(crate::particle_spec::data_tree(Some(file)).unwrap());
            let points = crate::particle_snapshot::snapshot_points(file, &data).unwrap();
            points[0]["position"][2].as_f64().unwrap()
        };
        let was = height(&read(&format!("particles/{core}_c")).unwrap());
        assert!((height(copy) - was - 35.0).abs() < 0.1);
        let trace = sewn.files.iter().find(|(p, _)| p.ends_with("/spectre_arcana_weapon_ambient_blade_trace_core.vpcf_c"));
        let names = crate::resource::references(&trace.unwrap().1).unwrap();
        assert!(names.contains(&format!("particles/mm_fx/ab12/{core}")), "{names:?}");
    }

    /// Whether the game let an item roll an unusual (`"can roll unusual"` in its static attributes).
    fn rolls(block: &[u8]) -> bool {
        regex::bytes::Regex::new(r#"(?i-u)"can roll unusual"\s+(\{[^}]*"value"\s+)?"1""#).unwrap().is_match(block)
    }

    fn meshes(model: &[u8]) -> usize {
        let ctrl = crate::kv3::read(crate::resource::data(model, "CTRL", 0).unwrap()).unwrap();
        ctrl.root.get("embedded_meshes").map_or(0, |m| m.items().len())
    }

    /// On the game's own files (MM_TEST_PAK01 = a pak01_dir.vpk): an item that rolled an unusual,
    /// with Ethereal Flame, goes into its hero's body. The body has the item's meshes, keeps its own
    /// particles and lists the effect's copy, the copy reads the pick's set, and the item's path draws nothing.
    #[test]
    fn on_the_games_own_files() {
        let Ok(pak) = std::env::var("MM_TEST_PAK01") else { return };
        let ix = crate::vpk::Index::open(std::path::Path::new(&pak)).unwrap();
        let read = |p: &str| ix.read(p).ok().flatten();
        let text = read(crate::schema::SCHEMA_REL).unwrap();
        let flame =
            crate::unusual_effects::effects_of(&text).unwrap().iter().find(|e| e.id == 15.0).unwrap().system.clone();
        let mut tried = 0;
        let rolled: Vec<_> = crate::schema::items_of(&text)
            .unwrap()
            .iter()
            .filter(|i| !i.model.is_empty() && rolls(&text[i.start..i.end]))
            .cloned()
            .collect();
        // a model that only has its bind pose is sewn in; one with a motion of its own or cloth is not
        let moving: Vec<String> = rolled
            .iter()
            .filter(|i| read(&format!("{}_c", i.model)).is_some_and(|m| moves_by_itself(&m)))
            .map(|i| i.model.clone())
            .collect();
        eprintln!("{} items rolled an unusual, {} of them move by themselves", rolled.len(), moving.len());
        assert!(moving.contains(&"models/items/batrider/owl_rider_mount_v1/owl_rider_mount_v1.vmdl".to_string()));
        let still = "models/items/troll_warlord/the_icewrack_marauder_weapon/the_icewrack_marauder_weapon.vmdl";
        assert!(!moving.contains(&still.to_string()), "a bind pose alone is no motion");
        let owl = read("models/items/batrider/owl_rider_mount_v1/owl_rider_mount_v1.vmdl_c").unwrap();
        let bat = read("models/heroes/batrider/batrider.vmdl_c").unwrap();
        let fire: HashSet<String> = [flame.to_lowercase()].into();
        let kept = sewn_into_body(&bat, &owl, 0.0, std::slice::from_ref(&flame), &fire, "ab12", &read).unwrap();
        assert_eq!(kept, None, "the owl keeps its wings flapping on its own model");
        for item in crate::schema::items_of(&text).unwrap().iter() {
            if item.model.is_empty() || !rolls(&text[item.start..item.end]) {
                continue;
            }
            let heroes = crate::item_builder_slots::item_heroes(&text, item.start).unwrap();
            let [hero] = heroes.as_slice() else { continue };
            let Ok(model) = crate::item_builder_assets::hero_model_path(&read, hero) else { continue };
            let (Some(body), Some(worn)) = (read(&format!("{model}_c")), read(&format!("{}_c", item.model))) else {
                continue;
            };
            tried += 1;
            let own = crate::model_particles::model_particle_entries(Some(&body));
            let added: HashSet<String> = [flame.to_lowercase()].into();
            let token = pick_token(&item.id, &item.model);
            let Some(sewn) =
                sewn_into_body(&body, &worn, 0.0, std::slice::from_ref(&flame), &added, &token, &read).unwrap()
            else {
                continue;
            };
            assert_eq!(meshes(&sewn.body), meshes(&body) + meshes(&worn), "{}", item.model);
            let listed: Vec<String> =
                crate::model_particles::model_particle_entries(Some(&sewn.body)).into_iter().map(|l| l.path).collect();
            assert!(own.iter().all(|o| listed.contains(&o.path)), "the body keeps its own particles");
            let root = format!("particles/mm_fx/{token}/");
            assert!(listed.iter().any(|p| p.starts_with(&root)), "{listed:?}");
            assert!(!sewn.files.is_empty() && sewn.files.iter().all(|(p, _)| p.starts_with(&root)));
            let copy = &sewn.files.iter().find(|(p, _)| listed.iter().any(|l| format!("{l}_c") == *p)).unwrap().1;
            let kv = crate::kv3::read(crate::resource::data(copy, "DATA", 0).unwrap()).unwrap();
            let set = format!("mm_fx_{token}");
            let reads = kv
                .root
                .get("m_Initializers")
                .unwrap()
                .items()
                .iter()
                .any(|op| op.get("m_HitboxSetName").and_then(crate::kv3::Node::as_str) == Some(set.as_str()));
            assert!(reads, "the copy reads the pick's own set");
            assert!(no_meshes(&sewn.empty_item), "the item's own path draws nothing");
            eprintln!("sewn {} into {model} after {tried} tried", item.model);
            return;
        }
        panic!("no item that rolled an unusual went into its hero's body ({tried} tried)");
    }

    /// On the game's own files: a head sewn into Ancient Apparition's body is drawn whatever the body's
    /// groups are set to. It went with the body's first mesh, and the Shattered Sanity shoulder, which
    /// hides that one, took the picked head and arms along.
    #[test]
    fn a_sewn_part_outlives_a_hidden_body() {
        let Ok(pak) = std::env::var("MM_TEST_PAK01") else { return };
        let ix = crate::vpk::Index::open(std::path::Path::new(&pak)).unwrap();
        let read = |p: &str| ix.read(p).ok().flatten().unwrap();
        let body = read("models/heroes/ancient_apparition/ancient_apparition.vmdl_c");
        let crown = read("models/items/ancient_apparition/shatterblast_crown/shatterblast_crown.vmdl_c");
        let joined = crate::model_merge::merged_model(&body, &crown).unwrap().unwrap();
        let hide = |group: &str| {
            let groups = [(group.to_string(), 1.0)].into_iter().collect();
            let shown = crate::model_bodygroups::with_bodygroups(&joined, &groups).unwrap().unwrap();
            crate::model_bodygroups::hidden_meshes(&shown, &indexmap::IndexMap::new()).unwrap()
        };
        for group in ["body", "head", "arms"] {
            let hidden = hide(group);
            assert!(!hidden.is_empty(), "{group} hides its own meshes");
            assert!(!hidden.iter().any(|m| m.contains("crown")), "{group} hides {hidden:?}");
        }
    }

    /// Every attachment name of every mesh of a model.
    fn points(model: &[u8]) -> Vec<String> {
        let n = crate::resource::blocks(model).unwrap().iter().filter(|b| b.name == "MDAT").count();
        (0..n)
            .flat_map(|i| {
                let kv = crate::kv3::read(crate::resource::data(model, "MDAT", i).unwrap()).unwrap();
                kv.root
                    .get("m_attachments")
                    .map(|a| {
                        a.items()
                            .iter()
                            .filter_map(|x| x.get("key")?.as_str().map(String::from))
                            .collect::<Vec<String>>()
                    })
                    .unwrap_or_default()
            })
            .collect()
    }

    /// The attachment names a system's control point drivers name.
    fn driven(system: &[u8]) -> Vec<String> {
        let kv = crate::kv3::read(crate::resource::data(system, "DATA", 0).unwrap()).unwrap();
        let configs = kv.root.get("m_controlPointConfigurations").map(|c| c.items().to_vec()).unwrap_or_default();
        configs
            .iter()
            .flat_map(|c| c.get("m_drivers").map(|d| d.items().to_vec()).unwrap_or_default())
            .filter_map(|d| d.get("m_attachmentName")?.as_str().map(String::from))
            .filter(|n| !n.is_empty())
            .collect()
    }

    /// On the game's own files (MM_TEST_PAK01): an item whose own particle hangs on a point of its
    /// own goes into the body with that point under a name of its own, and the particle's copy looks
    /// for it by that name, not for the body's point of the old name.
    #[test]
    fn an_items_own_effect_keeps_its_own_point_in_the_body() {
        let Ok(pak) = std::env::var("MM_TEST_PAK01") else { return };
        let ix = crate::vpk::Index::open(std::path::Path::new(&pak)).unwrap();
        let read = |p: &str| ix.read(p).ok().flatten();
        let text = read(crate::schema::SCHEMA_REL).unwrap();
        for item in crate::schema::items_of(&text).unwrap().iter() {
            if item.model.is_empty() {
                continue;
            }
            let Some(worn) = read(&format!("{}_c", item.model.to_lowercase())) else { continue };
            let own = crate::model_particles::model_particle_entries(Some(&worn));
            let mine: HashSet<String> = points(&worn).iter().map(|p| p.to_lowercase()).collect();
            // a particle of its list that hangs on one of its points
            let Some(system) = own.iter().find(|l| {
                read(&format!("{}_c", l.path))
                    .is_some_and(|s| driven(&s).iter().any(|d| mine.contains(&d.to_lowercase())))
            }) else {
                continue;
            };
            let heroes = crate::item_builder_slots::item_heroes(&text, item.start).unwrap();
            let [hero] = heroes.as_slice() else { continue };
            let Ok(model) = crate::item_builder_assets::hero_model_path(&read, hero) else { continue };
            let Some(body) = read(&format!("{model}_c")) else { continue };
            let token = pick_token(&item.id, &item.model);
            let Some(sewn) = sewn_into_body(&body, &worn, 0.0, &[], &HashSet::new(), &token, &read).unwrap() else {
                continue;
            };
            let prefix = point_prefix(&token);
            let named = points(&sewn.body);
            assert!(named.iter().any(|p| p.starts_with(&prefix)), "the body has the item's points: {named:?}");
            let copy = format!("particles/mm_fx/{token}/{}_c", system.path.trim_start_matches("particles/"));
            let made = &sewn.files.iter().find(|(p, _)| *p == copy).unwrap_or_else(|| panic!("{copy} not copied")).1;
            let drives = driven(made);
            assert!(drives.iter().any(|d| d.starts_with(&prefix)), "{drives:?}");
            assert!(!drives.iter().any(|d| mine.contains(&d.to_lowercase())), "an old name is left: {drives:?}");
            let listed = crate::model_particles::model_particle_entries(Some(&sewn.body));
            assert!(listed.iter().any(|l| format!("{}_c", l.path) == copy), "the body lists the copy");
            eprintln!("{} into {model}: {} by {drives:?}", item.model, system.path);
            return;
        }
        panic!("no item with an effect on a point of its own went into a body");
    }

    #[test]
    fn an_arcana_or_an_item_that_changes_the_hero_stays_a_wearable_of_its_own() {
        let modifier = |ty: &str| {
            format!("\"1\"\n{{\n\t\"visuals\"\n\t{{\n\t\t\"asset_modifier\"\n\t\t{{\n\t\t\t\"type\"\t\t\"{ty}\"\n\t\t}}\n\t}}\n}}")
        };
        for ty in ["activity", "entity_model", "hero_model_change", "persona", "particle", "ACTIVITY"] {
            assert!(stays_apart(modifier(ty).as_bytes()), "{ty}");
        }
        for ty in ["particle_create", "model_skin", "additional_wearable", "ability_icon"] {
            assert!(!stays_apart(modifier(ty).as_bytes()), "{ty}");
        }
        assert!(stays_apart(b"\"1\"\n{\n\t\"item_rarity\"\t\t\"arcana\"\n}"));
        assert!(!stays_apart(b"\"1\"\n{\n\t\"item_rarity\"\t\t\"immortal\"\n}"));
    }

    /// On the game's own files (MM_TEST_PAK01): the Dead Heat Coronet asks for material set 2 of a
    /// model with no sets at all. It keeps the effect, in the model's own look; the set it could
    /// not take dropped the effect once, and the item went to a match bare.
    #[test]
    fn a_set_the_model_has_not_got_keeps_the_effect() {
        let Ok(pak) = std::env::var("MM_TEST_PAK01") else { return };
        let ix = crate::vpk::Index::open(std::path::Path::new(&pak)).unwrap();
        let model = ix.read("models/items/lina/lina_calavera/lina_calavera_head.vmdl_c").unwrap().unwrap();
        assert!(crate::model_skin::with_skin(&model, 2).is_none(), "the model has no set 2");
        let worn = crate::item_files::worn_model(&model, 2.0, &["particles/mm_fx/ab12/x.vpcf"], "mm_fx_ab12").unwrap();
        let listed = crate::model_particles::model_particle_entries(Some(&worn));
        assert!(listed.iter().any(|l| l.path == "particles/mm_fx/ab12/x.vpcf"), "{listed:?}");
    }

    /// On the game's own files (MM_TEST_PAK01): the Arms of Desolation, whose effect sat
    /// in the head once sewn in, changes the hero's motions and stays apart.
    #[test]
    fn arms_of_desolation_stay_apart() {
        let Ok(pak) = std::env::var("MM_TEST_PAK01") else { return };
        let ix = crate::vpk::Index::open(std::path::Path::new(&pak)).unwrap();
        let text = ix.read(crate::schema::SCHEMA_REL).unwrap().unwrap();
        let items = crate::schema::items_of(&text).unwrap();
        let arms = items.iter().find(|i| crate::schema::to_utf8(&i.name) == "Arms of Desolation").unwrap();
        assert!(stays_apart(&text[arms.start..arms.end]));
    }

    #[test]
    fn a_couriers_effect_goes_on_the_hero_and_a_seasonal_one_on_the_item() {
        assert!(on_hero("particles/econ/courier/courier_trail_lava/courier_trail_lava.vpcf"));
        assert!(on_hero("particles\\econ\\courier\\courier_roshan_frost\\courier_roshan_frost_ambient.vpcf"));
        assert!(on_hero("PARTICLES/econ/courier/courier_trail_01/courier_trail_01.vpcf"));
        assert!(!on_hero("particles/econ/seasonal/seasonal_ambient_silver.vpcf"));
        assert!(!on_hero("particles/econ/items/lina/lina_revenants_cinder/lina_revenants_cinder_head_ambient.vpcf"));
    }

    #[test]
    fn a_picks_token_is_its_own_and_steady() {
        let a = pick_token("8001", "models/heroes/x/x_head.vmdl_c");
        assert_eq!(a, pick_token("8001", "MODELS/heroes/x/x_head.vmdl_c"));
        assert_ne!(a, pick_token("8002", "models/heroes/x/x_head.vmdl_c"));
        assert!(a.len() == 8 && a.bytes().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn a_file_that_is_not_a_model_is_left_to_the_old_way() {
        let read = |_: &str| None;
        let made = sewn_into_body(b"body", b"item", 0.0, &[], &HashSet::new(), "ab12", &read).unwrap();
        assert_eq!(made, None);
    }
}

#[cfg(test)]
mod over_item_tests {
    use super::*;

    /// Discord, 2027-01-01: Frostbloom on a gun with a drum of its own sat in one point by the hero's beard.
    #[test]
    fn an_effect_on_a_gun_that_moves_by_itself_is_played_by_the_body_over_the_whole_gun() {
        let Some(game) = std::env::var_os("MM_TEST_GAME") else { return };
        let index = crate::vpk::Index::open(&std::path::Path::new(&game).join("dota/pak01_dir.vpk")).unwrap();
        let read = |p: &str| index.read(p).ok().flatten();
        let gun = read("models/items/sniper/machine_gun_charlie/machine_gun_charlie.vmdl_c").unwrap();
        let body = read("models/heroes/sniper/sniper.vmdl_c").unwrap();
        assert!(moves_by_itself(&gun));
        let effect = "particles/econ/seasonal/seasonal_ambient_silver.vpcf".to_string();
        let (made, files) = over_item(&body, &gun, &[effect], "t", &read).unwrap().unwrap();
        let played = crate::model_particles::model_particle_entries(Some(&made));
        assert!(played.iter().any(|l| l.path.starts_with("particles/mm_fx/t/")));
        assert!(!files.is_empty());

        let boxes = crate::model_hitboxes::surface_boxes(&gun).unwrap();
        assert!(boxes.iter().any(|b| b.bone == "barrel"), "the drum is a bone of the gun's alone");
        let on_body = on_bones_of(&body, &gun, boxes.clone());
        assert_eq!(on_body.len(), boxes.len(), "no part of the gun is left without the effect");
        assert!(on_body.iter().all(|b| b.bone.eq_ignore_ascii_case("weaponroot_0")));
        // moved to the bone above, the drum is where it was: inside the gun
        let reach = |list: &[SurfaceBox]| list.iter().flat_map(|b| b.min.into_iter().chain(b.max)).fold(0.0, |m: f64, v| m.max(v.abs()));
        assert!(reach(&on_body) < reach(&boxes) * 1.3);
    }
}

#[cfg(test)]
mod laser_tests {
    use super::*;

    /// CB888X and HKAQEC, 2026-12-29: no laser on Tinker's arm and its glow by his feet. The game sews
    /// the emptied item in by its lists of meshes, and hangs the gun's bones by its mesh's bind pose.
    #[test]
    fn tinkers_laser_is_bound_to_his_own_shoulder_and_drawn_once() {
        let Some(game) = std::env::var_os("MM_TEST_GAME") else { return };
        let index = crate::vpk::Index::open(&std::path::Path::new(&game).join("dota/pak01_dir.vpk")).unwrap();
        let read = |p: &str| index.read(p).ok().flatten();
        let gun = read("models/items/tinker/tinker_ti10_immortal_laser/tinker_ti10_immortal_laser.vmdl_c").unwrap();
        let body = read("models/heroes/tinker/tinker.vmdl_c").unwrap();
        let sewn = sewn_anyway(&body, &gun, 0.0, &[], &HashSet::new(), "t", &read).unwrap().unwrap();
        assert!(no_meshes(&sewn.empty_item) && !no_meshes(&gun));

        let hung = hung_as_worn(&body, &gun).unwrap().unwrap();
        let shoulder = |model: &[u8], k: usize| -> Option<Vec<f64>> {
            let kv = crate::kv3::read(crate::resource::data(model, "MDAT", k).ok()?).ok()?;
            let bones = list(kv.root.get("m_skeleton")?, "m_bones");
            let bone = bones.iter().find(|b| text(b.get("m_boneName")).eq_ignore_ascii_case("clavicle_a_r"))?;
            list(bone, "m_invBindPose").iter().map(|n| kv.number_of(n)).collect()
        };
        let places = crate::source2::model::bind_places(&body);
        let at = places.iter().find(|(n, _)| n.eq_ignore_ascii_case("clavicle_a_r")).unwrap().1;
        let bound = (0..8).filter_map(|k| shoulder(&hung, k)).next().expect("the gun's mesh has his shoulder");
        // the shoulder's own place goes to nought by its inverse bind pose
        for row in bound.chunks(4) {
            let sum = row[3] + (0..3).map(|i| row[i] * f64::from(at[i])).sum::<f64>();
            assert!(sum.abs() < 0.1, "{bound:?} at {at:?}");
        }
    }
}
