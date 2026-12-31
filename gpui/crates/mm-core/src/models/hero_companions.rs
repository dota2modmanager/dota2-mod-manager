//! A hero's other forms and the creatures he summons, each on the 3D stage in his place: Lone
//! Druid's Spirit Bear and true form, Dragon Knight's dragon, Lycan's wolves, Brewmaster's spirits.
//!
//! The game names no list of them. What it does name: the unit scripts (npc_units.txt) give each
//! summon its model, and a hero's own script names the models his abilities turn him into. Those
//! that live in the hero's own model folder are his; a persona's folder is another hero's look.
//! A unit that neither moves nor attacks is a prop his ability puts down (Zeus's Nimbus sigil, a
//! ward), not a creature, and is left out. Each stands in its loadout, or its idle, as the hero does.
//! The few the game's own hero page shows next to him stand there too.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::OnceLock;

use indexmap::IndexMap;
use regex::bytes::Regex;
use serde::Serialize;
use serde_json::Value;

use crate::hero_preview::{Game, Plan, PlanPart};
use crate::hero_preview_picks as picks;
use crate::loadout_resources::{loadout_models, Exporter, Wanted};
use crate::model_glb::Clips;
use crate::model_loadout as loadout;

/// How many there are to look at: Techies' mines and signs, the most any hero has, fit.
pub const MOST: usize = 8;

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

/// A form or a creature of the hero's, for a renderer that reads the game's models itself.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Beside {
    /// What it is whatever it looks like: the unit's name, or the game's own model of the form.
    pub of: String,
    /// The game's word for it, empty when it has none.
    pub label: String,
    pub model: String,
    pub clip: Option<String>,
    /// The item builder's slot that dresses it, without the hero: "summon", "ability4".
    pub slot: String,
    /// An item worn or tried on is nothing but this creature.
    pub picked: bool,
    /// The item's effects on it, and the ones it has in place of the model's own.
    pub fx: Vec<String>,
    pub replacements: IndexMap<String, String>,
    /// The place the game's hero page gives this creature, for the few it shows.
    pub place: Option<Place>,
    /// A pet a worn item brings, which the 3D view can do without.
    pub pet: bool,
    /// What the hero wears in this form of his: the models his things have for it.
    pub parts: Vec<PlanPart>,
}

/// The ability behind a form or a unit the game has no word for.
const BY_ABILITY: [(&str, &str); 16] = [
    ("dragon_knight/dragon_knight_dragon", "dragon_knight_elder_dragon_form"),
    ("gyrocopter/gyro_missile", "gyrocopter_homing_missile"),
    ("lone_druid/true_form", "lone_druid_true_form"),
    ("lycan/lycan_wolf", "lycan_shapeshift"),
    ("nerubian_assassin/mound", "nyx_assassin_burrow"),
    ("nightstalker/nightstalker_night", "night_stalker_darkness"),
    ("pangolier/pangolier_gyroshell2", "pangolier_gyroshell"),
    ("ringmaster/ringmaster_box", "ringmaster_the_box"),
    ("terrorblade/demon", "terrorblade_metamorphosis"),
    ("undying/undying_flesh_golem", "undying_flesh_golem"),
    ("dota_death_prophet_exorcism_spirit", "death_prophet_exorcism"),
    ("npc_dota_dark_willow_creature", "dark_willow_bedlam"),
    ("npc_dota_meepo_megameepo_frame", "meepo_megameepo"),
    ("npc_dota_ringmaster_unicycle", "ringmaster_summon_unicycle"),
    ("npc_dota_side_gunner", "gyrocopter_side_gunner_spawn_ability"),
    ("aghsfort_mars_bulwark_soldier", "mars_bulwark"),
];

/// Or the unit whose word is as good.
const KIN: [(&str, &str); 2] =
    [("npc_dota_lycan_spirit_wolf", "npc_dota_lycan_wolf1"), ("npc_dota_frogling_event", "npc_dota_largo_frogling")];

/// The key the game's texts have for a unit or a form.
fn token(of: &str) -> Option<String> {
    let of = KIN.iter().find(|(unit, _)| *unit == of).map_or(of, |(_, kin)| kin);
    let form = of.strip_prefix("models/heroes/").and_then(|m| m.strip_suffix(".vmdl")).unwrap_or(of);
    let ability = BY_ABILITY.iter().find(|(m, _)| *m == form).map(|(_, a)| format!("DOTA_Tooltip_ability_{a}"));
    ability.or_else(|| Some(of.to_string()).filter(|of| of.starts_with("npc_")))
}

