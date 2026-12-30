//! What the hero preview dresses the hero in, read off items_game:
//! each item's model and the body it swaps in, its material set, second models and body groups,
//! the effects a style swaps, the stock head, and a persona's slots.

use std::sync::{Arc, Mutex, OnceLock};

use indexmap::IndexMap;
use regex::Regex;
use serde_json::{json, Value};

use crate::i18n::{lang, Lang};
use crate::item_builder_assets::{normalize_asset_path, AssetCopy};
use crate::kv::{block_bounds, each_child};

type R<T> = Result<T, String>;

fn latin1(b: &[u8]) -> String {
    b.iter().map(|&c| c as char).collect()
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn field_of(text: &[u8], start: usize, key: &str) -> R<Option<String>> {
    Ok(crate::schema::item_fields(text, start).map_err(err)?.into_iter().find(|(k, _)| k == key).map(|(_, v)| v))
}

fn model_player(text: &[u8], item_id: &str) -> R<Option<String>> {
    match crate::schema::find_item(text, item_id, None).map_err(err)? {
        Some((start, _)) => Ok(field_of(text, start, "model_player")?.filter(|m| !m.is_empty())),
        None => Ok(None),
    }
}

/// The model an item puts on in the style picked, and the body it swaps the hero for. The build
/// copies the item's model over the stock one (`stock`); its other copies are particles and other
/// units' models, which the hero does not wear.
/// `target`: the same-slot wearable the pick is written over, when not the hero's default.
pub fn item_model(
    text: &[u8],
    item_id: &str,
    key: Option<&str>,
    hero: &str,
    stock: Option<&str>,
    target: Option<&str>,
) -> R<Value> {
    let ids: Vec<String> = key.unwrap_or("").split(',').map(String::from).collect();
    let target = target.filter(|t| !t.is_empty());
    if let Ok(patch) = crate::item_builder::item_effect_patch(text, item_id, &ids, target, None, None) {
        let copies = &patch.assets.asset_copies;
        let mut replacements: IndexMap<String, String> = IndexMap::new();
        for c in copies {
            if let AssetCopy::Unit { from, to, .. } | AssetCopy::Path { from, to, .. } = c {
                if to.to_lowercase().ends_with(".vpcf") {
                    replacements.insert(to.to_lowercase(), from.to_lowercase());
                }
            }
        }
        let body = copies.iter().find_map(|c| match c {
            AssetCopy::Hero { from, hero: h, .. } if h == hero => Some(from.clone()),
            _ => None,
        });
        let own = stock.filter(|s| !s.is_empty()).and_then(|s| {
            copies.iter().find_map(|c| match c {
                AssetCopy::Unit { from, to, .. } | AssetCopy::Path { from, to, .. }
                    if normalize_asset_path(to) == normalize_asset_path(s) =>
                {
                    Some(from.clone())
                }
                _ => None,
            })
        });
        // emptied in place of another item than the stock one, the slot is as empty
        let nothing = crate::loadout_pedestal::EMPTY_MODEL;
        let own = own.or_else(|| {
            let gone = copies.iter().any(|c| matches!(c, AssetCopy::Path { from, .. } if from == nothing));
            gone.then(|| nothing.to_string())
        });
        // an arcana that is the whole hero puts on nothing besides its body
        let model = match own.filter(|o| !o.is_empty()) {
            Some(o) => Some(o),
            None => model_player(text, item_id)?,
        };
        return Ok(
            json!({ "model": model, "body": body, "block": latin1(&patch.block), "added": patch.added, "replacements": replacements }),
        );
    }
    // an item the table has lost: its block's own model, if any
    Ok(json!({ "model": model_player(text, item_id)?, "body": Value::Null }))
}

/// Io in one of the shapes that are a body of their own.
pub(crate) fn io_body(model: &str) -> bool {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?i)/(?:io_ti7|io_calavera|dark_carnival_io)\.vmdl$").unwrap())
        .is_match(&normalize_asset_path(model))
}

