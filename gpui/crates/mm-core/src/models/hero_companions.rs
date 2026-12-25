//! A hero's other forms and the creatures he summons, stood beside him on the 3D stage: Lone
//! Druid's Spirit Bear and true form, Dragon Knight's dragon, Lycan's wolves, Brewmaster's spirits.
//!
//! The game names no list of them. What it does name: the unit scripts (npc_units.txt) give each
//! summon its model, and a hero's own script names the models his abilities turn him into. Those
//! that live in the hero's own model folder are his; a persona's folder is another hero's look.
//! A unit that neither moves nor attacks is a prop his ability puts down (Zeus's Nimbus sigil, a
//! ward), not a creature, and does not stand beside him. Each stands in its loadout, or its idle,
//! as the hero does.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::OnceLock;

use indexmap::IndexMap;
use regex::bytes::Regex;
use serde::Serialize;
use serde_json::Value;

use crate::hero_preview::{Game, Plan};
use crate::hero_preview_picks as picks;
use crate::loadout_resources::{loadout_models, Exporter, Wanted};
use crate::model_glb::Clips;
use crate::model_loadout as loadout;

/// How many stand beside the hero: Brewmaster's four spirits fit, a crowd would not.
pub const MOST: usize = 4;

/// The model an item puts on a summon: the unit's model its visuals swap in ("entity_model", how
/// the game dresses the Spirit Bear), else the item's own model.
pub fn summon_model(block: &[u8]) -> Option<String> {
    static ENTITY: OnceLock<Regex> = OnceLock::new();
    static PLAYER: OnceLock<Regex> = OnceLock::new();
    let entity = ENTITY.get_or_init(|| {
        Regex::new(r#"(?is)"type"\s+"entity_model"\s+"asset"\s+"[^"]*"\s+"modifier"\s+"([^"]+\.vmdl)""#).unwrap()
    });
    let player = PLAYER.get_or_init(|| Regex::new(r#"(?i)"model_player"\s+"([^"]+\.vmdl)""#).unwrap());
    entity.captures(block).or_else(|| player.captures(block)).map(|c| norm(&String::from_utf8_lossy(&c[1])))
}

/// What the item builder's summon slot has on: the item tried on, else the one put on (the
/// library's record of that slot); its model, or None for the stock summon.
pub fn summon_pick(text: &[u8], slots: &[serde_json::Value], library: &[serde_json::Value]) -> Option<String> {
    let slot = slots.iter().find(|s| s.get("slot").and_then(|v| v.as_str()).is_some_and(|s| s.ends_with(":summon")))?;
    let name = slot.get("slot").and_then(|v| v.as_str())?;
    let tried = slot.get("tryOn").and_then(|t| t.get("itemId")).and_then(|v| v.as_str()).filter(|s| !s.is_empty());
    let worn = || {
        library
            .iter()
            .find(|r| {
                r.get("slot").and_then(|v| v.as_str()) == Some(name)
                    && r.get("enabled") != Some(&serde_json::Value::Bool(false))
            })
            .and_then(|r| r.get("itemId"))
            .map(crate::js::string)
    };
    let id = tried.map(str::to_string).or_else(worn)?;
    let (start, end) = crate::schema::find_item(text, &id, None).ok()??;
    summon_model(&text[start..end])
}

/// One of them as the window takes it: its model dressed with its materials, and the clip it stands in.
#[derive(Debug, Clone, Serialize)]
pub struct Companion {
    pub model: String,
    pub clip: Option<String>,
    #[serde(skip)]
    pub glb: Vec<u8>,
}

fn norm(p: &str) -> String {
    p.replace('\\', "/").trim().to_lowercase()
}

/// Every model path a script names, in order, each once.
fn models_in(text: &[u8]) -> Vec<String> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r#"(?i)"(models/[A-Za-z0-9_/.\-]+\.vmdl)""#).unwrap());
    let mut out: Vec<String> = Vec::new();
    for c in re.captures_iter(text) {
        let m = norm(&String::from_utf8_lossy(&c[1]));
        if !out.contains(&m) {
            out.push(m);
        }
    }
    out
}

/// The models of the units that neither move nor attack: a sigil, a ward, a totem. Each unit is a
/// block one level inside the file's root block.
fn props_in(text: &[u8]) -> Vec<String> {
    let text = String::from_utf8_lossy(text);
    let mut out = Vec::new();
    let mut depth = 0usize;
    let mut unit = String::new();
    for line in text.lines() {
        let code = line.split("//").next().unwrap_or("");
        if depth >= 2 {
            unit.push_str(code);
            unit.push('\n');
        }
        for ch in code.chars() {
            match ch {
                '{' => depth += 1,
                '}' => {
                    depth = depth.saturating_sub(1);
                    if depth == 1 {
                        if unit.contains("DOTA_UNIT_CAP_NO_ATTACK") && unit.contains("DOTA_UNIT_CAP_MOVE_NONE") {
                            out.extend(models_in(unit.as_bytes()));
                        }
                        unit.clear();
                    }
                }
                _ => {}
            }
        }
    }
    out
}

/// The hero's other forms and summons, by model path: those his script and the unit scripts name
/// in his own model folder, but not his body, not what he wears (`worn`), not a persona's, and
/// only those the game has (`has`, compiled paths). His forms first, then his summons.
/// `summoned`: what the item builder's summon slot puts on (a Spirit Bear set), which stands in
/// for the first of his summons, as the game swaps that unit's model.
pub fn companion_models(
    read: &dyn Fn(&str) -> Option<Vec<u8>>,
    has: &dyn Fn(&str) -> bool,
    hero: &str,
    body: &str,
    worn: &[String],
    summoned: Option<&str>,
) -> Vec<String> {
    let mut list = found(read, has, hero, body, worn);
    if let Some(s) = summoned.filter(|s| !s.is_empty()) {
        match list.iter().position(|(_, unit)| *unit) {
            Some(at) => list[at].0 = norm(s),
            None if list.len() < MOST => list.push((norm(s), true)),
            None => {}
        }
    }
    list.into_iter().map(|(m, _)| m).collect()
}

/// The forms and summons with whether each is a unit of its own (a summon) or a form of his.
fn found(
    read: &dyn Fn(&str) -> Option<Vec<u8>>,
    has: &dyn Fn(&str) -> bool,
    hero: &str,
    body: &str,
    worn: &[String],
) -> Vec<(String, bool)> {
    let full = if hero.starts_with("npc_dota_hero_") { hero.to_string() } else { format!("npc_dota_hero_{hero}") };
    let Ok(own) = crate::item_builder_assets::hero_model_path(read, &full) else { return vec![] };
    let own = norm(&own);
    // a persona's body lives in a hero folder of its own (models/heroes/invoker_kid/): it is another
    // hero's look, and the base hero's forms and summons are not beside it (Invoker Kid has no Forge Spirit)
    let at = if norm(body).starts_with("models/heroes/") { norm(body) } else { own.clone() };
    let Some((folder, _)) = at.rsplit_once('/') else { return vec![] };
    let folder = format!("{folder}/");
    let skip: Vec<String> = worn.iter().map(|w| norm(w)).chain([own.clone(), norm(body)]).collect();
    let script = read(&format!("scripts/npc/heroes/{full}.txt")).unwrap_or_default();
    let units = read("scripts/npc/npc_units.txt").unwrap_or_default();
    let props = props_in(&units);
    let mut out: Vec<(String, bool)> = Vec::new();
    let forms = models_in(&script).into_iter().map(|m| (m, false));
    for (m, unit) in forms.chain(models_in(&units).into_iter().map(|m| (m, true))) {
        if out.len() >= MOST {
            break;
        }
        let ok = m.starts_with(&folder)
            && !m.contains("persona")
            && !skip.contains(&m)
            && !(unit && props.contains(&m))
            && !out.iter().any(|(o, _)| *o == m)
            && has(&format!("{m}_c"));
        if ok {
            out.push((m, unit));
        }
    }
    out
}

/// One who stands next to the hero, for a renderer that reads the game's models itself.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Beside {
    pub model: String,
    pub clip: Option<String>,
    /// An item worn or tried on is nothing but this creature.
    pub picked: bool,
    /// The item's effects on it, and the ones it has in place of the model's own.
    pub fx: Vec<String>,
    pub replacements: IndexMap<String, String>,
    /// The place the game's hero page gives this creature, for the few it shows.
    pub place: Option<Place>,
}

impl Beside {
    /// Whether it is there without being asked for: the game's page shows it, or an item is it.
    pub fn shown(&self) -> bool {
        self.picked || self.place.is_some()
    }
}

/// Where a creature stands on the hero page: units of the game from the hero, Source's angles.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    pub position: [f32; 3],
    pub angles: [f32; 3],
    pub scale: f32,
}

