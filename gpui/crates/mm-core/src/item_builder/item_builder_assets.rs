//! What an item builder pick needs beyond its block in items_game: the game's files it puts under the plain paths (models, particles,
//! pictures, the hero's own model), and the sounds and voice it makes the hero's own.

use indexmap::IndexMap;
use regex::bytes::Regex;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use crate::arcana::as_model;
use crate::i18n::t;
use crate::item_builder_slots::stock_models;
use crate::item_sounds::{SoundSwap, VoiceCue};
use crate::kv::{self, KvError};
use crate::model_attachments::attached_as;
use crate::model_cloth::{torn_when_sewn, without_cloth, ClothDragger};
use crate::model_sequences::{numbered_as, walks};
use crate::model_skin::with_skin;
use crate::schema::items_of;

/// A file of the game's archive staged under another path in the built VPK.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum AssetCopy {
    /// a hero's own model: where it lives is in the hero's script, and it goes in with the item's
    /// activity modifiers taken off
    Hero {
        #[serde(default)]
        from: String,
        hero: String,
        #[serde(default)]
        activities: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        skin: Option<u64>,
    },
    /// a summon's model, under its unit's plain model, numbered as the plain one
    Unit {
        from: String,
        to: String,
        unit: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        skin: Option<u64>,
    },
    /// any other file; an `optional` one is left out when the game has not got it, a `form` is a
    /// hero's other body an item swaps in, which keeps its own cloth
    Path {
        from: String,
        to: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        optional: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        skin: Option<u64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        form: Option<bool>,
    },
}

/// A sprite of the game's sprite sheets shown in place of another.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SpriteSwap {
    pub sprite: String,
    #[serde(rename = "as")]
    pub as_: String,
}

/// A hero model whose HUD portrait settings go under the hero's own model's path.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PortraitSwap {
    pub model: String,
    pub hero: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<f64>,
}

/// What a pick asks of the game's files, beside its block.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemAssets {
    pub asset_copies: Vec<AssetCopy>,
    pub sounds: Vec<SoundSwap>,
    pub voices: Vec<VoiceCue>,
    pub portraits: Vec<PortraitSwap>,
    pub sprites: Vec<SpriteSwap>,
}

/// The folders under panorama/images each kind of picture swap is shown from.
const PICTURES: [(&str, &[&str]); 3] = [
    ("icon_replacement_hero", &["heroes", "heroes/selection"]),
    ("icon_replacement_hero_minimap", &["heroes/icons"]),
    ("ability_icon", &["spellicons"]),
];

pub fn normalize_asset_path(p: &str) -> String {
    crate::item_skin::normalize_asset_path(p)
}

pub fn compiled_asset_path(p: &str) -> String {
    let clean = normalize_asset_path(p);
    // the old HUD skins are plain pictures
    if clean.ends_with("_c") || clean.ends_with(".png") {
        clean
    } else {
        format!("{clean}_c")
    }
}

/// The pictures of a HUD skin that its other styles have of their own, in a folder per style. The
/// game picks that folder by the style of the owner's item, and the stock item has none.
const HUD_PICTURES: [(&str, &[&str]); 3] = [
    (
        "actionpanel",
        &[
            "center_left",
            "center_left_wide",
            "center_right",
            "light_16_10",
            "light_16_9",
            "light_4_3",
            "minimapborder",
            "portrait",
            "portrait_wide",
            "spacer_16_10",
            "spacer_16_9",
        ],
    ),
    (
        "inventory",
        &[
            "background_4_3",
            "background_wide",
            "light_right_16_10",
            "light_right_16_9",
            "light_right_4_3",
            "rocks_16_10",
            "rocks_16_9",
            "rocks_4_3",
            "spacer",
            "spacer_flipped",
            "stash_active_lower",
            "stash_lower",
            "stash_upper",
        ],
    ),
    ("scoreboard", &["daynight", "topbar"]),
];