/// A unit's name without its level: the items call all of "npc_dota_lycan_wolf1" and on by one name.
fn kind(of: &str) -> &str {
    of.trim_end_matches(|c: char| c.is_ascii_digit()).trim_end_matches('_')
}

/// Gives everyone the game's word for it, English where the language lacks one.
fn name_all(all: &mut [Beside], read: &dyn Fn(&str) -> Option<Vec<u8>>, language: &str) {
    for language in [language, "english"] {
        if all.iter().all(|b| !b.label.is_empty() || token(&b.of).is_none()) {
            return;
        }
        let Some(texts) = read(&format!("resource/localization/abilities_{language}.txt")) else { continue };
        for b in all.iter_mut().filter(|b| b.label.is_empty()) {
            let word = token(&b.of).and_then(|t| Regex::new(&format!(r#"(?i)"{}"[ \t]+"([^"\r\n]+)""#, regex::escape(&t))).ok());
            let word = word.and_then(|re| Some(String::from_utf8_lossy(&re.captures(&texts)?[1]).trim().to_string()));
            b.label = word.unwrap_or_default();
        }
    }
}

/// The hero's page with one of his forms or creatures in his place: his stage, its body, and what
/// that body can do.
pub fn alone(plan: &Plan, b: &Beside, read: &dyn Fn(&str) -> Option<Vec<u8>>) -> Plan {
    let seqs = loadout::all_sequences(read, read(&format!("{}_c", b.model)).as_deref());
    let mut stage = plan.stage.clone();
    if let Some(stage) = stage.as_object_mut() {
        // how much larger the page has the hero himself
        stage.remove("scale");
    }
    Plan {
        body: b.model.clone(),
        body_fx: b.fx.clone(),
        replacements: b.replacements.clone(),
        clip: b.clip.clone(),
        idle: b.clip.clone().unwrap_or_default(),
        motions: loadout::motion_list(&seqs, &[], &Default::default()),
        stage,
        portrait_keys: plan.portrait_keys.clone(),
        parts: b.parts.clone(),
        ..Plan::default()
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
    /// The item's own size of the unit ("entity_scale").
    scale: Option<f32>,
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
        let place = slot.rsplit(':').next().unwrap_or_default();
        let summon = place.starts_with("summon");
        let to = |model: String, fx: Vec<String>| Beside {
            of: String::new(),
            label: String::new(),
            model,
            clip: None,
            slot: if summon || own.is_none() { place.to_string() } else { String::new() },
            picked: summon || own.is_none(),
            fx,
            replacements: picks::preview_particle_replacements(&visuals, false).unwrap_or_default(),
            place: None,
            pet: false,
            parts: Vec::new(),
        };
        let fx = crate::particle_spec::item_particles(&visuals, 0.0);
        let mut some = false;
        let said = picks::modifiers(&visuals)?;
        let size = |of: &str| {
            let of_it = |m: &&IndexMap<String, String>| {
                m.get("type").is_some_and(|t| t == "entity_scale") && m.get("asset").is_some_and(|a| norm(a) == of)
            };
            said.iter().find(of_it)?.get("scale_size")?.parse().ok()
        };
        for m in &said {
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
                let to = to(model, if own.is_none() { fx.clone() } else { vec![] });
                out.push(Swap { scale: size(&of), of, to });
            }
        }
        // a spirit that is the item's own model, whatever unit it is
        if let Some(model) = own.clone().filter(|_| summon && !some) {
            out.push(Swap { of: String::new(), to: to(model, fx), scale: None });
        }
    }
    Ok(out)
}

/// The pets the worn items bring: Crystal Maiden's wolf pup, Almond. The item says how large one is on
/// the page and where it stands by the hero.
fn pets(text: &[u8], slots: &[Value], library: &[Value], hero: &str, persona: bool) -> Result<Vec<Beside>, String> {
    let on = |r: &&Value| {
        r.get("categoryId").and_then(Value::as_str) == Some("cosmetic") && r.get("enabled") != Some(&Value::Bool(false))
    };
    let installed: Vec<Value> = library.iter().filter(on).cloned().collect();
    let places = crate::schema::places_of(text).map_err(|e| e.to_string())?;
    let mut out: Vec<Beside> = Vec::new();
    for worn in picks::preview_equipment(text, &installed, slots)? {
        // Crystal Maiden's arcana is not on her persona, and its wolf is not beside it
        if worn.get("slot").and_then(Value::as_str).unwrap_or_default().contains("_persona_") != persona {
            continue;
        }
        let Some(&(start, _)) = worn.get("itemId").map(crate::js::string).and_then(|id| places.get(&id)) else { continue };
        let Some(visuals) = crate::item_builder::item_visuals(text, start).map_err(|e| e.to_string())? else { continue };
        let style = worn.get("effectId").and_then(Value::as_str).map_or(0, crate::item_builder_styles::style_of);
        for pet in pets_of(&visuals, style, hero)? {
            if !out.iter().any(|b| b.model == pet.model) {
                out.push(pet);
            }
        }
    }
    Ok(out)
}

/// The pets one item brings in this style. A style may have another pet or none, and the item says so
/// by the style's own number.
fn pets_of(visuals: &[u8], style: u64, hero: &str) -> Result<Vec<Beside>, String> {
    let of_style = |m: &IndexMap<String, String>| m.get("style").is_none_or(|s| *s == style.to_string());
    let mut out = Vec::new();
    for m in picks::modifiers(visuals)?.iter().filter(|m| m.get("type").is_some_and(|t| t == "pet") && of_style(m)) {
        let Some(model) = m.get("asset").map(|a| norm(a)).filter(|m| m.ends_with(".vmdl")) else { continue };
        let own = pet_offset(visuals, &model, hero).or_else(|| m.get("loadout_default_offset").cloned());
        let place = Place {
            position: three(own.as_ref()).unwrap_or_default(),
            angles: [0.0; 3],
            scale: m.get("loadout_scale").and_then(|s| s.parse().ok()).unwrap_or(1.0),
        };
        out.push(Beside { of: model.clone(), model, place: Some(place), pet: true, ..Beside::default() });
    }
    Ok(out)
}

/// Where a pet stands by this hero, when its item has a place of his own for him.
fn pet_offset(visuals: &[u8], model: &str, hero: &str) -> Option<String> {
    let text = String::from_utf8_lossy(visuals).to_lowercase();
    let from = text.find(&format!("\"{model}\""))?;
    let own = text[from..].split("\"asset_modifier").next()?;
    let list = own.split("\"loadout_hero_offsets\"").nth(1)?.split('}').next()?;
    let short = hero.strip_prefix("npc_dota_hero_").unwrap_or(hero);
    let after = list.split(&format!("\"{short}\"")).nth(1)?;
    after.split('"').nth(1).map(str::to_string)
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

/// The slots of the hero's whose items have no model of their own, each with what those items say.
fn looks(text: &[u8], items: &[crate::schema::SchemaItem], hero: &str, persona: bool) -> Vec<(String, String)> {
    let hero = format!("\"{hero}\"");
    let of_kind = |i: &&crate::schema::SchemaItem| {
        i.has_visuals && i.model.is_empty() && !i.slot.is_empty() && i.slot.contains("_persona_") == persona
    };
    let said = |i: &crate::schema::SchemaItem| {
        let block = std::str::from_utf8(&text[i.start..i.end]).ok().filter(|b| b.contains(&hero))?;
        Some((i.slot.clone(), block.to_lowercase()))
    };
    items.iter().filter(of_kind).filter_map(said).collect()
}

/// The creatures in the looks the items give them, those an item was chosen for first.
fn changed(mut list: Vec<(String, bool)>, swaps: Vec<Swap>, units: &IndexMap<String, Unit>) -> Vec<Beside> {
    let mut out: Vec<Beside> = Vec::new();
    // a unit by its name, a form by its model
    let called = |m: &str| units.iter().find(|(_, u)| u.model == m).map_or(m.to_string(), |(name, _)| name.clone());
    for Swap { of, mut to, .. } in swaps {
        let unit = units.get(&of).or_else(|| units.iter().find(|(name, _)| kind(name) == of).map(|(_, u)| u));
        let stock = unit.map_or(&of, |u| &u.model);
        let at = match of.is_empty() {
            true => list.iter().position(|(_, unit)| *unit),
            false => list.iter().position(|(m, _)| m == stock),
        };
        let own = at.map(|at| list.remove(at));
        to.of = own.as_ref().map(|(m, _)| called(m)).or(Some(of).filter(|of| !of.is_empty())).unwrap_or(to.model.clone());
        let stands = own.is_some() || to.picked;
        if stands && !out.iter().any(|b| b.model == to.model) {
            out.push(to);
        }
    }
    out.extend(list.into_iter().map(|(model, _)| Beside { of: called(&model), model, ..Beside::default() }));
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
        let swap = swap.map(|at| swaps.remove(at));
        // an item's size of the unit stands for the page's and the unit's own together: Lycosidae's
        // spiderling is 0.245 in the game, not 0.245 of the page's 0.633
        if let Some(scale) = swap.as_ref().and_then(|s| s.scale) {
            place.scale = scale;
        }
        let to = swap.map(|s| s.to).unwrap_or_else(own);
        // the same look for its other levels
        swaps.retain(|s| s.to.model != to.model);
        out.push(Beside { of: of.clone(), place: Some(place), ..to });
    }
    out
}

/// All his forms and creatures as `plan` dresses him in `slots`, those of the game's page first.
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
        visuals.map(|v| crate::particle_spec::showcase_particles(&v, 0.0)).unwrap_or_default()
    };
    let mut all = on_page(places(&entry.unwrap_or_default()), &mut list, &mut swaps, &units, &effects);
    all.extend(pets(text, slots, library, &full, persona)?);
    all.extend(changed(list, swaps, &units));
    let file = |m: &str| (game.read)(&format!("{m}_c"));
    name_all(&mut all, game.read, crate::i18n::lang().valve());
    let items = crate::schema::items_of(text).map_err(|e| e.to_string())?;
    let looks = looks(text, &items, &full, persona);
    for b in all.iter_mut().filter(|b| b.slot.is_empty()) {
        let of = if b.of.contains('/') { format!("\"{}\"", b.of) } else { format!("\"{}", kind(&b.of)) };
        b.slot = looks.iter().find(|(_, said)| said.contains(&of)).map(|(slot, _)| slot.clone()).unwrap_or_default();
    }
    for n in 1..4 {
        let form = norm(&crate::item_builder_assets::hero_form_path(game.read, &full, n)?);
        // a hero without such a form has his own body for it
        if form != own {
            for b in all.iter_mut().filter(|b| b.of == form) {
                b.parts = worn_in_form(&plan.parts, n, game.read);
            }
        }
    }
    Ok(all
        .into_iter()
        .filter_map(|b| {
            let file = file(&b.model)?;
            // the form the hero is in is not next to him
            (b.model != plan.body).then(|| Beside { clip: stance(game.read, Some(&file)), ..b })
        })
        .collect())
}

