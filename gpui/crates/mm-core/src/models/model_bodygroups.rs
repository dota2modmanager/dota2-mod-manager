//! A model with some of its body groups shown differently by default.
//! Each mesh belongs to a choice of a group, `m_meshGroups` names the choices ("head_@1_#&1" is
//! choice 1 of "head"), and `m_nDefaultMeshGroupMask` holds a bit per choice: a file can make any
//! choice the model's own default, with no line of the item table.

use std::sync::OnceLock;

use indexmap::IndexMap;
use regex::Regex;

use crate::kv3::{self, Block, Node, Value};

/// The bits a mask can hold exactly in the number it is read into.
const SAFE_BITS: usize = 52;

fn choice() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^(.+?)_@(\d+)_").unwrap())
}

fn round(x: f64) -> f64 {
    (x + 0.5).floor()
}

/// A mask as its 64 bits. "All of them" is past what a float holds, and rounds up to a number whose
/// low 64 bits are none: read so, a mesh shown whatever the choice was never shown.
pub(crate) fn bits(kv: &Block, node: &Node) -> i128 {
    whole(kv.number_of(node).unwrap_or(0.0))
}

fn whole(n: f64) -> i128 {
    let n = round(n);
    i128::from(if n < 0.0 { n as i64 as u64 } else { n as u64 })
}

/// Those of the bits of a mask that have a choice, `count` of them.
fn of_choices(mask: i128, count: usize) -> i128 {
    mask & ((1 << count) - 1)
}

/// The default mask with these groups set; None when the model has none of them.
fn mask_with(kv: &Block, groups: &IndexMap<String, f64>) -> Option<i128> {
    let names = kv.root.get("m_meshGroups")?;
    let held = kv.root.get("m_nDefaultMeshGroupMask").filter(|n| matches!(n.value, Value::Number { .. }))?;
    let Value::Array { items, .. } = &names.value else { return None };
    if items.len() > SAFE_BITS {
        return None;
    }
    let mut mask = of_choices(bits(kv, held), items.len());
    let mut did = false;
    for (bit, n) in items.iter().enumerate() {
        let Some(c) = n.as_str().and_then(|s| choice().captures(s)) else { continue };
        let Some(&want) = groups.get(&c[1].to_lowercase()) else { continue };
        let on = 1i128 << bit;
        mask = if c[2].parse::<f64>().unwrap_or(f64::NAN) == want { mask | on } else { mask & !on };
        did = true;
    }
    did.then_some(mask)
}

/// The mask the model is drawn with when no one sets a group; None when it has no groups.
pub(crate) fn default_mask(kv: &Block) -> Option<i128> {
    let Value::Array { items, .. } = &kv.root.get("m_meshGroups")?.value else { return None };
    let held = kv.root.get("m_nDefaultMeshGroupMask").filter(|n| matches!(n.value, Value::Number { .. }))?;
    (!items.is_empty() && items.len() <= SAFE_BITS).then(|| of_choices(bits(kv, held), items.len()))
}

fn placeholder() -> Node {
    Node::new(Value::Other { ty: 0, value: None })
}

/// A 0 or 1 the file keeps as a type alone has no room for another number: the mask goes with bytes
/// of its own, in the plain type of its kind.
fn with_bytes(held: &mut Node, mask: i128) -> bool {
    let Value::Number { ty, cell: None, .. } = held.value else { return false };
    let (ty, raw) = match ty {
        15 | 16 => (3, (mask as i64).to_le_bytes().to_vec()),
        17 | 18 => (5, (mask as f64).to_le_bytes().to_vec()),
        26 | 27 => match u32::try_from(mask) {
            Ok(m) => (12, m.to_le_bytes().to_vec()),
            Err(_) => return false,
        },
        _ => return false,
    };
    held.value = Value::Number { ty, cell: None, type_at: None, raw: Some(raw.into()) };
    true
}