/// The pictures of a HUD skin's style laid over those of its first one; none for another item.
pub fn hud_style_copies(visuals: &[u8], style: u64) -> Vec<AssetCopy> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r#"(?is-u)"type"\s+"hud_skin"[^{}]*?"modifier"\s+"([^"]+)""#).unwrap());
    let Some(skin) = re.captures(visuals).filter(|_| style > 0).map(|c| kv::latin1(&c[1]).to_lowercase()) else {
        return vec![];
    };
    let of = |(part, names): &(&str, &'static [&'static str])| {
        let folder = format!("resource/flash3/images/hud_skins/{skin}/{part}");
        names.iter().map(move |name| AssetCopy::Path {
            from: format!("{folder}/style{style}/{name}.png"),
            to: format!("{folder}/{name}.png"),
            optional: Some(true),
            skin: None,
            form: None,
        })
    };
    HUD_PICTURES.iter().flat_map(of).collect()
}

fn picture(folder: &str, name: &str) -> String {
    format!("panorama/images/{folder}/{}_png.vtex_c", normalize_asset_path(name))
}

/// The attack a persona's owner sees, which nothing in items_game or the hero's script swaps.
fn persona_attacks(hero: &str) -> &'static [(&'static str, &'static str)] {
    match hero {
        "npc_dota_hero_invoker" => &[(
            "particles/units/heroes/hero_invoker_kid/invoker_kid_base_attack_all.vpcf",
            "particles/units/heroes/hero_invoker/invoker_base_attack.vpcf",
        )],
        _ => &[],
    }
}

/// The plain model of a unit the item swaps for `model`, when the unit is one of these heroes'
/// summons and `model` can be numbered as the plain one; or None.
pub type SummonModels<'a> = dyn FnMut(&str, &[String], &str) -> Option<String> + 'a;

type Fields = IndexMap<String, String>;

fn is_modifier_key(key: &[u8]) -> bool {
    key.len() >= 14 && key[..14].eq_ignore_ascii_case(b"asset_modifier") && key[14..].iter().all(u8::is_ascii_digit)
}

fn js_number(s: &str) -> f64 {
    crate::js::to_number(&serde_json::Value::String(s.to_string()))
}