/// The hero's things as they are in his form `n`; one with no model for it is not seen there.
fn worn_in_form(parts: &[PlanPart], n: u64, read: &dyn Fn(&str) -> Option<Vec<u8>>) -> Vec<PlanPart> {
    let mut out = Vec::new();
    for p in parts {
        let Some(there) = p.forms.iter().find(|f| f.form == n) else { continue };
        let Some(file) = read(&format!("{}_c", there.model)) else { continue };
        let seqs = loadout::all_sequences(read, Some(&file));
        out.push(PlanPart {
            model: there.model.clone(),
            fx: there.fx.clone(),
            clip: loadout::wearable_clip(&seqs),
            hidden: crate::model_bodygroups::hidden_meshes(&file, &IndexMap::new()).unwrap_or_default(),
            entrance: None,
            rare: None,
            forms: vec![],
            ..p.clone()
        });
    }
    out
}

/// What a companion stands in: its loadout, else its idle.
fn stance(read: &dyn Fn(&str) -> Option<Vec<u8>>, file: Option<&[u8]>) -> Option<String> {
    let seqs = loadout::all_sequences(read, file);
    // a pet stands on the page in an idle of its own
    let page = ["loadout".to_string()];
    loadout::loadout_sequence(&seqs, &[]).or_else(|| loadout::idle_sequence(&seqs, &page))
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
    use crate::hero_preview::FormPart;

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

    #[test]
    fn a_form_wears_the_models_the_things_have_for_it() {
        let night = |form, model: &str| FormPart { form, model: model.into(), fx: vec!["night.vpcf".into()] };
        let part = |slot: &str, forms| PlanPart {
            slot: slot.into(),
            model: format!("{slot}.vmdl"),
            skin: 2.0,
            fx: vec!["day.vpcf".into()],
            forms,
            ..PlanPart::default()
        };
        let parts = [
            part("back", vec![night(1, "back_night.vmdl")]),
            part("tail", vec![]),
            part("legs", vec![night(1, "gone.vmdl")]),
        ];
        let read = |p: &str| (p == "back_night.vmdl_c").then(Vec::new);
        let worn = worn_in_form(&parts, 1, &read);
        assert_eq!(worn.len(), 1);
        assert_eq!((worn[0].model.as_str(), worn[0].skin, worn[0].fx.as_slice()), ("back_night.vmdl", 2.0, &["night.vpcf".to_string()][..]));
        assert!(worn_in_form(&parts, 2, &read).is_empty());
    }

    fn creature(model: &str, picked: bool) -> Beside {
        Beside { model: model.into(), picked, ..Beside::default() }
    }

    #[test]
    fn a_pet_stands_where_its_item_puts_it_and_only_in_its_style() {
        let item = b"\"visuals\"
{
	\"asset_modifier0\"
	{
		\"type\"		\"pet\"
		\"asset\"		\"models/pets/wolf.vmdl\"
		\"style\"		\"0\"
	}
	\"asset_modifier1\"
	{
		\"type\"		\"pet\"
		\"asset\"		\"models/pets/almond.vmdl\"
		\"style\"		\"2\"
		\"loadout_scale\"		\"0.5\"
		\"loadout_default_offset\"		\"0 100 0\"
		\"loadout_hero_offsets\"
		{
			\"axe\"		\"10 120 0\"
		}
	}
}
";
        let of = |style, hero| pets_of(item, style, hero).unwrap();
        let wolf = of(0, "npc_dota_hero_axe");
        assert_eq!(wolf.len(), 1);
        assert_eq!(wolf[0].model, "models/pets/wolf.vmdl");
        assert_eq!(wolf[0].place, Some(Place { position: [0.0; 3], angles: [0.0; 3], scale: 1.0 }));
        assert!(of(1, "npc_dota_hero_axe").is_empty());
        let place = |hero| of(2, hero)[0].place.unwrap();
        assert_eq!((place("npc_dota_hero_axe").position, place("npc_dota_hero_axe").scale), ([10.0, 120.0, 0.0], 0.5));
        assert_eq!(place("npc_dota_hero_lina").position, [0.0, 100.0, 0.0]);
    }

    #[test]
    fn a_unit_is_known_by_its_model() {
        let units = b"\"DOTAUnits\"\n{\n\t\"Version\"\t\"1\"\n\t// a golem\n\t\"npc_golem\"\n\t{\n\t\t\"Model\"\t\"models/Golem.vmdl\"\n\t\t\"wearable\"\t\"8362\"\n\t\t\"ModelScale\"\t\"0.8\"\n\t\t\"Wear\"\n\t\t{\n\t\t\t\"Model\"\t\"models/hat.vmdl\"\n\t\t}\n\t}\n}\n";
        let golem = Unit { model: "models/golem.vmdl".into(), wearable: Some("8362".into()), scale: Some(0.8), loadout_scale: None };
        assert_eq!(unit_models(units), IndexMap::from([("npc_golem".into(), golem)]));
    }

    #[test]
    fn they_go_by_the_games_words_in_the_language_or_in_english() {
        let texts = |p: &str| match p {
            "resource/localization/abilities_russian.txt" => Some("\"npc_dota_lycan_wolf1\"\t\"Волк\"\n".as_bytes().to_vec()),
            "resource/localization/abilities_english.txt" => {
                Some(b"\"npc_dota_lycan_wolf1\" \"Wolf\"\n\"DOTA_Tooltip_Ability_lycan_shapeshift\" \"Shapeshift\"\n".to_vec())
            }
            _ => None,
        };
        let of = |of: &str| Beside { of: of.into(), ..Beside::default() };
        let mut all = [of("npc_dota_lycan_spirit_wolf"), of("models/heroes/lycan/lycan_wolf.vmdl"), of("models/x.vmdl")];
        name_all(&mut all, &texts, "russian");
        assert_eq!(all.map(|b| b.label), ["Волк", "Shapeshift", ""]);
    }

    #[test]
    fn a_creature_is_of_the_slot_whose_items_name_it() {
        let text = br#""items_game" { "items" {
            "1" { "prefab" "default_item" "item_slot" "head" "model_player" "h.vmdl" "used_by_heroes" { "npc_dota_hero_lycan" "1" } }
            "2" { "prefab" "default_item" "item_slot" "ability4" "used_by_heroes" { "npc_dota_hero_lycan" "1" }
                "visuals" { "m" { "type" "hero_model_change" "asset" "models/heroes/lycan/Lycan_wolf.vmdl" "modifier" "a.vmdl" } } }
        } }"#;
        let items = crate::schema::items_of(text).unwrap();
        let of = |hero: &str| looks(text, &items, hero, false);
        assert!(matches!(&of("npc_dota_hero_lycan")[..], [(slot, said)] if slot == "ability4" && said.contains("lycan/lycan_wolf.vmdl")));
        assert!(of("npc_dota_hero_axe").is_empty() && looks(text, &items, "npc_dota_hero_lycan", true).is_empty());
    }

    #[test]
    fn a_chosen_creature_takes_the_place_of_its_own_unit_and_comes_first() {
        let units = IndexMap::from([("npc_bear".to_string(), Unit { model: "bear.vmdl".into(), ..Unit::default() })]);
        let list = || vec![("form.vmdl".to_string(), false), ("bear.vmdl".to_string(), true)];
        let swap = |of: &str, to: &str, picked| Swap { of: of.into(), to: creature(to, picked), scale: None };
        let got = changed(list(), vec![swap("npc_bear", "panda.vmdl", true)], &units);
        let of = |of: &str, b: Beside| Beside { of: of.into(), ..b };
        let form = || of("form.vmdl", creature("form.vmdl", false));
        assert_eq!(got, [of("npc_bear", creature("panda.vmdl", true)), form()]);
        // the items name every level of a unit at once
        let bears = IndexMap::from([("npc_bear1".to_string(), units["npc_bear"].clone())]);
        let got = changed(list(), vec![swap("npc_bear", "panda.vmdl", true)], &bears);
        assert_eq!(got, [of("npc_bear1", creature("panda.vmdl", true)), form()]);
        // a ward is not among those who stand there, and is seen all the same when it was chosen
        let got = changed(list(), vec![swap("npc_ward", "ward.vmdl", true)], &units);
        assert_eq!(got.iter().map(|b| b.model.as_str()).collect::<Vec<_>>(), ["ward.vmdl", "form.vmdl", "bear.vmdl"]);
        // an arcana changes the form he turns into, but is not that form
        let got = changed(list(), vec![swap("form.vmdl", "demon.vmdl", false), swap("npc_x", "x.vmdl", false)], &units);
        assert_eq!(got, [of("form.vmdl", creature("demon.vmdl", false)), of("npc_bear", creature("bear.vmdl", false))]);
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
        let own = Beside { of: "npc_ward_1".into(), fx: vec!["7.vpcf".into()], place: Some(place), ..creature("ward.vmdl", false) };
        assert_eq!((got, list), (vec![own], vec![("form.vmdl".to_string(), false)]));
        // the items' look for all its levels is one ward
        let swap = |of: &str| Swap { of: of.into(), to: creature("snake.vmdl", true), scale: None };
        let mut swaps = vec![swap("npc_ward_1"), swap("npc_ward_2")];
        let got = on_page(page(), &mut vec![], &mut swaps, &units, &worn);
        assert_eq!((got, swaps), (vec![Beside { of: "npc_ward_1".into(), place: Some(place), ..creature("snake.vmdl", true) }], vec![]));
        // an item's own size stands for the page's and the unit's together
        let sized = Swap { scale: Some(0.245), ..swap("npc_ward_1") };
        let got = on_page(page(), &mut vec![], &mut vec![sized], &units, &worn);
        assert_eq!(got[0].place, Some(Place { scale: 0.245, ..place }));
    }
}
