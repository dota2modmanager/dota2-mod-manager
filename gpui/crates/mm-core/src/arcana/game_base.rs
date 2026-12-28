//! A persona's or an arcana's base made from the user's own game files.
//!
//! A base (arcana_bases.rs) puts the persona at the plain hero's paths: Valve's persona model
//! under the hero's model path with its morph texture beside it, an empty model at each of the
//! hero's stock wearables, and the persona's particles under the plain ones they replace. Taken
//! apart, the bases once rebuilt by hand were Valve's persona model compiled again with three
//! names changed: its own, and the folder its morph texture sits in, which is named after the
//! model. Its meshes, bones, sequences and materials are Valve's, in Valve's order. So the same
//! base is made here with no compiler: the compiled model is read out of pak01, every path it
//! names under its own name is moved to the plain one (in RERL, ids with them, and in every KV3
//! block), and the files that moved are copied to their new names.
//!
//! It is made at each build from the user's own pak01: nothing of Valve's is shipped or kept, and
//! a patch that changes the persona changes the base with it. A recompile through Workshop Tools
//! (tools/resource_compiler.rs) is not needed for this and would lose things: ModelDoc reorders
//! the bones, regenerates the morphs and showed a mesh Valve keeps hidden (LOD mask 0).

use crate::arcana_notes::ArcanaBase;
use crate::i18n::t;
use crate::item_builder_assets::{
    of_another_hero,
    compiled_asset_path, hero_model_bytes, hero_model_path, normalize_asset_path, unit_models,
};
use crate::item_builder_slots::is_persona_slot;
use crate::item_visuals::{item_visuals, AssetModifier};
use crate::loadout_pedestal::EMPTY_MODEL;
use crate::model_sequences::numbered_as;
use crate::model_skin::with_skin;
use crate::recolor::{covers, recolor_one, recolor_paths, recolor_set, Rgb};
use crate::schema::{items_of, SchemaItem};
use crate::vpk::{entry_at, Entry};

/// `path` with its start `from` (a path with no extension) put as `to`, when it starts there:
/// the name itself with any extension, or anything in the folder of that name.
pub fn moved_to(path: &str, from: &str, to: &str) -> Option<String> {
    let rest = path.get(from.len()..)?;
    let at = path.get(..from.len())?;
    (at.eq_ignore_ascii_case(from) && (rest.is_empty() || rest.starts_with('/') || rest.starts_with('.')))
        .then(|| format!("{to}{rest}"))
}

fn without_extension(p: &str) -> &str {
    match p.rfind('.') {
        Some(i) if !p[i..].contains('/') => &p[..i],
        _ => p,
    }
}

/// Whether a modifier is worn in `style`: one that names no style is worn in every one.
fn in_style(of: &Option<String>, style: u64) -> bool {
    of.as_deref().is_none_or(|s| s.is_empty() || s.parse::<u64>().ok() == Some(style))
}

/// The plain model of a unit of npc_units.txt: its own, or the one every unit named after it
/// shares (Pugna's ward is one unit; Lich's spire is one).
fn unit_model(read: &dyn Fn(&str) -> Option<Vec<u8>>, unit: &str) -> Option<String> {
    let units = unit_models(&read("scripts/npc/npc_units.txt")?);
    let unit = unit.to_lowercase();
    let named: Vec<&String> = match units.get(&unit) {
        Some(m) => m.iter().collect(),
        None => units.iter().filter(|(n, _)| n.starts_with(&unit)).filter_map(|(_, m)| m.as_ref()).collect(),
    };
    let mut models: Vec<String> =
        named.into_iter().filter(|m| !m.is_empty()).map(|m| normalize_asset_path(m)).collect();
    models.dedup();
    (models.len() == 1).then(|| models.remove(0))
}

/// The modifier of type `ty` on the hero (with `of_hero` false, also one that names nothing), the
/// one the style names before one worn in every style.
fn styled_modifier<'a>(mods: &[&'a AssetModifier], ty: &str, hero: &str, of_hero: bool) -> Option<&'a AssetModifier> {
    let all = || {
        mods.iter()
            .copied()
            .filter(|m| m.ty == ty && (m.asset.eq_ignore_ascii_case(hero) || !of_hero && m.asset.is_empty()))
    };
    all().find(|m| m.style.as_deref().is_some_and(|s| !s.is_empty())).or_else(|| all().next())
}

/// An item's slot as the game reads it: one that names none is the weapon.
fn slot_of(slot: &str) -> &str {
    if slot.is_empty() {
        "weapon"
    } else {
        slot
    }
}

/// The models of the hero's stock items in `slot`.
fn stock_models(text: &[u8], items: &[SchemaItem], hero: &str, slot: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    for item in items {
        if item.prefab != "default_item" || item.model.is_empty() || slot_of(&item.slot) != slot {
            continue;
        }
        if crate::item_builder_slots::item_heroes(text, item.start)
            .map_err(|e| e.to_string())?
            .iter()
            .any(|h| h == hero)
        {
            out.push(normalize_asset_path(&item.model));
        }
    }
    Ok(out)
}

type Put<'a> = dyn FnMut(String, Vec<u8>) + 'a;

/// A compiled model `from` put at `to` the way the game would read it there: its own name and the
/// folder named after it moved in every block, and the files it names in that folder (its morph
/// textures) copied to the new one as they are. `activities`: what the hero's body is made to play;
/// `skin`: the material set it is worn in; `scale`: how much bigger it is made (body_scale);
/// `unit`: whether the server animates it, by the numbers of the plain model at `to`.
#[allow(clippy::too_many_arguments)]
fn moved_model(
    read: &dyn Fn(&str) -> Option<Vec<u8>>,
    from: &str,
    to: &str,
    activities: &[String],
    skin: usize,
    scale: f64,
    unit: bool,
    put: &mut Put,
) -> Result<(), String> {
    let data = read(&compiled_asset_path(from)).ok_or_else(|| t("Не найден {0}", &[serde_json::json!(from)]))?;
    let data = if activities.is_empty() { data } else { hero_model_bytes(data, activities) };
    let data = if skin == 0 { data } else { with_skin(&data, skin).unwrap_or(data) };
    let data = if scale == 1.0 { data } else { crate::model_scale::scale_model(&data, scale)? };
    let plain = if unit { read(&compiled_asset_path(to)) } else { None };
    let data = plain.and_then(|p| numbered_as(&data, &p)).unwrap_or(data);
    let (a, b) = (without_extension(from).to_string(), without_extension(to).to_string());
    let rename = |s: &str| moved_to(s, &a, &b);
    let moved = crate::resource::renamed(&data, &rename);
    for name in crate::resource::references(&data).unwrap_or_default() {
        let Some(next) = rename(&name) else { continue };
        if name.eq_ignore_ascii_case(from) || next.eq_ignore_ascii_case(&name) {
            continue;
        }
        if let Some(file) = read(&compiled_asset_path(&name)) {
            put(compiled_asset_path(&next), file);
        }
    }
    put(compiled_asset_path(to), moved);
    Ok(())
}

