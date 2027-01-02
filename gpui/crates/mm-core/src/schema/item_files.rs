//! The item builder's picks as files alone: a look the game takes from a pak in
//! the language folder, with no edit of the game's files and no line in its item table. The item's
//! effects go into the wearable's key values with hitboxes on its surface, its material set becomes
//! the model's default, its motions are taken off the hero's body, the hero parts it hides become
//! the default of the model that has them, and a second model it wears goes inside its first. What
//! is left needs the table, and a pick with such a part says what it lost (`left`).

use crate::particle_surface::Rework;
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use indexmap::{IndexMap, IndexSet};

use crate::item_builder_assets::{hero_model_path, normalize_asset_path};
use crate::kv::{self, latin1, KvError};
use crate::model_sequences::numbered_as;
use crate::particle_points::{points_of, with_points, Point};
use crate::schema_build::{FilesShared, TablePatch};
use crate::vpk::{entry_at, Entry};

/// What of an item a file cannot say, by the type of its asset_modifier, with the word the log uses.
const TABLE_ONLY: [(&str, &str); 6] = [
    ("hero_scale", "its size"),
    ("custom_kill_effect", "its kill effect"),
    ("particle_control_point", "its effect points"),
    ("buff_modifier", "its buff effect"),
    ("arcana_level", "its arcana levels"),
    ("pet", "its pet"),
];

pub(crate) type Fields = IndexMap<String, String>;

fn is_modifier_key(key: &[u8]) -> bool {
    static RE: OnceLock<regex::bytes::Regex> = OnceLock::new();
    RE.get_or_init(|| regex::bytes::Regex::new(r"(?i-u)^asset_modifier[0-9]*$").unwrap()).is_match(key)
}

/// The fields of each asset_modifier of the first style in an item block's visuals.
pub(crate) fn modifiers(block: &[u8]) -> Result<Vec<Fields>, KvError> {
    let mut out = Vec::new();
    for c in kv::children(block, kv::block_bounds(block, 0)?)? {
        let Some(body) = c.body.filter(|_| c.key.eq_ignore_ascii_case(b"visuals")) else { continue };
        for m in kv::children(block, body)? {
            let Some(mb) = m.body.filter(|_| is_modifier_key(m.key)) else { continue };
            let mut fields = Fields::new();
            for f in kv::children(block, mb)? {
                if let Some(v) = f.value.filter(|_| !f.is_block()) {
                    fields.insert(latin1(f.key).to_lowercase(), latin1(v));
                }
            }
            if fields.get("style").is_none_or(|s| s.is_empty() || s == "0") {
                out.push(fields);
            }
        }
    }
    Ok(out)
}

fn of_type<'a>(mods: &'a [Fields], ty: &str) -> impl Iterator<Item = &'a Fields> + 'a {
    let ty = ty.to_string();
    mods.iter().filter(move |f| f.get("type").map(|t| t.to_lowercase()).unwrap_or_default() == ty)
}

pub(crate) fn truthy(v: Option<&String>) -> Option<&String> {
    v.filter(|s| !s.is_empty())
}

/// The points an item block of the game's sets on its effects in one of its styles, by the effect's file.
pub fn points_in_style(block: &[u8], style: u64) -> Result<Vec<(String, Point)>, String> {
    let visuals = visuals_of(block).map_err(|e| e.to_string())?;
    if visuals.is_empty() {
        return Ok(vec![]); // a plain item has none
    }
    points_of(&crate::item_builder_styles::with_style(&visuals, style).map_err(|e| e.to_string())?.0)
}

/// The visuals block alone.
fn visuals_of(block: &[u8]) -> Result<Vec<u8>, KvError> {
    let mut out = Vec::new();
    for c in kv::children(block, kv::block_bounds(block, 0)?)? {
        if c.is_block() && c.key.eq_ignore_ascii_case(b"visuals") {
            out = block[c.start..c.end].to_vec();
        }
    }
    Ok(out)
}

/// The set a pick wears its model in, 0 for the first. Its style says it before a model_skin
/// modifier does: that one can be the hero's body's (Razor's arcana wears the body in set 3 and
/// the whip in set 2).
pub(crate) fn skin_of(block: &[u8]) -> Result<f64, KvError> {
    let visuals = visuals_of(block)?;
    if visuals.is_empty() {
        return Ok(0.0);
    }
    let model = crate::schema::item_fields(block, 0)?.iter().any(|(k, v)| k == "model_player" && !v.is_empty());
    let set = if model { crate::item_skin::own_skin(&visuals) } else { crate::item_skin::worn_skin(&visuals, 0, None) };
    Ok(set? as f64)
}

/// The set the hero's own body wears with this block, 0 for the first: the model_skin of the style worn
/// (Monkey King's arcana: water, death and fire).
fn body_skin(block: &[u8]) -> Result<usize, KvError> {
    let mods = modifiers(block)?;
    let worn = of_type(&mods, "model_skin").find(|f| f.get("style").is_none_or(|s| s.trim() == "0"));
    Ok(worn.and_then(|f| f.get("skin")?.trim().parse().ok()).unwrap_or(0))
}

/// Whether an item goes in a slot of the hero's persona ("head_persona_1").
fn of_persona(block: &[u8]) -> Result<bool, KvError> {
    let fields = crate::schema::item_fields(block, 0)?;
    Ok(fields.iter().any(|(k, v)| k == "item_slot" && v.to_lowercase().contains("_persona")))
}

/// A choice of a body group an item makes, on the model that has the group.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct BodyGroup {
    pub model: String,
    pub group: String,
    pub value: f64,
}

/// What a pick's block asks of its files.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Parts {
    pub systems: Vec<String>,
    pub skin: f64,
    pub motions: Vec<String>,
    pub groups: Vec<BodyGroup>,
    pub extras: Vec<String>,
    pub left: Vec<String>,
}

/// The hero's form an effect is for (`required_model_variant`), 0 for the first one and for any.
fn form_of_effect(f: &Fields) -> usize {
    f.get("required_model_variant").and_then(|v| v.trim().parse().ok()).unwrap_or(0)
}

/// The models an item has for the hero's other forms, by the form: Night Stalker at night
/// (`model_player1`), Tiny as he grows (up to `model_player3`).
fn form_models(block: &[u8]) -> Result<Vec<(usize, String)>, KvError> {
    let fields = crate::schema::item_fields(block, 0)?;
    let model = |n: usize| {
        let key = format!("model_player{n}");
        fields.iter().find(|(k, v)| *k == key && !v.is_empty()).map(|(_, v)| (n, compiled(&normalize_asset_path(v))))
    };
    Ok((1..4).filter_map(model).collect())
}

/// Files by their paths in the game.
type Files = Vec<(String, Vec<u8>)>;