/// A field of three numbers.
fn three(v: Option<&String>) -> Option<[f32; 3]> {
    let n: Vec<f32> = v?.split_whitespace().filter_map(|n| n.parse().ok()).collect();
    <[f32; 3]>::try_from(n).ok()
}

/// Where the hero himself goes when the page shows a creature of his next to him, out of his entry
/// in the portraits file.
pub fn aside(entry: &HashMap<String, String>) -> Option<Place> {
    Some(Place {
        position: three(entry.get("SummonPosition"))?,
        angles: three(entry.get("SummonAngles")).unwrap_or_default(),
        scale: entry.get("SummonScale").and_then(|s| s.parse().ok()).unwrap_or(1.0),
    })
}

/// The creatures the hero page shows and their places ("summons" of the same entry), by the name
/// of the unit.
fn places(entry: &HashMap<String, String>) -> Vec<(String, Place)> {
    let mut out: Vec<_> = entry
        .iter()
        .filter_map(|(k, at)| {
            let unit = k.strip_prefix("summons/")?.strip_suffix("/Position")?;
            let get = |key: &str| entry.get(&format!("summons/{unit}/{key}"));
            let place = Place {
                position: three(Some(at))?,
                angles: three(get("Angles")).unwrap_or_default(),
                scale: get("Scale").and_then(|s| s.parse().ok()).unwrap_or(1.0),
            };
            Some((norm(unit), place))
        })
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

/// What an item makes of one of the hero's forms or creatures.
#[derive(Debug, Clone, PartialEq)]
struct Swap {
    /// The unit's name, or the model of the form.
    of: String,
    to: Beside,
}

/// The creatures and forms the items in `slots` change: "entity_model" names the unit (Warlock's
/// golem, Venomancer's ward), "hero_model_change" the form (Lone Druid's bear, Undying's golem).
fn swaps(text: &[u8], slots: &[Value], library: &[Value], persona: bool) -> Result<Vec<Swap>, String> {
    let name = |s: &Value| s.get("slot").and_then(Value::as_str).map(str::to_string).unwrap_or_default();
    let tried = |slot: &str| slots.iter().any(|s| name(s) == slot && s.get("tryOn").is_some_and(crate::js::truthy));
    let on = |r: &&Value| {
        r.get("categoryId").and_then(Value::as_str) == Some("cosmetic") && r.get("enabled") != Some(&Value::Bool(false))
    };
    let installed: Vec<Value> = library.iter().filter(on).cloned().collect();
    let places = crate::schema::places_of(text).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for worn in picks::preview_equipment(text, &installed, slots)? {
        let slot = name(&worn);
        // a persona has creatures of its own, the hero's are not beside it and the other way round
        let other = slot.contains("_persona_") != persona && !(tried(&slot) && !persona);
        if other || !slots.iter().any(|s| name(s) == slot) {
            continue;
        }
        let Some(&(start, _)) = worn.get("itemId").map(crate::js::string).and_then(|id| places.get(&id)) else { continue };
        // most items have no block of visuals at all
        let visuals = crate::item_builder::item_visuals(text, start).map_err(|e| e.to_string())?;
        let visuals = visuals.filter(|v| !v.is_empty()).unwrap_or_else(|| b"\"visuals\" { }".to_vec());
        let style = worn.get("effectId").and_then(Value::as_str).map_or(0, crate::item_builder_styles::style_of);
        let visuals = crate::item_builder_styles::with_style(&visuals, style).map_err(|e| e.to_string())?.0;
        let fields = crate::schema::item_fields(text, start).map_err(|e| e.to_string())?;
        let own = fields.iter().find(|(k, v)| k == "model_player" && !v.is_empty()).map(|(_, v)| norm(v));
        let summon = slot.rsplit(':').next().is_some_and(|s| s.starts_with("summon"));
        let to = |model: String, fx: Vec<String>| Beside {
            model,
            clip: None,
            picked: summon || own.is_none(),
            fx,
            replacements: picks::preview_particle_replacements(&visuals, false).unwrap_or_default(),
            place: None,
        };
        let fx = crate::particle_spec::item_particles(&visuals);
        let mut some = false;
        for m in picks::modifiers(&visuals)? {
            let of = m.get("asset").map(|a| norm(a)).unwrap_or_default();
            let model = m.get("modifier").map(|a| norm(a)).filter(|m| m.ends_with(".vmdl"));
            let creature = match m.get("type").map(String::as_str) {
                Some("entity_model") => !of.starts_with("npc_dota_hero_"),
                Some("hero_model_change") => true,
                _ => false,
            };
            let plain = m.get("style").is_none_or(|s| s == "0");
            if let Some(model) = model.filter(|_| creature && plain) {
                some = true;
                out.push(Swap { of, to: to(model, if own.is_none() { fx.clone() } else { vec![] }) });
            }
        }
        // a spirit that is the item's own model, whatever unit it is
        if let Some(model) = own.clone().filter(|_| summon && !some) {
            out.push(Swap { of: String::new(), to: to(model, fx) });
        }
    }
    Ok(out)
}

/// What the script of the units says of one.
#[derive(Debug, Clone, Default, PartialEq)]
struct Unit {
    model: String,
    /// The item it always has on, by its number: the flames of Warlock's golem.
    wearable: Option<String>,
    /// Its size on the hero page beside the page's own number: LoadoutScale, else ModelScale.
    scale: Option<f32>,
    loadout_scale: Option<f32>,
}

/// Each unit, by its name.
fn unit_models(units: &[u8]) -> IndexMap<String, Unit> {
    static LINE: OnceLock<Regex> = OnceLock::new();
    let line = LINE.get_or_init(|| Regex::new(r#"^\s*"([^"]+)"(?:\s+"([^"]*)")?"#).unwrap());
    let (mut out, mut depth, mut unit) = (IndexMap::<String, Unit>::new(), 0, String::new());
    for l in units.split(|b| *b == b'\n') {
        let word = |i| line.captures(l).and_then(|c| Some(norm(&String::from_utf8_lossy(c.get(i)?.as_bytes()))));
        match (depth, word(1), word(2)) {
            (1, Some(name), None) => unit = name,
            (2, Some(key), Some(model)) if key == "model" => {
                let own = out.entry(unit.clone()).or_default();
                if own.model.is_empty() {
                    own.model = model;
                }
            }
            (2, Some(key), Some(value)) if ["wearable", "modelscale", "loadoutscale"].contains(&key.as_str()) => {
                let own = out.entry(unit.clone()).or_default();
                match key.as_str() {
                    "wearable" => own.wearable = own.wearable.take().or(Some(value)),
                    "modelscale" => own.scale = own.scale.or(value.parse().ok()),
                    _ => own.loadout_scale = own.loadout_scale.or(value.parse().ok()),
                }
            }
            _ => {}
        }
        let code = l.trim_ascii_start();
        if code.starts_with(b"{") {
            depth += 1;
        } else if code.starts_with(b"}") {
            depth -= 1;
        }
    }
    out
}

/// The creatures in the looks the items give them, those an item was chosen for first.
fn changed(mut list: Vec<(String, bool)>, swaps: Vec<Swap>, units: &IndexMap<String, Unit>) -> Vec<Beside> {
    let mut out: Vec<Beside> = Vec::new();
    for Swap { of, to } in swaps {
        let stock = units.get(&of).map_or(&of, |u| &u.model);
        let at = match of.is_empty() {
            true => list.iter().position(|(_, unit)| *unit),
            false => list.iter().position(|(m, _)| m == stock),
        };
        let stands = at.map(|at| list.remove(at)).is_some() || to.picked;
        if stands && !out.iter().any(|b| b.model == to.model) {
            out.push(to);
        }
    }
    out.extend(list.into_iter().map(|(model, _)| Beside { model, ..Beside::default() }));
    out.sort_by_key(|b| !b.picked);
    out.truncate(MOST);
    out
}

/// The creatures of the hero page in the looks the items give them, taken out of `list` and `swaps`.
fn on_page(
    page: Vec<(String, Place)>,
    list: &mut Vec<(String, bool)>,
    swaps: &mut Vec<Swap>,
    units: &IndexMap<String, Unit>,
    worn: &dyn Fn(&str) -> Vec<String>,
) -> Vec<Beside> {
    let mut out = Vec::new();
    for (name, mut place) in page {
        // "npc_dota_shadow_shaman_ward" is there by its levels alone, "..._ward_1"
        let known = units.get_key_value(&name).or_else(|| units.iter().find(|(k, _)| k.starts_with(&name)));
        let Some((of, unit)) = known.filter(|(_, u)| !u.model.is_empty()) else { continue };
        list.retain(|(m, _)| *m != unit.model);
        place.scale *= unit.loadout_scale.or(unit.scale).unwrap_or(1.0);
        let swap = swaps.iter().position(|s| s.of == *of || s.of == name);
        let own = || Beside {
            model: unit.model.clone(),
            fx: unit.wearable.as_deref().map(worn).unwrap_or_default(),
            ..Beside::default()
        };
        let to = swap.map(|at| swaps.remove(at).to).unwrap_or_else(own);
        // the same look for its other levels
        swaps.retain(|s| s.to.model != to.model);
        out.push(Beside { place: Some(place), ..to });
    }
    out
}

/// All who can stand next to him as `plan` dresses him in `slots`.
pub fn beside(
    text: &[u8],
    game: &Game,
    library: &[Value],
    hero: &str,
    slots: &[Value],
    plan: &Plan,
) -> Result<Vec<Beside>, String> {
    let full = if hero.starts_with("npc_dota_hero_") { hero.to_string() } else { format!("npc_dota_hero_{hero}") };
    let own = norm(&crate::item_builder_assets::hero_model_path(game.read, &full)?);
    let folder = |m: &str| m.rsplit_once('/').map(|(f, _)| f.to_string());
    let persona = plan.body.starts_with("models/heroes/") && folder(&plan.body) != folder(&own);
    let worn: Vec<String> = plan.parts.iter().map(|x| x.model.clone()).collect();
    let mut list = found(game.read, game.has, hero, &plan.body, &worn);
    let units = unit_models(&(game.read)("scripts/npc/npc_units.txt").unwrap_or_default());
    let mut swaps = swaps(text, slots, library, persona)?;
    let portraits = crate::hero_showcase::portraits(game.read, &plan.portrait_keys);
    let entry = portraits.and_then(|p| crate::hero_showcase::showcase_entry(&p, &plan.portrait_keys));
    let known = crate::schema::places_of(text).map_err(|e| e.to_string())?;
    let effects = |id: &str| {
        let visuals = known.get(id).and_then(|&(start, _)| crate::item_builder::item_visuals(text, start).ok()?);
        visuals.map(|v| crate::particle_spec::showcase_particles(&v)).unwrap_or_default()
    };
    let mut all = on_page(places(&entry.unwrap_or_default()), &mut list, &mut swaps, &units, &effects);
    all.extend(changed(list, swaps, &units));
    let file = |m: &str| (game.read)(&format!("{m}_c"));
    Ok(all
        .into_iter()
        .filter_map(|b| {
            let file = file(&b.model)?;
            // the form the hero is in is not next to him
            (b.model != plan.body).then(|| Beside { clip: stance(game.read, Some(&file)), ..b })
        })
        .collect())
}

/// What a companion stands in: its loadout, else its idle.
fn stance(read: &dyn Fn(&str) -> Option<Vec<u8>>, file: Option<&[u8]>) -> Option<String> {
    let seqs = loadout::all_sequences(read, file);
    loadout::loadout_sequence(&seqs, &[]).or_else(|| loadout::idle_sequence(&seqs, &[]))
}

/// Each companion exported with its stance and dressed in its materials, side by side; one that
/// cannot be had is left out.
pub fn companions(
    models: &[String],
    read: &dyn Fn(&str) -> Option<Vec<u8>>,
    glb: &(dyn Exporter + Sync),
) -> Vec<Companion> {
    let clips: Vec<Option<String>> = models.iter().map(|m| stance(read, read(&format!("{m}_c")).as_deref())).collect();
    let files: Vec<Option<PathBuf>> = std::thread::scope(|sc| {
        let jobs: Vec<_> = models
            .iter()
            .zip(&clips)
            .map(|(m, c)| {
                sc.spawn(move || {
                    let list: Vec<String> = c.iter().cloned().collect();
                    glb.glbs(std::slice::from_ref(m), &Clips::Some(list), false).get(m).cloned().flatten()
                })
            })
            .collect();
        jobs.into_iter().map(|j| j.join().ok().flatten()).collect()
    });
    let mut out = Vec::new();
    for ((model, clip), file) in models.iter().zip(clips).zip(files) {
        let Some(file) = file else { continue };
        let wanted = [Wanted { file, model: model.clone(), skin: 0 }];
        let Ok(mut dressed) = loadout_models(&wanted, read, glb, None) else { continue };
        if let Some(Some(bytes)) = dressed.pop() {
            out.push(Companion { model: model.clone(), clip, glb: bytes });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bear_set_names_its_bear_by_the_unit_it_swaps() {
        let block = b"\"visuals\"
{
	\"asset_modifier0\"
	{
		\"type\"		\"entity_model\"
		\"asset\"		\"npc_dota_lone_druid_bear\"
		\"modifier\"		\"models/items/lone_druid/viciouskraitpanda/viciouskrait_panda.vmdl\"
	}
}
";
        assert_eq!(
            summon_model(block).as_deref(),
            Some("models/items/lone_druid/viciouskraitpanda/viciouskrait_panda.vmdl")
        );
        assert_eq!(
            summon_model(b"\"model_player\"	\"models/items/x/y.vmdl\"").as_deref(),
            Some("models/items/x/y.vmdl")
        );
        assert_eq!(summon_model(b"\"item_slot\"	\"summon\""), None);
    }

    fn script(model: &str, more: &str) -> Vec<u8> {
        format!(
            "\"DOTAHeroes\"\n{{\n\t\"npc_dota_hero_lone_druid\"\n\t{{\n\t\t\"Model\"\t\"{model}\"\n{more}\t}}\n}}\n"
        )
        .into_bytes()
    }

    #[test]
    fn the_bear_and_the_true_form_stand_beside_the_druid() {
        let hero = script(
            "models/heroes/lone_druid/lone_druid.vmdl",
            "\t\t\"model\"\t\"models/heroes/lone_druid/true_form.vmdl\"\n\t\t\"x\"\t\"models/heroes/lone_druid/lone_druid.vmdl\"\n",
        );
        let units = b"\"DOTAUnits\"\n{\n\t\"npc_dota_lone_druid_bear1\"\n\t{\n\t\t\"Model\"\t\"models/heroes/lone_druid/spirit_bear.vmdl\"\n\t}\n\t\"npc_dota_lone_druid_bear2\"\n\t{\n\t\t\"Model\"\t\"models/heroes/lone_druid/spirit_bear.vmdl\"\n\t}\n\t\"npc_dota_creep\"\n\t{\n\t\t\"Model\"\t\"models/creeps/lane_creeps/creep_radiant_melee.vmdl\"\n\t}\n\t\"npc_sigil\"\n\t{\n\t\t\"Model\"\t\"models/heroes/lone_druid/sigil.vmdl\"\n\t\t\"AttackCapabilities\"\t\"DOTA_UNIT_CAP_NO_ATTACK\" // a prop\n\t\t\"MovementCapabilities\"\t\"DOTA_UNIT_CAP_MOVE_NONE\"\n\t}\n\t\"npc_persona\"\n\t{\n\t\t\"Model\"\t\"models/heroes/lone_druid/lone_druid_persona.vmdl\"\n\t}\n}\n".to_vec();
        let read = |p: &str| match p {
            "scripts/npc/heroes/npc_dota_hero_lone_druid.txt" => Some(hero.clone()),
            "scripts/npc/npc_units.txt" => Some(units.clone()),
            _ => None,
        };
        let has = |p: &str| p.ends_with(".vmdl_c");
        let body = "models/heroes/lone_druid/lone_druid.vmdl";
        let got = companion_models(&read, &has, "lone_druid", body, &[], None);
        assert_eq!(got, vec!["models/heroes/lone_druid/true_form.vmdl", "models/heroes/lone_druid/spirit_bear.vmdl"]);
        // what the hero wears is not beside him, nor what the game has not got
        let worn = ["models/heroes/lone_druid/true_form.vmdl".to_string()];
        assert_eq!(
            companion_models(&read, &has, "lone_druid", body, &worn, None),
            vec!["models/heroes/lone_druid/spirit_bear.vmdl"]
        );
        assert!(companion_models(&read, &|_| false, "lone_druid", "x", &[], None).is_empty());
        // a persona is another hero's look: none of the druid's own stand beside it
        assert!(
            companion_models(&read, &has, "lone_druid", "models/heroes/lone_druid_kid/kid.vmdl", &[], None).is_empty()
        );
        // a bear set picked stands in for the bear, not for his true form
        let panda = "models/items/lone_druid/bear/spirit_of_calm/spirit_of_calm.vmdl";
        assert_eq!(
            companion_models(&read, &has, "lone_druid", body, &[], Some(panda)),
            vec!["models/heroes/lone_druid/true_form.vmdl", panda]
        );
    }

    fn creature(model: &str, picked: bool) -> Beside {
        Beside { model: model.into(), picked, ..Beside::default() }
    }

    #[test]
    fn a_unit_is_known_by_its_model() {
        let units = b"\"DOTAUnits\"\n{\n\t\"Version\"\t\"1\"\n\t// a golem\n\t\"npc_golem\"\n\t{\n\t\t\"Model\"\t\"models/Golem.vmdl\"\n\t\t\"wearable\"\t\"8362\"\n\t\t\"ModelScale\"\t\"0.8\"\n\t\t\"Wear\"\n\t\t{\n\t\t\t\"Model\"\t\"models/hat.vmdl\"\n\t\t}\n\t}\n}\n";
        let golem = Unit { model: "models/golem.vmdl".into(), wearable: Some("8362".into()), scale: Some(0.8), loadout_scale: None };
        assert_eq!(unit_models(units), IndexMap::from([("npc_golem".into(), golem)]));
    }

    #[test]
    fn a_chosen_creature_takes_the_place_of_its_own_unit_and_comes_first() {
        let units = IndexMap::from([("npc_bear".to_string(), Unit { model: "bear.vmdl".into(), ..Unit::default() })]);
        let list = || vec![("form.vmdl".to_string(), false), ("bear.vmdl".to_string(), true)];
        let swap = |of: &str, to: &str, picked| Swap { of: of.into(), to: creature(to, picked) };
        let got = changed(list(), vec![swap("npc_bear", "panda.vmdl", true)], &units);
        assert_eq!(got, [creature("panda.vmdl", true), creature("form.vmdl", false)]);
        // a ward is not among those who stand there, and is seen all the same when it was chosen
        let got = changed(list(), vec![swap("npc_ward", "ward.vmdl", true)], &units);
        assert_eq!(got.iter().map(|b| b.model.as_str()).collect::<Vec<_>>(), ["ward.vmdl", "form.vmdl", "bear.vmdl"]);
        // an arcana changes the form he turns into, but is not that form
        let got = changed(list(), vec![swap("form.vmdl", "demon.vmdl", false), swap("npc_x", "x.vmdl", false)], &units);
        assert_eq!(got, [creature("demon.vmdl", false), creature("bear.vmdl", false)]);
    }

    #[test]
    fn the_creatures_of_the_page_stand_in_its_places_as_the_items_make_them() {
        let entry = |of: &str| {
            HashMap::from([
                (format!("summons/{of}/Position"), "45.5 -46 0.0".to_string()),
                (format!("summons/{of}/Angles"), "-0.0 175 0".to_string()),
                (format!("summons/{of}/Scale"), "0.5".to_string()),
            ])
        };
        let place = Place { position: [45.5, -46.0, 0.0], angles: [0.0, 175.0, 0.0], scale: 0.4 };
        let ward = Unit { model: "ward.vmdl".into(), wearable: Some("7".into()), scale: Some(0.8), loadout_scale: None };
        let units = IndexMap::from([("npc_ward_1".to_string(), ward)]);
        let worn = |id: &str| vec![format!("{id}.vpcf")];
        let page = || places(&entry("npc_ward"));
        // the page names the ward without its level
        let mut list = vec![("ward.vmdl".to_string(), true), ("form.vmdl".to_string(), false)];
        let got = on_page(page(), &mut list, &mut vec![], &units, &worn);
        let own = Beside { fx: vec!["7.vpcf".into()], place: Some(place), ..creature("ward.vmdl", false) };
        assert_eq!((got, list), (vec![own], vec![("form.vmdl".to_string(), false)]));
        // the items' look for all its levels is one ward
        let swap = |of: &str| Swap { of: of.into(), to: creature("snake.vmdl", true) };
        let mut swaps = vec![swap("npc_ward_1"), swap("npc_ward_2")];
        let got = on_page(page(), &mut vec![], &mut swaps, &units, &worn);
        assert_eq!((got, swaps), (vec![Beside { place: Some(place), ..creature("snake.vmdl", true) }], vec![]));
    }
}