/// How much bigger a persona's body is made than Valve's model: its size in a match (its
/// `hero_scale`) over the plain hero's (the script's ModelScale). A match is played by the server,
/// and it knows the plain hero alone: the young Invoker stands at Invoker's 0.74 there, not his own
/// 1, unless his body is 1.351 times bigger. The table's `hero_scale` would then make him that much
/// bigger again where the client plays him (the hero screen, Try out, bots), so the build leaves it
/// out (item_builder::without_file_swaps), and persona_scales makes his items as big as his body.
fn body_scale(read: &dyn Fn(&str) -> Option<Vec<u8>>, hero: &str, size: Option<&AssetModifier>) -> f64 {
    let Some(own) = size.and_then(|m| m.modifier.trim().parse::<f64>().ok()).filter(|s| *s > 0.0) else {
        return 1.0;
    };
    let plain = read(&format!("scripts/npc/heroes/{hero}.txt"))
        .map(|s| crate::hero_showcase::model_scale(&s))
        .filter(|s| *s > 0.0)
        .unwrap_or(1.0);
    let scale = own / plain;
    // within a hundredth is Valve's own size
    if (scale - 1.0).abs() > 0.01 {
        scale
    } else {
        1.0
    }
}

/// The files of a base the table marks `game`, made from pak01 for the style its row names (the
/// first when it names none). `text`: items_game; `read`: a file of pak01 by its path. An error
/// says what of the game was not found.
pub fn game_base_entries(
    base: &ArcanaBase,
    text: &[u8],
    read: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> Result<Vec<Entry>, String> {
    let hero = format!("npc_dota_hero_{}", base.hero);
    let style = base.styles.as_ref().and_then(|s| s.first().copied()).unwrap_or(0);
    let visuals = item_visuals(text, &base.item)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| t("Нет предмета {0} в таблице игры", &[serde_json::json!(base.item)]))?;
    let mods: Vec<&AssetModifier> = visuals.modifiers.iter().filter(|m| in_style(&m.style, style)).collect();
    // what the style names outranks what is worn in every style
    let styled = |ty: &str, of_hero: bool| styled_modifier(&mods, ty, &hero, of_hero);
    let plain = normalize_asset_path(&hero_model_path(read, &hero)?);
    // the material set the hero is worn in (Voth Domosh's skin 1)
    let skin: usize = styled("model_skin", false).and_then(|m| m.modifier.parse().ok()).unwrap_or(0);
    let mut activities: Vec<String> = mods.iter().filter(|m| m.ty == "activity").map(|m| m.modifier.clone()).collect();
    // an arcana that keeps the hero's own body (Voth Domosh) still changes what it plays and wears
    let persona = match styled("entity_model", true) {
        Some(m) => normalize_asset_path(&m.modifier),
        None if base.persona != Some(true) && (skin != 0 || !activities.is_empty()) => plain.clone(),
        None => return Err(t("Персона {0} не меняет модель героя", &[serde_json::json!(base.item)])),
    };
    // Dota's own code tells Razor's arcana how far the target is, and only to the arcana's owner: with
    // neither word he hit without a move. He fights from afar, so that swing is the plain one.
    if persona.eq_ignore_ascii_case("models/items/razor/razor_arcana/razor_arcana.vmdl") {
        activities.push("arcana_ranged".into());
    }
    let mut out: Vec<Entry> = Vec::new();
    // the first file at a path stays: the persona's own models go in before the empty ones
    let mut put = |path: String, data: Vec<u8>| {
        if !out.iter().any(|e| e.path().eq_ignore_ascii_case(&path)) {
            out.push(entry_at(&path, data.into()));
        }
    };

    // the body: Valve's persona model with its own name and its folder moved to the plain hero's,
    // at the size the persona has in a match
    let scale = body_scale(read, &hero, styled("hero_scale", true));
    moved_model(read, &persona, &plain, &activities, skin, scale, true, &mut put)?;

    let items = items_of(text).map_err(|e| e.to_string())?;
    // the stock models in the slots an arcana's set fills: its pieces go there, not the stock
    // model refitted to its body
    let filled: Vec<String> = if base.persona == Some(true) {
        Vec::new()
    } else {
        let slots: Vec<&str> = items.iter().filter(|i| base.parts.contains(&i.id)).map(|i| slot_of(&i.slot)).collect();
        items
            .iter()
            .filter(|i| i.prefab == "default_item" && !i.model.is_empty() && slots.contains(&slot_of(&i.slot)))
            .map(|i| normalize_asset_path(&i.model))
            .collect()
    };

    // a style's own models of the persona's pieces (Lifestealer's _alt arms) where the first style's
    // are, and an arcana's refits of the items worn with it
    for m in mods.iter().filter(|m| m.ty == "model" && !m.asset.is_empty() && !m.modifier.is_empty()) {
        let (from, to) = (normalize_asset_path(&m.modifier), normalize_asset_path(&m.asset));
        if filled.iter().any(|f| f.eq_ignore_ascii_case(&to)) {
            continue;
        }
        if read(&compiled_asset_path(&from)).is_some() {
            moved_model(read, &from, &to, &[], 0, 1.0, false, &mut put)?;
        }
    }

    // an arcana's own pieces as it wears them, where its set puts them (the stock model of their
    // slot) and at their own paths: refitted (Voth Domosh's polearm turned sword) and in the
    // material set the arcana is worn in
    for part in items.iter().filter(|i| base.persona != Some(true) && base.parts.contains(&i.id)) {
        if part.model.is_empty() {
            continue;
        }
        let own = normalize_asset_path(&part.model);
        let refit = mods
            .iter()
            .find(|m| m.ty == "model" && normalize_asset_path(&m.asset).eq_ignore_ascii_case(&own))
            .map(|m| normalize_asset_path(&m.modifier))
            .and_then(|from| read(&compiled_asset_path(&from)));
        let Some(data) = refit.clone().or_else(|| read(&compiled_asset_path(&own))) else { continue };
        // the set the piece's own style names comes before the body's (Razor's whip: 2, the body: 3)
        let named = || -> Result<Option<usize>, crate::kv::KvError> {
            let Some(v) = crate::item_visuals(text, part.start)? else { return Ok(None) };
            let (of_style, _, applied) = crate::item_builder_styles::with_style(&v, style)?;
            if style > 0 && !applied {
                return Ok(None);
            }
            Ok(crate::item_skin::first_style_skin(&of_style)?.and_then(|s| crate::kv::latin1(&s).trim().parse().ok()))
        };
        let worn = match named().map_err(|e| e.to_string())?.unwrap_or(skin) {
            0 => None,
            n => with_skin(&data, n).filter(|w| *w != data),
        };
        // the effects the piece hangs on itself (particle_create): the game puts them on the piece's
        // entity, and at the stock path the entity is the stock item's, whose block has none of
        // them. Voth Domosh's swords are drawn by one (the polearm's ambient, made the swords'),
        // the second sword in the other hand all of it
        let own_fx: Vec<String> = match item_visuals(text, &part.id) {
            Ok(Some(v)) => v
                .modifiers
                .into_iter()
                .filter(|m| m.ty == "particle_create" && !m.modifier.is_empty() && in_style(&m.style, style))
                .map(|m| normalize_asset_path(&m.modifier))
                .collect(),
            _ => Vec::new(),
        };
        if refit.is_none() && worn.is_none() {
            continue;
        }
        let data = worn.clone().unwrap_or(data);
        let refs: Vec<&str> = own_fx.iter().map(String::as_str).collect();
        let data = match refs.is_empty() {
            true => data,
            false => crate::model_particles::with_more_particles(&data, &refs).unwrap_or(data),
        };
        for stock in stock_models(text, &items, &hero, slot_of(&part.slot))? {
            put(compiled_asset_path(&stock), data.clone());
        }
        if worn.is_some() {
            put(compiled_asset_path(&own), data);
        }
    }

    // the persona's units (Pugna's ward) where the plain unit's model is, and the forms it turns
    // into where the plain form's is, from the persona and the items it gives its own slots
    let mut given: Vec<AssetModifier> = Vec::new();
    for item in items.iter().filter(|_| base.persona == Some(true)) {
        if item.prefab != "default_item" || !is_persona_slot(&item.slot) || !item.has_visuals {
            continue;
        }
        let heroes = crate::item_builder_slots::item_heroes(text, item.start).map_err(|e| e.to_string())?;
        if !heroes.contains(&hero) {
            continue;
        }
        if let Ok(Some(v)) = item_visuals(text, &item.id) {
            given.extend(v.modifiers.into_iter().filter(|m| in_style(&m.style, style)));
        }
    }
    let wearer = std::slice::from_ref(&hero);
    let others = |path: &str| of_another_hero(text, wearer, path).map_err(|e| e.to_string());
    for m in mods.iter().copied().chain(given.iter()) {
        // a form the hero turns into (Davion's dragon) where the plain form's model is
        if m.ty == "hero_model_change" && !m.asset.is_empty() && !m.modifier.is_empty() {
            let (from, to) = (normalize_asset_path(&m.modifier), normalize_asset_path(&m.asset));
            if !from.eq_ignore_ascii_case(&to) && !others(&to)? && read(&compiled_asset_path(&from)).is_some() {
                moved_model(read, &from, &to, &[], 0, 1.0, true, &mut put)?;
            }
            continue;
        }
        if m.ty != "entity_model" || m.asset.is_empty() || m.asset.eq_ignore_ascii_case(&hero) || m.modifier.is_empty()
        {
            continue;
        }
        let Some(unit) = unit_model(read, &m.asset) else { continue };
        let from = normalize_asset_path(&m.modifier);
        if !unit.eq_ignore_ascii_case(&from) && !others(&unit)? && read(&compiled_asset_path(&from)).is_some() {
            moved_model(read, &from, &unit, &[], 0, 1.0, true, &mut put)?;
        }
    }

    // the plain hero's wearables drawn as nothing: the persona's body has them on it. An arcana's
    // body does not, and its set's pieces go where the stock ones are, which a base's file would
    // take from them (without_base_files)
    let empty =
        read(&compiled_asset_path(EMPTY_MODEL)).ok_or_else(|| t("Не найден {0}", &[serde_json::json!(EMPTY_MODEL)]))?;
    for item in items.iter().filter(|_| base.persona == Some(true)) {
        if item.prefab != "default_item" || item.model.is_empty() || is_persona_slot(&item.slot) {
            continue;
        }
        let heroes = crate::item_builder_slots::item_heroes(text, item.start).map_err(|e| e.to_string())?;
        let model = normalize_asset_path(&item.model);
        if heroes.contains(&hero) && !model.eq_ignore_ascii_case(&plain) {
            put(compiled_asset_path(&model), empty.clone());
        }
    }

    // the persona's particles under the plain ones they replace; their children keep their paths
    for m in mods.iter().filter(|m| m.ty == "particle") {
        if m.asset.is_empty() || m.modifier.is_empty() || others(&m.asset)? {
            continue;
        }
        if let Some(data) = read(&compiled_asset_path(&m.modifier)) {
            put(compiled_asset_path(&m.asset), data);
        }
    }
    Ok(out)
}