/// The base style picked by name, not left to the default.
pub(crate) fn explicit_base(key: &str) -> bool {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?:^|,)style-0(?:,|$)").unwrap()).is_match(key)
}

/// The modifiers of a visuals block: each asset_modifier's scalar fields, keys in lower case.
pub fn modifiers(visuals: &[u8]) -> R<Vec<IndexMap<String, String>>> {
    let mut out = Vec::new();
    let mut failed = None;
    each_child(visuals, block_bounds(visuals, 0).map_err(err)?, |m| {
        let key = latin1(m.key).to_lowercase();
        let named = key.strip_prefix("asset_modifier").is_some_and(|r| r.bytes().all(|c| c.is_ascii_digit()));
        let Some(body) = m.body.filter(|_| named) else { return true };
        let mut fields = IndexMap::new();
        if let Err(e) = each_child(visuals, body, |f| {
            if let Some(v) = f.value {
                fields.insert(latin1(f.key).to_lowercase(), latin1(v));
            }
            true
        }) {
            failed = Some(e);
            return false;
        }
        out.push(fields);
        true
    })
    .map_err(err)?;
    match failed {
        Some(e) => Err(err(e)),
        None => Ok(out),
    }
}

/// A material group addressed to the hero's body, even on a wearable. An item that wears the hero's
/// model in place of one of its own (Pudge's arcana) sets that model's with a model_skin naming no asset.
pub fn body_skin_for(visuals: &[u8], hero: &str, model: &str, implicit_body: bool) -> R<Option<f64>> {
    let implicit_body = implicit_body || entity_model(&latin1(visuals), hero, 0).is_some();
    let mut skin = None;
    for f in modifiers(visuals)? {
        let target = normalize_asset_path(f.get("asset").map_or("", String::as_str));
        let target = target.strip_suffix("_c").unwrap_or(&target);
        let Some(value) = f.get("skin") else { continue };
        let aimed = target == hero
            || target == format!("npc_dota_hero_{hero}")
            || target == model
            || (target.is_empty() && implicit_body);
        if f.get("type").is_some_and(|t| t.to_lowercase() == "model_skin")
            && f.get("style").map_or("0", String::as_str) == "0"
            && aimed
            && !value.is_empty()
            && value.bytes().all(|c| c.is_ascii_digit())
        {
            skin = Some(crate::js::to_number(&json!(value)));
        }
    }
    Ok(skin)
}

fn modifier_blocks(block: &str) -> Vec<String> {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r#"(?i)"asset_modifier[0-9]*"\s*\{([^{}]*)\}"#).expect("a valid pattern"))
        .captures_iter(block)
        .map(|c| c[1].to_string())
        .collect()
}