/// The model with these groups set (name and choice), or None when it has none of them.
pub fn with_bodygroups(model: &[u8], groups: &IndexMap<String, f64>) -> Result<Option<Vec<u8>>, String> {
    let e = |e: &dyn std::fmt::Display| e.to_string();
    let mut kv = kv3::read(crate::resource::data_block(model).map_err(|x| e(&x))?).map_err(|x| e(&x))?;
    let Some(mask) = mask_with(&kv, groups) else { return Ok(None) };
    let mut root = std::mem::replace(&mut kv.root, placeholder());
    let ok = match root.get_mut("m_nDefaultMeshGroupMask") {
        Some(held) => kv.set_number(held, mask as f64).map_err(|x| e(&x))? || with_bytes(held, mask),
        None => false,
    };
    kv.root = root;
    if !ok {
        return Ok(None);
    }
    let next = kv3::write(&kv).map_err(|x| e(&x))?;
    Ok(Some(crate::resource::replace(model, "DATA", 0, &next).map_err(|x| e(&x))?))
}

const ARCANA: &str = "arcana";

/// The model showing the choice its "arcana" group takes at an arcana's `level` (a level past the
/// last choice is the last), as the game sets it on every wearable of the hero. None: no such group,
/// or it shows that choice already.
///
/// A default alone holds on the loadout screen only: the one model a match sews a hero into
/// (model_combine.rs) shows every choice at once, and Spectre's blue arcana had red hair over it. So
/// the meshes of the level are made those of every choice, and the rest of none.
pub fn with_arcana_level(model: &[u8], level: f64) -> Result<Option<Vec<u8>>, String> {
    let kv = kv3::read(crate::resource::data_block(model).map_err(|x| x.to_string())?).map_err(|x| x.to_string())?;
    let Some(last) = last_choice(&kv, ARCANA) else { return Ok(None) };
    let want = IndexMap::from([(ARCANA.to_string(), level.min(last))]);
    let led = if mask_with(&kv, &want) == default_mask(&kv) { None } else { with_bodygroups(model, &want)? };
    Ok(settled(led.as_deref().unwrap_or(model))?.or(led))
}

/// Whether the model shows the first choice of its "arcana" group while no one sets it.
pub fn at_first_level(model: &[u8]) -> Result<bool, String> {
    let kv = kv3::read(crate::resource::data_block(model).map_err(|x| x.to_string())?).map_err(|x| x.to_string())?;
    let first = IndexMap::from([(ARCANA.to_string(), 0.0)]);
    Ok(last_choice(&kv, ARCANA).is_some() && mask_with(&kv, &first) == default_mask(&kv))
}

/// The model with the meshes its "arcana" group shows by default shown at every choice of it, and the
/// others at none. None: no such group, they are so already, or the file has no room for it.
pub fn settled(model: &[u8]) -> Result<Option<Vec<u8>>, String> {
    let mut kv = kv3::read(crate::resource::data_block(model).map_err(|x| x.to_string())?).map_err(|x| x.to_string())?;
    let Some(made) = default_mask(&kv) else { return Ok(None) };
    let mut every = 0i128;
    match kv.root.get("m_meshGroups").map(|n| &n.value) {
        Some(Value::Array { items, .. }) if items.len() <= SAFE_BITS => {
            for (bit, n) in items.iter().enumerate() {
                let Some(c) = n.as_str().and_then(|s| choice().captures(s)) else { continue };
                every |= if c[1].eq_ignore_ascii_case(ARCANA) { 1 << bit } else { 0 };
            }
        }
        _ => return Ok(None),
    }
    let one = made & every;
    let mut root = std::mem::replace(&mut kv.root, placeholder());
    let mut changed = false;
    let mut gone = Vec::new();
    if let Some(Node { value: Value::Array { items, .. }, .. }) = root.get_mut("m_refMeshGroupMasks") {
        for (i, n) in items.iter_mut().enumerate() {
            let held = bits(&kv, n);
            let next = if held & one != 0 { held | every } else { held & !every };
            // one of every choice there is has bits past those of the choices
            if held & every == 0 || next == held {
                continue;
            }
            if !kv.set_number(n, next as f64).map_err(|x| x.to_string())? && !with_bytes(n, next) {
                return Ok(None);
            }
            changed = true;
            if next == 0 {
                gone.push(i);
            }
        }
    }
    // the sewn model asks a mesh for its distances alone, so one of no choice is of no distance too
    if let Some(Node { value: Value::Array { items, .. }, .. }) = root.get_mut("m_refLODGroupMasks") {
        for i in gone {
            if let Some(n) = items.get_mut(i) {
                kv.set_number(n, 0.0).map_err(|x| x.to_string())?;
            }
        }
    }
    kv.root = root;
    if !changed {
        return Ok(None);
    }
    let next = kv3::write(&kv).map_err(|x| x.to_string())?;
    Ok(Some(crate::resource::replace(model, "DATA", 0, &next).map_err(|x| x.to_string())?))
}