/// A base made from the game's files with the gem colour of its recolour set written in
/// (ArcanaBase::recolor): its own particles and materials, and of the set's other files read from
/// `paths` the arcana's own, the hero's ability effects, the hero's materials and the files beside
/// the base's own particles. Another item's files under the hero's folder are left to that item:
/// some take a gem of their own. A mod's item brings no gem, so with none written in the game draws
/// the arcana in Valve's blue. `color` puts another colour in place of the gem's, once, on the
/// game's own files (a colour written over the gem's would be scaled twice). A file that cannot be
/// recoloured is left as the game's.
pub fn in_gem_color(
    base: &ArcanaBase,
    entries: Vec<Entry>,
    color: Option<Rgb>,
    paths: &dyn Fn() -> Vec<String>,
    read: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> Result<Vec<Entry>, String> {
    let Some(name) = &base.recolor else { return Ok(entries) };
    let set = recolor_set(name).ok_or_else(|| format!("recolor: no set {name}"))?;
    let target = color.unwrap_or(set.gem);
    let mut have = std::collections::HashSet::new();
    let mut out: Vec<Entry> = entries
        .into_iter()
        .map(|e| {
            let p = e.path();
            have.insert(p.to_lowercase());
            match recolor_one(set, &p, &e.data, target, true) {
                Some(Ok((file, n))) if n.changed > 0 => entry_at(&p, file.into()),
                _ => e,
            }
        })
        .collect();
    let beside: Vec<String> = have
        .iter()
        .filter(|p| p.starts_with("particles/") && p.ends_with(".vpcf_c"))
        .filter_map(|p| p.rsplit_once('/').map(|(dir, _)| format!("{dir}/")))
        .collect();
    let under = |p: &str, dirs: &[String]| dirs.iter().any(|d| p.starts_with(d.as_str()));
    let wanted = |p: &str| {
        under(p, &set.own)
            || under(p, &set.abilities)
            || under(p, &beside)
            || (p.ends_with(".vmat_c") && p.starts_with("materials/models/heroes/"))
    };
    let all = paths();
    let rest = all.iter().map(String::as_str).filter(|p| wanted(p) && !have.contains(&p.to_lowercase()));
    let colored = recolor_paths(rest, read, name, target, true)?;
    out.extend(colored.files.into_iter().map(|(p, f)| entry_at(&p, f.into())));
    Ok(out)
}

/// Another item's files on a hero whose base brings a gem (`in_gem_color`): the game gives the gem's
/// colour to the materials and effects of everything the hero wears, so they take it too. `assets`
/// are the pick's, made of the game's files; the materials its models name and the effects its own
/// start go in too, with the colour whole. An item with a gem of its own keeps to that.
pub fn pick_in_gem_color(
    base: &ArcanaBase,
    assets: Vec<Entry>,
    color: Option<Rgb>,
    read: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> Vec<Entry> {
    let Some(set) = base.recolor.as_ref().and_then(|name| recolor_set(name)) else { return assets };
    let target = color.unwrap_or(set.gem);
    let gems: Vec<_> = crate::data::recolor_sets().iter().map(|(_, s)| s).filter(|s| s.bake).collect();
    let painted = |p: &str, file: &[u8]| -> Option<Vec<u8>> {
        if gems.iter().any(|s| covers(s, p)) {
            return None;
        }
        recolor_one(set, p, file, target, true)?.ok().filter(|(_, n)| n.changed > 0).map(|(made, _)| made)
    };
    let mut named = std::collections::BTreeSet::new();
    for e in assets.iter().filter(|e| e.ext == "vmdl_c") {
        let names = crate::resource::references(&e.data).unwrap_or_default();
        named.extend(names.iter().filter(|n| n.starts_with("materials/models/items/")).map(|n| compiled_asset_path(n)));
    }
    let mut out: Vec<Entry> = Vec::with_capacity(assets.len());
    for e in assets {
        let p = e.path();
        named.remove(&p.to_lowercase());
        out.push(painted(&p.to_lowercase(), &e.data).map_or(e, |made| entry_at(&p, made.into())));
    }
    out.extend(named.iter().filter_map(|p| Some(entry_at(p, painted(p, &read(p)?)?.into()))));
    // the effects those start: a blade's own names the beam, the embers and the rest
    let children = |file: &[u8]| -> Vec<String> {
        let names = crate::resource::references(file).unwrap_or_default();
        names.iter().filter(|n| n.ends_with(".vpcf")).map(|n| compiled_asset_path(n)).filter(|p| covers(set, p)).collect()
    };
    let effects = out.iter().filter(|e| e.ext == "vpcf_c");
    let mut queue: Vec<String> = effects.clone().flat_map(|e| children(&e.data)).collect();
    let mut seen: std::collections::HashSet<String> = effects.map(|e| e.path().to_lowercase()).collect();
    while let Some(p) = queue.pop() {
        if !seen.insert(p.clone()) {
            continue;
        }
        let Some(file) = read(&p) else { continue };
        queue.extend(children(&file));
        if let Some(made) = painted(&p, &file) {
            out.push(entry_at(&p, made.into()));
        }
    }
    out
}

/// The base of this id made from a pak01 on its own, its gem colour (or `color`) written in: for
/// the arcana window and `mm-cli game-base`, which have no table build around them.
pub fn game_base_from(index: &crate::vpk::Index, id: &str, color: Option<Rgb>) -> Result<Vec<Entry>, String> {
    let base = crate::data::arcana_bases()
        .iter()
        .find(|b| b.id == id && b.game == Some(true))
        .ok_or_else(|| format!("game-base: no base {id} made from the game's files"))?;
    let read = |p: &str| index.read(p).ok().flatten();
    let text = read("scripts/items/items_game.txt").ok_or("game-base: no items_game.txt in the pak")?;
    let entries = game_base_entries(base, &text, &read)?;
    in_gem_color(base, entries, color, &|| index.paths().map(String::from).collect(), &read)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The young Invoker's body is made as big as he is in a match (1) over Invoker's 0.74, which
    /// a match plays it at; a persona as big as its hero is left at Valve's size.
    #[test]
    fn a_persona_body_is_made_as_big_as_it_stands_in_a_match() {
        let size = |s: &str| AssetModifier {
            ty: "hero_scale".into(),
            asset: "npc_dota_hero_invoker".into(),
            modifier: s.into(),
            style: None,
        };
        let read = |p: &str| {
            (p == "scripts/npc/heroes/npc_dota_hero_invoker.txt").then(|| {
                b"\"npc_dota_hero_invoker\" { \"ModelScale\"\t\t\"0.740000\" \"LoadoutScale\" \"0.74\" }".to_vec()
            })
        };
        let s = body_scale(&read, "npc_dota_hero_invoker", Some(&size("1")));
        assert!((s - 1.0 / 0.74).abs() < 1e-9, "{s}");
        assert_eq!(body_scale(&read, "npc_dota_hero_invoker", Some(&size("0.745"))), 1.0);
        assert_eq!(body_scale(&read, "npc_dota_hero_invoker", None), 1.0);
    }
    #[test]
    fn moves_the_name_and_its_folder_only() {
        let (from, to) = ("models/items/a/persona_base", "models/heroes/a/a");
        assert_eq!(moved_to("models/items/a/persona_base.vmdl", from, to).as_deref(), Some("models/heroes/a/a.vmdl"));
        assert_eq!(
            moved_to("Models/Items/A/Persona_Base/x_vmorf.vtex", from, to).as_deref(),
            Some("models/heroes/a/a/x_vmorf.vtex")
        );
        // a sibling whose name only starts the same is another file
        assert_eq!(moved_to("models/items/a/persona_base_death.vmdl", from, to), None);
        assert_eq!(moved_to("materials/models/items/a/persona_base.vmat", from, to), None);
        assert_eq!(moved_to("models", from, to), None);
    }

    const ITEMS: &str = r#""items_game"
{
    "items"
    {
        "1"
        {
            "name" "Plain head"
            "prefab" "default_item"
            "item_slot" "head"
            "model_player" "models/heroes/a/a_head.vmdl"
            "used_by_heroes" { "npc_dota_hero_a" "1" }
        }
        "2"
        {
            "name" "Plain persona slot"
            "prefab" "default_item"
            "item_slot" "persona_selector"
            "model_player" "models/heroes/a/persona_stub.vmdl"
            "used_by_heroes" { "npc_dota_hero_a" "1" }
        }
        "3"
        {
            "name" "Another hero's head"
            "prefab" "default_item"
            "item_slot" "head"
            "model_player" "models/heroes/b/b_head.vmdl"
            "used_by_heroes" { "npc_dota_hero_b" "1" }
        }
        "100"
        {
            "name" "Persona"
            "prefab" "wearable"
            "item_slot" "persona_selector"
            "used_by_heroes" { "npc_dota_hero_a" "1" }
            "visuals"
            {
                "asset_modifier0" { "type" "entity_model" "asset" "npc_dota_hero_a" "modifier" "models/items/a/persona/persona.vmdl" }
                "asset_modifier1" { "type" "particle" "asset" "particles/a/plain.vpcf" "modifier" "particles/a/persona.vpcf" }
                "asset_modifier2" { "type" "entity_model" "asset" "npc_dota_hero_a" "modifier" "models/items/a/persona/persona_alt.vmdl" "style" "1" }
                "asset_modifier3" { "type" "model" "asset" "models/items/a/persona/arms.vmdl" "modifier" "models/items/a/persona/arms_alt.vmdl" "style" "1" }
            }
        }
        "200"
        {
            "name" "Arcana"
            "prefab" "wearable"
            "item_slot" "hero_base"
            "used_by_heroes" { "npc_dota_hero_a" "1" }
            "visuals"
            {
                "asset_modifier0" { "type" "entity_model" "asset" "npc_dota_hero_a" "modifier" "models/items/a/persona/persona.vmdl" }
                "asset_modifier1" { "type" "model" "asset" "models/heroes/a/a_head.vmdl" "modifier" "models/items/a/arcana/head_refit.vmdl" }
            }
        }
        "202"
        {
            "name" "Arcana with the plain body"
            "prefab" "wearable"
            "item_slot" "hero_base"
            "used_by_heroes" { "npc_dota_hero_a" "1" }
            "visuals"
            {
                "asset_modifier0" { "type" "activity" "asset" "ALL" "modifier" "wield" }
                "asset_modifier1" { "type" "model" "asset" "models/items/a/arcana/sword.vmdl" "modifier" "models/items/a/arcana/sword_refit.vmdl" }
            }
        }
        "203"
        {
            "name" "Arcana's sword, in the slot an item with none is in"
            "prefab" "wearable"
            "model_player" "models/items/a/arcana/sword.vmdl"
            "used_by_heroes" { "npc_dota_hero_a" "1" }
        }
        "4"
        {
            "name" "Plain weapon"
            "prefab" "default_item"
            "item_slot" "weapon"
            "model_player" "models/heroes/a/a_weapon.vmdl"
            "used_by_heroes" { "npc_dota_hero_a" "1" }
        }
        "201"
        {
            "name" "Arcana's head"
            "prefab" "wearable"
            "item_slot" "head"
            "model_player" "models/items/a/arcana/head.vmdl"
            "used_by_heroes" { "npc_dota_hero_a" "1" }
        }
        "101"
        {
            "name" "Persona ward"
            "prefab" "default_item"
            "item_slot" "ability3_persona_1"
            "used_by_heroes" { "npc_dota_hero_a" "1" }
            "visuals"
            {
                "asset_modifier0" { "type" "entity_model" "asset" "npc_dota_a_ward" "modifier" "models/items/a/persona/ward.vmdl" }
            }
        }
        "102"
        {
            "name" "Persona dragon form"
            "prefab" "default_item"
            "item_slot" "shapeshift_persona_1"
            "used_by_heroes" { "npc_dota_hero_a" "1" }
            "visuals"
            {
                "asset_modifier0" { "type" "hero_model_change" "asset" "models/heroes/a/a_dragon.vmdl" "modifier" "models/items/a/persona/dragon.vmdl" }
            }
        }
    }
}
"#;

    fn base() -> ArcanaBase {
        ArcanaBase {
            id: "persona_a".into(),
            hero: "a".into(),
            item: "100".into(),
            styles: None,
            requires: None,
            parts: vec!["100".into()],
            persona: Some(true),
            game: Some(true),
            recolor: None,
        }
    }

    /// A compiled model that names nothing but itself.
    fn named(name: &str) -> Vec<u8> {
        let rerl = [8u32.to_le_bytes(), 0u32.to_le_bytes()].concat();
        crate::resource::made(&[("RERL", rerl), ("DATA", crate::resource::made_kv3(&[("m_name", name)]))])
    }

    fn m_name(data: &[u8]) -> Option<String> {
        let kv = crate::kv3::read(crate::resource::data_block(data).unwrap()).unwrap();
        kv.root.get("m_name").and_then(|n| n.as_str()).map(str::to_string)
    }

    fn pak() -> std::collections::HashMap<String, Vec<u8>> {
        let rerl = {
            let mut b = 8u32.to_le_bytes().to_vec();
            b.extend_from_slice(&0u32.to_le_bytes());
            b
        };
        let body = crate::resource::made(&[
            ("RERL", rerl),
            ("DATA", crate::resource::made_kv3(&[("m_name", "models/items/a/persona/persona.vmdl")])),
        ]);
        let body =
            crate::resource::set_references(&body, &["models/items/a/persona/persona/m_vmorf.vtex".into()]).unwrap();
        [
            (
                "scripts/npc/heroes/npc_dota_hero_a.txt",
                b"\"npc_dota_hero_a\"
{
	\"Model\" \"models/heroes/a/a.vmdl\"
}
"
                .to_vec(),
            ),
            (
                "scripts/npc/npc_units.txt",
                b"\"DOTAUnits\"
{
	\"npc_dota_a_ward_1\" { \"Model\" \"models/heroes/a/a_ward.vmdl\" }
	\"npc_dota_a_ward_2\" { \"Model\" \"models/heroes/a/a_ward.vmdl\" }
}
"
                .to_vec(),
            ),
            ("models/items/a/persona/persona.vmdl_c", body),
            ("models/items/a/persona/persona_alt.vmdl_c", named("models/items/a/persona/persona_alt.vmdl")),
            ("models/items/a/persona/arms_alt.vmdl_c", named("models/items/a/persona/arms_alt.vmdl")),
            ("models/items/a/persona/ward.vmdl_c", named("models/items/a/persona/ward.vmdl")),
            ("models/items/a/persona/dragon.vmdl_c", named("models/items/a/persona/dragon.vmdl")),
            ("models/items/a/arcana/head_refit.vmdl_c", named("models/items/a/arcana/head_refit.vmdl")),
            ("models/items/a/arcana/sword_refit.vmdl_c", named("models/items/a/arcana/sword_refit.vmdl")),
            ("models/heroes/a/a.vmdl_c", named("models/heroes/a/a.vmdl")),
            ("models/items/a/persona/persona/m_vmorf.vtex_c", b"morph".to_vec()),
            ("models/development/invisiblebox.vmdl_c", b"empty".to_vec()),
            ("particles/a/persona.vpcf_c", b"fx".to_vec()),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect()
    }

    #[test]
    fn a_persona_made_from_the_game_puts_its_body_at_the_heros_paths() {
        let pak = pak();
        let read = |p: &str| pak.get(p).cloned();
        let out = game_base_entries(&base(), ITEMS.as_bytes(), &read).unwrap();
        let mut paths: Vec<String> = out.iter().map(|e| e.path()).collect();
        paths.sort();
        assert_eq!(
            paths,
            [
                "models/heroes/a/a.vmdl_c",
                "models/heroes/a/a/m_vmorf.vtex_c",
                "models/heroes/a/a_dragon.vmdl_c",
                "models/heroes/a/a_head.vmdl_c",
                "models/heroes/a/a_ward.vmdl_c",
                "models/heroes/a/a_weapon.vmdl_c",
                "particles/a/plain.vpcf_c",
            ],
            "the stock persona slot, another hero's wearable and the other style are left alone"
        );
        let get = |p: &str| out.iter().find(|e| e.path() == p).unwrap().data.to_vec();
        let body = get("models/heroes/a/a.vmdl_c");
        assert_eq!(crate::resource::references(&body).unwrap(), ["models/heroes/a/a/m_vmorf.vtex"]);
        let kv = crate::kv3::read(crate::resource::data_block(&body).unwrap()).unwrap();
        assert_eq!(kv.root.get("m_name").and_then(|n| n.as_str()), Some("models/heroes/a/a.vmdl"));
        assert_eq!(get("models/heroes/a/a/m_vmorf.vtex_c"), b"morph");
        assert_eq!(get("models/heroes/a/a_head.vmdl_c"), b"empty");
        assert_eq!(get("particles/a/plain.vpcf_c"), b"fx");
    }

    #[test]
    fn an_arcana_with_no_body_of_its_own_keeps_the_plain_one_and_refits_its_parts_where_the_stock_ones_are() {
        let pak = pak();
        let read = |p: &str| pak.get(p).cloned();
        let row = ArcanaBase {
            id: "arcana_b".into(),
            item: "202".into(),
            parts: vec!["202".into(), "203".into()],
            persona: None,
            ..base()
        };
        let out = game_base_entries(&row, ITEMS.as_bytes(), &read).unwrap();
        let at = |p: &str| out.iter().find(|e| e.path() == p).map(|e| m_name(&e.data));
        // the plain body, played as the arcana plays it
        assert_eq!(at("models/heroes/a/a.vmdl_c"), Some(Some("models/heroes/a/a.vmdl".into())));
        // the sword has no slot, so it is a weapon: its refit goes where the plain weapon is
        assert_eq!(at("models/heroes/a/a_weapon.vmdl_c"), Some(Some("models/items/a/arcana/sword_refit.vmdl".into())));
        // the head is the plain one, the arcana's set has none
        assert_eq!(at("models/heroes/a/a_head.vmdl_c"), None);
        // a persona has its own body or none
        let persona = ArcanaBase { persona: Some(true), ..row };
        assert!(game_base_entries(&persona, ITEMS.as_bytes(), &read).is_err());
    }

    #[test]
    fn an_arcana_leaves_the_stock_wearables_to_its_set() {
        let pak = pak();
        let read = |p: &str| pak.get(p).cloned();
        let arcana = |parts: &[&str]| ArcanaBase {
            id: "arcana_a".into(),
            item: "200".into(),
            parts: parts.iter().map(|p| p.to_string()).collect(),
            persona: None,
            ..base()
        };
        let paths = |b: &ArcanaBase| {
            let mut p: Vec<String> =
                game_base_entries(b, ITEMS.as_bytes(), &read).unwrap().iter().map(|e| e.path()).collect();
            p.sort();
            p
        };
        // the set's head goes where the stock head is, so the base leaves that path to it, and
        // the persona's ward and dragon are not the arcana's
        assert_eq!(paths(&arcana(&["200", "201"])), ["models/heroes/a/a.vmdl_c", "models/heroes/a/a/m_vmorf.vtex_c"]);
        // with no head in the set the stock head is worn, refitted to the arcana's body
        let out = game_base_entries(&arcana(&["200"]), ITEMS.as_bytes(), &read).unwrap();
        let head = out.iter().find(|e| e.path() == "models/heroes/a/a_head.vmdl_c").unwrap();
        assert_eq!(m_name(&head.data).as_deref(), Some("models/heroes/a/a_head.vmdl"));
    }

    #[test]
    fn the_persona_ward_is_drawn_where_the_plain_ward_is() {
        let pak = pak();
        let read = |p: &str| pak.get(p).cloned();
        let out = game_base_entries(&base(), ITEMS.as_bytes(), &read).unwrap();
        let ward = out.iter().find(|e| e.path() == "models/heroes/a/a_ward.vmdl_c").unwrap();
        assert_eq!(m_name(&ward.data).as_deref(), Some("models/heroes/a/a_ward.vmdl"));
    }

    #[test]
    fn the_persona_dragon_is_drawn_where_the_plain_dragon_is() {
        let pak = pak();
        let read = |p: &str| pak.get(p).cloned();
        let out = game_base_entries(&base(), ITEMS.as_bytes(), &read).unwrap();
        let dragon = out.iter().find(|e| e.path() == "models/heroes/a/a_dragon.vmdl_c").unwrap();
        assert_eq!(m_name(&dragon.data).as_deref(), Some("models/heroes/a/a_dragon.vmdl"));
    }

    #[test]
    fn a_style_gets_its_own_body_and_pieces() {
        let pak = pak();
        let read = |p: &str| pak.get(p).cloned();
        let alt = ArcanaBase { styles: Some(vec![1]), ..base() };
        let out = game_base_entries(&alt, ITEMS.as_bytes(), &read).unwrap();
        let get = |p: &str| out.iter().find(|e| e.path() == p).map(|e| e.data.to_vec());
        assert_eq!(m_name(&get("models/heroes/a/a.vmdl_c").unwrap()).as_deref(), Some("models/heroes/a/a.vmdl"));
        assert!(
            crate::resource::references(&get("models/heroes/a/a.vmdl_c").unwrap()).unwrap().is_empty(),
            "style 1 moves persona_alt, which names no morph texture"
        );
        let arms = get("models/items/a/persona/arms.vmdl_c").expect("the style's arms where the first style's are");
        assert_eq!(m_name(&arms).as_deref(), Some("models/items/a/persona/arms.vmdl"));
        assert!(get("models/heroes/a/a/m_vmorf.vtex_c").is_none(), "the first style's morph texture stays out");
    }

    #[test]
    fn a_base_says_what_of_the_game_it_did_not_find() {
        let mut pak = pak();
        pak.remove("models/items/a/persona/persona.vmdl_c");
        let read = |p: &str| pak.get(p).cloned();
        let e = game_base_entries(&base(), ITEMS.as_bytes(), &read).unwrap_err();
        assert!(e.contains("models/items/a/persona/persona.vmdl"), "{e}");
        let missing = ArcanaBase { item: "999".into(), ..base() };
        assert!(game_base_entries(&missing, ITEMS.as_bytes(), &read).unwrap_err().contains("999"));
    }

    /// MM_PAK01: the game's pak01_dir.vpk. Every base the table makes from the game is made, and a
    /// persona's hero gets the persona slot in the builder. Run after a patch.
    #[test]
    #[ignore]
    fn every_game_base_is_made_from_the_real_game() {
        let ix = crate::vpk::Index::open(std::path::Path::new(&std::env::var("MM_PAK01").unwrap())).unwrap();
        let read = |p: &str| ix.read(p).ok().flatten().map(|b| b.to_vec());
        let text = read("scripts/items/items_game.txt").unwrap();
        let slots = crate::item_builder_slots::persona_slots(&text).unwrap();
        for base in crate::data::arcana_bases().iter().filter(|b| b.game == Some(true)) {
            let out = game_base_entries(base, &text, &read).unwrap_or_else(|e| panic!("{}: {e}", base.id));
            let body = format!("{}_c", hero_model_path(&read, &format!("npc_dota_hero_{}", base.hero)).unwrap());
            assert!(out.iter().any(|e| e.path() == normalize_asset_path(&body)), "{}: no body", base.id);
            assert!(
                base.persona != Some(true)
                    || slots.iter().any(|s| s.persona.as_ref().is_some_and(|p| p.hero == base.hero && !p.part)
                        && s.options.iter().any(|o| o.id == base.item)),
                "{}: no persona slot with item {}",
                base.id,
                base.item
            );
        }
        // Rising Gale (#1202): in a lobby the stock slots can be the only models drawn, so a model with
        // no mesh at one of them would leave Windranger bald there
        let wind: Vec<_> = crate::data::arcana_bases().iter().filter(|b| b.item == "13806").collect();
        assert_eq!(wind.len(), 2);
        let items = items_of(&text).unwrap();
        for base in wind {
            let out = game_base_entries(base, &text, &read).unwrap();
            for e in out.iter().filter(|e| e.ext == "vmdl_c" && e.folder == "models/heroes/windrunner") {
                let meshes = crate::resource::blocks(&e.data).unwrap().iter().filter(|b| b.name == "MDAT" && b.size > 0).count();
                assert!(meshes > 0, "{}: {} has no mesh", base.id, e.path());
            }
            // each of the three is the base's, or the stock model of a slot one of the set's parts fills
            let filled: Vec<String> = items
                .iter()
                .filter(|i| base.parts.contains(&i.id))
                .flat_map(|i| stock_models(&text, &items, "npc_dota_hero_windrunner", slot_of(&i.slot)).unwrap())
                .map(|m| compiled_asset_path(&m))
                .collect();
            for slot in ["head", "cape", "shoulderpads"] {
                let stock = format!("models/heroes/windrunner/windrunner_{slot}.vmdl_c");
                let own = out.iter().any(|e| e.path() == stock);
                assert!(own || filled.contains(&stock), "{}: nothing is put at {stock}", base.id);
            }
        }
        // Terrorblade's red goes on his arcana's files, not on another of his items
        let tb = crate::data::arcana_bases().iter().find(|b| b.id == "fractal_horns_of_inner_abysm").unwrap();
        let paths = || ix.paths().map(String::from).collect();
        let red = in_gem_color(tb, game_base_entries(tb, &text, &read).unwrap(), None, &paths, &read).unwrap();
        assert!(red.iter().any(|e| e.path().contains("terrorblade_horns_arcana/")));
        assert!(!red.iter().any(|e| e.path().contains("back_ti8") || e.path().contains("corrupted_blades")));
        // another item's own files take it as that item goes on: Rictus Ripper's blades stayed blue
        let at = "models/items/terrorblade/dreadhunt_weapon/dreadhunt_weapon.vmdl_c";
        let blades = vec![entry_at("models/heroes/terrorblade/weapon.vmdl_c", read(at).unwrap().into())];
        let pink = pick_in_gem_color(tb, blades, Some([255.0, 40.0, 160.0]), &read);
        let vmat = "materials/models/items/terrorblade/dreadhunt_weapon/dreadhunt_weapon.vmat_c";
        assert!(pink.iter().any(|e| e.path() == vmat && e.data[..] != read(vmat).unwrap()[..]));
        let started = "particles/units/heroes/hero_terrorblade/terrorblade_ambient_sword_blade.vpcf_c";
        let blade = read("particles/econ/items/terrorblade/dreadhunt/dreadhunt_weapon_ambient_r.vpcf_c").unwrap();
        let pink = pick_in_gem_color(tb, vec![entry_at(started, blade.into())], Some([255.0, 40.0, 160.0]), &read);
        assert!(pink.iter().any(|e| e.path().ends_with("dreadhunt/dreadhunt_weapon_ambient_beam.vpcf_c")), "{}", pink.len());
        // and the wings with a gem of their own do not
        let own = "particles/econ/items/terrorblade/terrorblade_back_ti8/terrorblade_back_ambient_ti8_core.vpcf_c";
        let wings = pick_in_gem_color(tb, vec![entry_at(own, read(own).unwrap().into())], Some([255.0, 40.0, 160.0]), &read);
        assert_eq!(wings[0].data[..], read(own).unwrap()[..]);
    }

    #[test]
    fn the_extension_only_comes_off_the_file() {
        assert_eq!(without_extension("models/heroes/a/a.vmdl"), "models/heroes/a/a");
        assert_eq!(without_extension("models/he.roes/a/a"), "models/he.roes/a/a");
    }

    /// On the game's own files (MM_TEST_PAK01): Voth Domosh puts its swords at Legion Commander's
    /// stock weapon, and they carry the effect that draws their blades, the second sword with it.
    #[test]
    fn voth_domosh_swords_carry_their_blades() {
        let Ok(pak) = std::env::var("MM_TEST_PAK01") else { return };
        let ix = crate::vpk::Index::open(std::path::Path::new(&pak)).unwrap();
        let base = crate::data::arcana_bases().iter().find(|b| b.hero == "legion_commander" && b.game == Some(true));
        let Some(base) = base else { return };
        let read = |p: &str| ix.read(p).ok().flatten();
        let text = read("scripts/items/items_game.txt").unwrap();
        let out = game_base_entries(base, &text, &read).unwrap();
        let at = "models/heroes/legion_commander/legion_commander_weapon.vmdl_c";
        let weapon = out.iter().find(|e| e.path().eq_ignore_ascii_case(at)).expect("the swords at the stock weapon");
        let fx: Vec<String> =
            crate::model_particles::model_particle_entries(Some(&weapon.data)).into_iter().map(|l| l.path).collect();
        assert!(fx.iter().any(|p| p.contains("legion_arcana_polearm_ambient")), "{fx:?}");
    }

    /// On the game's own files (MM_TEST_PAK01). Reported 2026-12-26: Razor in his arcana dealt damage and
    /// did not swing.
    #[test]
    fn razor_swings_in_his_arcana() {
        let Ok(pak) = std::env::var("MM_TEST_PAK01") else { return };
        let ix = crate::vpk::Index::open(std::path::Path::new(&pak)).unwrap();
        let read = |p: &str| ix.read(p).ok().flatten();
        let text = read("scripts/items/items_game.txt").unwrap();
        for base in crate::data::arcana_bases().iter().filter(|b| b.hero == "razor" && b.game == Some(true)) {
            let out = game_base_entries(base, &text, &read).unwrap();
            let body = out.iter().find(|e| e.path().eq_ignore_ascii_case("models/heroes/razor/razor.vmdl_c")).unwrap();
            let kv = crate::kv3::read(crate::resource::data(&body.data, "ASEQ", 0).unwrap()).unwrap();
            let plain = kv.root.get("m_localS1SeqDescArray").unwrap().items().iter().any(|s| {
                let acts = s.get("m_activityArray").map(|a| a.items()).unwrap_or_default();
                let acts: Vec<&str> = acts.iter().filter_map(|a| a.get("m_name").and_then(|n| n.as_str())).collect();
                acts == ["ACT_DOTA_ATTACK"]
            });
            assert!(plain, "{}", base.id);
        }
    }

    /// On the game's own files (MM_TEST_PAK01). Reported 2026-12-27: Razor in his arcana slid in a frozen
    /// pose on Valve's servers. The server sends the place of the plain hero's sequence among the
    /// described ones, so at each place every body plays what the plain hero plays there.
    #[test]
    fn a_body_from_the_game_moves_by_the_servers_numbers() {
        let Ok(pak) = std::env::var("MM_TEST_PAK01") else { return };
        let ix = crate::vpk::Index::open(std::path::Path::new(&pak)).unwrap();
        let read = |p: &str| ix.read(p).ok().flatten();
        let text = read("scripts/items/items_game.txt").unwrap();
        // each described sequence: its activity, and the clips it plays
        let played = |model: &[u8]| -> Vec<(Option<String>, String)> {
            let kv = crate::kv3::read(crate::resource::data(model, "ASEQ", 0).unwrap()).unwrap();
            let descs = kv.root.get("m_localS1SeqDescArray").map(|a| a.items()).unwrap_or_default();
            descs
                .iter()
                .map(|s| {
                    let acts = s.get("m_activityArray").map(|a| a.items()).unwrap_or_default();
                    let mut acts = acts.iter().filter_map(|a| a.get("m_name").and_then(|n| n.as_str()));
                    let refs = s.get("m_fetch").and_then(|f| f.get("m_localReferenceArray")).map(|r| r.items());
                    let refs: Vec<_> = refs.unwrap_or_default().iter().map(|n| kv.number_of(n)).collect();
                    (acts.find(|a| a.starts_with("ACT_")).map(String::from), format!("{refs:?}"))
                })
                .collect()
        };
        let (mut looked, mut wrong) = (0, Vec::new());
        for base in crate::data::arcana_bases().iter().filter(|b| b.game == Some(true)) {
            let at = compiled_asset_path(&hero_model_path(&read, &format!("npc_dota_hero_{}", base.hero)).unwrap());
            let out = game_base_entries(base, &text, &read).unwrap();
            let body = out.iter().find(|e| e.path().eq_ignore_ascii_case(&at)).unwrap();
            let (theirs, ours) = (played(&read(&at).unwrap()), played(&body.data));
            // an effigy is not the hero, and a taunt takes an item of its own
            let in_match = |p: &Option<String>| p.as_ref().is_some_and(|a| !a.ends_with("_STATUE") && a != "ACT_DOTA_TAUNT");
            for (i, (act, _)) in theirs.iter().enumerate().filter(|(_, p)| in_match(&p.0)) {
                // as_model shows the arcana's motion in the plain one too, and leaves the activity to the
                // arcana's (Legion Commander's two swords)
                let shown = ours[i].0.is_none() && ours.iter().any(|(a, clips)| a == act && *clips == ours[i].1);
                let common = act.as_ref().map(|a| a.trim_end_matches("_RARE"));
                if ours[i].0.as_deref() != common && ours[i].0 != *act && !shown {
                    wrong.push(format!("{} at {i}: {:?}, not {act:?}", base.id, ours[i].0));
                }
            }
            looked += 1;
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
        assert!(looked > 30, "{looked}");
    }
}