/// The bodies of the hero's other forms with the pick's models for them sewn in, and their effects'
/// copies: Night Stalker lost his head and arms at night. None where one of them does not go in.
fn other_bodies(
    pick: &Unplaced,
    hero: &str,
    first: &str,
    made: &dyn Fn(&str) -> Option<Vec<u8>>,
    read: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> Result<Option<Files>, String> {
    let e = |x: KvError| x.to_string();
    let mods = modifiers(&pick.block).map_err(e)?;
    let by_path = |p: &str| made(&p.to_lowercase()).or_else(|| read(p));
    let mut out = Files::new();
    for (n, model) in form_models(&pick.block).map_err(e)? {
        let at = compiled(&crate::item_builder_assets::hero_form_path(read, hero, n as u64)?).to_lowercase();
        if at == first || out.iter().any(|(p, _)| *p == at) {
            continue;
        }
        let model = model.to_lowercase();
        let (Some(host), Some(item)) = (by_path(&at), by_path(&model)) else { return Ok(None) };
        let own = of_type(&mods, "particle_create")
            .filter(|f| form_of_effect(f) == n || !f.contains_key("required_model_variant"))
            .filter_map(|f| truthy(f.get("modifier")).cloned());
        let systems =
            unique(own.chain(pick.systems.iter().filter(|s| pick.added.contains(&s.to_lowercase())).cloned()));
        let token = crate::item_in_body::pick_token(&pick.id, &model);
        let sewn = crate::item_in_body::sewn_anyway(&host, &item, pick.skin, &systems, &pick.added, &token, &by_path)?;
        let Some(sewn) = sewn else { return Ok(None) };
        out.extend(sewn.files);
        out.push((at, sewn.body));
    }
    Ok(Some(out))
}

/// A pick's models for the hero's other forms, under the paths of the stock item's: without them
/// Night Stalker took his wings off every night and Tiny his set at the first growth.
fn other_forms(
    pick: &[u8],
    stock: &[u8],
    skin: f64,
    set: &str,
    read: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> Result<Vec<(String, Vec<u8>)>, KvError> {
    let (own, mods) = (form_models(pick)?, modifiers(pick)?);
    let mut out = Vec::new();
    for (n, at) in form_models(stock)? {
        let Some(model) = own.iter().find(|(m, _)| *m == n).and_then(|(_, p)| read(&p.to_lowercase())) else { continue };
        let systems = unique(
            of_type(&mods, "particle_create")
                .filter(|f| form_of_effect(f) == n || !f.contains_key("required_model_variant"))
                .filter_map(|f| truthy(f.get("modifier")).cloned()),
        );
        let systems: Vec<&str> = systems.iter().map(String::as_str).collect();
        out.push((at, worn_model(&model, skin, &systems, set).unwrap_or(model)));
    }
    Ok(out)
}

fn unique(it: impl Iterator<Item = String>) -> Vec<String> {
    it.collect::<IndexSet<String>>().into_iter().collect()
}

/// What a pick's block asks of its files: its effects, material set and motions, and what it asks
/// that a file cannot say. `level` is the arcana level its hero wears, 0 without an arcana.
pub fn pick_parts(block: &[u8], own: Option<&str>, unplaced: bool, level: f64) -> Result<Parts, KvError> {
    let mods = modifiers(block)?;
    let words = |ty: &str| unique(of_type(&mods, ty).filter_map(|f| truthy(f.get("modifier")).cloned()));
    // not an effect only the item's showcase has: written into the model it would play in the match too
    let systems = unique(
        of_type(&mods, "particle_create")
            .filter(|f| f.get("spawn_in_loadout_only").map(String::as_str) != Some("1"))
            .filter(|f| form_of_effect(f) == 0)
            .filter(|f| crate::particle_spec::of_arcana_level(f.get("required_arcana_level").map(String::as_str), level))
            .filter_map(|f| truthy(f.get("modifier")).cloned()),
    );
    // an effect of the item's own takes its points into its file (particle_points.rs)
    let drawn: Vec<String> = systems.iter().map(|s| normalize_asset_path(s).to_lowercase()).collect();
    let in_file = of_type(&mods, "particle_control_point")
        .any(|f| drawn.contains(&normalize_asset_path(f.get("asset").map_or("", String::as_str)).to_lowercase()));
    let mut left = unique(mods.iter().filter_map(|f| {
        let ty = f.get("type").map(|t| t.to_lowercase()).unwrap_or_default();
        if ty == "particle_control_point" && in_file {
            return None;
        }
        TABLE_ONLY.iter().find(|(k, _)| *k == ty).map(|(_, w)| w.to_string())
    }));
    if unplaced {
        left.push("its model".into());
    }
    if !systems.is_empty() && own.is_none_or(str::is_empty) {
        left.push("its effect".into());
    }
    let groups = of_type(&mods, "bodygroup_visibility")
        .filter_map(|f| {
            let (asset, modifier) = (truthy(f.get("asset"))?, truthy(f.get("modifier"))?);
            let v = f.get("value").map_or(0.0, |v| crate::js::to_number(&serde_json::Value::String(v.clone())));
            Some(BodyGroup {
                model: normalize_asset_path(asset),
                group: modifier.to_lowercase(),
                value: if v.is_nan() { 0.0 } else { v },
            })
        })
        .collect();
    Ok(Parts {
        systems,
        skin: skin_of(block)?,
        motions: words("activity"),
        groups,
        extras: extras_of_mods(&mods),
        left,
    })
}

/// The activity modifiers a block's visuals switch on for its hero.
pub fn motions_of(block: &[u8]) -> Result<Vec<String>, KvError> {
    Ok(unique(of_type(&modifiers(block)?, "activity").filter_map(|f| truthy(f.get("modifier")).cloned())))
}

/// What the hex of each hero turns its target into; an item names the model in its place as "hex".
const HEXES: [(&str, &str); 2] = [
    ("npc_dota_hero_lion", "models/props_gameplay/frog.vmdl"),
    ("npc_dota_hero_shadow_shaman", "models/props_gameplay/chicken.vmdl"),
];

/// The models a pick's hex turns its target into, each with the plain one it stands for.
fn hexes_of(block: &[u8]) -> Result<Vec<(String, String)>, KvError> {
    let heroes = crate::item_builder_slots::item_heroes(block, 0)?;
    let plain = |asset: &str| {
        if asset.eq_ignore_ascii_case("hex") {
            return HEXES.iter().find(|(h, _)| heroes.iter().any(|x| x == h)).map(|(_, m)| (*m).to_string());
        }
        Some(normalize_asset_path(asset)).filter(|p| p.ends_with(".vmdl"))
    };
    Ok(of_type(&modifiers(block)?, "hex_model")
        .filter_map(|f| Some((plain(truthy(f.get("asset"))?)?, normalize_asset_path(truthy(f.get("modifier"))?))))
        .collect())
}

/// How many times bigger the item draws each unit its hero calls than the unit is, by the compiled
/// path of the unit's model. The item's size takes the place of the unit's own, and its name may be a
/// part of the unit's: Visage's "npc_dota_visage_familiar" is a familiar of any level.
fn unit_sizes(block: &[u8], units: &[u8]) -> Result<IndexMap<String, f64>, KvError> {
    let mods = modifiers(block)?;
    let set = of_type(&mods, "entity_scale").filter_map(|f| {
        let size = f.get("scale_size")?.trim().parse::<f64>().ok().filter(|s| *s > 0.0 && s.is_finite())?;
        Some((truthy(f.get("asset"))?.to_lowercase(), size))
    });
    let set: Vec<(String, f64)> = set.filter(|(unit, _)| !unit.contains("loadout")).collect();
    let mut out = IndexMap::new();
    if set.is_empty() {
        return Ok(out);
    }
    let own = crate::item_builder_assets::unit_values(units, b"modelscale");
    for (unit, model) in crate::item_builder_assets::unit_models(units) {
        let (Some(model), Some((_, size))) = (model, set.iter().find(|(part, _)| unit.contains(part))) else {
            continue;
        };
        let own = own.get(&unit).cloned().flatten().and_then(|s| s.trim().parse::<f64>().ok()).filter(|s| *s > 0.0);
        // two units of one model (a spiderling and a spiderite) take the first one's
        out.entry(compiled(&normalize_asset_path(&model)).to_lowercase()).or_insert(size / own.unwrap_or(1.0));
    }
    Ok(out)
}

fn extras_of_mods(mods: &[Fields]) -> Vec<String> {
    unique(of_type(mods, "additional_wearable").filter_map(|f| truthy(f.get("asset")).map(|a| normalize_asset_path(a))))
}

/// The arcana level a block's visuals give the hero; 0 without one.
pub(crate) fn arcana_level(block: &[u8]) -> Result<f64, KvError> {
    Ok(of_type(&modifiers(block)?, "arcana_level")
        .filter_map(|f| f.get("level")?.trim().parse::<f64>().ok())
        .filter(|l| l.is_finite())
        .fold(0.0, f64::max))
}

/// The second models of a block, as paths.
pub fn extras_of(block: &[u8]) -> Result<Vec<String>, KvError> {
    Ok(extras_of_mods(&modifiers(block)?))
}

/// The material set each second model of a block is worn in, the first set's left out.
fn extra_skins(block: &[u8]) -> Result<IndexMap<String, usize>, KvError> {
    Ok(of_type(&modifiers(block)?, "additional_wearable")
        .filter_map(|f| {
            let skin = f.get("skin")?.trim().parse::<usize>().ok().filter(|s| *s > 0)?;
            Some((normalize_asset_path(truthy(f.get("asset"))?), skin))
        })
        .collect())
}

/// A second model as the game has it, in its material set; one without that set as it is.
fn second_model(
    path: &str,
    skins: &IndexMap<String, usize>,
    read: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> Option<Vec<u8>> {
    let model = read(&compiled(path))?;
    let worn = skins.get(path).and_then(|s| crate::model_skin::with_skin(&model, *s));
    Some(worn.unwrap_or(model))
}

/// A second model's place: under a stock second model's path, with the model to put there (None:
/// that path goes empty).
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Under {
    pub path: String,
    pub model: Option<String>,
}

/// Where a pick's second models go: the pick's own take the stock item's paths, and with none left
/// that path goes empty; one the stock item has no path for rides inside the first model.
pub fn extra_places(stock: &[String], extras: &[String]) -> (Vec<Under>, Vec<String>) {
    // each stock place takes the next merged model, and what is left over stays merged (shift() in the TypeScript)
    let mut queue: std::collections::VecDeque<String> = extras.iter().filter(|x| !stock.contains(x)).cloned().collect();
    let under = stock
        .iter()
        .filter(|s| !extras.contains(s))
        .map(|path| Under { path: path.clone(), model: queue.pop_front() })
        .collect();
    (under, queue.into_iter().collect())
}

/// A wearable as it goes in: in its material set, carrying its effects over the boxes of `set`. None: the
/// file stays as it was.
pub fn worn_model(model: &[u8], skin: f64, systems: &[&str], set: &str) -> Option<Vec<u8>> {
    // a set the model has not got (a coronet of no material sets asked for set 2) leaves it as the
    // game shows it, in its own; it took the effect down with it once
    let out = if skin != 0.0 && !skin.is_nan() {
        crate::model_skin::with_skin(model, skin as usize).unwrap_or_else(|| model.to_vec())
    } else {
        model.to_vec()
    };
    if systems.is_empty() {
        return Some(out);
    }
    // no boxes (a model this cannot read) leaves the effect at the model's origin, which is still the effect
    let boxed = crate::model_hitboxes::with_surface_hitboxes(&out, &[set]).unwrap_or(out);
    crate::model_particles::with_particles(&boxed, systems)
}

/// One source and what of it stays behind without the table.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct LeftBehind {
    pub source: String,
    pub what: Vec<String>,
}

/// A build's files, and what of the picks they could not carry.
#[derive(Debug, Clone, Default)]
pub struct ItemFiles {
    pub entries: Vec<Entry>,
    pub left: Vec<LeftBehind>,
}

/// Whether a pick wears its effects on the hero's body alone: it has no model of its own and so
/// no stock path (a body arcana in the base slot, Bladeform Legacy, Demon Eater), and it is not a
/// model the slot has no place for.
fn on_body_alone(block: &[u8], own: Option<&str>, unplaced: bool) -> Result<bool, KvError> {
    let fields = crate::schema::item_fields(block, 0)?;
    let model = normalize_asset_path(fields.iter().find(|(k, _)| k == "model_player").map_or("", |(_, v)| v.trim()));
    Ok(own.is_none() && !unplaced && model.is_empty())
}

/// The compiled path of the form a pick dresses instead of the hero (Lycan's wolf, Undying's golem,
/// Dragon Knight's dragon), lowercased. The effects such an item makes in a match are the form's: its
/// items mark those of the hero page with `spawn_in_loadout_only`.
pub fn form_of(block: &[u8]) -> Result<Option<String>, KvError> {
    let mods = modifiers(block)?;
    let asset = of_type(&mods, "hero_model_change").find_map(|f| truthy(f.get("asset")).cloned());
    Ok(asset.map(|a| compiled(&normalize_asset_path(&a)).to_lowercase()))
}

/// The compiled paths of the free mount models the hero wears (a rider's beast), lowercased: a
/// courier's effect goes on them as on the body.
fn stock_mounts(table: &[u8], hero: &str) -> Result<Vec<String>, KvError> {
    let mut out = Vec::new();
    for item in crate::schema::items_of(table)?.iter() {
        let stock = item.baseitem || item.prefab.eq_ignore_ascii_case("default_item");
        if !stock || item.model.is_empty() || !item.slot.eq_ignore_ascii_case("mount") {
            continue;
        }
        if crate::item_builder_slots::item_heroes(table, item.start)?.iter().any(|h| h == hero) {
            out.push(compiled(&item.model.replace('\\', "/")).to_lowercase());
        }
    }
    Ok(out)
}

/// The compiled path of a hero's body, lowercased.
fn body_path(read: &dyn Fn(&str) -> Option<Vec<u8>>, hero: &str) -> Result<String, String> {
    let at = format!("{}_c", hero_model_path(read, hero)?).to_lowercase();
    Ok(match at.strip_suffix("_c_c") {
        Some(s) => format!("{s}_c"),
        None => at,
    })
}

/// A hero whose body can list no effect, and the model of his that lists them instead. Dota stops
/// when a match with Monkey King ends and his body has made one, whichever it is (report CFDJVF,
/// 2026-12-26); on what he wears the same effects are fine.
const LISTED_ELSEWHERE: [(&str, &str); 1] =
    [("npc_dota_hero_monkey_king", "models/heroes/monkey_king/monkey_king_hair.vmdl_c")];

/// The compiled path of the model that lists a hero's own effects: his body, for all but the above.
fn fx_host(read: &dyn Fn(&str) -> Option<Vec<u8>>, hero: &str) -> Result<String, String> {
    match LISTED_ELSEWHERE.iter().find(|(h, _)| *h == hero) {
        Some((_, at)) => Ok(at.to_string()),
        None => body_path(read, hero),
    }
}

/// Whether an item's visuals say the game does not sew it into the hero in a match (model_combine.rs).
/// A third of the marks say 0: those are sewn in (Monkey King's stock armour).
fn kept_apart(block: &[u8]) -> bool {
    static RE: std::sync::OnceLock<regex::bytes::Regex> = std::sync::OnceLock::new();
    RE.get_or_init(|| regex::bytes::Regex::new(r#"(?i-u)"skip_model_combine"\s+"1""#).unwrap()).is_match(block)
}

/// A pick with an effect the person added, sewn into its hero's body (item_in_body.rs): the body's
/// path and what sewing made, or None where the pick is not one hero's or its models do not join
/// (it keeps the effect on itself then). The caller asks first whether the item has to stay a
/// wearable of its own (`stays_apart`). The body is the one the picks before made, if any. `anyway`:
/// an item that moves by itself goes in too, since the game would sew it in and stop it.
#[allow(clippy::too_many_arguments)]
fn sew_in(
    block: &[u8],
    id: &str,
    at: &str,
    item: &Entry,
    skin: f64,
    systems: &[String],
    added: &HashSet<String>,
    entries: &IndexMap<String, Entry>,
    under: &HashMap<String, Vec<u8>>,
    read: &dyn Fn(&str) -> Option<Vec<u8>>,
    anyway: bool,
) -> Result<Option<(String, crate::item_in_body::Sewn)>, String> {
    let heroes = crate::item_builder_slots::item_heroes(block, 0).map_err(|e| e.to_string())?;
    let [hero] = heroes.as_slice() else { return Ok(None) };
    // the effects would go into the body with it
    if LISTED_ELSEWHERE.iter().any(|(h, _)| h == hero) {
        return Ok(None);
    }
    let Ok(body_at) = body_path(read, hero) else { return Ok(None) };
    let body = entries
        .get(&body_at)
        .map(|en| en.data.to_vec())
        .or_else(|| under.get(&body_at).cloned())
        .or_else(|| read(&body_at));
    let Some(body) = body else { return Ok(None) };
    let token = crate::item_in_body::pick_token(id, at);
    // an effect of another style is in the build already, under the first one's path
    let made = |p: &str| {
        let at = p.to_lowercase();
        entries.get(&at).map(|en| en.data.to_vec()).or_else(|| under.get(&at).cloned()).or_else(|| read(p))
    };
    let sew = if anyway { crate::item_in_body::sewn_anyway } else { crate::item_in_body::sewn_into_body };
    let sewn = sew(&body, &item.data, skin, systems, added, &token, &made)?;
    Ok(sewn.map(|s| (body_at, s)))
}

/// The effects the person added to an item that stays a model of its own, played by the hero's body
/// over that item (`item_in_body::over_item`): the body's path, the body and the effects' copies.
fn over_in_body(
    block: &[u8],
    token: &str,
    item: &[u8],
    systems: &[String],
    entries: &IndexMap<String, Entry>,
    under: &HashMap<String, Vec<u8>>,
    read: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> Result<Option<(String, crate::item_in_body::Over)>, String> {
    let heroes = crate::item_builder_slots::item_heroes(block, 0).map_err(|e| e.to_string())?;
    let [hero] = heroes.as_slice() else { return Ok(None) };
    if systems.is_empty() || LISTED_ELSEWHERE.iter().any(|(h, _)| h == hero) {
        return Ok(None);
    }
    let Ok(body_at) = body_path(read, hero) else { return Ok(None) };
    let made = |p: &str| {
        let at = p.to_lowercase();
        entries.get(&at).map(|en| en.data.to_vec()).or_else(|| under.get(&at).cloned()).or_else(|| read(p))
    };
    let Some(body) = made(&body_at) else { return Ok(None) };
    Ok(crate::item_in_body::over_item(&body, item, systems, token, &made)?.map(|o| (body_at, o)))
}

/// A pick whose slot's stock item has no model, kept for after the other picks (`item_files`).
pub(crate) struct Unplaced {
    pub block: Vec<u8>,
    pub id: String,
    pub source: String,
    pub skin: f64,
    pub systems: Vec<String>,
    pub added: HashSet<String>,
    /// its second models (Fluid Frenzy's shoulders wear their water as one): they go in beside it
    pub extras: Vec<String>,
    /// the model an arcana worn with it makes of its own, for the arcana's body
    pub refit: Option<String>,
}

/// What putting an unplaced pick into a model the hero wears made: that model's path, the model,
/// the effects' copies, whether the pick's effects went in with it, and whether its second models did.
pub(crate) type Hosted = (String, Vec<u8>, Vec<(String, Vec<u8>)>, bool, bool);

/// The compiled paths of the stock models a hero's own slots wear, a persona's left out, each with
/// whether the table keeps the stock item apart too (Pudge's hook).
fn plain_models(table: &[u8], hero: &str) -> Result<HashMap<String, bool>, KvError> {
    let items = crate::schema::items_of(table)?;
    let plain = items.iter().filter(|i| !i.model.is_empty() && !crate::item_builder_slots::is_persona_item(i));
    let mut out = HashMap::new();
    for item in plain.filter(|i| i.baseitem || i.prefab.eq_ignore_ascii_case("default_item")) {
        if crate::item_builder_slots::item_heroes(table, item.start)?.iter().any(|h| h == hero) {
            let apart = kept_apart(&table[item.start..item.end]);
            *out.entry(compiled(&normalize_asset_path(&item.model)).to_lowercase()).or_default() |= apart;
        }
    }
    Ok(out)
}

/// The compiled paths of the stock models a hero wears (not a rider's mount), lowercased: an
/// unplaced pick can ride in one of them where the body will not take it.
fn stock_models(table: &[u8], hero: &str) -> Result<Vec<String>, KvError> {
    let mut out = Vec::new();
    for item in crate::schema::items_of(table)?.iter() {
        let stock = item.baseitem || item.prefab.eq_ignore_ascii_case("default_item");
        if !stock || item.model.is_empty() || item.slot.eq_ignore_ascii_case("mount") {
            continue;
        }
        if crate::item_builder_slots::item_heroes(table, item.start)?.iter().any(|h| h == hero) {
            let at = compiled(&normalize_asset_path(&item.model)).to_lowercase();
            if !out.contains(&at) {
                out.push(at);
            }
        }
    }
    Ok(out)
}

/// The model of a pick whose slot's stock item has none (Tidehunter's head and back, Brewmaster's
/// head) put into a model its hero wears: the body, morphs and all (model_merge.rs), and the hero's
/// stock models only where the body will not take it. Sewn with its effects where
/// it can be (item_in_body.rs), else joined bare with its effects left out (a model that moves by
/// itself stands still in there). None where the pick is not one hero's, has to stay a wearable of
/// its own (`stays_apart`: an arcana, an item that changes the motions) or no model takes it.
pub(crate) fn unplaced_into(
    pick: &Unplaced,
    levels: &IndexMap<String, f64>,
    table: Option<&[u8]>,
    made: &dyn Fn(&str) -> Option<Vec<u8>>,
    read: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> Result<Option<Hosted>, String> {
    let current = |at: &str| made(at).or_else(|| read(at));
    let e = |x: KvError| x.to_string();
    let fields = crate::schema::item_fields(&pick.block, 0).map_err(e)?;
    let model = normalize_asset_path(fields.iter().find(|(k, _)| k == "model_player").map_or("", |(_, v)| v));
    if model.is_empty() {
        return Ok(None);
    }
    // one that would stay a wearable of its own (an arcana, an item that changes the motions) has
    // no path to stay under here: it goes in as any other, its motions go on the body
    let heroes = crate::item_builder_slots::item_heroes(&pick.block, 0).map_err(e)?;
    let [hero] = heroes.as_slice() else { return Ok(None) };
    let at = compiled(&model).to_lowercase();
    // a base's copy is in the arcana's style already; else the refit for its body, else its own
    let refit = pick.refit.as_deref().filter(|r| !r.is_empty());
    let item = made(&at).or_else(|| refit.and_then(|r| read(&compiled(r)))).or_else(|| read(&at));
    let Some(mut item) = item else { return Ok(None) };
    // an arcana's piece shows nothing until the game sets the level it is worn at
    if crate::model_bodygroups::at_first_level(&item)? {
        let level = levels.get(hero).copied().filter(|l| *l > 0.0).unwrap_or(1.0);
        item = crate::model_bodygroups::with_arcana_level(&item, level)?.unwrap_or(item);
    }
    let mut hosts: Vec<String> = body_path(read, hero).into_iter().collect();
    if let Some(t) = table {
        for h in stock_models(t, hero).map_err(e)? {
            if !hosts.contains(&h) {
                hosts.push(h);
            }
        }
    }
    let token = crate::item_in_body::pick_token(&pick.id, &at);
    let worn = if pick.skin != 0.0 && !pick.skin.is_nan() {
        crate::model_skin::with_skin(&item, pick.skin as usize).unwrap_or_else(|| item.clone())
    } else {
        item.clone()
    };
    // an effect of another style is in the build already, under the first one's path
    let by_path = |p: &str| made(&p.to_lowercase()).or_else(|| read(p));
    for host_at in hosts {
        let Some(host) = current(&host_at) else { continue };
        let sewn =
            crate::item_in_body::sewn_anyway(&host, &item, pick.skin, &pick.systems, &pick.added, &token, &by_path)?;
        let (mut body, mut files, with_fx) = match sewn {
            Some(s) => (s.body, s.files, true),
            None => match crate::model_merge::merged_model(&host, &worn).ok().flatten() {
                Some(joined) => (joined, Vec::new(), false),
                None => continue,
            },
        };
        let mut all_extras = true;
        let skins = extra_skins(&pick.block).map_err(e)?;
        for extra in &pick.extras {
            let joined =
                second_model(extra, &skins, read).and_then(|x| crate::model_merge::merged_model(&body, &x).ok().flatten());
            match joined {
                Some(j) => body = j,
                None => all_extras = false,
            }
        }
        if hero == crate::schema::io_cube::HERO {
            let orb = made(crate::schema::io_cube::ORB_FILE);
            for (_, file) in files.iter_mut().filter(|(at, _)| at.ends_with("/wisp_ambient_ti7.vpcf_c")) {
                *file = crate::schema::io_cube::with_glow_on_cards(file)?;
            }
            // a game file it cannot read costs Io his look, not everybody else theirs
            let drawn = crate::schema::io_cube::drawn(&worn, &pick.block, &token, orb, read).unwrap_or_default();
            files.extend(drawn.into_iter().flatten());
        }
        match other_bodies(pick, hero, &host_at, made, read)? {
            Some(more) => files.extend(more),
            None => all_extras = false,
        }
        return Ok(Some((host_at, body, files, with_fx, all_extras)));
    }
    Ok(None)
}

fn compiled(p: &str) -> String {
    format!("{}_c", p.strip_suffix("_c").unwrap_or(p))
}

/// The snapshots an item puts in place of the stock item's, as compiled paths: (the stock one, its own).
fn shapes_of(block: &[u8]) -> Result<Vec<(String, String)>, KvError> {
    let mods = modifiers(block)?;
    let path = |f: &Fields, key: &str| truthy(f.get(key)).map(|v| compiled(&normalize_asset_path(v)).to_lowercase());
    Ok(of_type(&mods, "particle_snapshot").filter_map(|f| Some((path(f, "asset")?, path(f, "modifier")?))).collect())
}

/// The effects a stock item plays on the hero who wears it.
fn stock_systems(table: &[u8], id: &str) -> Result<Vec<String>, String> {
    let e = |x: KvError| x.to_string();
    let Some((start, end)) = crate::schema_merge::items_by_id(table).map_err(e)?.find(table, id).map_err(e)? else {
        return Ok(Vec::new());
    };
    Ok(pick_parts(&table[start..end], None, false, 0.0).map_err(e)?.systems)
}

/// The effects a system plays, itself with them, by their compiled paths.
fn played(systems: impl Iterator<Item = String>, read: &dyn Fn(&str) -> Option<Vec<u8>>) -> HashSet<String> {
    let mut left: Vec<String> = systems.collect();
    let mut out = HashSet::new();
    while let Some(system) = left.pop() {
        let at = compiled(&normalize_asset_path(&system)).to_lowercase();
        if !out.insert(at.clone()) {
            continue;
        }
        let named = read(&at).and_then(|f| crate::resource::references(&f).ok()).unwrap_or_default();
        left.extend(named.into_iter().filter(|n| n.to_lowercase().ends_with(".vpcf")));
    }
    out
}

/// The effects of the items the picks stand in for, silent. The hero goes on wearing the stock item,
/// or the bought one the pick was told to go over (Span of Sorrow's wisps behind other wings), with the pick's model under its path, and the item played its effects there: the blue glow
/// of Skywrath Mage's staff on every other staff, Shadow Shaman's lamp at his feet. One the pick
/// plays too stays, and so does one that another stock item plays or that `made` has a file for.
/// A pick sewn into the hero plays a copy of its own there, and its stock item is empty: the same
/// effect played on by that one burned at his feet (the smoke of Chaos Knight's hounds). So did the file
/// such a pick puts in the stock effect's place without playing it (the staff of the Eyriebound Imperator).
/// A stock item with no model of its own goes as quiet: a persona's piece takes the place of Pudge's
/// flies and chain, and they hung on the Toy Butcher. So does one in the list as itself, which says
/// what is left of it: a persona takes Pugna's ambient off.
fn quieted(
    list: &[TablePatch],
    table: Option<&[u8]>,
    made: &dyn Fn(&str) -> bool,
    read: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> Result<Vec<(String, Vec<u8>)>, String> {
    let e = |x: KvError| x.to_string();
    let Some(table) = table else { return Ok(Vec::new()) };
    let picks: Vec<&TablePatch> = list.iter().filter(|p| p.item == Some(true)).collect();
    let in_place: HashSet<&str> = picks.iter().filter(|p| p.item_id.is_some()).map(|p| p.id.as_str()).collect();
    let systems = |block: &[u8]| -> Result<Vec<String>, String> {
        let made = modifiers(block).map_err(e)?;
        Ok(of_type(&made, "particle_create").filter_map(|f| truthy(f.get("modifier")).cloned()).collect())
    };
    let copied = |pick: &TablePatch, system: &str| {
        let token = crate::item_in_body::pick_token(&pick.id, pick.own.as_deref().unwrap_or_default());
        let folder = crate::particle_surface::item_scope(&token).folder;
        made(&compiled(&crate::particle_surface::copy_of(&normalize_asset_path(system), &folder)))
    };
    let mut sewn: HashSet<&str> = HashSet::new();
    for pick in picks.iter().filter(|p| in_place.contains(p.id.as_str())) {
        if systems(&pick.block)?.iter().any(|s| copied(pick, s)) {
            sewn.insert(&pick.id);
        }
    }
    let (mut gone, mut kept, mut empty) = (Vec::new(), Vec::new(), HashSet::new());
    for item in crate::schema::items_of(table).map_err(e)?.iter() {
        let stock = item.baseitem || item.prefab.eq_ignore_ascii_case("default_item");
        if !(stock || in_place.contains(item.id.as_str())) || !item.has_visuals {
            continue;
        }
        let own = systems(&table[item.start..item.end])?;
        if sewn.contains(item.id.as_str()) {
            empty.extend(own.iter().map(|s| compiled(&normalize_asset_path(s)).to_lowercase()));
        }
        if in_place.contains(item.id.as_str()) { &mut gone } else { &mut kept }.extend(own);
    }
    for pick in picks {
        kept.extend(systems(&pick.block)?.into_iter().filter(|s| !copied(pick, s)));
        kept.extend(pick.added.iter().flatten().cloned());
    }
    let kept = played(kept.into_iter(), read);
    let mut out: Vec<(String, Vec<u8>)> = Vec::new();
    for at in unique(gone.iter().map(|s| compiled(&normalize_asset_path(s)).to_lowercase())) {
        if kept.contains(&at) || (made(&at) && !empty.contains(&at)) {
            continue;
        }
        if let Some(silent) = read(&at).and_then(|f| crate::map_optimize::silent_particle(&f).ok()) {
            out.push((at, silent));
        }
    }
    Ok(out)
}

/// Puts the effects an item has for wearing it with another one of the hero's (particle_combined:
/// the arcana's Chronosphere over the one Mace of Aeons brings) in the place of that one's own: under
/// its path, for a hero who wears it in Dota, and wherever a pick here put it. Says which picks have
/// one the game has no file for.
fn pair_effects(
    list: &[TablePatch],
    entries: &mut IndexMap<String, Entry>,
    read: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> Result<Vec<LeftBehind>, String> {
    let picks = || list.iter().filter(|p| p.item == Some(true));
    let mut left = Vec::new();
    for patch in picks() {
        let mut lost = false;
        for f in of_type(&modifiers(&patch.block).map_err(|e| e.to_string())?, "particle_combined") {
            let (Some(of), Some(both)) = (truthy(f.get("asset")), truthy(f.get("modifier"))) else { continue };
            let [of, both] = [of, both].map(|p| compiled(&normalize_asset_path(p).to_lowercase()));
            let Some(file) = read(&both) else {
                lost = true;
                continue;
            };
            let mut places = vec![of.clone()];
            if let Some(one) = read(&of) {
                let brought = picks().flat_map(|p| p.assets.as_deref().unwrap_or(&[]));
                places.extend(brought.filter(|en| *en.data == *one).map(|en| en.path().to_lowercase()));
            }
            for at in places {
                entries.insert(at.clone(), entry_at(&at, file.clone().into()));
            }
        }
        if lost && !patch.based {
            let source = if patch.source.is_empty() { patch.id.clone() } else { patch.source.clone() };
            left.push(LeftBehind { source, what: vec!["its paired effects".into()] });
        }
    }
    Ok(left)
}

/// The list a table build made, as one pak's files. `read`: a file of the game's pak01, for the
/// models the picks did not already copy; `beneath`: files that go in after the picks' (the bases).
pub fn item_files(
    list: &[TablePatch],
    beneath: &[Entry],
    read: &dyn Fn(&str) -> Option<Vec<u8>>,
    shared: Option<&FilesShared>,
) -> Result<ItemFiles, String> {
    let e = |x: KvError| x.to_string();
    let mut entries: IndexMap<String, Entry> = IndexMap::new();
    let mut left: Vec<LeftBehind> = Vec::new();
    let mut bodies: IndexMap<String, Vec<String>> = IndexMap::new();
    let mut looks: IndexMap<String, usize> = IndexMap::new();
    let mut hidden: IndexMap<String, IndexMap<String, f64>> = IndexMap::new();
    // couriers' effects the person added, by hero: they go on the body (and its mount), as a
    // courier wears them, where dota-studio puts them too
    let mut hero_fx: IndexMap<String, Vec<String>> = IndexMap::new();
    // the effects of a pick with no stock path (a body arcana), by hero: they go on the body alone
    let mut body_fx: IndexMap<String, Vec<String>> = IndexMap::new();
    // the effects of a pick that dresses another form of the hero, by the form's path
    let mut form_fx: IndexMap<String, Vec<String>> = IndexMap::new();
    // the stock paths an item sewn into its body left with nothing to draw
    let mut emptied: HashSet<String> = HashSet::new();
    // the picks sewn into a body here that the game would sew in itself: the body's path and the model
    let mut in_its_place: Vec<(String, Vec<u8>)> = Vec::new();
    let mut table: Option<Vec<u8>> = None;
    let mut unplaced: Vec<Unplaced> = Vec::new();
    // the sprite sheet, portraits and soundevents of the item picks alone, in place of the table's copy
    let own: HashSet<String> = shared.map(|s| s.paths.iter().cloned().collect()).unwrap_or_default();
    for en in shared.map(|s| s.entries.as_slice()).unwrap_or(&[]) {
        entries.insert(en.path().to_lowercase(), en.clone());
    }
    // a body or a model the picks did not bring is the arcana base's where it has one, then the game's
    let under: HashMap<String, Vec<u8>> =
        beneath.iter().map(|en| (en.path().to_lowercase(), en.data.to_vec())).collect();
    // the arcana level each hero wears, by the whole outfit: an effect of a piece may be for one level
    let mut levels: IndexMap<String, f64> = IndexMap::new();
    for patch in list.iter().filter(|p| p.item == Some(true)) {
        let level = arcana_level(&patch.block).map_err(e)?;
        if level > 0.0 {
            for hero in crate::item_builder_slots::item_heroes(&patch.block, 0).map_err(e)? {
                let worn = levels.entry(hero).or_default();
                *worn = worn.max(level);
            }
        }
    }
    let level_of = |block: &[u8]| -> Result<f64, String> {
        let heroes = crate::item_builder_slots::item_heroes(block, 0).map_err(e)?;
        Ok(heroes.iter().filter_map(|h| levels.get(h)).fold(0.0, |a, b| a.max(*b)))
    };
    // what the picks set on their own effects, by the effect's compiled path
    let mut points: IndexMap<String, Vec<Point>> = IndexMap::new();
    for patch in list.iter().filter(|p| p.item == Some(true)) {
        let drawn = pick_parts(&patch.block, None, false, level_of(&patch.block)?).map_err(e)?.systems;
        let drawn: Vec<String> = drawn.iter().map(|s| compiled(&normalize_asset_path(s).to_lowercase())).collect();
        for (at, point) in points_of(&visuals_of(&patch.block).map_err(e)?)? {
            if drawn.contains(&at) {
                points.entry(at).or_default().push(point);
            }
        }
    }
    let game = read;
    let read = |p: &str| {
        let file = game(p)?;
        let set = points.get(&p.to_lowercase()).and_then(|v| with_points(&file, v).ok());
        Some(set.unwrap_or(file))
    };
    let read: &dyn Fn(&str) -> Option<Vec<u8>> = &read;
    let units = std::cell::OnceCell::new();
    let units = || units.get_or_init(|| game("scripts/npc/npc_units.txt").unwrap_or_default()).as_slice();
    for patch in list {
        let source = if patch.source.is_empty() { patch.id.clone() } else { patch.source.clone() };
        // a persona, worn through the table; what is not a pick at all, a mod's block, the caller counts itself
        if patch.item != Some(true) {
            if patch.added.is_some() {
                left.push(LeftBehind { source, what: vec!["its persona".into()] });
            } else if let Some(look) = &patch.look {
                if table.is_none() {
                    table = read(crate::schema::SCHEMA_REL);
                }
                let made = match &table {
                    Some(t) => crate::courier_models::unit_look(t, read, look)?,
                    None => Default::default(),
                };
                for en in made.entries {
                    entries.entry(en.path().to_lowercase()).or_insert(en);
                }
                if !made.left.is_empty() {
                    left.push(LeftBehind { source, what: made.left });
                }
            }
            continue;
        }
        let pick_own = patch.own.as_deref().filter(|o| !o.is_empty());
        let level = level_of(&patch.block)?;
        let Parts { mut systems, mut skin, mut motions, mut groups, mut extras, left: mut what } =
            pick_parts(&patch.block, pick_own, patch.unplaced == Some(true), level).map_err(e)?;
        for (plain, hex) in hexes_of(&patch.block).map_err(e)? {
            let to = compiled(&plain);
            match read(&compiled(&hex)) {
                Some(data) => {
                    // the server sends a motion by its number in the plain model
                    let data = read(&to).and_then(|p| numbered_as(&data, &p)).unwrap_or(data);
                    let made = Entry { data: data.into(), ..entry_at(&to, crate::vpk::empty()) };
                    entries.entry(to.to_lowercase()).or_insert(made);
                }
                None => what.push("its hex model".into()),
            }
        }
        // an arcana with its base here is the base's files, made with the arcana's material, motions
        // and paired effects in them: its block in items_game is not taken apart on top of them.
        // The effects it hangs on the hero are in the table alone, so those still go on.
        if patch.based {
            skin = 0.0;
            motions.clear();
            groups.clear();
            extras.clear();
            // but a piece whose slot's stock item has no model has no path in the base either
            // (Planetfall's head): it goes into the body below, or is said to be left out
            what.retain(|w| patch.unplaced == Some(true) && (w == "its model" || w == "its effect"));
        }
        for en in patch.assets.as_deref().unwrap_or(&[]) {
            let p = en.path().to_lowercase();
            if !own.contains(&p) && !entries.contains_key(&p) {
                entries.insert(p, en.clone());
            }
        }
        // the item's own shape for an effect made over the stock item (particle_snapshot): the glow of
        // Juggernaut's Juljae Sword is at its hilt, and along the blade in the stock shape
        for (stock, own) in shapes_of(&patch.block).map_err(e)? {
            if !entries.contains_key(&stock) && !under.contains_key(&stock) {
                if let Some(file) = read(&own) {
                    entries.insert(stock.clone(), entry_at(&stock, file.into()));
                }
            }
        }
        // a courier's effect the person added goes on the hero's whole body, not on the item
        let added_all: HashSet<String> = patch.added.iter().flatten().map(|s| s.to_lowercase()).collect();
        // and a pick with no stock path of its own (a body arcana in the hero's base slot) wears all
        // of its effects there: by the table the game hangs them on the hero, and without a path
        // they were left out ("without the table has not got its effect"), the arcana's aura lost
        // so does a pick whose model is the game's empty one (Axe Unleashed's torso and fists), which
        // can hold none. Its block names the stock path by now, so the file itself says it
        let nothing = pick_own.is_some_and(|o| {
            let at = o.to_lowercase();
            let empty = || read(&compiled(crate::loadout_pedestal::EMPTY_MODEL));
            entries.get(&at).is_some_and(|en| empty().is_some_and(|m| *en.data == *m))
        });
        if !systems.is_empty() && (nothing || on_body_alone(&patch.block, pick_own, patch.unplaced == Some(true)).map_err(e)?) {
            what.retain(|w| w != "its effect");
            // the pick's block went without the file swaps, so its own entry says which form it dresses
            if table.is_none() {
                table = read(crate::schema::SCHEMA_REL);
            }
            let entry = match (&table, &patch.item_id) {
                (Some(t), Some(id)) => {
                    crate::schema_merge::items_by_id(t).map_err(e)?.find(t, id).map_err(e)?.map(|(s, end)| &t[s..end])
                }
                _ => None,
            };
            if let Some(form) = form_of(entry.unwrap_or(&patch.block)).map_err(e)? {
                let list = form_fx.entry(form).or_default();
                let of_form = |s: &&String| !(added_all.contains(&s.to_lowercase()) && crate::item_in_body::on_hero(s));
                for s in systems.iter().filter(of_form) {
                    if !list.contains(s) {
                        list.push(s.clone());
                    }
                }
                let own: HashSet<String> = list.iter().cloned().collect();
                systems.retain(|s| !own.contains(s));
            }
            for hero in crate::item_builder_slots::item_heroes(&patch.block, 0).map_err(e)? {
                let list = body_fx.entry(hero).or_default();
                for s in &systems {
                    if !list.contains(s) {
                        list.push(s.clone());
                    }
                }
            }
            systems.clear();
        }
        let courier: Vec<String> = systems
            .iter()
            .filter(|s| added_all.contains(&s.to_lowercase()) && crate::item_in_body::on_hero(s))
            .cloned()
            .collect();
        if !courier.is_empty() {
            systems.retain(|s| !courier.contains(s));
            for hero in crate::item_builder_slots::item_heroes(&patch.block, 0).map_err(e)? {
                let list = hero_fx.entry(hero).or_default();
                for s in &courier {
                    if !list.contains(s) {
                        list.push(s.clone());
                    }
                }
            }
        }
        // a pick for a slot whose stock item has no model (Tidehunter's head and back, Brewmaster's
        // head) has no path to go under: after the other picks, so none writes over it, its model
        // goes into a model the hero wears instead of being left out
        if patch.unplaced == Some(true) && pick_own.is_none() {
            unplaced.push(Unplaced {
                block: patch.block.clone(),
                id: patch.id.clone(),
                source: source.clone(),
                skin,
                systems: systems.clone(),
                added: added_all.clone(),
                extras: extras.clone(),
                refit: patch.refit.clone(),
            });
        }
        if let Some(own) = pick_own.filter(|_| !systems.is_empty() || skin != 0.0) {
            let at = own.to_lowercase();
            // an effect the person added spreads over the item; the item's own was made for it
            let added: HashSet<String> = patch.added.iter().flatten().map(|s| s.to_lowercase()).collect();
            // an arcana's piece is in its base, whose copy the pick left its path to
            let of_base = || under.get(&at).filter(|_| patch.based).map(|d| entry_at(own, d.clone().into()));
            // a stock item worn as itself brings no copy of its model
            let itself = || {
                let own_model = patch.item_id.as_deref() == Some(patch.id.as_str());
                own_model.then(|| under.get(&at).cloned().or_else(|| read(&at))).flatten().map(|d| entry_at(own, d.into()))
            };
            let entry = entries.get(&at).cloned().or_else(of_base).or_else(itself);
            if table.is_none() {
                table = read(crate::schema::SCHEMA_REL);
            }
            // what a rider sits on is sewn in as well: Mirana rode off without the glow of her mount
            let (sewn_by_game, apart_by_game) = match &table {
                Some(t) => match crate::schema_merge::items_by_id(t).map_err(e)?.find(t, &patch.id).map_err(e)? {
                    Some((s, end)) => (!kept_apart(&t[s..end]), kept_apart(&t[s..end])),
                    None => (false, false),
                },
                None => (false, false),
            };
            let sewn = match &entry {
                Some(en) if systems.iter().any(|s| added.contains(&s.to_lowercase())) => {
                    // what the item does is in its own entry: the pick's block went without the file swaps
                    if table.is_none() {
                        table = read(crate::schema::SCHEMA_REL);
                    }
                    let apart = match (&table, &patch.item_id) {
                        (Some(t), Some(id)) => {
                            match crate::schema_merge::items_by_id(t).map_err(e)?.find(t, id).map_err(e)? {
                                Some((s, end)) => crate::item_in_body::stays_apart(&t[s..end]),
                                None => true,
                            }
                        }
                        _ => crate::item_in_body::stays_apart(&patch.block),
                    };
                    if apart {
                        None
                    } else {
                        sew_in(&patch.block, &patch.id, &at, en, skin, &systems, &added, &entries, &under, read, false)?
                    }
                }
                Some(en)
                    if patch.based && systems.iter().any(|s| crate::item_in_body::rides_its_bones(s, read)) =>
                {
                    // the choice of the level goes in with it: in the body no level is set on it
                    let leveled = crate::model_bodygroups::with_arcana_level(&en.data, level.max(1.0))?;
                    let item = leveled.map_or_else(|| en.clone(), |m| entry_at(own, m.into()));
                    // one that moves by itself as well, where the game would sew it in (Juggernaut's mask)
                    let anyway = sewn_by_game;
                    sew_in(&patch.block, &patch.id, &at, &item, skin, &systems, &added, &entries, &under, read, anyway)?
                }
                // the game sews in what goes under this stock path, and the item's points stay behind
                // (and what it moves by itself: Ember Spirit's nunchaku hung in the air)
                Some(en)
                    if sewn_by_game
                        && (crate::item_in_body::moves_by_itself(&en.data)
                            || systems.iter().any(|s| crate::item_in_body::rides_its_bones(s, read))) =>
                {
                    // the choice of the level goes in with it, as above
                    let leveled = crate::model_bodygroups::with_arcana_level(&en.data, level.max(1.0))?;
                    let item = leveled.map_or_else(|| en.clone(), |m| entry_at(own, m.into()));
                    sew_in(&patch.block, &patch.id, &at, &item, skin, &systems, &added, &entries, &under, read, true)?
                }
                _ => None,
            };
            // one that hangs on the hero goes on his own list: he is no parent of what is sewn into him,
            // and an item kept apart plays it twice, on him and where the item was made (the flame of
            // Pudge's hook burned beside him as well)
            if sewn.is_none() && (sewn_by_game || apart_by_game) {
                let scope = crate::particle_surface::item_scope(&crate::item_in_body::pick_token(&patch.id, &at));
                let heroes = crate::item_builder_slots::item_heroes(&patch.block, 0).map_err(e)?;
                let mut on_him = Vec::new();
                for s in systems.iter().filter(|s| !added.contains(&s.to_lowercase())) {
                    // the points of an item kept apart are its own; a picture bent by bones goes by the
                    // hero's already, he is what the effect hangs on
                    let on_item = match apart_by_game {
                        true => crate::item_in_body::hangs_on_item(s, read),
                        false => crate::item_in_body::rides_its_bones(s, read),
                    };
                    if on_item || !crate::item_in_body::hangs_on_wearer(s, read) {
                        continue;
                    }
                    let mut r = |p: &str| {
                        let at = p.to_lowercase();
                        entries.get(&at).map(|en| en.data.to_vec()).or_else(|| under.get(&at).cloned()).or_else(|| read(p))
                    };
                    let rework = Rework { body: Some(Default::default()), ..Rework::default() };
                    let Some((root, files)) = crate::particle_surface::scoped_system(&mut r, s, &scope, &rework)? else {
                        continue;
                    };
                    for (p, d) in files {
                        entries.insert(p.to_lowercase(), entry_at(&p, d.into()));
                    }
                    for hero in &heroes {
                        hero_fx.entry(hero.clone()).or_default().push(root.clone());
                    }
                    on_him.push(s.clone());
                }
                systems.retain(|s| !on_him.contains(s));
            }
            if let Some((body_at, sewn)) = sewn {
                for (p, d) in sewn.files {
                    entries.insert(p.to_lowercase(), entry_at(&p, d.into()));
                }
                entries.insert(body_at.clone(), entry_at(&body_at, sewn.body.into()));
                emptied.insert(at.clone());
                if let Some(en) = entry.as_ref().filter(|_| sewn_by_game && !patch.based && !kept_apart(&patch.block)) {
                    let worn = (skin != 0.0).then(|| crate::model_skin::with_skin(&en.data, skin as usize)).flatten();
                    in_its_place.push((body_at.clone(), worn.unwrap_or_else(|| en.data.to_vec())));
                }
                entries.insert(at, entry_at(own, sewn.empty_item.into()));
            } else if let Some(entry) = entry {
                let mut roots = Vec::new();
                // a set of this pick alone, as one sewn into the body has: a moving item keeps its own model
                let token = crate::item_in_body::pick_token(&patch.id, &at);
                let scope = crate::particle_surface::item_scope(&token);
                let spread: Vec<String> = systems.iter().filter(|s| added.contains(&s.to_lowercase())).cloned().collect();
                if let Some((body_at, (body, files))) =
                    over_in_body(&patch.block, &token, &entry.data, &spread, &entries, &under, read)?
                {
                    for (p, d) in files {
                        entries.insert(p.to_lowercase(), entry_at(&p, d.into()));
                    }
                    entries.insert(body_at.clone(), entry_at(&body_at, body.into()));
                    systems.retain(|s| !added.contains(&s.to_lowercase()));
                }
                // the stock item the game goes on wearing plays it itself: in the model as well, it
                // shows nowhere (the glow of Kunkka's swords)
                if table.is_none() {
                    table = read(crate::schema::SCHEMA_REL);
                }
                let stock = match &table {
                    Some(t) if patch.item_id.as_deref() != Some(patch.id.as_str()) => stock_systems(t, &patch.id)?,
                    _ => Vec::new(),
                };
                let twice = |s: &String| stock.iter().any(|o| o.eq_ignore_ascii_case(s)) && !added.contains(&s.to_lowercase());
                for s in systems.iter().filter(|s| !twice(s)) {
                    let copy = if added.contains(&s.to_lowercase()) {
                        let mut r = |p: &str| read(p);
                        crate::particle_surface::surface_system_in(&mut r, s, &scope)?
                    } else {
                        None
                    };
                    match copy {
                        Some((root, files)) => {
                            for (p, d) in files {
                                entries.insert(p.to_lowercase(), entry_at(&p, d.into()));
                            }
                            roots.push(root);
                        }
                        None => roots.push(s.clone()),
                    }
                }
                let refs: Vec<&str> = roots.iter().map(String::as_str).collect();
                match worn_model(&entry.data, skin, &refs, &scope.set) {
                    Some(worn) => {
                        entries.insert(at, entry_at(&entry.path(), worn.into()));
                    }
                    None if !systems.is_empty() => what.push("its effect".into()),
                    None => {}
                }
            } else if !systems.is_empty() {
                what.push("its effect".into());
            }
        }
        if pick_own.is_some() && table.is_none() {
            let t = read(crate::schema::SCHEMA_REL).ok_or_else(|| "the game has no item table".to_string())?;
            table = Some(t);
        }
        let stock = match (pick_own, &table) {
            (Some(own), Some(t)) => {
                match crate::schema_merge::items_by_id(t).map_err(e)?.find(t, &patch.id).map_err(e)? {
                    Some((s, end)) => {
                        let set = crate::particle_surface::item_scope(&crate::item_in_body::pick_token(&patch.id, own)).set;
                        if patch.item_id.as_deref() != Some(patch.id.as_str()) && !patch.based {
                            for (at, file) in other_forms(&patch.block, &t[s..end], skin, &set, read).map_err(e)? {
                                let at = at.to_lowercase();
                                if !entries.contains_key(&at) {
                                    entries.insert(at.clone(), entry_at(&at, file.into()));
                                }
                            }
                        }
                        extras_of(&t[s..end]).map_err(e)?
                    }
                    None => Vec::new(),
                }
            }
            _ => Vec::new(),
        };
        let (under, merged) = extra_places(&stock, &extras);
        let skins = extra_skins(&patch.block).map_err(e)?;
        for u in under {
            let at = compiled(&u.path).to_lowercase();
            let file = u.model.as_deref().map_or_else(|| read(&at), |m| second_model(m, &skins, read));
            let put = match (file, &u.model) {
                (Some(f), Some(_)) => Some(f),
                (Some(f), None) => crate::model_bodygroups::without_meshes(&f)?,
                (None, _) => None,
            };
            match put {
                Some(p) => {
                    entries.insert(at.clone(), entry_at(&at, p.into()));
                }
                None => what.push("a second model".into()),
            }
        }
        if !merged.is_empty() {
            let at = pick_own.map(str::to_lowercase);
            let entry = at.as_ref().and_then(|a| entries.get(a)).cloned();
            for extra in &merged {
                let second = second_model(extra, &skins, read);
                let current = at.as_ref().and_then(|a| entries.get(a));
                // a model this cannot read stays out, and the window says so
                let joined = match (current, &second) {
                    (Some(c), Some(s)) => crate::model_merge::merged_model(&c.data, s).ok().flatten(),
                    _ => None,
                };
                match (joined, &at, &entry) {
                    (Some(j), Some(a), Some(en)) => {
                        entries.insert(a.clone(), entry_at(&en.path(), j.into()));
                    }
                    _ => what.push("a second model".into()),
                }
            }
        }
        // a pick colours the hero himself, one with a model of its own as well: the paint on the face
        // under Lina's Calavera head, the blue beast under the Snowbeast's. One whose base is here has
        // it in the base's files, one that brings another body has no use for the plain one, and a
        // persona's item colours the persona
        let plain = !patch.based && !of_persona(&patch.block).map_err(e)?;
        let look = if plain && of_type(&modifiers(&patch.block).map_err(e)?, "entity_model").next().is_none() {
            body_skin(&patch.block).map_err(e)?
        } else {
            0
        };
        if look > 0 {
            for hero in crate::item_builder_slots::item_heroes(&patch.block, 0).map_err(e)? {
                // the sets of an arcana's body are its own styles
                if (pick_own.is_some() || patch.unplaced == Some(true)) && levels.contains_key(&hero) {
                    continue;
                }
                bodies.entry(hero.clone()).or_default();
                looks.insert(hero, look);
            }
        }
        if !motions.is_empty() {
            for hero in crate::item_builder_slots::item_heroes(&patch.block, 0).map_err(e)? {
                let list = bodies.entry(hero).or_default();
                for m in &motions {
                    if !list.contains(m) {
                        list.push(m.clone());
                    }
                }
            }
        }
        if !groups.is_empty() {
            let fields = crate::schema::item_fields(&patch.block, 0).map_err(e)?;
            let mine = normalize_asset_path(fields.iter().find(|(k, _)| k == "model_player").map_or("", |(_, v)| v));
            for g in &groups {
                // the item's own model goes under its stock path; a hero's body, or an arcana's, stays where it is
                let model = match pick_own {
                    Some(o) if g.model == mine => o.to_string(),
                    _ => g.model.clone(),
                };
                let at = compiled(&model.to_lowercase());
                hidden.entry(at).or_default().insert(g.group.clone(), g.value);
            }
        }
        for (at, size) in unit_sizes(&patch.block, units()).map_err(e)? {
            // a unit the item only sizes keeps its plain model, which is everyone's
            let brought = patch.assets.as_deref().unwrap_or(&[]).iter().any(|a| a.path().eq_ignore_ascii_case(&at));
            let Some(en) = entries.get_mut(&at).filter(|_| brought) else { continue };
            match crate::model_scale::scale_model(&en.data, size) {
                Ok(sized) => en.data = sized.into(),
                Err(_) => what.push("its size".into()),
            }
        }
        if !what.is_empty() {
            left.push(LeftBehind { source, what });
        }
    }
    let current = |entries: &IndexMap<String, Entry>, at: &str| {
        entries.get(at).map(|en| en.data.to_vec()).or_else(|| under.get(at).cloned()).or_else(|| read(at))
    };
    if !unplaced.is_empty() && table.is_none() {
        table = read(crate::schema::SCHEMA_REL);
    }
    for pick in &unplaced {
        let now = |at: &str| entries.get(at).map(|en| en.data.to_vec()).or_else(|| under.get(at).cloned());
        let Some((host_at, host, files, with_fx, with_extras)) = unplaced_into(pick, &levels, table.as_deref(), &now, read)?
        else {
            continue;
        };
        for (p, d) in files {
            entries.insert(p.to_lowercase(), entry_at(&p, d.into()));
        }
        entries.insert(host_at.clone(), entry_at(&host_at, host.into()));
        if let Some(l) = left.iter_mut().find(|l| l.source == pick.source) {
            l.what.retain(|w| {
                w != "its model" && (!with_fx || w != "its effect") && (!with_extras || w != "a second model")
            });
        }
        left.retain(|l| !l.what.is_empty());
    }
    for (hero, motions) in &bodies {
        let at = body_path(read, hero)?;
        let Some(body) = current(&entries, &at) else { continue };
        let mut made = Ok(body);
        for m in motions {
            made = made.and_then(|b| crate::arcana::as_model(&b, Some(m)));
        }
        if let Some(look) = looks.get(hero) {
            made = made.map(|b| crate::model_skin::with_skin(&b, *look).unwrap_or(b));
        }
        match made {
            Ok(b) => {
                entries.insert(at.clone(), entry_at(&at, b.into()));
            }
            Err(_) => left.push(LeftBehind { source: hero.clone(), what: vec!["its motions".into()] }),
        }
    }
    // with the table the game sets every wearable's "arcana" group to the level the hero wears.
    // Without it Planetfall's own arms and totem stayed on the empty choice
    if !levels.is_empty() && table.is_none() {
        table = read(crate::schema::SCHEMA_REL);
    }
    if let Some(t) = &table {
        for (hero, level) in &levels {
            for at in stock_models(t, hero).map_err(e)? {
                let Some(model) = current(&entries, &at) else { continue };
                if let Some(m) = crate::model_bodygroups::with_arcana_level(&model, *level)? {
                    entries.insert(at.clone(), entry_at(&at, m.into()));
                }
            }
        }
    }
    // a piece of a hero who wears no arcana has its choices too, and shows its own default one
    for patch in list.iter().filter(|p| p.item == Some(true)) {
        let Some(at) = patch.own.as_deref().filter(|o| !o.is_empty()).map(str::to_lowercase) else { continue };
        let heroes = crate::item_builder_slots::item_heroes(&patch.block, 0).map_err(e)?;
        if heroes.iter().any(|h| levels.contains_key(h)) {
            continue;
        }
        let Some(model) = entries.get(&at).filter(|_| at.ends_with(".vmdl_c")).map(|en| en.data.clone()) else { continue };
        if let Ok(Some(m)) = crate::model_bodygroups::settled(&model) {
            entries.insert(at.clone(), entry_at(&at, m.into()));
        }
    }
    for (at, groups) in &hidden {
        let shown = match current(&entries, at) {
            Some(model) => crate::model_bodygroups::with_bodygroups(&model, groups)?,
            None => None,
        };
        match shown {
            Some(s) => {
                entries.insert(at.clone(), entry_at(at, s.into()));
            }
            None => left.push(LeftBehind { source: at.clone(), what: vec!["the hero parts it hides".into()] }),
        }
    }
    // couriers' effects on the body, and on the hero's stock mount unless an item sewn in took its place
    for (hero, systems) in &hero_fx {
        let mut hosts = vec![fx_host(read, hero)?];
        if table.is_none() {
            table = read(crate::schema::SCHEMA_REL);
        }
        if let Some(t) = &table {
            hosts.extend(stock_mounts(t, hero).map_err(e)?.into_iter().filter(|m| !emptied.contains(m)));
        }
        let refs: Vec<&str> = systems.iter().map(String::as_str).collect();
        for at in hosts {
            let Some(model) = current(&entries, &at) else { continue };
            match crate::model_particles::with_more_particles(&model, &refs) {
                Some(m) => {
                    entries.insert(at.clone(), entry_at(&at, m.into()));
                }
                None => left.push(LeftBehind { source: hero.clone(), what: vec!["its courier effect".into()] }),
            }
        }
    }
    // a body arcana's own effects on the body, and a form's on the form
    let on_bodies = body_fx.iter().filter(|(_, s)| !s.is_empty()).map(|(hero, s)| Ok((hero, fx_host(read, hero)?, s)));
    let on_forms = form_fx.iter().map(|(at, s)| Ok((at, at.clone(), s)));
    for found in on_bodies.chain(on_forms).collect::<Vec<Result<_, String>>>() {
        let (hero, at, systems) = found?;
        let Some(model) = current(&entries, &at) else { continue };
        let refs: Vec<&str> = systems.iter().map(String::as_str).collect();
        match crate::model_particles::with_more_particles(&model, &refs) {
            Some(m) => {
                entries.insert(at.clone(), entry_at(&at, m.into()));
            }
            None => left.push(LeftBehind { source: hero.clone(), what: vec!["its effect".into()] }),
        }
    }
    left.extend(pair_effects(list, &mut entries, read)?);
    for (at, set) in &points {
        if let Some(made) = current(&entries, at).and_then(|file| with_points(&file, set).ok()) {
            entries.insert(at.to_string(), entry_at(at, made.into()));
        }
    }
    if table.is_none() && list.iter().any(|p| p.item == Some(true) && p.item_id.is_some()) {
        table = read(crate::schema::SCHEMA_REL);
    }
    for (at, file) in quieted(list, table.as_deref(), &|p| entries.contains_key(p) || under.contains_key(p), read)? {
        entries.insert(at.clone(), entry_at(&at, file.into()));
    }
    for en in beneath {
        let p = en.path().to_lowercase();
        if !entries.contains_key(&p) {
            entries.insert(p, en.clone());
        }
    }
    // the game draws what it sews in with the body's material and the piece's own pictures; in the body
    // from the start a piece keeps a material of its own, and Spectre's Soul Diffuser turned red
    let mut drawn: HashSet<String> = HashSet::new();
    for (body_at, model) in &in_its_place {
        let first = |model: &[u8]| crate::model_parts::materials_drawn(model).unwrap_or_default();
        let Some(body) = current(&entries, body_at) else { continue };
        let Some(of_body) = first(&body).first().and_then(|m| current(&entries, &compiled(m).to_lowercase())) else { continue };
        for material in first(model) {
            let to = compiled(&material).to_lowercase();
            if !drawn.insert(to.clone()) {
                continue;
            }
            if let Some(made) = current(&entries, &to).and_then(|own| crate::model_combine::drawn_as(&of_body, &own)) {
                entries.insert(to.clone(), entry_at(&to, made.into()));
            }
        }
    }
    // the table keeps such an item out of the one model a match sews a hero into, and under a stock
    // item's path it is sewn in: the body then says that every piece keeps a material of its own
    let mut sewn = std::collections::BTreeSet::new();
    for patch in list.iter().filter(|p| p.item == Some(true)) {
        if kept_apart(&patch.block) {
            sewn.extend(crate::item_builder_slots::item_heroes(&patch.block, 0).map_err(e)?);
        }
    }
    for hero in &sewn {
        let Ok(at) = body_path(read, hero) else { continue };
        let Some(body) = current(&entries, &at) else { continue };
        if let Ok(Some(m)) = crate::model_combine::with_own_materials(&body) {
            entries.insert(at.clone(), entry_at(&at, m.into()));
        } else {
            continue;
        }
        // the pieces the game does sew in go by the body's material still; one looks different only
        // where an arcana has changed the body's
        if !levels.contains_key(hero) {
            continue;
        }
        let first = |model: &[u8]| crate::model_parts::materials_drawn(model).unwrap_or_default();
        let Some(of_body) = first(&body).first().and_then(|m| read(&compiled(m))) else { continue };
        let Some(t) = &table else { continue };
        let plain = plain_models(t, hero).map_err(e)?;
        for piece in stock_models(t, hero).map_err(e)? {
            let Some(stock_apart) = plain.get(&piece) else { continue };
            let pick = list.iter().find(|p| p.own.as_deref().is_some_and(|o| o.eq_ignore_ascii_case(&piece)));
            let apart = pick.map_or(*stock_apart, |p| kept_apart(&p.block));
            if apart || under.contains_key(&piece) || emptied.contains(&piece) {
                continue;
            }
            let Some(model) = current(&entries, &piece) else { continue };
            for material in first(&model) {
                let to = compiled(&material).to_lowercase();
                if entries.contains_key(&to) {
                    continue;
                }
                if let Some(made) = read(&to).and_then(|own| crate::model_combine::drawn_as(&of_body, &own)) {
                    entries.insert(to.clone(), entry_at(&to, made.into()));
                }
            }
        }
    }
    Ok(ItemFiles { entries: entries.into_values().collect(), left })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mark_of_nought_does_not_keep_an_item_apart() {
        assert!(kept_apart(b"\"visuals\" { \"skip_model_combine\"\t\t\"1\" }"));
        assert!(!kept_apart(b"\"visuals\" { \"skip_model_combine\"\t\t\"0\" }"));
        assert!(!kept_apart(b"\"visuals\" { }"));
    }

    #[test]
    fn an_item_with_no_visuals_sets_no_points() {
        let item = b"\"19157\"\n{\n\t\"name\"\t\"A plain cape\"\n}";
        assert_eq!(points_in_style(item, 1).unwrap(), vec![]);
    }

    #[test]
    fn a_body_arcana_with_no_model_wears_its_effects_on_the_body() {
        let body_arcana = b"\"9059\"\n{\n\t\"item_slot\"\t\t\"hero_base\"\n\t\"prefab\"\t\t\"wearable\"\n}";
        let wearable = b"\"9021\"\n{\n\t\"item_slot\"\t\t\"head\"\n\t\"model_player\"\t\t\"models/items/x/x.vmdl\"\n}";
        assert!(on_body_alone(body_arcana, None, false).unwrap());
        // an item with a model keeps its effects on its model, wherever that goes
        assert!(!on_body_alone(wearable, None, false).unwrap());
        assert!(!on_body_alone(wearable, Some("models/heroes/x/x_head.vmdl_c"), false).unwrap());
        // a model the slot has no place for is reported as such, not moved to the body
        assert!(!on_body_alone(body_arcana, None, true).unwrap());
    }

    #[test]
    fn the_body_wears_the_set_of_the_style_worn() {
        let of = |mods: &str| {
            body_skin(format!("\"9050\"\n{{\n\t\"visuals\"\n\t{{\n{mods}\t}}\n}}").as_bytes()).unwrap()
        };
        let skin = |n: u8, set: u8, style: &str| {
            format!("\t\t\"asset_modifier{n}\"\n\t\t{{\n\t\t\t\"type\"\t\"model_skin\"\n\t\t\t\"skin\"\t\"{set}\"\n{style}\t\t}}\n")
        };
        let style = |s: u8| format!("\t\t\t\"style\"\t\"{s}\"\n");
        assert_eq!(of(&(skin(0, 3, &style(1)) + &skin(1, 2, &style(0)))), 2);
        assert_eq!(of(&skin(0, 1, "")), 1);
        assert_eq!(of(&skin(0, 3, &style(1))), 0);
        assert_eq!(of(""), 0);
    }

    #[test]
    fn an_item_of_another_form_says_which() {
        let of = |ty: &str| {
            let block = format!(
                "\"18252\"\n{{\n\t\"visuals\"\n\t{{\n\t\t\"asset_modifier0\"\n\t\t{{\n\t\t\t\"type\"\t\"{ty}\"\n\
\t\t\t\"asset\"\t\"models/heroes/lycan/lycan_wolf.vmdl\"\n\t\t}}\n\t}}\n}}"
            );
            form_of(block.as_bytes()).unwrap()
        };
        assert_eq!(of("hero_model_change").as_deref(), Some("models/heroes/lycan/lycan_wolf.vmdl_c"));
        assert_eq!(of("entity_model"), None);
    }

    /// Axe Unleashed's torso and fists are the game's empty model with effects on it, 2026-12-25.
    #[test]
    fn an_empty_model_leaves_its_effects_to_the_body() {
        let block = b"\"12965\"\n{\n\t\"used_by_heroes\"\n\t{\n\t\t\"npc_dota_hero_axe\"\t\t\"1\"\n\t}\n\t\"visuals\"\n\t{\n\
\t\t\"asset_modifier\"\n\t\t{\n\t\t\t\"type\"\t\t\"particle_create\"\n\t\t\t\"modifier\"\t\t\"particles/a.vpcf\"\n\t\t}\n\t}\n}";
        let own = "models/heroes/axe/axe_armor.vmdl_c";
        let mut patch = TablePatch::worn_pick("12965", block, false);
        patch.own = Some(own.into());
        patch.assets = Some(vec![entry_at(own, b"nothing".to_vec().into())]);
        let read = |p: &str| match p {
            "scripts/npc/heroes/npc_dota_hero_axe.txt" => Some(b"\"Model\" \"models/axe.vmdl\"".to_vec()),
            crate::schema::SCHEMA_REL => Some(b"\"items_game\" { \"items\" { } }".to_vec()),
            p => (p == compiled(crate::loadout_pedestal::EMPTY_MODEL)).then(|| b"nothing".to_vec()),
        };
        // this body is not there to take them, and it is not the item that is said to have lost them
        assert!(item_files(&[patch], &[], &read, None).unwrap().left.is_empty());
    }

    /// An arcana whose base is here goes as the base's files alone: what its block in items_game
    /// asks of the table (paired effects, arcana levels) is not counted as left behind, and the
    /// base's body is not written over. The same arcana with no base still says what it lost.
    #[test]
    fn an_arcana_with_its_base_here_asks_nothing_of_the_table() {
        let block = b"\"9059\"\n{\n\t\"item_slot\"\t\t\"hero_base\"\n\t\"prefab\"\t\t\"wearable\"\n\t\"visuals\"\n\t{\n\
\t\t\"asset_modifier0\"\n\t\t{\n\t\t\t\"type\"\t\t\"particle_create\"\n\t\t\t\"modifier\"\t\t\"particles/econ/items/juggernaut/jugg_arcana/juggernaut_arcana_ambient.vpcf\"\n\t\t}\n\
\t\t\"asset_modifier1\"\n\t\t{\n\t\t\t\"type\"\t\t\"arcana_level\"\n\t\t\t\"modifier\"\t\t\"1\"\n\t\t}\n\
\t\t\"asset_modifier2\"\n\t\t{\n\t\t\t\"type\"\t\t\"particle_combined\"\n\t\t\t\"asset\"\t\t\"a.vpcf\"\n\t\t\t\"modifier\"\t\t\"b.vpcf\"\n\t\t}\n\
\t}\n}";
        let body = "models/heroes/juggernaut/juggernaut.vmdl_c";
        let beneath = vec![entry_at(body, b"the base's body".to_vec().into())];
        let read = |_: &str| None;
        let plain = item_files(&[TablePatch::worn_pick("9059", block, false)], &beneath, &read, None).unwrap();
        let lost: Vec<&String> = plain.left.iter().flat_map(|l| &l.what).collect();
        assert!(lost.contains(&&"its arcana levels".to_string()), "{lost:?}");
        assert!(lost.contains(&&"its paired effects".to_string()), "{lost:?}");
        let based = item_files(&[TablePatch::worn_pick("9059", block, true)], &beneath, &read, None).unwrap();
        // the aura the arcana hangs on the hero goes on too: nothing is left behind
        assert!(based.left.is_empty(), "{:?}", based.left);
        let paths: Vec<String> = based.entries.iter().map(|e| e.path()).collect();
        assert_eq!(paths, vec![body.to_string()]);
        assert_eq!(&*based.entries[0].data, b"the base's body");
    }

    /// Filmed in Dota on 2027-01-02: Lion's fish and Shadow Shaman's sheep as files look as the table has them.
    #[test]
    fn a_hex_of_its_own_stands_in_the_plain_ones_place() {
        let made = |hero: &str, asset: &str, modifier: &str| {
            let block = format!(
                "\"1\"\n{{\n\"used_by_heroes\"\n{{\n\"npc_dota_hero_{hero}\" \"1\"\n}}\n\"visuals\"\n{{\n\"asset_modifier0\"\n{{\n\
\"type\" \"hex_model\"\n\"asset\" \"{asset}\"\n\"modifier\" \"{modifier}\"\n}}\n}}\n}}"
            );
            let read = |p: &str| (p == "models/items/hex/fish.vmdl_c").then(|| b"FISH".to_vec());
            let made = item_files(&[TablePatch::worn_pick("1", block.as_bytes(), false)], &[], &read, None).unwrap();
            let files: Vec<String> = made.entries.iter().filter(|e| *e.data == b"FISH"[..]).map(Entry::path).collect();
            (files, made.left.iter().any(|l| l.what.iter().any(|w| w == "its hex model")))
        };
        let (fish, frog) = ("models/items/hex/fish.vmdl", "models/props_gameplay/frog.vmdl");
        let at = |p: &str| (vec![format!("{p}_c")], false);
        assert_eq!(made("lion", "hex", fish), at(frog));
        assert_eq!(made("shadow_shaman", "hex", fish), at("models/props_gameplay/chicken.vmdl"));
        assert_eq!(made("lion", frog, fish), at(frog));
        assert_eq!(made("lion", "hex", "models/items/hex/gone.vmdl"), (vec![], true));
    }

    /// Every hex of the game moves by the plain hex's numbers: a fish sent "run" swam on the spot.
    #[test]
    fn a_hex_moves_by_the_plain_ones_numbers() {
        let Some(pak) = std::env::var_os("MM_TEST_PAK01") else { return };
        let ix = crate::vpk::Index::open(std::path::Path::new(&pak)).unwrap();
        let read = |p: &str| ix.read(p).ok().flatten();
        let text = read("scripts/items/items_game.txt").unwrap();
        let (mut seen, mut off) = (0, vec![]);
        for item in crate::schema::items_of(&text).unwrap().iter() {
            for (plain, hex) in hexes_of(&text[item.start..item.end]).unwrap() {
                let (Some(model), Some(plain)) = (read(&compiled(&hex)), read(&compiled(&plain))) else { continue };
                seen += 1;
                if numbered_as(&model, &plain).is_none() {
                    off.push(format!("{} {hex}", item.id));
                }
            }
        }
        assert!(seen >= 6 && off.is_empty(), "{seen}: {off:?}");
    }

    /// Asked of Dota on 2027-01-02: Visage's familiar, 0.66 of its model, is 0.7 with Tolling Shadows on.
    #[test]
    fn a_unit_is_as_big_as_its_item_makes_it() {
        let block = b"\"1\"\n{\n\"visuals\"\n{\n\"asset_modifier0\"\n{\n\"type\" \"entity_scale\"\n\"asset\" \"npc_dota_familiar\"\n\
\"scale_size\" \"0.7\"\n}\n\"asset_modifier1\"\n{\n\"type\" \"entity_scale\"\n\"asset\" \"npc_dota_loadout_generic\"\n\"scale_size\" \"2\"\n}\n}\n}";
        let units = b"\"DOTAUnits\" { \"npc_dota_familiar3\" { \"Model\" \"models/a.vmdl\" \"ModelScale\" \"0.5\" }\n\
\"npc_dota_familiar_ward\" { \"Model\" \"models/b.vmdl\" } \"npc_dota_loadout_generic\" { \"Model\" \"models/c.vmdl\" } }";
        let sizes = super::unit_sizes(block, units).unwrap();
        assert_eq!(sizes.into_iter().collect::<Vec<_>>(), [("models/a.vmdl_c".to_string(), 1.4), ("models/b.vmdl_c".into(), 0.7)]);
    }

    /// On the game's own files: each of its items that sizes a unit goes in with the unit in that size.
    #[test]
    fn every_unit_an_item_sizes_goes_in_sized() {
        let Ok(pak) = std::env::var("MM_TEST_PAK01") else { return };
        let ix = crate::vpk_shared::shared_index(std::path::Path::new(&pak)).unwrap();
        let read = |p: &str| ix.read(p).ok().flatten();
        let table = read(crate::schema::SCHEMA_REL).unwrap();
        let units = read("scripts/npc/npc_units.txt").unwrap();
        let game = std::path::Path::new(&pak).ancestors().nth(2).unwrap();
        for id in ["4103", "5905", "7463", "7593", "9091", "13165", "13167", "18853"] {
            let item = crate::schema::items_of(&table).unwrap().iter().find(|i| i.id == id).cloned().unwrap();
            let pick = serde_json::json!({ "name": id, "categoryId": "cosmetic", "slot": "items", "itemId": id });
            let built = crate::schema_build::TableBuild::new()
                .build(&table, game, &[pick], &mut |_, _| {}, &mut |l| panic!("{l}"))
                .unwrap();
            let made = item_files(&built.list, &built.beneath, &read, Some(&built.files_shared)).unwrap();
            let sizes = super::unit_sizes(&table[item.start..item.end], &units).unwrap();
            let brought = built.list[0].assets.as_deref().unwrap();
            let sized = sizes.iter().filter(|(at, _)| {
                let of = |list: &[Entry]| list.iter().find(|e| e.path().eq_ignore_ascii_case(at)).map(|e| e.data.to_vec());
                of(brought).is_some_and(|plain| of(&made.entries) != Some(plain))
            });
            assert!(sized.count() > 0, "{id} {}: {sizes:?}", item.name);
            assert!(!made.left.iter().any(|l| l.what.iter().any(|w| w == "its size")), "{id} {:?}", made.left);
        }
    }

    /// Mace of Aeons has a Chronosphere of its own and the arcana one for the two together. Without the
    /// table the mace's was drawn, whether the mace was picked here or worn in Dota.
    #[test]
    fn an_arcanas_effect_for_a_pair_goes_over_the_other_items() {
        let swap = |ty: &str, asset: &str, modifier: &str| {
            format!("\"1\"\n{{\n\"visuals\"\n{{\n\"asset_modifier0\"\n{{\n\"type\" \"{ty}\"\n\"asset\" \"{asset}\"\n\"modifier\" \"{modifier}\"\n}}\n}}\n}}")
        };
        let read = |p: &str| {
            let known = ["particles/mace.vpcf_c", "particles/both.vpcf_c"].contains(&p);
            known.then(|| p.as_bytes().to_vec())
        };
        let mut mace = TablePatch::worn_pick("1", swap("particle", "particles/plain.vpcf", "particles/mace.vpcf").as_bytes(), false);
        mace.assets = Some(vec![entry_at("particles/plain.vpcf_c", b"particles/mace.vpcf_c".to_vec().into())]);
        let arcana = swap("particle_combined", "particles/mace.vpcf", "particles/both.vpcf");
        let arcana = TablePatch::worn_pick("2", arcana.as_bytes(), false);
        let files = |list: &[TablePatch]| -> Vec<(String, Vec<u8>)> {
            let made = item_files(list, &[], &read, None).unwrap();
            assert!(made.left.is_empty(), "{:?}", made.left);
            made.entries.iter().map(|e| (e.path(), e.data.to_vec())).collect()
        };
        let both = b"particles/both.vpcf_c".to_vec();
        let worn = ("particles/mace.vpcf_c".to_string(), both.clone());
        assert_eq!(files(std::slice::from_ref(&arcana)), std::slice::from_ref(&worn));
        assert_eq!(files(&[mace, arcana]), [("particles/plain.vpcf_c".to_string(), both), worn]);
    }

    /// The files of one item of the game's put over its hero's stock one, on the game's own files.
    fn worn_over_stock(item: &str, slot_model: &str) -> Option<HashMap<String, Vec<u8>>> {
        let pak = std::env::var("MM_TEST_PAK01").ok()?;
        let ix = crate::vpk::Index::open(std::path::Path::new(&pak)).unwrap();
        let read = |p: &str| ix.read(p).ok().flatten();
        let table = read(crate::schema::SCHEMA_REL).unwrap();
        let items = crate::schema::items_of(&table).unwrap();
        let stock = items.iter().find(|i| i.prefab == "default_item" && i.model == slot_model).unwrap();
        let own = items.iter().find(|i| i.id == item).unwrap();
        let at = compiled(&stock.model);
        let model = read(&compiled(&own.model)).unwrap();
        let mut pick = TablePatch::of(&table[own.start..own.end], vec![entry_at(&at, model.into())]);
        pick.id = stock.id.clone();
        pick.item_id = Some(item.to_string());
        pick.own = Some(at);
        pick.item = Some(true);
        let made = item_files(&[pick], &[], &read, None).unwrap().entries;
        Some(made.iter().map(|e| (e.path(), e.data.to_vec())).collect())
    }

    /// Winterblight's flames were not drawn without the table: the game sews Wraith King's blade into
    /// him and leaves its points behind. Drow Ranger's bow is kept apart, so it stays where it is.
    #[test]
    fn an_item_the_game_sews_in_goes_into_the_body_with_its_effects() {
        let Some(blade) = worn_over_stock("7211", "models/heroes/wraith_king/wraith_king_weapon.vmdl") else { return };
        let body = blade.iter().find(|(p, _)| p.ends_with("/wraith_king.vmdl_c")).expect("a body");
        let listed = crate::resource::references(body.1).unwrap();
        assert!(listed.iter().any(|r| r.starts_with("particles/mm_fx/") && r.contains("winterblight")), "{listed:?}");
        let bow = worn_over_stock("4272", "models/heroes/drow/drow_weapon.vmdl").unwrap();
        assert!(!bow.keys().any(|p| p.ends_with("/drow_base.vmdl_c") || p.ends_with("/drow.vmdl_c")), "{:?}", bow.keys());
    }

    /// The flame of Pudge's Scorching Talon hangs on Pudge: listed in the hook, which the game keeps
    /// apart, it burned on him and once more beside him.
    #[test]
    fn an_effect_on_the_hero_leaves_an_item_kept_apart() {
        let Some(hook) = worn_over_stock("6458", "models/heroes/pudge/righthook.vmdl") else { return };
        let flame = |at: &str| {
            let listed = crate::model_particles::model_particle_entries(hook.get(at).map(|d| &d[..]));
            listed.iter().any(|l| l.path.contains("scorching_talon_ambient"))
        };
        assert!(flame("models/heroes/pudge/pudge.vmdl_c") && !flame("models/heroes/pudge/righthook.vmdl_c"));
    }

    /// Crystal Maiden's arcana with Roost of the Winter Raven, reported 2026-12-30: no snow under her
    /// feet. The shoulders give the arcana an aura of theirs and a cape with nothing in it, and the
    /// aura was left out with the cape.
    #[test]
    fn an_aura_outlives_a_cape_that_is_empty() {
        let Ok(pak) = std::env::var("MM_TEST_PAK01") else { return };
        let ix = crate::vpk::Index::open(std::path::Path::new(&pak)).unwrap();
        let read = |p: &str| ix.read(p).ok().flatten();
        let fx = "particles/econ/items/crystal_maiden";
        let aura = format!("{fx}/crystal_maiden_maiden_of_icewrack/maiden_arcana_body_ambient.vpcf");
        let cape = "models/heroes/crystal_maiden/crystal_maiden_cape.vmdl_c";
        let empty = read("models/heroes/crystal_maiden/crystal_maiden_arcana_back_refit.vmdl_c").unwrap();
        let raven = read(&format!("{fx}/cm_screeauk/cm_screeauk_arcana_body_ambient.vpcf_c")).unwrap();
        let table = read(crate::schema::SCHEMA_REL).unwrap();
        let (start, end) = crate::schema_merge::items_by_id(&table).unwrap().find(&table, "7385").unwrap().unwrap();
        let mut pick = TablePatch::worn_pick("38", &table[start..end], false);
        pick.item_id = Some("7385".into());
        pick.own = Some(cape.into());
        pick.assets = Some(vec![entry_at(cape, empty.into()), entry_at(&format!("{aura}_c"), raven.into())]);
        let made = item_files(&[pick], &[], &read, None).unwrap();
        let body = made.entries.iter().find(|e| e.path().ends_with("/crystal_maiden.vmdl_c")).expect("a body");
        let listed = crate::model_particles::model_particle_entries(Some(&body.data));
        assert!(listed.iter().any(|l| l.path.ends_with("/maiden_arcana_body_ambient.vpcf")), "{listed:?}");
        assert!(!made.left.iter().any(|l| l.what.iter().any(|w| w == "its effect")), "{:?}", made.left);
    }

    /// ZNACW2, 2026-12-28: the Abominable Snowbeast's head on a purple beast. The table has the item
    /// put its hero's body in a set of its own, a head and a belt no less than a costume.
    #[test]
    fn an_item_with_a_model_paints_the_hero_too() {
        let Ok(pak) = std::env::var("MM_TEST_PAK01") else { return };
        let ix = crate::vpk::Index::open(std::path::Path::new(&pak)).unwrap();
        let read = |p: &str| ix.read(p).ok().flatten();
        let painted = |made: &HashMap<String, Vec<u8>>, at: &str, to: &str| {
            let refs = crate::model_skin::model_skin_materials(read(at).as_deref(), 1);
            let plain = refs.iter().find(|(_, set)| set.contains(to)).map(|(plain, _)| plain.clone());
            let plain = plain.unwrap_or_else(|| panic!("no {to} in set 1 of {at}"));
            // the plain material is set 0's no more: it has nothing left to swap in the made body
            !crate::model_skin::model_skin_materials(made.get(at).map(|d| &d[..]), 1).contains_key(&plain)
        };
        let belt = worn_over_stock("34232", "models/heroes/beastmaster/beastmaster_belt.vmdl").unwrap();
        assert!(painted(&belt, "models/heroes/beastmaster/beastmaster.vmdl_c", "beastmaster_mh"));
        // a head whose stock item has no model goes into the body
        let table = read(crate::schema::SCHEMA_REL).unwrap();
        let (start, end) = crate::schema_merge::items_by_id(&table).unwrap().find(&table, "24736").unwrap().unwrap();
        let mut pick = TablePatch::worn_pick("24736", &table[start..end], false);
        pick.unplaced = Some(true);
        let made = item_files(&[pick], &[], &read, None).unwrap().entries;
        let made: HashMap<_, _> = made.iter().map(|e| (e.path().to_lowercase(), e.data.to_vec())).collect();
        assert!(painted(&made, "models/heroes/primal_beast/primal_beast_base.vmdl_c", "primal_beast_body_frostivus"));
    }

    /// Night Stalker went back to his stock wings every night.
    #[test]
    fn an_item_has_its_models_for_the_heros_other_forms() {
        let Some(made) = worn_over_stock("14047", "models/heroes/nightstalker/nightstalker_wings.vmdl") else { return };
        let night = made.get("models/heroes/nightstalker/nightstalker_wings_night.vmdl_c").expect("wings for the night");
        let listed = crate::resource::references(night).unwrap();
        assert!(listed.iter().any(|r| r.ends_with("_back_night.vpcf")), "{listed:?}");
        assert!(!listed.iter().any(|r| r.ends_with("dusk_reaper_back.vpcf")), "{listed:?}");
    }

    /// On the game's own files (MM_TEST_PAK01): a staff over Skywrath Mage's silences the glow of the
    /// stock one; a staff that asks for that glow plays a copy of it on the hero, in its own shape, and
    /// the stock one is silent there too.
    #[test]
    fn a_stock_items_effects_go_unless_the_pick_plays_them() {
        let Ok(pak) = std::env::var("MM_TEST_PAK01") else { return };
        let ix = crate::vpk::Index::open(std::path::Path::new(&pak)).unwrap();
        let read = |p: &str| ix.read(p).ok().flatten();
        let table = read(crate::schema::SCHEMA_REL).unwrap();
        let glow = "particles/units/heroes/hero_skywrath_mage/skywrath_mage_staff_ambient.vpcf";
        let dressed = |item: &str| {
            let (start, end) = crate::schema::find_item(&table, item, None).unwrap().unwrap();
            let stock = crate::schema::items_of(&table).unwrap();
            let stock = stock
                .iter()
                .find(|i| i.prefab == "default_item" && i.has_visuals && stock_systems(&table, &i.id).unwrap().iter().any(|s| s == glow))
                .unwrap();
            let own = compiled(&stock.model);
            let model = crate::schema::items_of(&table).unwrap().iter().find(|i| i.id == item).unwrap().model.clone();
            let mut pick = TablePatch::of(&table[start..end], vec![entry_at(&own, read(&compiled(&model)).unwrap().into())]);
            pick.id = stock.id.clone();
            pick.item_id = Some(item.to_string());
            pick.own = Some(own.clone());
            pick.item = Some(true);
            let made = item_files(&[pick], &[], &read, None).unwrap().entries;
            let file = |p: &str| made.iter().find(|e| e.path() == p).map(|e| e.data.to_vec());
            let copy = glow.strip_prefix("particles/").unwrap();
            let copies = made
                .iter()
                .filter(|e| e.path().ends_with(".vmdl_c"))
                .flat_map(|e| crate::resource::references(&e.data).unwrap())
                .filter(|r| r.starts_with("particles/mm_fx/") && r.ends_with(copy))
                .count();
            (file(&compiled(glow)), file(&own).unwrap(), copies, made.iter().any(|e| e.path().ends_with(".vsnap_c")))
        };
        let (silent, _, copies, _) = dressed("4447");
        assert_eq!(copies, 0);
        let silent = silent.expect("the stock glow is silent");
        assert_eq!(crate::particle_check::classes_in(&silent), Some(vec![]));
        let (stocks, model, copies, shaped) = dressed("12524");
        assert_eq!(copies, 1, "its own glow plays once");
        assert_eq!(crate::particle_check::classes_in(&stocks.expect("the stock glow is silent")), Some(vec![]));
        assert!(!crate::resource::references(&model).unwrap().iter().any(|r| r == glow), "listed twice");
        assert!(shaped);
    }

    /// Seen in Dota on 2027-01-02: the head of the Hounds of Chaos smoked at the rider's feet as well, and
    /// Underlord's green orb hung under his belly. On the game's own files (MM_TEST_PAK01).
    #[test]
    fn an_effect_of_a_sewn_item_plays_once() {
        let Ok(pak) = std::env::var("MM_TEST_PAK01") else { return };
        let ix = crate::vpk::Index::open(std::path::Path::new(&pak)).unwrap();
        let read = |p: &str| ix.read(p).ok().flatten();
        let table = read(crate::schema::SCHEMA_REL).unwrap();
        let model = |id: &str| compiled(&crate::schema::items_of(&table).unwrap().iter().find(|i| i.id == id).unwrap().model);
        for (stock, item, effect) in [
            ("181", "6267", "particles/units/heroes/hero_chaos_knight/chaos_knight_horse_ambient.vpcf_c"),
            ("620", "12293", "particles/units/heroes/heroes_underlord/underlord_ambient.vpcf_c"),
        ] {
            let (start, end) = crate::schema::find_item(&table, item, None).unwrap().unwrap();
            let mut pick =
                TablePatch::of(&table[start..end], vec![entry_at(&model(stock), read(&model(item)).unwrap().into())]);
            pick.id = stock.into();
            pick.item_id = Some(item.into());
            pick.own = Some(model(stock));
            pick.item = Some(true);
            let made = item_files(&[pick], &[], &read, None).unwrap().entries;
            let rest = effect.strip_prefix("particles/").unwrap();
            assert!(made.iter().any(|e| e.path().starts_with("particles/mm_fx/") && e.path().ends_with(rest)), "{item}");
            let stocks = made.iter().find(|e| e.path() == effect).unwrap_or_else(|| panic!("{item} plays it twice"));
            assert_eq!(crate::particle_check::classes_in(&stocks.data), Some(vec![]), "{item}");
        }
    }

    /// YSXAF8, 2027-01-01: Foulfell wings put over the Span of Sorrow a player wears, and the Span's
    /// white wisps stayed behind his back. On the game's own files (MM_TEST_PAK01).
    #[test]
    fn a_bought_items_effects_go_when_another_is_put_over_it() {
        let Ok(pak) = std::env::var("MM_TEST_PAK01") else { return };
        let ix = crate::vpk::Index::open(std::path::Path::new(&pak)).unwrap();
        let read = |p: &str| ix.read(p).ok().flatten();
        let table = read(crate::schema::SCHEMA_REL).unwrap();
        let (span, wings) = ("9750", "9499");
        let model = |id: &str| compiled(&crate::schema::items_of(&table).unwrap().iter().find(|i| i.id == id).unwrap().model);
        let (start, end) = crate::schema::find_item(&table, wings, None).unwrap().unwrap();
        let mut pick = TablePatch::of(&table[start..end], vec![entry_at(&model(span), read(&model(wings)).unwrap().into())]);
        pick.id = span.into();
        pick.item_id = Some(wings.into());
        pick.own = Some(model(span));
        pick.item = Some(true);
        let made = item_files(&[pick], &[], &read, None).unwrap().entries;
        let systems = stock_systems(&table, span).unwrap();
        assert!(!systems.is_empty());
        for s in systems {
            let file = made.iter().find(|e| e.path() == compiled(&s)).unwrap_or_else(|| panic!("{s} goes on playing"));
            assert_eq!(crate::particle_check::classes_in(&file.data), Some(vec![]));
        }
    }

    /// On the game's own files (MM_TEST_PAK01): what a persona takes off its hero is silent without the
    /// table too. Pudge's chain hung on the Toy Butcher, and Morphling's water ran down his automaton.
    #[test]
    fn a_persona_silences_the_plain_heros_effects() {
        let Ok(pak) = std::env::var("MM_TEST_PAK01") else { return };
        let ix = crate::vpk::Index::open(std::path::Path::new(&pak)).unwrap();
        let read = |p: &str| ix.read(p).ok().flatten();
        let table = read(crate::schema::SCHEMA_REL).unwrap();
        let layouts = crate::item_builder_slots::persona_layouts(&table).unwrap();
        for hero in ["pudge", "morphling", "lich", "pugna", "oracle"] {
            let layout = &layouts[hero];
            // what the persona's own pieces stand in for, and what it takes off with nothing in its place
            let hosts = layout.parts.iter().map(|p| (&p.host, "the persona's"));
            let gone: Vec<_> = hosts.chain(layout.off.iter().map(|i| (i, i.id.as_str()))).collect();
            let patches: Vec<TablePatch> = gone
                .iter()
                .map(|(stock, worn)| {
                    let mut patch = TablePatch::worn_pick(&stock.id, b"\"1\" { }", false);
                    patch.item_id = Some(worn.to_string());
                    patch
                })
                .collect();
            let made = item_files(&patches, &[], &read, None).unwrap().entries;
            let systems: Vec<String> = gone.iter().flat_map(|(i, _)| stock_systems(&table, &i.id).unwrap()).collect();
            assert!(!systems.is_empty(), "{hero}");
            for system in systems {
                let file = made.iter().find(|e| e.path() == compiled(&system));
                let file = file.unwrap_or_else(|| panic!("{hero}: {system} plays on"));
                assert_eq!(crate::particle_check::classes_in(&file.data), Some(vec![]), "{system}");
            }
        }
    }

    /// On the game's own files (MM_TEST_PAK01): a rider's free mount is found for the courier's
    /// effect to go on it as on the body; a hero with no mount has none.
    #[test]
    fn a_riders_free_mount_takes_the_couriers_effect_too() {
        let Ok(pak) = std::env::var("MM_TEST_PAK01") else { return };
        let ix = crate::vpk::Index::open(std::path::Path::new(&pak)).unwrap();
        let text = ix.read(crate::schema::SCHEMA_REL).unwrap().unwrap();
        let mounts = stock_mounts(&text, "npc_dota_hero_batrider").unwrap();
        assert!(!mounts.is_empty(), "the rider has a mount");
        assert!(mounts.iter().all(|m| m.ends_with(".vmdl_c") && ix.read(m).unwrap().is_some()), "{mounts:?}");
        assert!(stock_mounts(&text, "npc_dota_hero_lina").unwrap().is_empty());
    }

    /// On the game's own files (MM_TEST_PAK01): Monkey King's body lists no effect, neither his
    /// arcana's nor a courier's nor one added to an item. Any there stops Dota as the match ends.
    #[test]
    fn monkey_kings_body_lists_no_effect_and_his_head_does() {
        let Ok(pak) = std::env::var("MM_TEST_PAK01") else { return };
        let ix = crate::vpk::Index::open(std::path::Path::new(&pak)).unwrap();
        let read = |p: &str| ix.read(p).ok().flatten();
        let text = read(crate::schema::SCHEMA_REL).unwrap();
        let of = |id: &str| {
            let (s, e) = crate::schema_merge::items_by_id(&text).unwrap().find(&text, id).unwrap().unwrap();
            TablePatch::worn_pick(id, &text[s..e], false)
        };
        let courier = "particles/econ/courier/courier_trail_lava/courier_trail_lava.vpcf";
        let unusual = "particles/econ/items/monkey_king/arcana/monkey_king_arcana_crown.vpcf";
        let weapon = "models/heroes/monkey_king/monkey_king_base_weapon.vmdl_c";
        let item = |i: usize, fx: &str| format!("\"asset_modifier{i}\"\n{{\n\"type\" \"particle_create\"\n\"modifier\" \"{fx}\"\n}}\n");
        let block = format!(
            "\"1\"\n{{\n\"item_slot\" \"weapon\"\n\"model_player\" \"{}\"\n\"used_by_heroes\"\n{{\n\
\"npc_dota_hero_monkey_king\" \"1\"\n}}\n\"visuals\"\n{{\n{}{}}}\n}}\n",
            weapon.trim_end_matches("_c"),
            item(1, courier),
            item(2, unusual)
        );
        let mut held = TablePatch::worn_pick("1", block.as_bytes(), false);
        held.own = Some(weapon.into());
        held.assets = Some(vec![entry_at(weapon, read(weapon).unwrap().into())]);
        held.added = Some(vec![courier.into(), unusual.into()]);
        let made = item_files(&[of("9050"), held], &[], &read, None).unwrap();
        let listed = |at: &str| -> Vec<String> {
            let model = made.entries.iter().find(|e| e.path().eq_ignore_ascii_case(at)).map(|e| e.data.to_vec());
            crate::model_particles::model_particle_entries(model.as_deref()).into_iter().map(|l| l.path).collect()
        };
        assert_eq!(listed(&body_path(&read, "npc_dota_hero_monkey_king").unwrap()), Vec::<String>::new());
        let head = listed("models/heroes/monkey_king/monkey_king_hair.vmdl_c");
        assert!(head.iter().any(|p| p == courier) && head.iter().any(|p| p.ends_with("/monkey_king_arcana.vpcf")), "{head:?}");
        assert_eq!(listed(weapon).len(), 1, "the added effect stays on the weapon: {:?}", listed(weapon));
    }

    /// On the game's own files (MM_TEST_PAK01): Morphling's stock items have no model of their own,
    /// so the whole of Fluid Frenzy, picked together, goes into his body: the head with its morph
    /// and its sharks' own roots, the shoulders (a wearable that would stay apart) with their water,
    /// a second model. Nothing is left out, and the body reads back whole.
    #[test]
    fn fluid_frenzy_goes_into_morphlings_body() {
        let Ok(pak) = std::env::var("MM_TEST_PAK01") else { return };
        let ix = crate::vpk::Index::open(std::path::Path::new(&pak)).unwrap();
        let read = |p: &str| ix.read(p).ok().flatten();
        let text = read(crate::schema::SCHEMA_REL).unwrap();
        let picks: Vec<TablePatch> = crate::schema::items_of(&text)
            .unwrap()
            .iter()
            .filter(|i| i.model.contains("/tritons_revenge_"))
            .map(|i| {
                let mut p = TablePatch::worn_pick(&i.id, &text[i.start..i.end], false);
                p.unplaced = Some(true);
                p
            })
            .collect();
        assert_eq!(picks.len(), 5, "head, arms, misc, back, shoulders");
        let made = item_files(&picks, &[], &read, None).unwrap();
        let lost: Vec<_> =
            made.left.iter().filter(|l| l.what.iter().any(|w| w == "its model" || w == "a second model")).collect();
        assert!(lost.is_empty(), "{lost:?}");
        let body_at = "models/heroes/morphling/morphling.vmdl_c";
        let body = made.entries.iter().find(|e| e.path().to_lowercase() == body_at).expect("the body");
        let stock = read(body_at).unwrap();
        assert!(meshes(&body.data) > meshes(&stock) + 5, "{} meshes against {}", meshes(&body.data), meshes(&stock));
        whole(&body.data);
        if let Ok(out) = std::env::var("MM_BENCH_PAK") {
            std::fs::write(out, crate::vpk::build(&made.entries)).unwrap();
        }
    }

    /// A joined model reads back: every block a mesh row names is there and of its kind, and the
    /// morph its rules read has as many controllers as the rules ask for.
    fn whole(model: &[u8]) {
        let blocks = crate::resource::blocks(model).unwrap();
        let ctrl = crate::kv3::read(crate::resource::data(model, "CTRL", 0).unwrap()).unwrap();
        crate::kv3::read(crate::resource::data(model, "DATA", 0).unwrap()).unwrap();
        fn walk(kv: &crate::kv3::Block, n: &crate::kv3::Node, out: &mut Vec<(String, f64)>) {
            match &n.value {
                crate::kv3::Value::Object(m) => {
                    for (k, v) in m.iter() {
                        match kv.number_of(v) {
                            Some(x) if k.ends_with("Block") || k.ends_with("_block") || k == "m_nBlockIndex" => {
                                out.push((k.clone(), x))
                            }
                            _ => walk(kv, v, out),
                        }
                    }
                }
                crate::kv3::Value::Array { items, .. } => items.iter().for_each(|x| walk(kv, x, out)),
                _ => {}
            }
        }
        for row in ctrl.root.get("embedded_meshes").unwrap().items() {
            let mut refs = Vec::new();
            walk(&ctrl, row, &mut refs);
            for (k, at) in refs.into_iter().filter(|(_, at)| *at >= 0.0) {
                let b = &blocks[at as usize];
                let want: &[&str] = match k.as_str() {
                    "m_nDataBlock" | "data_block" => &["MDAT"],
                    "m_nMorphBlock" | "morph_block" => &["MRPH"],
                    "vbib_block" | "m_nVBIBBlock" => &["VBIB", "MBUF"],
                    _ => &["MVTX", "MIDX", "MBUF", "VBIB", "MADJ", "MSLT", "TBUF"],
                };
                assert!(want.contains(&b.name.as_str()), "{k} names a {}", b.name);
                if b.name == "MRPH" {
                    let m = crate::kv3::read(&model[b.at..b.at + b.size]).unwrap();
                    let n = m.root.get("m_FlexControllers").unwrap().items().len() as f64;
                    for rule in m.root.get("m_FlexRules").map(|r| r.items()).unwrap_or(&[]) {
                        for op in rule.get("m_FlexOps").unwrap().items() {
                            if op.get("m_OpCode").and_then(|c| c.as_str()) == Some("FLEX_OP_FETCH1") {
                                assert!(m.number_of(op.get("m_Data").unwrap()).unwrap() < n);
                            }
                        }
                    }
                }
            }
        }
    }

    fn meshes(model: &[u8]) -> usize {
        let ctrl = crate::kv3::read(crate::resource::data(model, "CTRL", 0).unwrap()).unwrap();
        ctrl.root.get("embedded_meshes").map_or(0, |m| m.items().len())
    }

    /// On the game's own files (MM_TEST_PAK01 = a pak01_dir.vpk): every head and back pick of
    /// Tidehunter and head pick of Brewmaster, whose stock items there have no model, goes into a
    /// model the hero wears, his body, morphs and all, and the file reads back whole.
    #[test]
    fn a_pick_with_no_stock_path_goes_into_a_model_the_hero_wears() {
        let Ok(pak) = std::env::var("MM_TEST_PAK01") else { return };
        let ix = crate::vpk::Index::open(std::path::Path::new(&pak)).unwrap();
        let read = |p: &str| ix.read(p).ok().flatten();
        let text = read(crate::schema::SCHEMA_REL).unwrap();
        let items = crate::schema::items_of(&text).unwrap();
        for (hero, slot, floor) in [
            // every one of the game's own on 2026-11-26
            ("npc_dota_hero_tidehunter", "head", 19),
            ("npc_dota_hero_tidehunter", "back", 16),
            ("npc_dota_hero_brewmaster", "head", 10),
        ] {
            let picks: Vec<_> = items
                .iter()
                .filter(|i| {
                    i.prefab == "wearable"
                        && i.slot.eq_ignore_ascii_case(slot)
                        && !i.model.is_empty()
                        && !crate::item_in_body::stays_apart(&text[i.start..i.end])
                        && crate::item_builder_slots::item_heroes(&text, i.start).unwrap() == [hero]
                })
                .collect();
            assert!(!picks.is_empty(), "{hero} has {slot} items");
            let (mut placed, mut silent) = (Vec::new(), Vec::new());
            for pick in &picks {
                let mut patch = TablePatch::worn_pick(&pick.id, &text[pick.start..pick.end], false);
                patch.unplaced = Some(true);
                let made = item_files(&[patch], &[], &read, None).unwrap();
                let host = made.entries.iter().find(|e| {
                    let at = e.path().to_lowercase();
                    at.ends_with(".vmdl_c") && read(&at).is_some_and(|stock| meshes(&e.data) > meshes(&stock))
                });
                let hosted = host.is_some();
                if let Some(h) = host {
                    assert_eq!(
                        h.path().to_lowercase(),
                        body_path(&read, hero).unwrap(),
                        "{hero} {slot}: {}",
                        pick.name
                    );
                    whole(&h.data);
                }
                let lost = made.left.iter().any(|l| l.what.iter().any(|w| w == "its model"));
                // a model model_merge.rs will not join (morphs, another mesh layout, a skeleton it
                // cannot take) stays left out, and the window says so
                match (hosted, lost) {
                    (true, false) => placed.push(pick.name.clone()),
                    (false, true) => {}
                    _ => silent.push(pick.name.clone()),
                }
            }
            eprintln!("{hero} {slot}: {} of {} picks placed", placed.len(), picks.len());
            assert!(silent.is_empty(), "{hero} {slot}: {silent:?}");
            assert!(placed.len() >= floor, "{hero} {slot}: only {placed:?}");
            // the look the complaint showed (Discord, 2026-11-25)
            if hero == "npc_dota_hero_tidehunter" {
                assert!(placed.iter().any(|n| n.starts_with("Maelrawn's abyssal Guard")), "{placed:?}");
            }
        }
    }

    /// On the game's own files (MM_TEST_PAK01): the Planetfall head worn with the arcana it is a part
    /// of. The slot's stock item has no model, so the base has no path to put the head at, and it was
    /// left out without a word: a bald Earthshaker (Discord, after 6.0.0).
    #[test]
    fn a_set_piece_its_base_has_no_place_for_goes_on_the_arcanas_body() {
        let Ok(pak) = std::env::var("MM_TEST_PAK01") else { return };
        let ix = crate::vpk::Index::open(std::path::Path::new(&pak)).unwrap();
        let read = |p: &str| ix.read(p).ok().flatten();
        let text = read(crate::schema::SCHEMA_REL).unwrap();
        let (start, end) = crate::schema_merge::items_by_id(&text).unwrap().find(&text, "34382").unwrap().unwrap();
        let at = body_path(&read, "npc_dota_hero_earthshaker").unwrap();
        let own = "models/items/earthshaker/earthshaker_arcana/earthshaker_arcana_head_refit.vmdl";
        let refit = "models/items/earthshaker/earthshaker_arcana/earthshaker_arcana_head.vmdl";
        for id in ["planetfall", "planetfall_v2"] {
            let base = crate::data::arcana_bases().iter().find(|b| b.id == id).unwrap();
            let beneath = crate::game_base::game_base_entries(base, &text, &read).unwrap();
            let body = beneath.iter().find(|e| e.path().eq_ignore_ascii_case(&at)).unwrap().data.to_vec();
            let mut patch = TablePatch::worn_pick("34382", &text[start..end], true);
            patch.unplaced = Some(true);
            patch.refit = Some(refit.into());
            let made = item_files(&[patch], &beneath, &read, None).unwrap();
            let worn = made.entries.iter().find(|e| e.path().eq_ignore_ascii_case(&at)).unwrap();
            // the head as the arcana's style wears it: the base's own copy, or the game's refit
            let head = beneath.iter().find(|e| e.path().eq_ignore_ascii_case(&compiled(own)));
            let head = head.map(|e| e.data.to_vec()).or_else(|| read(&compiled(refit))).unwrap();
            // of its two styles and the empty choice, the one it is worn in, near and far
            assert_eq!((meshes(&head), meshes(&worn.data)), (9, meshes(&body) + 4), "{id}");
            assert!(!made.left.iter().any(|l| l.what.contains(&"its model".to_string())), "{id}: {:?}", made.left);
            whole(&worn.data);
        }
    }

    /// The same picks through the whole build, as the window saves them, and a head of another set
    /// under the arcana, which goes in as the arcana makes it (its `_refit`). Nothing is written.
    #[test]
    fn heads_picked_with_planetfall_are_on_its_body_after_the_build() {
        let Ok(pak) = std::env::var("MM_TEST_PAK01") else { return };
        let pak = std::path::PathBuf::from(pak);
        let game = pak.parent().unwrap().parent().unwrap();
        let ix = crate::vpk::Index::open(&pak).unwrap();
        let read = |p: &str| ix.read(p).ok().flatten();
        let text = read(crate::schema::SCHEMA_REL).unwrap();
        let at = body_path(&read, "npc_dota_hero_earthshaker").unwrap();
        let rec = |slot: &str, id: &str| {
            serde_json::json!({ "categoryId": "cosmetic", "slot": format!("item:earthshaker:{slot}"), "itemId": id, "name": id, "enabled": true })
        };
        let body_with = |heads: &[&str]| {
            let mut recs = vec![rec("hero_base", "12692")];
            recs.extend(heads.iter().map(|id| rec("head", id)));
            let mut log = Vec::new();
            let built = crate::schema_build::TableBuild::new()
                .build(&text, game, &recs, &mut |_, _| {}, &mut |l| log.push(l))
                .unwrap();
            assert_eq!(built.list.iter().filter(|p| p.item == Some(true)).count(), recs.len(), "{log:?}");
            let refit = built.list.iter().find_map(|p| p.refit.clone());
            let made = item_files(&built.list, &built.beneath, &read, Some(&built.files_shared)).unwrap();
            assert!(!made.left.iter().any(|l| l.what.contains(&"its model".to_string())), "{:?}", made.left);
            (meshes(&made.entries.iter().find(|e| e.path().eq_ignore_ascii_case(&at)).unwrap().data), refit)
        };
        let (bald, _) = body_with(&[]);
        for id in ["34382", "17858"] {
            let (with_head, refit) = body_with(&[id]);
            let refit = refit.expect("the arcana makes this head again");
            let all = meshes(&read(&compiled(&refit)).unwrap());
            // the arcana's own head has two styles and an empty choice, and one of them is worn
            assert_eq!(with_head - bald, if all == 9 { 4 } else { all }, "{id} {refit}");
        }
    }

    /// A set piece with no stock path that no model takes is said to be left out, base or not.
    #[test]
    fn a_set_piece_that_goes_nowhere_is_not_left_out_in_silence() {
        let block = b"\"34382\"\n{\n\t\"item_slot\"\t\t\"head\"\n\t\"prefab\"\t\t\"wearable\"\n\t\"model_player\"\t\t\"models/x/head.vmdl\"\n}";
        let mut patch = TablePatch::worn_pick("34382", block, true);
        patch.unplaced = Some(true);
        let made = item_files(&[patch], &[], &|_: &str| None, None).unwrap();
        assert_eq!(made.left.len(), 1, "{:?}", made.left);
        assert_eq!(made.left[0].what, vec!["its model".to_string()]);
    }
}