/// The number of a group's last choice; None when the model has no such group.
fn last_choice(kv: &Block, group: &str) -> Option<f64> {
    let Value::Array { items, .. } = &kv.root.get("m_meshGroups")?.value else { return None };
    items
        .iter()
        .filter_map(|n| choice().captures(n.as_str()?))
        .filter(|c| c[1].eq_ignore_ascii_case(group))
        .filter_map(|c| c[2].parse::<f64>().ok())
        .reduce(f64::max)
}

/// The model with nothing to draw: a stock item's second model comes from the table whatever goes
/// under the item's path, so a pick without one leaves that file empty. Its lists of meshes are left
/// with nothing in them, as in a model Valve made without any: with the groups' masks alone at nought
/// a match that sews the item into the hero drew it all the same, and a second laser gun lay under
/// Tinker's feet. None: not a model this reads.
pub fn without_meshes(model: &[u8]) -> Result<Option<Vec<u8>>, String> {
    const LISTS: [&str; 5] =
        ["m_refMeshes", "m_refMeshGroupMasks", "m_refLODGroupMasks", "m_remappingTable", "m_remappingTableStarts"];
    let e = |e: &dyn std::fmt::Display| e.to_string();
    let mut kv = kv3::read(crate::resource::data_block(model).map_err(|x| e(&x))?).map_err(|x| e(&x))?;
    if !matches!(kv.root.get("m_refMeshGroupMasks").map(|n| &n.value), Some(Value::Array { .. })) {
        return Ok(None);
    }
    for list in LISTS {
        empty_list(&mut kv.root, list);
    }
    let out = crate::resource::replace(model, "DATA", 0, &kv3::write(&kv).map_err(|x| e(&x))?).map_err(|x| e(&x))?;
    if !crate::resource::blocks(&out).map_err(|x| e(&x))?.iter().any(|b| b.name == "CTRL") {
        return Ok(Some(out));
    }
    let mut ctrl = kv3::read(crate::resource::data(&out, "CTRL", 0).map_err(|x| e(&x))?).map_err(|x| e(&x))?;
    empty_list(&mut ctrl.root, "embedded_meshes");
    let next = kv3::write(&ctrl).map_err(|x| e(&x))?;
    Ok(Some(crate::resource::replace(&out, "CTRL", 0, &next).map_err(|x| e(&x))?))
}

fn empty_list(root: &mut Node, key: &str) {
    if let Some(Node { value: Value::Array { items, .. }, .. }) = root.get_mut(key) {
        items.clear();
    }
}