/// `"k"\s+"([^"]*)"`, the first in the body.
fn field(body: &str, k: &str) -> Option<String> {
    let re = Regex::new(&format!(r#"(?i)"{}"\s+"([^"]*)""#, regex::escape(k))).ok()?;
    re.captures(body).map(|c| c[1].to_string())
}

/// The body an item's "entity_model" modifier puts the hero in: a persona's, which the item's own
/// copies leave out because a persona goes on through its base. `form` is the one shown of a hero
/// with several, whose items name theirs: "npc_dota_hero_tiny_variant_2".
pub fn entity_model(block: &str, hero: &str, form: u64) -> Option<String> {
    let grown = format!("{hero}_variant_{form}");
    modifier_blocks(block).into_iter().find_map(|m| {
        let modifier = field(&m, "modifier").unwrap_or_default();
        (field(&m, "type").is_some_and(|t| t.to_lowercase() == "entity_model")
            && field(&m, "style").as_deref().unwrap_or("0") == "0"
            && field(&m, "asset").is_some_and(|a| a == hero || a == grown)
            && modifier.to_lowercase().ends_with(".vmdl"))
        .then_some(modifier)
    })
}

/// Whether an item is the body of another form of the hero than the one shown.
pub fn other_form(block: &str, hero: &str, form: u64) -> bool {
    let any = format!("{hero}_variant_");
    let forms: Vec<String> = modifier_blocks(block)
        .iter()
        .filter(|m| field(m, "type").is_some_and(|t| t.eq_ignore_ascii_case("entity_model")))
        .filter_map(|m| field(m, "asset")?.strip_prefix(&any).map(String::from))
        .collect();
    !forms.is_empty() && !forms.contains(&form.to_string())
}

/// The other forms of the hero that an item's visuals dress: Lycan's wolf, Undying's golem.
pub fn dressed_forms(visuals: &[u8]) -> Result<Vec<String>, String> {
    let of_form = |m: &IndexMap<String, String>| m.get("type").is_some_and(|t| t.eq_ignore_ascii_case("hero_model_change"));
    Ok(modifiers(visuals)?.iter().filter(|m| of_form(m)).filter_map(|m| m.get("asset").cloned()).collect())
}

/// What an item wears besides its model, in the first style: second models, the body groups it sets,
/// its arcana level, and the hero's size on the loadout ("hero_scale", by unit): the game reads a
/// modifier's `LoadoutScale` there, else its `ModelScale` (client.dll 0x181d819d1), as it does a
/// hero's script, so Vengeful Spirit in her arcana stands at 0.9, not her own 0.98.
pub fn worn_extras(visuals: &str) -> Value {
    let (mut models, mut groups, mut arcana) = (Vec::new(), Vec::new(), 0.0f64);
    let mut scales = serde_json::Map::new();
    for m in modifier_blocks(visuals) {
        let style = field(&m, "style").filter(|s| !s.is_empty()).map_or(0.0, |s| crate::js::to_number(&json!(s)));
        if style != 0.0 {
            continue;
        }
        let ty = field(&m, "type").map(|t| t.to_lowercase());
        let asset = field(&m, "asset").filter(|a| !a.is_empty());
        if let (Some("additional_wearable"), Some(a)) = (ty.as_deref(), &asset) {
            models.push(normalize_asset_path(a));
        }
        if ty.as_deref() == Some("arcana_level") {
            let level = field(&m, "level").map_or(f64::NAN, |v| crate::js::to_number(&json!(v)));
            arcana = if level > arcana { level } else { arcana };
        }
        if let (Some("hero_scale"), Some(a)) = (ty.as_deref(), &asset) {
            let size = |k: &str| field(&m, k).map(|v| crate::js::to_number(&json!(v))).filter(|x| *x > 0.0);
            if let Some(s) = size("LoadoutScale").or_else(|| size("ModelScale")) {
                scales.insert(a.to_lowercase(), crate::js::json_number(s));
            }
        }
        let modifier = field(&m, "modifier").filter(|x| !x.is_empty());
        if let (Some("bodygroup_visibility"), Some(a), Some(md)) = (ty.as_deref(), &asset, modifier) {
            let value = field(&m, "value").map_or(f64::NAN, |v| crate::js::to_number(&json!(v)));
            let value = if value.is_nan() || value == 0.0 { 0.0 } else { value };
            groups.push(json!({ "model": normalize_asset_path(a), "group": md.to_lowercase(), "value": crate::js::json_number(value) }));
        }
    }
    json!({ "models": models, "groups": groups, "arcana": crate::js::json_number(arcana), "scales": scales })
}

/// The groups a wearable is drawn with: the game sets every wearable's "arcana" group to the hero's
/// arcana level (the worn style's `arcana_level`, 0 without one) before its own.
pub fn wearable_groups(own: Option<&IndexMap<String, f64>>, arcana: f64) -> IndexMap<String, f64> {
    let mut groups = IndexMap::from([("arcana".to_string(), arcana)]);
    groups.extend(own.into_iter().flatten().map(|(k, v)| (k.clone(), *v)));
    groups
}

fn item_text(text: &[u8], id: &str) -> R<Value> {
    Ok(match crate::schema::find_item(text, id, None).map_err(err)? {
        Some((start, end)) => json!({ "id": id, "start": start, "end": end, "text": latin1(&text[start..end]) }),
        None => Value::Null,
    })
}

/// The separately authored crown that goes with Great Sage's Reckoning.
pub fn monkey_king_crown(text: &[u8], hero: &str, equipped: &[Value]) -> R<Value> {
    let id_of = |r: &Value| r.get("itemId").map_or("undefined".to_string(), crate::js::string);
    if hero != "npc_dota_hero_monkey_king" || !equipped.iter().any(|r| id_of(r) == "9050") {
        return Ok(Value::Null);
    }
    item_text(text, "34183")
}

/// The selected style's effect swaps, even when they change another model's ambient.
pub fn preview_particle_replacements(visuals: &[u8], include_snapshots: bool) -> R<IndexMap<String, String>> {
    let mut out = IndexMap::new();
    for f in modifiers(visuals)? {
        let ty = f.get("type").map_or("", String::as_str);
        if f.get("style").map_or("0", String::as_str) != "0" {
            continue;
        }
        let suffix = if ty == "particle_snapshot" && include_snapshots {
            Some(".vsnap")
        } else if ty == "particle" || ty == "particle_combined" {
            Some(".vpcf")
        } else {
            None
        };
        let strip = |k: &str| {
            let n = normalize_asset_path(f.get(k).map_or("", String::as_str));
            n.strip_suffix("_c").map(String::from).unwrap_or(n)
        };
        let (from, to) = (strip("asset"), strip("modifier"));
        if let Some(sfx) = suffix {
            if from.ends_with(sfx) && to.ends_with(sfx) {
                out.insert(from, to);
            }
        }
    }
    Ok(out)
}

/// The control point values an item's visuals give a system (`particle_control_point`): its path,
/// the point's number, and what the point is set to (a colour, a scale, an offset).
pub fn preview_control_points(visuals: &[u8]) -> R<Vec<(String, i64, [f64; 3])>> {
    let mut out = Vec::new();
    for f in modifiers(visuals)? {
        if f.get("type").map_or("", String::as_str) != "particle_control_point"
            || f.get("style").map_or("0", String::as_str) != "0"
        {
            continue;
        }
        let asset = normalize_asset_path(f.get("asset").map_or("", String::as_str));
        let asset = asset.strip_suffix("_c").map(String::from).unwrap_or(asset).to_lowercase();
        let Some(index) = f.get("control_point_number").and_then(|n| n.trim().parse::<i64>().ok()) else { continue };
        let mut at = [0.0; 3];
        for (i, v) in f.get("cp_position").map_or("", String::as_str).split_whitespace().take(3).enumerate() {
            at[i] = v.parse().unwrap_or(0.0);
        }
        if asset.ends_with(".vpcf") {
            out.push((asset, index, at));
        }
    }
    Ok(out)
}

/// Terrorblade's blade swaps for the preview: the visuals' own, with `existing` over them.
pub fn preview_blade_replacements(
    existing: Option<&IndexMap<String, String>>,
    visuals: Option<&[u8]>,
) -> R<Option<IndexMap<String, String>>> {
    let Some(v) = visuals.filter(|v| !v.is_empty()) else { return Ok(existing.cloned()) };
    let mut out = preview_particle_replacements(v, true)?;
    for (k, x) in existing.into_iter().flatten() {
        out.insert(k.clone(), x.clone());
    }
    Ok(Some(out))
}

/// A reader of the game's particles through the swaps: an economy swap can aim at a nested child
/// as well as the equipped effect's root; `own` is the part's own, over the rest.
pub fn preview_particle_read(
    read: &dyn Fn(&str) -> Option<Vec<u8>>,
    replacements: &IndexMap<String, String>,
    own: Option<&IndexMap<String, String>>,
    suppress_stock_blades: bool,
    file: &str,
) -> Option<Vec<u8>> {
    let key = match file.get(file.len().saturating_sub(2)..) {
        Some(end) if end.eq_ignore_ascii_case("_c") => &file[..file.len() - 2],
        _ => file,
    };
    let selected = own.and_then(|o| o.get(key)).or_else(|| replacements.get(key)).map_or(key, String::as_str);
    if suppress_stock_blades && crate::hero_particle_styles::is_stock_terrorblade_blade(selected) {
        return None;
    }
    if selected == key {
        read(file)
    } else {
        read(&format!("{selected}_c"))
    }
}

/// The slots a hero's script gives him, in lower case.
pub fn hero_slots(script: &[u8]) -> Vec<String> {
    static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let re = RE.get_or_init(|| regex::Regex::new(r#"(?i)"SlotName"\s+"([^"]+)""#).unwrap());
    let script = String::from_utf8_lossy(script);
    re.captures_iter(&script).map(|c| c[1].to_lowercase()).collect()
}

/// A slot the hero had once: the item table still has a stock item for it, and the game puts it on
/// no more. Tiny's head, body and arms are such, now that his models are whole; a mod's model of him
/// would have the old stone showing through it.
pub fn slot_gone(own: &[String], slot: &str) -> bool {
    let name = slot.rsplit(':').next().unwrap_or(slot).to_lowercase();
    let kept = ["persona", "summon", "body_head", "hero_base", "ambient_effects", "ability_effects"];
    !own.is_empty() && !own.contains(&name) && !kept.iter().any(|k| name.contains(k))
}

/// The face out of the hidden body_head slot, apart from a hat or hair.
pub fn preview_stock_head(
    text: &[u8],
    hero: &str,
    body: &str,
    has: &dyn Fn(&str) -> bool,
    hat_equipped: bool,
) -> R<Option<String>> {
    let name = hero.strip_prefix("npc_dota_hero_").unwrap_or(hero);
    let split_head = ["arc_warden", "faceless_void", "invoker", "phantom_lancer", "tinker"].contains(&name);
    if body != format!("models/heroes/{name}/{name}.vmdl") {
        return Ok(None);
    }
    let has_model = |m: &str| has(&format!("{}_c", normalize_asset_path(m)));
    let mut heads = Vec::new();
    for item in crate::schema::items_of(text).map_err(err)?.iter() {
        let low = item.model.to_lowercase();
        if (item.slot == "body_head" || (split_head && item.slot == "head"))
            && (item.baseitem || item.prefab == "default_item")
            && !item.model.is_empty()
            && item.model != body
            && !low.contains("persona")
            && !low.contains("hair")
            && crate::item_builder_slots::item_heroes(text, item.start).map_err(err)?.iter().any(|h| h == hero)
            && has_model(&item.model)
        {
            heads.push(item.clone());
        }
    }
    let head = heads.iter().find(|i| i.slot == "body_head").or(if hat_equipped { None } else { heads.first() });
    if let Some(h) = head {
        return Ok(Some(normalize_asset_path(&h.model)));
    }
    let conventional = format!("models/heroes/{name}/{name}_head.vmdl");
    // a conventional face is safe under hats only for the known independent meshes
    let ok = split_head && (!hat_equipped || name == "invoker" || name == "phantom_lancer") && has_model(&conventional);
    Ok(ok.then_some(conventional))
}

fn slot_text(r: &Value) -> String {
    r.get("slot").map_or("undefined".to_string(), crate::js::string)
}

/// The builder's picks tried on over the installed loadout, without changing either. What is worn in
/// Dota comes here only where nothing tried on goes over it (owner_preview3d.rs).
pub fn preview_equipment(text: &[u8], installed: &[Value], slots: &[Value]) -> R<Vec<Value>> {
    let places = crate::schema::places_of(text).map_err(err)?;
    let mut staged: IndexMap<String, Value> = IndexMap::new();
    for s in slots {
        if let Some(t) = s.get("tryOn").filter(|t| crate::js::truthy(t)) {
            staged.insert(slot_text(s), t.clone());
        }
    }
    let mut out: Vec<Value> = installed.iter().filter(|r| r["inDota"] == true || !staged.contains_key(&slot_text(r))).cloned().collect();
    for (slot, pick) in &staged {
        let id = pick.get("itemId").filter(|i| crate::js::truthy(i)).map(crate::js::string);
        let Some(id) = id else { continue };
        let Some(&(start, _)) = places.get(&id) else { continue };
        let mut row = pick.as_object().cloned().unwrap_or_default();
        row.insert("slot".into(), json!(slot));
        row.insert("name".into(), json!(field_of(text, start, "name")?.unwrap_or_default()));
        out.push(Value::Object(row));
    }
    // an item picked for its pictures alone is not on the hero
    out.retain(|r| {
        let key = r["effectId"].as_str().unwrap_or("");
        !crate::item_builder::pictures_only(&key.split(',').map(String::from).collect::<Vec<_>>())
    });
    Ok(out)
}

/// The hero's own effects; Razor's stock weapon is an effect, so it is there without a wearable.
pub fn preview_hero_particles(
    script: Option<&[u8]>,
    hero: &str,
    stock_weapon: bool,
    has: &dyn Fn(&str) -> bool,
) -> R<Vec<String>> {
    let particles = match script {
        Some(s) => crate::particle_spec::hero_loadout_particles(s).map_err(err)?,
        None => vec![],
    };
    if hero != "npc_dota_hero_razor" || !stock_weapon {
        return Ok(particles);
    }
    let folder = "particles/units/heroes/hero_razor/";
    let weapon = ["razor_whip_ambient", "razor_weapon_ambient", "razor_whip", "razor_weapon", "razor_loadout"]
        .iter()
        .map(|n| format!("{folder}{n}.vpcf"))
        .find(|p| has(&format!("{p}_c")));
    let Some(w) = weapon else { return Ok(particles) };
    // a Set keeps the first of each
    let mut seen = std::collections::HashSet::new();
    let mut out: Vec<String> = particles.into_iter().chain([w]).collect();
    out.retain(|p| seen.insert(p.clone()));
    Ok(out)
}

/// The Crest's glow, which some builds ship apart from the wearable's effect list.
pub fn preview_crest_particles<'a>(
    roots: &[String],
    model: &str,
    item_id: &str,
    paths: impl IntoIterator<Item = &'a str>,
) -> Vec<String> {
    if item_id != "6646" || !model.to_lowercase().contains("razor_helmet_blade") {
        return roots.to_vec();
    }
    let folder = "particles/econ/items/razor/razor_punctured_crest/";
    if roots.iter().any(|r| r.starts_with(folder) && r.to_lowercase().contains("ambient")) {
        return roots.to_vec();
    }
    for p in paths {
        let l = p.to_lowercase();
        let name = l.rsplit('/').next().unwrap_or("");
        if p.starts_with(folder)
            && l.ends_with("_ambient.vpcf_c")
            && name.len() > "_ambient.vpcf_c".len()
            && !l.contains("gold")
        {
            let mut out = roots.to_vec();
            out.push(p[..p.len() - 2].to_string());
            return out;
        }
    }
    roots.to_vec()
}

/// A slot of plain items, and the stock item in it.
struct Stock {
    slot: String,
    item: String,
    heroes: Vec<String>,
}

/// Every hero's stock slots, kept while the table is the same. They go by their names, so in each
/// language by its own.
fn stock_of(text: &[u8]) -> R<Arc<Vec<Stock>>> {
    static SLOTS: [crate::memo::Slot<Vec<Stock>>; Lang::ALL.len()] = [const { Mutex::new(None) }; Lang::ALL.len()];
    crate::memo::per_text(&SLOTS[lang() as usize], text, |text| {
        let all = crate::item_builder_slots::stock_item_slots(text).map_err(err)?;
        let plain = all.into_iter().filter(|s| s.persona.is_none() && s.ability_fx.is_none());
        Ok(plain.map(|s| Stock { slot: s.slot, item: s.target_id, heroes: s.hero_ids }).collect())
    })
}

/// The asked slots, and the hero's stock slots the window leaves out. The item builder lists only
/// the slots with something to pick, and the game still wears the stock item in the others:
/// Terrorblade's Ambient Effects, which has no paid alternative, burn at his feet on the hero page.
pub fn with_stock_slots(text: &[u8], hero: &str, slots: &[Value]) -> R<Vec<Value>> {
    let short = hero.strip_prefix("npc_dota_hero_").unwrap_or(hero);
    let asked: std::collections::HashSet<&str> =
        slots.iter().filter_map(|s| s.get("slot").and_then(Value::as_str)).collect();
    let mut out = slots.to_vec();
    for s in stock_of(text)?.iter() {
        // a slot asked for without its stock item still has one
        let unsaid = |o: &&mut Value| o["slot"] == s.slot.as_str() && o.get("stock").is_none() && o.is_object();
        if let Some(o) = out.iter_mut().find(unsaid) {
            o["stock"] = json!(s.item);
        }
        if s.heroes.iter().any(|h| h == short) && !asked.contains(s.slot.as_str()) {
            out.push(json!({ "slot": s.slot, "stock": s.item }));
        }
    }
    Ok(out)
}

/// The slots the preview dresses, with a persona's counted: a persona on is worn with its own
/// items alone, so the plain slots go and each of its own is there; one off takes its own slots
/// with it.
pub fn persona_preview_slots(text: &[u8], hero: &str, slots: &[Value], equipped: &[Value]) -> R<Vec<Value>> {
    let layouts = crate::item_builder_slots::persona_layouts(text).map_err(err)?;
    let layout = layouts.get(hero.strip_prefix("npc_dota_hero_").unwrap_or(hero));
    let slot_of = |s: &Value| s.get("slot").map(crate::js::string).unwrap_or_default();
    let selector = slots.iter().position(|s| crate::item_builder_personas::is_selector_slot(&slot_of(s)));
    let (Some(layout), Some(sel)) = (layout, selector) else { return Ok(slots.to_vec()) };
    let sel_slot = slot_of(&slots[sel]);
    let at = sel_slot.rfind(':').map_or("", |i| &sel_slot[..=i]).to_string();
    let part = |slot: &str| layout.parts.iter().any(|p| slot == format!("{at}{}", p.slot));
    let id_of = |r: &Value| r.get("itemId").map_or("undefined".to_string(), crate::js::string);
    let on = equipped.iter().any(|r| slot_text(r) == sel_slot && layout.personas.iter().any(|p| p.id == id_of(r)));
    if !on {
        return Ok(slots.iter().filter(|s| !part(&slot_of(s))).cloned().collect());
    }
    let mut kept: Vec<Value> =
        slots.iter().enumerate().filter(|(i, s)| *i == sel || part(&slot_of(s))).map(|(_, s)| s.clone()).collect();
    for p in &layout.parts {
        let want = format!("{at}{}", p.slot);
        if !kept.iter().any(|s| slot_of(s) == want) {
            kept.push(json!({ "slot": want, "stock": p.host.id }));
        }
    }
    Ok(kept)
}

#[cfg(test)]
mod stock_slot_tests {
    use super::*;

    /// Terrorblade with a stock head (a paid one to pick instead) and stock ambient effects (none).
    const TABLE: &[u8] = br#""items_game"
{
    "items"
    {
        "478" { "name" "TB Head" "prefab" "default_item" "item_slot" "head" "model_player" "models/tb/head.vmdl" "used_by_heroes" { "npc_dota_hero_terrorblade" "1" } }
        "540" { "name" "TB Ambient Effects" "prefab" "default_item" "item_slot" "ambient_effects" "used_by_heroes" { "npc_dota_hero_terrorblade" "1" } }
        "900" { "name" "Paid Head" "prefab" "wearable" "item_slot" "head" "model_player" "models/tb/paid.vmdl" "used_by_heroes" { "npc_dota_hero_terrorblade" "1" } }
    }
}"#;

    #[test]
    fn a_slot_the_hero_has_no_more_is_left_empty() {
        let own = hero_slots(br#""ItemSlots" { "0" { "SlotName" "weapon" } "1" { "SlotName"	"Shoulder" } }"#);
        assert_eq!(own, ["weapon", "shoulder"]);
        let gone = |slot| slot_gone(&own, slot);
        assert!(gone("item:tiny:head") && gone("item:tiny:arms"));
        assert!(!gone("item:tiny:weapon") && !gone("item:tiny:shoulder"));
        assert!(!gone("item:tiny:head_persona_1") && !gone("item:tiny:hero_base") && !gone("item:tiny:summon"));
        assert!(!slot_gone(&[], "item:tiny:head"), "a script that cannot be read takes nothing off");
    }

    #[test]
    fn a_stock_slot_with_nothing_to_pick_is_still_worn() {
        let asked = vec![json!({ "slot": "item:terrorblade:head", "stock": "478" })];
        let slots = with_stock_slots(TABLE, "npc_dota_hero_terrorblade", &asked).unwrap();
        assert_eq!(slots[0], asked[0]);
        assert_eq!(slots[1..], [json!({ "slot": "item:terrorblade:ambient_effects", "stock": "540" })]);
        assert_eq!(with_stock_slots(TABLE, "npc_dota_hero_axe", &asked).unwrap(), asked);
    }

    #[test]
    fn a_model_skin_without_an_asset_dresses_the_model_an_item_swaps_in() {
        let pudge = "npc_dota_hero_pudge";
        let skin = r#""asset_modifier" { "type" "model_skin" "style" "0" "skin" "1" }"#;
        let swap = r#""asset_modifier" { "type" "entity_model" "asset" "npc_dota_hero_pudge" "modifier" "models/arcana.vmdl" }"#;
        let (swapped, alone) = (format!(r#""visuals" {{ {swap} {skin} }}"#), format!(r#""visuals" {{ {skin} }}"#));
        assert_eq!(body_skin_for(swapped.as_bytes(), pudge, "models/arcana.vmdl", false).unwrap(), Some(1.0));
        assert_eq!(body_skin_for(alone.as_bytes(), pudge, "models/heroes/pudge/pudge.vmdl", false).unwrap(), None);
    }

    /// The game sets a wearable's "arcana" group to the hero's arcana level, which the worn style's
    /// `arcana_level` gives (Vengeful Spirit's wings, Monkey King's crowns); an item's own groups go over it.
    #[test]
    fn a_wearable_wears_the_arcana_level_of_the_worn_style() {
        let level = r#""asset_modifier" { "type" "arcana_level" "level" "2" "style" "0" }"#;
        assert_eq!(worn_extras(level)["arcana"], json!(2));
        assert_eq!(worn_extras("")["arcana"], json!(0));
        let own = IndexMap::from([("arcana".to_string(), 3.0), ("head".to_string(), 1.0)]);
        assert_eq!(wearable_groups(None, 2.0), IndexMap::from([("arcana".to_string(), 2.0)]));
        assert_eq!(wearable_groups(Some(&own), 2.0), own);
    }

    /// An item's "hero_scale" sizes its hero on the loadout: its LoadoutScale, else its ModelScale.
    #[test]
    fn a_worn_hero_scale_sizes_the_hero_on_the_loadout() {
        let venge = r#""asset_modifier" { "type" "hero_scale" "asset" "npc_dota_hero_vengefulspirit" "LoadoutScale" "0.900000" }"#;
        assert_eq!(worn_extras(venge)["scales"], json!({ "npc_dota_hero_vengefulspirit": 0.9 }));
        let model = r#""asset_modifier" { "type" "hero_scale" "asset" "npc_dota_hero_tiny" "ModelScale" "1.2" }"#;
        assert_eq!(worn_extras(model)["scales"], json!({ "npc_dota_hero_tiny": 1.2 }));
        assert_eq!(worn_extras("")["scales"], json!({}));
    }

    #[test]
    fn an_items_control_point_values_are_read() {
        let v = r#"{ "asset_modifier1" { "type" "particle_control_point" "asset" "Particles/a/b.vpcf" "control_point_number" "25" "cp_position" "210 122 1.5" }
                     "asset_modifier2" { "type" "particle_control_point" "asset" "particles/a/b.vpcf" "control_point_number" "26" "cp_position" "1 0.9 0.7" "style" "1" } }"#;
        assert_eq!(preview_control_points(v.as_bytes()).unwrap(), vec![("particles/a/b.vpcf".to_string(), 25, [210.0, 122.0, 1.5])]);
    }
}