/// Whether a file is another hero's, by the hero's folder it lies in. An item may swap those for its
/// wearer alone (Rubick's arcana has its own look for the spells he steals and what they summon), and
/// a file under the plain path is everyone's: with the arcana on, every Chronosphere of the match was
/// green. A folder no hero is named after (Zeus's is "zeus", and he is "zuus") is nobody else's.
pub(crate) fn of_another_hero(text: &[u8], heroes: &[String], path: &str) -> Result<bool, KvError> {
    let path = normalize_asset_path(path);
    let folder = path
        .strip_prefix("particles/units/heroes/hero_")
        .or_else(|| path.strip_prefix("models/heroes/"))
        .and_then(|rest| rest.split_once('/'));
    let Some((folder, file)) = folder else { return Ok(false) };
    let bare = |s: &str| s.trim_start_matches("npc_dota_hero_").replace('_', "").to_lowercase();
    let folder = bare(folder);
    let file = bare(file);
    if heroes.is_empty() || heroes.iter().any(|h| bare(h) == folder || file.contains(&bare(h))) {
        return Ok(false);
    }
    for item in items_of(text)?.iter().filter(|i| i.prefab == "default_item") {
        if crate::item_builder_slots::item_heroes(text, item.start)?.iter().any(|h| bare(h) == folder) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The files, sounds, voice, portraits and sprites an item's visuals swap, its first style's.
/// `text` is items_game, for the heroes' stock models; `heroes` the item's, npc_dota_hero_*.
pub fn item_assets(
    text: &[u8],
    visuals: &[u8],
    heroes: &[String],
    summon: Option<&mut SummonModels>,
) -> Result<ItemAssets, KvError> {
    let mut mods: Vec<Fields> = Vec::new();
    for c in kv::children(visuals, kv::block_bounds(visuals, 0)?)? {
        let Some(body) = c.body else { continue };
        if !is_modifier_key(c.key) {
            continue;
        }
        let mut f = Fields::new();
        for x in kv::children(visuals, body)? {
            if let Some(v) = x.value {
                f.insert(kv::latin1(x.key).to_lowercase(), kv::latin1(v));
            }
        }
        if f.get("style").is_none_or(|s| s.is_empty() || s == "0") {
            mods.push(f);
        }
    }
    let typed = |ty: &str, keys: &[&str]| -> Vec<&Fields> {
        mods.iter()
            .filter(|f| f.get("type").map_or("", String::as_str).to_lowercase() == ty)
            .filter(|f| keys.iter().all(|k| f.get(*k).is_some_and(|v| !v.is_empty())))
            .collect()
    };
    let get = |f: &Fields, k: &str| f.get(k).cloned().unwrap_or_default();
    let mut activities: Vec<String> = Vec::new();
    for f in typed("activity", &["modifier"]) {
        let m = get(f, "modifier");
        if !activities.contains(&m) {
            activities.push(m);
        }
    }
    // the material set the item wears its hero's body in, which the server leaves at the first
    let skin_text = match typed("model_skin", &["skin"]).first() {
        Some(f) => Some(get(f, "skin")),
        None => crate::item_skin::first_style_skin(visuals)?.map(|s| kv::latin1(&s)),
    };
    let skin = skin_text.map_or(0.0, |s| js_number(&s));
    let skin = if skin.is_nan() || skin == 0.0 { None } else { Some(skin as u64) };
    let stock: HashSet<String> = stock_models(text, heroes)?.iter().map(|m| normalize_asset_path(m)).collect();
    let entity = typed("entity_model", &["asset", "modifier"]);
    let is_hero = |f: &&Fields| {
        let unit = get(f, "asset").to_lowercase();
        heroes.iter().any(|h| *h == unit || form_of_unit(&unit).is_some_and(|(hero, _)| hero == h))
    };
    let models: Vec<&Fields> = entity.iter().copied().filter(is_hero).collect();
    let others: Vec<&Fields> = entity.iter().copied().filter(|f| !is_hero(f)).collect();
    let summons = summon_copies(&others, heroes, summon);
    let swapped = |ty: &str, folders: &[&str]| -> Vec<AssetCopy> {
        typed(ty, &["asset", "modifier"])
            .iter()
            .flat_map(|f| {
                folders.iter().map(|folder| AssetCopy::Path {
                    from: picture(folder, &get(f, "modifier")),
                    to: picture(folder, &get(f, "asset")),
                    optional: Some(true),
                    skin: None,
                    form: None,
                })
            })
            .collect()
    };
    let persona = !typed("persona", &[]).is_empty();
    // the grid heroes are picked from shows the plain hero to the owner of an arcana
    let shown = |folder: &&str| persona || **folder != *"heroes/selection";
    let mut pictures: Vec<AssetCopy> = PICTURES
        .iter()
        .flat_map(|(ty, folders)| swapped(ty, &folders.iter().filter(|f| shown(f)).copied().collect::<Vec<_>>()))
        .collect();
    if persona && typed("icon_replacement_hero", &["asset", "modifier"]).is_empty() {
        pictures.extend(swapped("icon_replacement_hero_minimap", PICTURES[0].1));
    }
    if persona {
        for hero in heroes {
            pictures.extend(persona_attacks(hero).iter().map(|(from, to)| AssetCopy::Path {
                from: from.to_string(),
                to: to.to_string(),
                optional: Some(true),
                skin: None,
                form: None,
            }));
        }
    }
    let path = |f: &&Fields, form: bool| AssetCopy::Path {
        from: get(f, "modifier"),
        to: get(f, "asset"),
        optional: None,
        skin: None,
        form: form.then_some(true),
    };
    let mut copies: Vec<AssetCopy> = models
        .iter()
        .map(|f| AssetCopy::Hero {
            from: get(f, "modifier"),
            hero: get(f, "asset").to_lowercase(),
            activities: activities.clone(),
            skin,
        })
        .collect();
    copies.extend(summons);
    copies.extend(
        typed("model", &["asset", "modifier"])
            .iter()
            .filter(|f| stock.contains(&normalize_asset_path(&get(f, "asset"))))
            .map(|f| path(f, false)),
    );
    for f in typed("hero_model_change", &["asset", "modifier"]) {
        let asset = get(f, "asset");
        if normalize_asset_path(&asset).starts_with("models/heroes/") && !of_another_hero(text, heroes, &asset)? {
            copies.push(path(&f, true));
        }
    }
    for f in typed("particle", &["asset", "modifier"]) {
        if !of_another_hero(text, heroes, &get(f, "asset"))? {
            copies.push(path(&f, false));
        }
    }
    copies.extend(pictures);
    Ok(ItemAssets {
        asset_copies: copies,
        sounds: typed("sound", &["asset", "modifier"])
            .iter()
            .map(|f| SoundSwap { sound: get(f, "asset"), as_: get(f, "modifier") })
            .collect(),
        // a persona's criterion "is_target" is said of the hero it targets, not of the one wearing it
        voices: typed("response_criteria", &["asset"])
            .iter()
            .filter(|f| f.get("is_target").is_none_or(String::is_empty))
            .flat_map(|f| {
                let key =
                    f.get("modifier").filter(|m| !m.is_empty()).cloned().unwrap_or_else(|| "customresponse".into());
                heroes.iter().map(move |hero| VoiceCue {
                    hero: hero.clone(),
                    key: key.clone(),
                    value: get(f, "asset"),
                    whole: false,
                })
            })
            .collect(),
        portraits: models
            .iter()
            .map(|f| PortraitSwap { model: get(f, "modifier"), hero: get(f, "asset").to_lowercase(), scale: None })
            .collect(),
        sprites: typed("icon_replacement_hero_minimap", &["asset", "modifier"])
            .iter()
            .map(|f| SpriteSwap {
                sprite: format!("minimap_heroicon_{}", get(f, "asset")),
                as_: format!("minimap_heroicon_{}", get(f, "modifier")),
            })
            .collect(),
    })
}

/// The summons' copies, one per plain model; two swaps onto one plain model with different models
/// are both left to the table.
fn summon_copies(swaps: &[&Fields], heroes: &[String], summon: Option<&mut SummonModels>) -> Vec<AssetCopy> {
    let Some(summon) = summon else { return vec![] };
    let mut by_path: IndexMap<String, Vec<(String, String, String)>> = IndexMap::new();
    for f in swaps {
        let unit = f.get("asset").cloned().unwrap_or_default().to_lowercase();
        let from = f.get("modifier").cloned().unwrap_or_default();
        let Some(to) = summon(&unit, heroes, &from) else { continue };
        by_path.entry(normalize_asset_path(&to)).or_default().push((from, to, unit));
    }
    by_path
        .into_values()
        .filter(|all| all.iter().map(|(from, ..)| normalize_asset_path(from)).collect::<HashSet<_>>().len() == 1)
        .flatten()
        .map(|(from, to, unit)| AssetCopy::Unit { from, to, unit, skin: None })
        .collect()
}

/// Where a hero's own model lives: the first "Model" in its script.
pub fn hero_model_path(read: &dyn Fn(&str) -> Option<Vec<u8>>, hero: &str) -> Result<String, String> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        let s = r"[\t\n\x0B\x0C\r \xA0]";
        Regex::new(&format!(r#"(?mi-u)^{s}*"Model"{s}+"([^"]+)""#)).unwrap()
    });
    let script = read(&format!("scripts/npc/heroes/{hero}.txt"));
    script
        .and_then(|s| re.captures(&s).map(|c| kv::latin1(&c[1])))
        .ok_or_else(|| t("Не найдена модель героя {0}", &[serde_json::json!(hero)]))
}

/// The hero and the form a unit name says: "npc_dota_hero_tiny_variant_2" is Tiny's third body.
pub(crate) fn form_of_unit(unit: &str) -> Option<(&str, u64)> {
    let (hero, form) = unit.rsplit_once("_variant_")?;
    Some((hero, form.parse().ok()?))
}

/// The model of a form the hero grows into ("Model1", "Model2", ...: Tiny), or its own.
pub fn hero_form_path(read: &dyn Fn(&str) -> Option<Vec<u8>>, hero: &str, form: u64) -> Result<String, String> {
    let grown = || {
        let script = read(&format!("scripts/npc/heroes/{hero}.txt")).filter(|_| form > 0)?;
        let re = Regex::new(&format!(r#"(?mi-u)^\s*"Model{form}"\s+"([^"]+)""#)).ok()?;
        re.captures(&script).map(|c| kv::latin1(&c[1]))
    };
    grown().map_or_else(|| hero_model_path(read, hero), Ok)
}

fn dirname(p: &str) -> &str {
    match p.rfind('/') {
        Some(0) => "/",
        Some(i) => &p[..i],
        None => ".",
    }
}

/// What reads a file of the game's archive by its path.
pub type Reader = dyn Fn(&str) -> Option<Vec<u8>> + Send;

/// Where the plain models of a hero's own summons live, read out of the game's unit scripts.
pub struct Summons {
    read: Box<Reader>,
    units: Option<IndexMap<String, Option<String>>>,
    folders: HashMap<String, Option<String>>,
    numbered: HashMap<String, bool>,
}

/// Each unit of npc_units.txt, lowercased, with the model it names.
pub fn unit_models(text: &[u8]) -> IndexMap<String, Option<String>> {
    unit_values(text, b"model")
}

/// Each unit of npc_units.txt, lowercased, with its value of this key.
pub fn unit_values(text: &[u8], key: &[u8]) -> IndexMap<String, Option<String>> {
    let mut units = IndexMap::new();
    if let Ok(b) = kv::block_bounds(text, 0) {
        let _ = kv::each_child(text, b, |c| {
            if let Some(body) = c.body {
                let mut value = None;
                let _ = kv::each_child(text, body, |f| {
                    if f.value.is_some() && f.key.eq_ignore_ascii_case(key) {
                        value = f.value.map(kv::latin1);
                    }
                    true
                });
                units.insert(kv::latin1(c.key).to_lowercase(), value);
            }
            true
        });
    }
    units
}

impl Summons {
    /// One per game index: it keeps what it has read, as the TypeScript keeps one per VpkIndex.
    pub fn new(read: impl Fn(&str) -> Option<Vec<u8>> + Send + 'static) -> Self {
        Summons { read: Box::new(read), units: None, folders: HashMap::new(), numbered: HashMap::new() }
    }

    fn units(&mut self) -> &IndexMap<String, Option<String>> {
        if self.units.is_none() {
            self.units = Some((self.read)("scripts/npc/npc_units.txt").map(|t| unit_models(&t)).unwrap_or_default());
        }
        self.units.as_ref().unwrap()
    }

    fn folder_of(&mut self, hero: &str) -> Option<String> {
        if !self.folders.contains_key(hero) {
            let f = hero_model_path(&*self.read, hero).ok().map(|m| format!("{}/", dirname(&normalize_asset_path(&m))));
            self.folders.insert(hero.to_string(), f);
        }
        self.folders[hero].clone()
    }

    fn fits(&mut self, model: &str, plain: &str) -> bool {
        let key = format!("{model}|{plain}");
        if let Some(&f) = self.numbered.get(&key) {
            return f;
        }
        let a = (self.read)(&compiled_asset_path(model));
        let b = (self.read)(&compiled_asset_path(plain));
        let f = matches!((a, b), (Some(a), Some(b)) if numbered_as(&a, &b).is_some());
        self.numbered.insert(key, f);
        f
    }

    /// The plain model `model` goes under for `unit`, or None.
    pub fn resolve(&mut self, unit: &str, heroes: &[String], model: &str) -> Option<String> {
        let units = self.units();
        let named: Vec<Option<String>> = match units.get(unit) {
            Some(m) => vec![m.clone()],
            None => units.iter().filter(|(name, _)| name.starts_with(unit)).map(|(_, m)| m.clone()).collect(),
        };
        let mut models: Vec<String> = Vec::new();
        for m in named.into_iter().flatten().filter(|m| !m.is_empty()) {
            let m = normalize_asset_path(&m);
            if !models.contains(&m) {
                models.push(m);
            }
        }
        if models.len() != 1 {
            return None;
        }
        let own = heroes.iter().any(|h| self.folder_of(h).is_some_and(|f| models[0].starts_with(&f)));
        (own && self.fits(model, &models[0])).then(|| models[0].clone())
    }
}

/// A hero model as it goes under the plain hero's path: its animations that need the item's
/// activity modifiers made the ones it plays without them. One the reader cannot open goes in as
/// it is.
pub(crate) fn hero_model_bytes(data: Vec<u8>, activities: &[String]) -> Vec<u8> {
    let mut model = data.clone();
    for m in activities {
        match as_model(&model, Some(m)) {
            Ok(next) => model = next,
            Err(_) => return data,
        }
    }
    model
}

/// A body, and the plain model it plays the clips of: that one's new path and its bytes.
type BodyAndClips = (Vec<u8>, (String, Vec<u8>));

/// A model that has no clips of its own and names the plain one for them, as each of Tiny's bodies
/// does: over that very model it named itself and stood frozen. The plain model goes beside it
/// under another name, and the body names that one. The body and the plain model, or None for a body
/// with its own clips.
fn clips_beside(
    body: &[u8],
    to: &str,
    read: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> Option<BodyAndClips> {
    let plain = to.strip_suffix(".vmdl_c")?;
    let (from, beside) = (format!("{plain}.vmdl"), format!("{plain}_mm_clips.vmdl"));
    if !crate::model_loadout::included_models(body).iter().any(|m| normalize_asset_path(m) == from) {
        return None;
    }
    let clips = read(to)?;
    let own = crate::resource::renamed(body, &|p| (normalize_asset_path(p) == from).then(|| beside.clone()));
    Some((own, (format!("{beside}_c"), clips)))
}

/// The compiled files of `copies` read out of pak01 and staged under their plain paths, as
/// (path, bytes). `skip`: the paths, lowercased, something else fills.
pub fn game_asset_entries(
    read: &dyn Fn(&str) -> Option<Vec<u8>>,
    copies: &[AssetCopy],
    skip: &dyn Fn(&str) -> bool,
) -> Result<Vec<(String, Vec<u8>)>, String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut dragger = ClothDragger::new(|p: &str| read(p));
    for copy in copies {
        let to = match copy {
            AssetCopy::Hero { hero, .. } => compiled_asset_path(&match form_of_unit(hero) {
                Some((hero, form)) => hero_form_path(read, hero, form)?,
                None => hero_model_path(read, hero)?,
            }),
            AssetCopy::Unit { to, .. } | AssetCopy::Path { to, .. } => compiled_asset_path(to),
        };
        let from = match copy {
            // a hero's copy from nowhere is the hero's own model, with its modifiers off
            AssetCopy::Hero { from, .. } if from.is_empty() => to.clone(),
            AssetCopy::Hero { from, .. } | AssetCopy::Unit { from, .. } | AssetCopy::Path { from, .. } => {
                compiled_asset_path(from)
            }
        };
        if from.is_empty() || to.is_empty() || seen.contains(&to) || skip(&to.to_lowercase()) {
            continue;
        }
        let data = read(&from);
        let Some(data) = data else {
            // the game's own table names effects it has not got (Tyrian Rectifier's chakram hit): the
            // stock effect stays, and the item is worn without that one
            if matches!(copy, AssetCopy::Path { optional: Some(true), .. }) || from.ends_with(".vpcf_c") {
                continue;
            }
            return Err(t("Не найден {0}", &[serde_json::json!(from)]));
        };
        let skin = match copy {
            AssetCopy::Hero { skin, .. } | AssetCopy::Unit { skin, .. } | AssetCopy::Path { skin, .. } => {
                skin.unwrap_or(0) as usize
            }
        };
        // in the item's material set first: a unit is left out if it has not got it, a hero's body
        // or an item goes in as it is, since the wrong colours beat the plain model
        let worn = match copy {
            AssetCopy::Unit { .. } if skin != 0 => with_skin(&data, skin),
            _ if skin != 0 => Some(with_skin(&data, skin).unwrap_or(data)),
            _ => Some(data),
        };
        let bytes = match copy {
            AssetCopy::Unit { .. } => worn.and_then(|w| numbered_as(&w, &read(&to).unwrap_or_default())),
            AssetCopy::Hero { activities, .. } => {
                worn.map(|w| {
                    let (own, plain) = (hero_model_bytes(w, activities), read(&to).unwrap_or_default());
                    attached_as(&numbered_as(&own, &plain).unwrap_or(own), &plain)
                })
            }
            AssetCopy::Path { form, .. } => {
                let drags = to.ends_with(".vmdl_c") && form != &Some(true) && (torn_when_sewn(&from) || dragger.drags(&to));
                let worn = worn.map(|w| if drags { without_cloth(&w) } else { w });
                // Terrorblade's demon form is an item's model, and the hero himself while it lasts
                let plain = if to.ends_with(".vmdl_c") { read(&to).filter(|p| walks(p)) } else { None };
                worn.map(|w| plain.and_then(|p| numbered_as(&w, &p)).unwrap_or(w))
            }
        };
        let Some(mut bytes) = bytes else { continue };
        if to.ends_with(".vmdl_c") {
            if let Some((own, clips)) = clips_beside(&bytes, &to, read) {
                bytes = own;
                if seen.insert(clips.0.clone()) {
                    out.push(clips);
                }
            }
        }
        out.push((to.clone(), bytes));
        seen.insert(to);
    }
    Ok(out)
}

#[cfg(test)]
mod missing_file_tests {
    use super::*;

    /// F83DJD, 2026-12-27: Tiny stood still in every set, whose bodies play the plain model's clips.
    #[test]
    fn a_body_that_plays_the_plain_models_clips_keeps_them_when_it_takes_its_place() {
        let Some(game) = std::env::var_os("MM_TEST_GAME") else { return };
        let pak = std::path::Path::new(&game).join("dota/pak01_dir.vpk");
        let index = crate::vpk::Index::open(&pak).unwrap();
        let read = |p: &str| index.read(p).ok().flatten();
        let copy = AssetCopy::Hero {
            hero: "npc_dota_hero_tiny_variant_0".into(),
            from: "models/items/tiny/scarlet_quarry/scarlet_quarry01.vmdl".into(),
            skin: None,
            activities: vec![],
        };
        let made = game_asset_entries(&read, &[copy], &|_| false).unwrap();
        let file = |p: &str| &made.iter().find(|(to, _)| to == p).unwrap_or_else(|| panic!("no {p}")).1;
        let plain = "models/heroes/tiny/tiny_01/tiny_01.vmdl_c";
        let clips = "models/heroes/tiny/tiny_01/tiny_01_mm_clips.vmdl";
        assert_eq!(crate::model_loadout::included_models(file(plain)), [clips]);
        assert!(crate::resource::references(file(plain)).unwrap().iter().any(|r| r == clips));
        assert_eq!(*file(&format!("{clips}_c")), read(plain).unwrap(), "the game's own model, untouched");
    }

    /// WS8Z52, 2026-12-31: the plates of Heaven-Piercing Pauldrons stretched behind Invoker.
    #[test]
    fn pauldrons_torn_by_sewing_go_in_without_their_cloth() {
        let Some(game) = std::env::var_os("MM_TEST_GAME") else { return };
        let index = crate::vpk::Index::open(&std::path::Path::new(&game).join("dota/pak01_dir.vpk")).unwrap();
        let read = |p: &str| index.read(p).ok().flatten();
        let worn = |from: &str| {
            let copy = AssetCopy::Path {
                from: from.into(),
                to: "models/heroes/invoker/invoker_shoulder.vmdl".into(),
                optional: None,
                skin: None,
                form: None,
            };
            assert!(crate::model_cloth::has_cloth(&read(&format!("{from}_c")).unwrap()));
            crate::model_cloth::has_cloth(&game_asset_entries(&read, &[copy], &|_| false).unwrap()[0].1)
        };
        assert!(!worn("models/items/invoker/immortal_armor/immortal_armor.vmdl"));
        assert!(worn("models/items/invoker/steampowered_magic_arms/steampowered_magic_arms.vmdl"));
    }

    /// Stoneback Sovereign, 2026-12-25: the table names Tiny's bodies by form, and without the table
    /// on he stood in his plain stone with the set's tree in hand.
    #[test]
    fn an_item_that_is_a_form_of_the_hero_goes_under_that_forms_model() {
        let script = "\"Model\" \"models/tiny_01.vmdl\"\n\"Model1\" \"models/tiny_02.vmdl\"\n";
        let read = |p: &str| match p {
            "scripts/npc/heroes/npc_dota_hero_tiny.txt" => Some(script.as_bytes().to_vec()),
            p => p.starts_with("models/").then(|| p.as_bytes().to_vec()),
        };
        let heroes = ["npc_dota_hero_tiny".to_string()];
        for (form, to) in [(0, "models/tiny_01.vmdl_c"), (1, "models/tiny_02.vmdl_c")] {
            let visuals = format!(
                r#""visuals" {{ "asset_modifier" {{ "type" "entity_model" "asset" "npc_dota_hero_tiny_variant_{form}" "modifier" "models/totem.vmdl" }} }}"#
            );
            let assets = item_assets(br#""items_game" { "items" { } }"#, visuals.as_bytes(), &heroes, None).unwrap();
            let out = game_asset_entries(&read, &assets.asset_copies, &|_| false).unwrap();
            assert_eq!(out, [(to.to_string(), b"models/totem.vmdl_c".to_vec())]);
        }
    }

    #[test]
    fn an_effect_the_game_has_not_got_does_not_take_the_item_off() {
        let copy = |from: &str, to: &str| AssetCopy::Path {
            from: from.into(),
            to: to.into(),
            optional: None,
            skin: None,
            form: None,
        };
        let read = |p: &str| (p == "particles/ti9_chakram.vpcf_c").then(|| b"chakram".to_vec());
        let hit = copy("particles/ti9_hit.vpcf", "particles/hit.vpcf");
        let chakram = copy("particles/ti9_chakram.vpcf", "particles/chakram.vpcf");
        let out = game_asset_entries(&read, &[hit, chakram], &|_| false).unwrap();
        assert_eq!(out, [("particles/chakram.vpcf_c".to_string(), b"chakram".to_vec())]);
        // the item's own model is the item: without it there is nothing to wear
        assert!(game_asset_entries(&read, &[copy("models/a.vmdl", "models/b.vmdl")], &|_| false).is_err());
    }
}

#[cfg(test)]
mod picture_tests {
    use super::*;

    #[test]
    fn an_arcana_keeps_the_plain_picture_of_the_pick_grid_and_a_persona_brings_its_own() {
        let to = |persona: &str| {
            let block = format!(
                "\"visuals\"\n{{\n\"asset_modifier0\"\n{{\n\"type\" \"icon_replacement_hero\"\n\"asset\" \"npc_dota_hero_axe\"\n\
                 \"modifier\" \"npc_dota_hero_axe_alt1\"\n}}\n{persona}}}\n"
            );
            let copies = item_assets(b"\"items_game\"\n{\n\"items\"\n{\n}\n}\n", block.as_bytes(), &[], None).unwrap().asset_copies;
            let grid = |c: &AssetCopy| matches!(c, AssetCopy::Path { to, .. } if to.contains("heroes/selection/"));
            let bar = |c: &AssetCopy| matches!(c, AssetCopy::Path { to, .. } if to.contains("images/heroes/npc_"));
            (copies.iter().any(grid), copies.iter().any(bar))
        };
        assert_eq!(to(""), (false, true));
        assert_eq!(to("\"asset_modifier1\"\n{\n\"type\" \"persona\"\n\"persona\" \"1\"\n}\n"), (true, true));
    }

    /// Rubick's arcana gives the spells he steals its own look, and under the plain path that look was on
    /// the heroes he steals from: every Void in the match cast a green Chronosphere.
    #[test]
    fn a_look_for_stolen_spells_stays_off_the_heroes_they_are_from() {
        let stock = |id: u32, hero: &str| {
            format!("\"{id}\" {{ \"prefab\" \"default_item\" \"used_by_heroes\" {{ \"npc_dota_hero_{hero}\" \"1\" }} }}\n")
        };
        let heroes = [stock(1, "rubick"), stock(2, "faceless_void"), stock(3, "zuus")].concat();
        let text = format!("\"items_game\" {{ \"items\" {{ {heroes} }} }}");
        let theirs = |hero: &str, path: &str| {
            super::of_another_hero(text.as_bytes(), &[format!("npc_dota_hero_{hero}")], path).unwrap()
        };
        let sphere = "particles/units/heroes/hero_faceless_void/faceless_void_chronosphere.vpcf";
        assert!(theirs("rubick", sphere) && !theirs("faceless_void", sphere));
        assert!(theirs("rubick", "models/heroes/facelessvoid/clone.vmdl"), "a folder may drop the underscore");
        assert!(!theirs("rubick", "particles/units/heroes/hero_faceless_void/sphere_rubick.vpcf"), "his by its name");
        assert!(!theirs("rubick", "particles/units/heroes/hero_zeus/zeus_eyes.vpcf"), "no hero is called zeus");
        assert!(!theirs("rubick", "particles/items_fx/blink_dagger_end.vpcf"));
    }
}