/// The names of the meshes these groups turn off: the toolchain exports every mesh of a model
/// whatever its mask, so the 3D preview hides them by name. A group no one sets wears the model's
/// default choice (Monkey King's arcana head keeps its crowns off until the game turns them on).
pub fn hidden_meshes(model: &[u8], groups: &IndexMap<String, f64>) -> Result<Vec<String>, String> {
    let e = |e: &dyn std::fmt::Display| e.to_string();
    let kv = crate::ntro::read_data(model)?;
    let made = mask_with(&kv, groups).or_else(|| default_mask(&kv));
    let masks = match kv.root.get("m_refMeshGroupMasks").map(|n| &n.value) {
        Some(Value::Array { items, .. }) => items,
        _ => return Ok(Vec::new()),
    };
    let Some(made) = made else { return Ok(Vec::new()) };
    let shows = |at: Option<usize>| {
        let held = at.and_then(|i| masks.get(i)).filter(|n| matches!(n.value, Value::Number { .. }))?;
        Some(bits(&kv, held) & made != 0)
    };
    // an old model keeps its meshes in files of their own, and has no list of embedded ones
    if !crate::resource::blocks(model).map_err(|x| e(&x))?.iter().any(|b| b.name == "CTRL") {
        let Some(Value::Array { items: files, .. }) = kv.root.get("m_refMeshes").map(|n| &n.value) else {
            return Ok(Vec::new());
        };
        let hidden = files.iter().enumerate().filter(|(i, _)| shows(Some(*i)) == Some(false));
        return Ok(hidden.filter_map(|(_, n)| Some(n.as_str()?.to_lowercase())).collect());
    }
    let ctrl = kv3::read(crate::resource::data(model, "CTRL", 0).map_err(|x| e(&x))?).map_err(|x| e(&x))?;
    let Some(Value::Array { items: list, .. }) = ctrl.root.get("embedded_meshes").map(|n| &n.value) else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for m in list {
        if !matches!(m.value, Value::Object(_)) {
            continue;
        }
        let field = |a: &str, b: &str| m.get(a).or_else(|| m.get(b));
        let name = field("name", "m_Name").and_then(Node::as_str);
        let index = field("mesh_index", "m_nMeshIndex")
            .filter(|n| matches!(n.value, Value::Number { .. }))
            .map_or(0.0, |n| ctrl.number_of(n).unwrap_or(0.0));
        // an index that is no array index reads nothing, as `items[1.5]` does
        let at = (index >= 0.0 && index.fract() == 0.0).then_some(index as usize);
        if let (Some(name), Some(false)) = (name, shows(at)) {
            out.push(name.to_lowercase());
        }
    }
    Ok(out)
}

/// For a model that shows nothing until the game turns a group on (Timbersaw's reactive armor, the
/// spear Mars calls out of smoke): the group and the choice that show its first mesh. None for any
/// other model.
pub fn first_choice(model: &[u8]) -> Option<(String, f64)> {
    let kv = crate::ntro::read_data(model).ok()?;
    let list = |name: &str| match &kv.root.get(name)?.value {
        Value::Array { items, .. } => Some(items),
        _ => None,
    };
    let bits = |n: &Node| bits(&kv, n);
    let (made, levels) = (default_mask(&kv)?, list("m_refLODGroupMasks")?);
    let near = || list("m_refMeshGroupMasks").into_iter().flatten().zip(levels).filter(|(_, l)| bits(l) & 1 != 0);
    if near().any(|(m, _)| bits(m) & made != 0) {
        return None;
    }
    let (first, _) = near().next()?;
    list("m_meshGroups")?.iter().enumerate().filter(|(bit, _)| bits(first) >> bit & 1 != 0).find_map(|(_, n)| {
        let c = choice().captures(n.as_str()?)?;
        Some((c[1].to_lowercase(), c[2].parse().ok()?))
    })
}

#[cfg(test)]
mod tests {
    /// A mod's body with the items sewn in: every mesh of it is of every choice, and none was shown.
    #[test]
    fn a_mask_of_every_choice_keeps_all_of_them() {
        assert_eq!(super::whole(u64::MAX as f64), i128::from(u64::MAX));
        assert_eq!(super::whole(-1.0), i128::from(u64::MAX));
        assert_eq!(super::whole(5.0), 5);
        assert_eq!(super::of_choices(super::whole(u64::MAX as f64), 2), 3);
    }

    /// On the game's own files (MM_TEST_PAK01): Mars's own spear is out of sight until he strikes, his
    /// shield is not.
    #[test]
    fn a_model_that_shows_nothing_names_the_choice_that_shows_it() {
        let Ok(pak) = std::env::var("MM_TEST_PAK01") else { return };
        let ix = crate::vpk::Index::open(std::path::Path::new(&pak)).unwrap();
        let choice = |m: &str| super::first_choice(&ix.read(m).unwrap().unwrap());
        assert_eq!(choice("models/heroes/mars/mars_spear.vmdl_c"), Some(("spear".to_string(), 1.0)));
        assert_eq!(choice("models/heroes/mars/mars_shield.vmdl_c"), None);
    }

    /// On the game's own files (MM_TEST_PAK01): Monkey King's arcana head draws none of its crowns
    /// while no one sets its "arcana" group, and draws the one a choice names.
    #[test]
    fn a_group_no_one_sets_hides_all_but_its_default_choice() {
        let Ok(pak) = std::env::var("MM_TEST_PAK01") else { return };
        let ix = crate::vpk::Index::open(std::path::Path::new(&pak)).unwrap();
        let head = ix
            .read("models/items/monkey_king/monkey_king_arcana_head/mesh/monkey_king_arcana.vmdl_c")
            .unwrap()
            .unwrap();
        let unset = super::hidden_meshes(&head, &indexmap::IndexMap::new()).unwrap();
        assert!(!unset.is_empty(), "the crowns are off by default");
        let picked = super::hidden_meshes(&head, &[("arcana".to_string(), 1.0)].into_iter().collect()).unwrap();
        assert_eq!(picked.len() + 1, unset.len(), "one crown on: {unset:?} / {picked:?}");
    }

    /// On the game's own files (MM_TEST_PAK01): the same head shows the crown of the arcana's level by
    /// default, a level past the last choice shows the last, and one shown already is left alone.
    #[test]
    fn an_arcanas_level_becomes_the_default_choice() {
        let Ok(pak) = std::env::var("MM_TEST_PAK01") else { return };
        let ix = crate::vpk::Index::open(std::path::Path::new(&pak)).unwrap();
        let read = |p: &str| ix.read(p).unwrap().unwrap();
        let head = read("models/items/monkey_king/monkey_king_arcana_head/mesh/monkey_king_arcana.vmdl_c");
        let none = indexmap::IndexMap::new();
        let first = super::with_arcana_level(&head, 1.0).unwrap().unwrap();
        let want = super::hidden_meshes(&head, &[("arcana".to_string(), 1.0)].into_iter().collect()).unwrap();
        assert_eq!(super::hidden_meshes(&first, &none).unwrap(), want);
        assert!(super::with_arcana_level(&first, 1.0).unwrap().is_none());
        assert!(super::at_first_level(&head).unwrap() && !super::at_first_level(&first).unwrap());
        // whatever choice the group is at, the crown of the level is the one drawn
        for set in [0.0, 1.0, 2.0] {
            let set = [("arcana".to_string(), set)].into_iter().collect();
            assert_eq!(super::hidden_meshes(&first, &set).unwrap(), want);
        }
        // the model a match sews a hero into looks at the distances of a mesh, not at its choices
        let kv = crate::kv3::read(crate::resource::data_block(&first).unwrap()).unwrap();
        let far = kv.root.get("m_refLODGroupMasks").unwrap().items();
        assert_eq!(far.iter().filter(|n| super::bits(&kv, n) == 0).count(), want.len());
        let past = super::with_arcana_level(&head, 99.0).unwrap().unwrap();
        assert_eq!(super::hidden_meshes(&past, &none).unwrap().len(), want.len());
        assert!(super::with_arcana_level(&read("models/heroes/mars/mars_shield.vmdl_c"), 1.0).unwrap().is_none());
    }
}
