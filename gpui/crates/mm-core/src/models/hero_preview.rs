//! The models of a hero as the item builder dresses it, for the 3D preview in the hero's window:
//! the body, and for each slot the item picked there, or the stock item
//! where none is. `plan` reads all of it out of the game's files and the table; `models` exports
//! what the plan names and hands the window each model's bytes with its pictures inside.

use std::sync::OnceLock;

use indexmap::IndexMap;
use regex::Regex;
use serde::Serialize;
use serde_json::{json, Value};

use crate::hero_preview_picks as picks;
use crate::item_builder_assets::normalize_asset_path as norm;
use crate::model_bodygroups::{first_choice, hidden_meshes};
use crate::model_loadout::{self as loadout, Motion};

type R<T> = Result<T, String>;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn latin1(b: &[u8]) -> String {
    b.iter().map(|&c| c as char).collect()
}

/// The clip a body without a loadout sequence stands in (Lone Druid, Magnus).
const IDLE: &str = "idle";

/// One worn model of the plan.
#[derive(Debug, Clone, Serialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlanPart {
    pub slot: String,
    pub name: String,
    pub model: String,
    pub skin: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub style: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub explicit_base_style: Option<bool>,
    /// Some(None) where the part is the Crest and the game has no golden rig for it
    #[serde(skip_serializing_if = "Option::is_none")]
    pub crest_rig: Option<Option<String>>,
    pub fx: Vec<String>,
    /// those of `fx` the person put on the item themselves: they spread over it
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub added: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub replacements: Option<IndexMap<String, String>>,
    pub clip: Option<String>,
    /// what it plays while the hero comes in, and while he does a rare one
    pub entrance: Option<String>,
    pub rare: Option<String>,
    pub hidden: Vec<String>,
    /// what it is on the hero's other forms: Night Stalker's things at night
    #[serde(skip)]
    pub forms: Vec<FormPart>,
}

/// A worn item on another form of the hero ("model_player1" and on).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FormPart {
    pub form: u64,
    pub model: String,
    pub fx: Vec<String>,
}

/// What the preview shows of a hero, before anything exports.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub body: String,
    pub body_skin: f64,
    pub body_fx: Vec<String>,
    pub replacements: IndexMap<String, String>,
    pub clip: Option<String>,
    /// what he does on the page, one after another; `clip` is the likeliest stand of it
    pub turns: loadout::Turns,
    pub idle: String,
    pub motions: Vec<Motion>,
    pub stage: Value,
    pub hero_fx: Vec<String>,
    /// the names the hero's entry in the game's portrait files goes by, the closest first
    #[serde(skip)]
    pub portrait_keys: Vec<String>,
    #[serde(skip)]
    pub bindings: IndexMap<String, Value>,
    pub parts: Vec<PlanPart>,
    /// the body's meshes the items worn turn off
    pub hidden: Vec<String>,
}

fn compiled(model: &str) -> String {
    match model.len().checked_sub(5).and_then(|i| model.get(i..)) {
        Some(end) if end.eq_ignore_ascii_case(".vmdl") => format!("{}.vmdl_c", &model[..model.len() - 5]),
        _ => model.to_string(),
    }
}

fn ends_vmdl(m: &str) -> bool {
    m.len() >= 5 && m.get(m.len() - 5..).is_some_and(|e| e.eq_ignore_ascii_case(".vmdl"))
}

fn truthy_str(v: Option<&Value>) -> Option<String> {
    v.filter(|x| crate::js::truthy(x)).map(crate::js::string)
}

/// `String(x)` as JavaScript writes it, "undefined" for a missing key.
fn js_str(v: Option<&Value>) -> String {
    v.map_or("undefined".into(), crate::js::string)
}

fn ids_of(key: Option<&str>) -> Vec<String> {
    key.unwrap_or("").split(',').map(String::from).collect()
}

/// An item's block as the TypeScript's findItem hands it.
struct Found {
    id: String,
    start: usize,
    end: usize,
}

struct Fields(Vec<(String, String)>);

impl Fields {
    fn get(&self, k: &str) -> Option<&str> {
        self.0.iter().find(|(key, _)| key == k).map(|(_, v)| v.as_str())
    }
    /// `get(k) || ''`, an empty value as none
    fn some(&self, k: &str) -> Option<&str> {
        self.get(k).filter(|v| !v.is_empty())
    }
    /// The item's models for the hero's other forms ("model_player1" and on), by the form.
    fn forms(&self) -> Vec<(u64, String)> {
        (1..4).filter_map(|n| Some((n, norm(self.some(&format!("model_player{n}"))?)))).collect()
    }
}

fn fields(text: &[u8], f: &Found) -> R<Fields> {
    Ok(Fields(crate::schema::item_fields(text, f.start).map_err(err)?))
}

struct Row {
    slot: String,
    rec: Option<Value>,
    stock: Option<Fields>,
    picked: Option<Value>,
    block: Option<Found>,
    worn: Option<Found>,
    visuals: Option<Vec<u8>>,
    raw_model: String,
    chosen_style: u64,
    explicit_base_style: bool,
}

/// `Number(x) || 0` for a field's text.
fn number_or_zero(v: Option<&str>) -> f64 {
    let n = v.map_or(0.0, |s| crate::js::to_number(&json!(s)));
    if n.is_nan() {
        0.0
    } else {
        n
    }
}

fn skin_u64(n: f64) -> u64 {
    if n.is_finite() && n > 0.0 {
        n as u64
    } else {
        0
    }
}

/// The game's pieces the plan reads.
pub struct Game<'a> {
    pub read: &'a dyn Fn(&str) -> Option<Vec<u8>>,
    pub has: &'a dyn Fn(&str) -> bool,
    pub paths: &'a dyn Fn() -> Vec<String>,
}

/// The arcana level the items worn in `slots` give the hero; some effects are for one of them alone.
fn worn_level(text: &[u8], places: &std::collections::HashMap<String, (usize, usize)>, equipped: &[Value], slots: &[Value]) -> R<f64> {
    let mut level = 0.0f64;
    for worn in equipped.iter().filter(|w| slots.iter().any(|s| s.get("slot") == w.get("slot"))) {
        let Some(&(start, _)) = places.get(&js_str(worn.get("itemId"))) else { continue };
        let Some(visuals) = crate::item_builder::item_visuals(text, start).map_err(err)?.filter(|v| !v.is_empty()) else {
            continue;
        };
        let style = worn.get("effectId").and_then(Value::as_str).map_or(0, crate::item_builder_styles::style_of);
        let styled = crate::item_builder_styles::with_style(&visuals, style).map_err(err)?.0;
        level = level.max(picks::worn_extras(&latin1(&styled))["arcana"].as_f64().unwrap_or(0.0));
    }
    Ok(level)
}

/// What the preview shows of `name` in `slots`, with the library's installed cosmetics worn where the slots pick nothing.
pub fn plan(text: &[u8], game: &Game, library: &[Value], name: &str, slots: &[Value], log: &dyn Fn(&str)) -> R<Plan> {
    let hero = if name.starts_with("npc_dota_hero_") { name.to_string() } else { format!("npc_dota_hero_{name}") };
    let short = hero.strip_prefix("npc_dota_hero_").unwrap_or(&hero).to_string();
    let read = game.read;
    // the window marks the slot on show when it dresses a later form of the hero
    let form = slots.iter().find_map(|s| s.get("form")?.as_u64()).unwrap_or(0);
    let mut body = norm(&crate::item_builder_assets::hero_form_path(read, &hero, form)?);
    let mut parts: Vec<PlanPart> = Vec::new();
    let mut hides: IndexMap<String, IndexMap<String, f64>> = IndexMap::new();
    let (mut modifiers, mut body_fx): (Vec<String>, Vec<String>) = (vec![], vec![]);
    let mut replacements: IndexMap<String, String> = IndexMap::new();
    let mut cp_values: Vec<(String, i64, [f64; 3])> = Vec::new();
    let (mut authored_body_skin, mut arcana_level, mut worn_scale) = (None::<f64>, 0.0_f64, None::<Value>);
    let mut body_skin_visuals: Vec<Vec<u8>> = vec![];
    let mut swaps: IndexMap<String, IndexMap<String, String>> = IndexMap::new();
    let layouts = crate::item_builder_slots::persona_layouts(text).map_err(err)?;
    let places = crate::schema::places_of(text).map_err(err)?;
    let find = |id: &str| places.get(id).map(|&(start, end)| Found { id: id.into(), start, end });
    let given: IndexMap<String, Option<String>> = layouts
        .get(&short)
        .map(|l| l.parts.iter().map(|x| (x.slot.clone(), x.given.as_ref().map(|g| g.id.clone()))).collect())
        .unwrap_or_default();
    let installed: Vec<Value> = library
        .iter()
        .filter(|r| {
            r.get("categoryId").and_then(Value::as_str) == Some("cosmetic")
                && r.get("enabled") != Some(&Value::Bool(false))
                && r.get("itemId").is_some_and(crate::js::truthy)
        })
        .cloned()
        .collect();
    let equipped = picks::preview_equipment(text, &installed, slots)?;
    let level = worn_level(text, &places, &equipped, slots)?;
    let slots = picks::persona_preview_slots(text, &hero, &picks::with_stock_slots(text, &hero, slots)?, &equipped)?;
    let crown = picks::monkey_king_crown(text, &hero, &equipped)?;
    let crown = (!crown.is_null()).then(|| Found {
        id: crate::js::string(&crown["id"]),
        start: crown["start"].as_u64().unwrap_or(0) as usize,
        end: crown["end"].as_u64().unwrap_or(0) as usize,
    });
    let arcana = crown.as_ref().and_then(|_| equipped.iter().find(|r| js_str(r.get("itemId")) == "9050"));
    let slot_of = |s: &Value| s.get("slot").map(crate::js::string).unwrap_or_default();

    let own_slots = read(&format!("scripts/npc/heroes/{hero}.txt")).map(|s| picks::hero_slots(&s)).unwrap_or_default();
    let mut rows: Vec<Row> = Vec::new();
    for s in &slots {
        let slot = slot_of(s);
        let rec = equipped.iter().find(|r| r.get("slot") == Some(&json!(slot))).cloned();
        if rec.is_none() && picks::slot_gone(&own_slots, &slot) {
            continue;
        }
        let crowned = rec.is_none() && slot.ends_with(":head") && crown.is_some();
        let stock_item = if crowned {
            crown.as_ref().map(|c| Found { id: c.id.clone(), start: c.start, end: c.end })
        } else {
            let last = slot.rsplit(':').next().unwrap_or("");
            let id =
                given.get(last).cloned().flatten().filter(|g| !g.is_empty()).unwrap_or_else(|| js_str(s.get("stock")));
            find(&id)
        };
        let stock = stock_item.as_ref().map(|f| fields(text, f)).transpose()?;
        let rec_id = rec.as_ref().map(|r| js_str(r.get("itemId")));
        let effect = rec.as_ref().and_then(|r| r.get("effectId")).filter(|v| !v.is_null()).map(crate::js::string);
        let (own, over) =
            (stock.as_ref().and_then(|f| f.some("model_player")), rec.as_ref().map(|r| &r["targetItemId"]));
        let picked = match &rec_id {
            Some(id) => Some(picks::item_model(text, id, effect.as_deref(), &hero, own, over.and_then(Value::as_str))?),
            None => None,
        };
        let block = match &rec_id {
            Some(id) => find(id),
            None => None,
        };
        let worn =
            block.as_ref().or(stock_item.as_ref()).map(|f| Found { id: f.id.clone(), start: f.start, end: f.end });
        let visuals = match &worn {
            Some(w) => crate::item_builder::item_visuals(text, w.start).map_err(err)?,
            None => None,
        };
        let raw_model = picked
            .as_ref()
            .and_then(|p| p.get("model"))
            .filter(|m| crate::js::truthy(m))
            .map(crate::js::string)
            .or_else(|| stock.as_ref().and_then(|f| f.some("model_player")).map(String::from))
            .unwrap_or_default();
        let key = match rec.as_ref().and_then(|r| r.get("effectId")).filter(|v| !v.is_null()) {
            Some(v) => crate::js::string(v),
            None if crowned => arcana
                .and_then(|a| a.get("effectId"))
                .filter(|v| !v.is_null())
                .map(crate::js::string)
                .unwrap_or_default(),
            None => String::new(),
        };
        let chosen_style = crate::item_builder_styles::style_of(&key);
        let explicit_base_style =
            picks::explicit_base(&truthy_str(rec.as_ref().and_then(|r| r.get("effectId"))).unwrap_or_default());
        rows.push(Row { slot, rec, stock, picked, block, worn, visuals, raw_model, chosen_style, explicit_base_style });
    }
    let mut family_styles: IndexMap<String, u64> = IndexMap::new();
    for row in &rows {
        let family = crate::model_style_meshes::style_family(&row.raw_model);
        if !family.is_empty() && row.chosen_style > 0 {
            family_styles.insert(family, row.chosen_style);
        }
    }
    for row in &rows {
        let Row { slot, rec, stock, picked, block, worn, visuals, raw_model, explicit_base_style, .. } = row;
        let family = crate::model_style_meshes::style_family(raw_model);
        let chosen_style = if *explicit_base_style {
            0
        } else if row.chosen_style > 0 {
            row.chosen_style
        } else {
            family_styles.get(&family).copied().unwrap_or(0)
        };
        let styled = match visuals {
            Some(v) => Some(crate::item_builder_styles::with_style(v, chosen_style).map_err(err)?),
            None => None,
        };
        let styled_model = styled.as_ref().and_then(|s| s.1.as_ref()).map(|m| latin1(m));
        let model = styled_model.filter(|m| !m.is_empty() && ends_vmdl(m)).unwrap_or_else(|| raw_model.clone());
        let rec_id = rec.as_ref().map(|r| js_str(r.get("itemId")));
        let id = rec_id.clone().unwrap_or_default();
        let is_io = hero == "npc_dota_hero_wisp" && rec.is_some() && picks::io_body(&model);
        let body_slot = slot.ends_with(":hero_base");
        let styled_visuals = styled.as_ref().map(|s| latin1(&s.0));
        if styled_visuals.as_deref().is_some_and(|v| picks::other_form(v, &hero, form)) {
            continue;
        }
        let applied = styled.as_ref().is_some_and(|s| s.2);
        let swap = styled_visuals
            .as_deref()
            .and_then(|v| picks::entity_model(v, &hero, form))
            .filter(|m| !m.is_empty())
            .or_else(|| {
                picked.as_ref().and_then(|p| p.get("body")).filter(|b| crate::js::truthy(b)).map(crate::js::string)
            })
            .or_else(|| (is_io || (body_slot && rec.is_some())).then(|| model.clone()).filter(|m| !m.is_empty()));
        if let Some(sw) = &swap {
            body = norm(sw);
        }
        if let (Some(_), Some(v)) = (rec, styled.as_ref().map(|s| &s.0).filter(|v| !v.is_empty())) {
            body_skin_visuals.push(v.clone());
        }
        if let Some(b) = block {
            let source =
                if applied { styled_visuals.clone().unwrap_or_default() } else { latin1(&text[b.start..b.end]) };
            modifiers.extend(crate::razor_crest_preview::crest_activities(text, &id, &source)?);
            if id == "7571" {
                modifiers.push("aeons".into());
            }
        }
        let fx_source: Vec<u8> = if applied {
            styled.as_ref().map(|s| s.0.clone()).unwrap_or_default()
        } else if let Some(b) =
            picked.as_ref().and_then(|p| p.get("block")).and_then(Value::as_str).filter(|b| !b.is_empty())
        {
            b.chars().map(|c| c as u8).collect()
        } else {
            worn.as_ref().map(|w| text[w.start..w.end].to_vec()).unwrap_or_default()
        };
        // the game's own item plays what its page shows, a pick what its files carry
        let mut roots = if rec.is_some() {
            crate::particle_spec::item_particles(&fx_source, level)
        } else {
            crate::particle_spec::showcase_particles(&fx_source, level)
        };
        let mut added: Vec<String> = (picked.iter().filter_map(|p| p["added"].as_array()).flatten())
            .filter_map(Value::as_str)
            .map(String::from)
            .collect();
        for system in &added {
            if !roots.iter().any(|r| r.eq_ignore_ascii_case(system)) {
                roots.push(system.clone());
            }
        }
        // a courier's effect goes on the whole hero, as it is installed
        let of_courier = |r: &String| {
            added.iter().any(|a| a.eq_ignore_ascii_case(r)) && crate::item_in_body::on_hero(r)
        };
        let (couriers, roots): (Vec<_>, Vec<_>) = roots.into_iter().partition(of_courier);
        body_fx.extend(couriers);
        added.retain(|r| !crate::item_in_body::on_hero(r));
        // the pak's whole listing only for the Crest, which looks there for its glow
        let paths = if id == "6646" { (game.paths)() } else { vec![] };
        let fx = picks::preview_crest_particles(&roots, &model, &id, paths.iter().map(String::as_str));
        let fallback_skin = match worn {
            Some(w) => number_or_zero(fields(text, w)?.get("skin")),
            None => 0.0,
        };
        let skin = match &styled {
            Some(s) => {
                crate::item_skin::worn_skin(&s.0, skin_u64(fallback_skin), Some(&norm(&model))).map_err(err)? as f64
            }
            None => fallback_skin,
        };
        let (style, explicit) = if chosen_style > 0 {
            (Some(chosen_style as f64), None)
        } else if *explicit_base_style {
            (None, Some(true))
        } else {
            (None, None)
        };
        // the game swaps an effect for everything on the hero, whatever item says so; his body's comes first
        if let Some(s) = styled.as_ref().filter(|_| rec.is_some()) {
            for (from, to) in picks::preview_particle_replacements(&s.0, false)? {
                replacements.entry(from).or_insert(to);
            }
            cp_values.extend(picks::preview_control_points(&s.0)?);
        }
        if body_slot || swap.is_some() || is_io || id == "34368" {
            if let Some(s) = &styled {
                replacements.extend(picks::preview_particle_replacements(&s.0, false)?);
            }
            if is_io {
                if let Some(r) = picked.as_ref().and_then(|p| p.get("replacements")).and_then(Value::as_object) {
                    for (k, v) in r {
                        replacements.insert(k.clone(), crate::js::string(v));
                    }
                }
            }
            if rec.is_some() && (body_slot || swap.is_some()) {
                let fb = if fallback_skin != 0.0 {
                    fallback_skin
                } else if id == "7247" {
                    chosen_style as f64
                } else {
                    0.0
                };
                let v = styled.as_ref().map(|s| s.0.as_slice()).unwrap_or(b"");
                authored_body_skin = Some(crate::item_skin::worn_skin(v, skin_u64(fb), None).map_err(err)? as f64);
            }
        }
        let name = rec
            .as_ref()
            .and_then(|r| truthy_str(r.get("name")))
            .or_else(|| stock.as_ref().and_then(|f| f.some("name")).map(String::from))
            .unwrap_or_default();
        // what an item makes for another form of the hero is on that form, who stands beside him
        let source = styled.as_ref().map_or(&fx_source, |s| &s.0);
        let of_form = model.is_empty() && !source.is_empty() && !picks::dressed_forms(source)?.is_empty();
        if model.is_empty() || is_io || body_slot || norm(&model) == body {
            body_fx.extend(fx.into_iter().filter(|_| !of_form));
        } else {
            let picked_reps: Option<IndexMap<String, String>> = picked
                .as_ref()
                .and_then(|p| p.get("replacements"))
                .and_then(Value::as_object)
                .map(|o| o.iter().map(|(k, v)| (k.clone(), crate::js::string(v))).collect());
            let reps = if hero == "npc_dota_hero_terrorblade" && slot.ends_with(":weapon") {
                picks::preview_blade_replacements(picked_reps.as_ref(), styled.as_ref().map(|s| s.0.as_slice()))?
            } else {
                // an item's particle_snapshot modifiers give the effects on it its own shape (items_game);
                // the stock blade's effect is drawn over the stock blade's mesh otherwise
                let mut r = picked_reps.unwrap_or_default();
                if let Some(v) = styled.as_ref().filter(|_| rec.is_some()).map(|s| s.0.as_slice()) {
                    for (from, to) in picks::preview_particle_replacements(v, true)? {
                        if from.ends_with(".vsnap") {
                            r.entry(from).or_insert(to);
                        }
                    }
                }
                Some(r).filter(|r| !r.is_empty())
            };
            let crest_rig = (id == "6646")
                .then(|| crate::razor_crest_preview::golden_crest_model(text, &norm(&model), "6646"))
                .transpose()?;
            let mut forms = Vec::new();
            for (form, model) in worn.as_ref().map(|w| fields(text, w)).transpose()?.map_or(vec![], |f| f.forms()) {
                let mut fx = crate::particle_spec::form_particles(&fx_source, level, form);
                fx.extend(added.iter().filter(|a| !fx.iter().any(|f| f.eq_ignore_ascii_case(a))).cloned().collect::<Vec<_>>());
                forms.push(FormPart { form, model, fx });
            }
            parts.push(PlanPart {
                slot: slot.clone(),
                name: name.clone(),
                model: norm(&model),
                skin,
                style,
                explicit_base_style: explicit,
                crest_rig,
                fx,
                added,
                replacements: reps,
                clip: None,
                entrance: None,
                rare: None,
                hidden: vec![],
                forms,
            });
        }
        if worn.is_some() {
            let source = styled_visuals
                .clone()
                .filter(|v| !v.is_empty())
                .or_else(|| visuals.as_ref().map(|v| latin1(v)).filter(|v| !v.is_empty()))
                .unwrap_or_else(|| worn.as_ref().map(|w| latin1(&text[w.start..w.end])).unwrap_or_default());
            let also = picks::worn_extras(&source);
            arcana_level = arcana_level.max(also["arcana"].as_f64().unwrap_or(0.0));
            worn_scale = also["scales"].get(&hero).filter(|s| s.is_number()).cloned().or(worn_scale);
            for extra in also["models"].as_array().into_iter().flatten() {
                parts.push(PlanPart {
                    slot: slot.clone(),
                    name: name.clone(),
                    model: crate::js::string(extra),
                    style,
                    explicit_base_style: explicit,
                    ..Default::default()
                });
            }
            for g in also["groups"].as_array().into_iter().flatten() {
                hides
                    .entry(crate::js::string(&g["model"]))
                    .or_default()
                    .insert(crate::js::string(&g["group"]), g["value"].as_f64().unwrap_or(0.0));
            }
        }
        if let Some(id) = rec_id {
            let effect = rec.as_ref().and_then(|r| r.get("effectId")).filter(|v| !v.is_null()).map(crate::js::string);
            let made = crate::item_builder_refits::pick_models(text, &id, &ids_of(effect.as_deref())).map_err(err)?;
            swaps.insert(slot.clone(), made.map(|m| m.swaps).unwrap_or_default());
        }
    }
    body = swaps.values().find_map(|made| made.get(&body).cloned()).unwrap_or(body);
    let head_slot = slots.iter().map(slot_of).find(|s| s.ends_with(":head"));
    let hat = head_slot.as_ref().is_some_and(|h| equipped.iter().any(|r| r.get("slot") == Some(&json!(h))));
    let stock_head = picks::preview_stock_head(text, &hero, &body, game.has, hat)?;
    if let Some(head) = stock_head {
        if !parts.iter().any(|p| p.slot.ends_with(":body_head") || p.model == head) {
            parts.push(PlanPart { slot: "body_head".into(), name: "Head".into(), model: head, ..Default::default() });
        }
    }
    let body_family = crate::model_style_meshes::style_family(&body);
    let mut targeted: Option<f64> = None;
    // an item that names no model paints the hero's body with its set (Lina's Calavera head, the
    // Snowbeast's), unless another body is on: an arcana's sets are its own styles
    let own_body = |v: &Vec<u8>| picks::entity_model(&crate::kv::latin1(v), &hero, form).is_none();
    let implicit = body_skin_visuals.iter().all(own_body);
    for visuals in &body_skin_visuals {
        if let Some(s) = picks::body_skin_for(visuals, &hero, &body, implicit)? {
            targeted = Some(s);
        }
    }
    let body_skin = match targeted {
        Some(s) => s,
        None if !body_family.is_empty() && family_styles.contains_key(&body_family) => {
            family_styles[&body_family] as f64
        }
        None => authored_body_skin.unwrap_or(0.0),
    };
    let picks_of: Vec<&String> = rows.iter().filter(|r| r.rec.is_some()).map(|r| &r.slot).collect();
    for x in parts.iter_mut() {
        for (slot, made) in &swaps {
            if *slot != x.slot {
                x.model = norm(made.get(&x.model).filter(|m| !m.is_empty()).unwrap_or(&x.model));
            }
        }
        let file = read(&compiled(&x.model));
        let seqs = loadout::all_sequences(read, file.as_deref());
        x.clip = loadout::wearable_clip(&seqs);
        let turns = loadout::Turns::of(&seqs, &modifiers, None);
        x.entrance = loadout::Turns::first(&turns.entrances).map(String::from);
        x.rare = loadout::Turns::first(&turns.rares).map(String::from);
        if let Some(f) = &file {
            let mut groups = picks::wearable_groups(hides.get(&x.model), arcana_level);
            // an item chosen to be looked at is there even if the game shows it only in a fight
            if let Some((group, choice)) = first_choice(f).filter(|_| picks_of.contains(&&x.slot)) {
                groups.entry(group).or_insert(choice);
            }
            x.hidden = hidden_meshes(f, &groups)?;
        }
    }
    let body_file = read(&compiled(&body));
    let hidden = body_file.as_deref().map(|f| hidden_meshes(f, hides.get(&body).unwrap_or(&IndexMap::new())));
    let hidden = hidden.transpose()?.unwrap_or_default();
    let seqs = loadout::all_sequences(read, body_file.as_deref());
    let clip = loadout::loadout_sequence(&seqs, &modifiers).or_else(|| {
        if hero == "npc_dota_hero_wisp" {
            loadout::wearable_clip(&seqs)
        } else {
            loadout::idle_sequence(&seqs, &modifiers)
        }
    });
    let turns = loadout::Turns::of(&seqs, &modifiers, clip.as_deref());
    let clip = loadout::Turns::first(&turns.stands).map(String::from).or(clip);
    let idle = loadout::idle_sequence(&seqs, &modifiers).filter(|s| !s.is_empty()).unwrap_or_else(|| IDLE.into());
    let script = read(&format!("scripts/npc/heroes/{hero}.txt"));
    let keys = crate::item_builder_slots::portrait_keys(text, layouts.get(&short), &equipped, &hero);
    let portraits = crate::hero_showcase::portraits(read, &keys);
    let mut stage = crate::hero_showcase::hero_stage(portraits.as_deref(), script.as_deref(), &keys);
    stage["backdrop"] = crate::hero_backdrop::of(read, &hero);
    stage["scale"] = worn_scale.unwrap_or(stage["scale"].take());
    let mut bindings: IndexMap<String, Value> = crate::unusual_effects::effects_of(text)
        .map_err(err)?
        .iter()
        .map(|e| (e.system.to_lowercase(), serde_json::to_value(e).unwrap_or(Value::Null)))
        .collect();
    // an item's particle_control_point sets a value on the system it names
    for (system, index, at) in cp_values {
        let entry = bindings.entry(system.clone()).or_insert_with(|| json!({ "system": system, "points": [] }));
        if let Some(points) = entry.get_mut("points").and_then(Value::as_array_mut) {
            points.retain(|p| p["index"].as_i64() != Some(index));
            points.push(json!({ "index": index, "attachType": "WORLDORIGIN", "attachment": null, "offset": at }));
        }
    }
    if hero == "npc_dota_hero_razor" && std::env::var_os("MM_PREVIEW_FX").is_some_and(|v| !v.is_empty()) {
        let head: Vec<&PlanPart> = parts.iter().filter(|p| p.slot.ends_with(":head")).collect();
        log(&format!(
            "razor preview plan: {}",
            crate::js::stringify(
                &json!({ "body": body, "clip": clip, "idle": idle, "modifiers": modifiers, "head": head }),
                ""
            )
        ));
    }
    let item_mods = loadout::item_modifiers(text);
    let motions = loadout::motion_list(&seqs, &modifiers, &item_mods);
    let stock_weapon = !rows.iter().any(|r| r.slot.ends_with(":weapon") && r.rec.is_some());
    let hero_fx = picks::preview_hero_particles(script.as_deref(), &hero, stock_weapon, game.has)?;
    Ok(Plan {
        body,
        body_skin,
        body_fx,
        replacements,
        clip,
        turns,
        idle,
        motions,
        stage,
        hero_fx,
        portrait_keys: keys,
        bindings,
        parts,
        hidden,
    })
}

// ---------------------------------------------------------------------------------------------
// The models, exported and made ready for the window

use std::path::PathBuf;
use std::sync::Mutex;

use crate::hero_preview_fx::{for_parts, preview_particles, FxPart, FxPlan, PlannedFx};
use crate::loadout_resources::{loadout_models, loadout_resources, loadout_texture_paths, Exporter, Wanted};
use crate::model_glb::Clips;
use crate::particle_spec::{model_attachments_with, model_hitbox_sets_with, particle_textures};

/// The exporter the preview asks: the loadout's, and a model in another material group.
pub trait PreviewExporter: Exporter + Sync {
    /// The model in material group `skin`, under these clips; None where it cannot be made.
    fn skinned(&self, model: &str, skin: usize, bytes: Option<&[u8]>, clips: &[String]) -> Option<PathBuf>;
    /// Whether this exporter makes other material groups at all.
    fn can_skin(&self) -> bool {
        true
    }
}

impl PreviewExporter for crate::model_glb::ModelGlb {
    fn skinned(&self, model: &str, skin: usize, bytes: Option<&[u8]>, clips: &[String]) -> Option<PathBuf> {
        crate::model_glb::ModelGlb::skinned(self, model, skin, bytes, clips)
    }
}

/// One worn model as the window takes it.
#[derive(Debug, Clone, Serialize)]
pub struct ShownPart {
    pub slot: String,
    pub name: String,
    pub glb: Vec<u8>,
    pub attachments: Vec<Value>,
    pub hidden: Vec<String>,
}

/// What the window gets: each model's bytes, its clips and effects.
#[derive(Debug, Clone, Serialize)]
pub struct Shown {
    pub body: Vec<u8>,
    pub clip: String,
    pub stage: Value,
    pub pedestal: Option<Vec<u8>>,
    /// the body's model path, for `motions`, and what else it can be shown doing
    pub model: String,
    pub motions: Vec<Motion>,
    pub parts: Vec<ShownPart>,
    pub missing: Vec<String>,
    /// the body's meshes the items worn turn off
    pub hidden: Vec<String>,
    /// the body's attachment points, and the particles: on the body (part -1) or on a part, by its place in `parts`
    pub attachments: Vec<Value>,
    pub hitboxes: Value,
    pub particles: Vec<PlannedFx>,
    /// the particles' textures as PNG bytes, by the path they name
    pub sprites: IndexMap<String, Vec<u8>>,
    pub resources: Value,
    /// his other forms and summons, stood beside him (hero_companions.rs)
    pub companions: Vec<crate::hero_companions::Companion>,
}

/// The models, or why there are none: "no-game" or "no-body".
#[derive(Debug, Clone)]
pub enum HeroModels {
    Shown(Box<Shown>),
    Not(&'static str),
}

/// An effect's system with what it draws with, for its picture.
#[derive(Debug, Clone)]
pub struct EffectPicture {
    pub def: Value,
    pub sprites: IndexMap<String, Vec<u8>>,
    pub resources: Value,
}

/// Models made ready once, kept up to this many bytes, oldest out first.
const PREPARED_BYTES: usize = 256 * 1024 * 1024;

/// What of the plan its particles are read from.
pub fn fx_plan<'a>(p: &Plan, read: &'a dyn Fn(&str) -> Option<Vec<u8>>) -> FxPlan<'a> {
    FxPlan {
        body: p.body.clone(),
        body_fx: p.body_fx.clone(),
        hero_fx: p.hero_fx.clone(),
        replacements: p.replacements.clone(),
        bindings: p.bindings.clone(),
        read,
        parts: p
            .parts
            .iter()
            .map(|x| FxPart {
                slot: x.slot.clone(),
                model: x.model.clone(),
                style: x.style.unwrap_or(0.0),
                fx: x.fx.clone(),
                added: x.added.clone(),
                replacements: x.replacements.clone(),
            })
            .collect(),
    }
}

fn unique(list: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    list.into_iter().filter(|x| seen.insert(x.clone())).collect()
}

/// The textures these systems draw with, as the window takes them.
pub fn sprites_of(defs: &[Value], res: &Value, glb: &dyn Exporter) -> IndexMap<String, Vec<u8>> {
    let mut wanted: Vec<String> = defs.iter().flat_map(particle_textures).collect();
    wanted.extend(res.get("sheets").and_then(Value::as_object).into_iter().flat_map(|o| o.keys().cloned()));
    for m in res.get("materials").and_then(Value::as_object).into_iter().flat_map(|o| o.values()) {
        wanted.extend(
            m.get("textures").and_then(Value::as_object).into_iter().flat_map(|t| t.values().map(crate::js::string)),
        );
    }
    let wanted = unique(wanted);
    if wanted.is_empty() {
        return IndexMap::new();
    }
    glb.sprites(&wanted).unwrap_or_default().into_iter().filter_map(|(k, v)| v.map(|v| (k, v))).collect()
}

fn defs_of(particles: &[PlannedFx]) -> Vec<Value> {
    particles.iter().map(|x| x.def.clone()).collect()
}

fn thread_error(e: Box<dyn std::any::Any + Send>) -> String {
    e.downcast_ref::<String>()
        .cloned()
        .or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()))
        .unwrap_or_else(|| "export failed".into())
}

type Input = (PathBuf, String, f64);

/// The 3D preview's models, made on demand, with the ones made ready kept between calls.
#[derive(Default)]
pub struct HeroPreview {
    prepared: Mutex<IndexMap<String, Vec<u8>>>,
}

impl HeroPreview {
    pub fn new() -> Self {
        Self::default()
    }

    /// The hero dressed in `slots` as the window shows it.
    #[allow(clippy::too_many_arguments)]
    pub fn models(
        &self,
        text: &[u8],
        game: Option<&Game>,
        library: &[Value],
        glb: &dyn PreviewExporter,
        hero: &str,
        slots: &[Value],
        log: &dyn Fn(&str),
    ) -> R<HeroModels> {
        let Some(game) = game else { return Ok(HeroModels::Not("no-game")) };
        let (p, summoned) = match crate::hero_preview_staged::staged(text, game, library, hero, slots, log) {
            Ok(p) => p,
            Err(e) => {
                log(&format!("preview 3d: {e}"));
                return Ok(HeroModels::Not("no-body"));
            }
        };
        let read = game.read;
        let body_clips: Vec<String> = match &p.clip {
            Some(c) if *c != p.idle => vec![c.clone(), p.idle.clone()],
            _ => vec![p.idle.clone()],
        };
        // out of the game's files alone, so they fetch while the models export: the materials'
        // pictures, and the particles with the models and pictures they name
        let worn: Vec<String> =
            std::iter::once(p.body.clone()).chain(p.parts.iter().map(|x| x.model.clone())).collect();
        let materials = loadout_texture_paths(&worn, read);
        let planned = preview_particles(&fx_plan(&p, read), Some(log))?;
        let planned_defs = defs_of(&planned);
        let textures = unique(planned_defs.iter().flat_map(particle_textures));
        let pedestal = p.stage.get("pedestal").filter(|v| crate::js::truthy(v)).map(crate::js::string);
        let mut files_wanted: Vec<String> =
            p.parts.iter().filter(|x| x.clip.is_none()).map(|x| x.model.clone()).collect();
        files_wanted.extend(p.parts.iter().filter_map(|x| x.crest_rig.clone().flatten()));
        files_wanted.extend(pedestal.clone());
        let clips = unique(p.parts.iter().filter_map(|x| x.clip.clone()));
        let can_skin = glb.can_skin();
        let body_skin = (p.body_skin > 0.0 && can_skin).then(|| (p.body_skin as usize, read(&compiled(&p.body))));
        let skins: Vec<Option<(usize, Option<Vec<u8>>)>> = p
            .parts
            .iter()
            .map(|x| (x.skin > 0.0 && can_skin).then(|| (x.skin as usize, read(&compiled(&x.model)))))
            .collect();
        let exported = std::thread::scope(|sc| {
            let warm = [materials, textures].map(|list| sc.spawn(move || glb.sprites(&list).map(|_| ())));
            let body = sc.spawn(|| glb.glbs(std::slice::from_ref(&p.body), &Clips::Some(body_clips.clone()), false));
            let styled = sc.spawn(|| {
                body_skin.as_ref().and_then(|(skin, bytes)| glb.skinned(&p.body, *skin, bytes.as_deref(), &body_clips))
            });
            let files = sc.spawn(|| glb.glbs(&files_wanted, &Clips::Some(vec![]), false));
            let by_clip: Vec<_> = clips
                .iter()
                .map(|clip| {
                    let models: Vec<String> =
                        p.parts.iter().filter(|x| x.clip.as_ref() == Some(clip)).map(|x| x.model.clone()).collect();
                    sc.spawn(move || glb.glbs(&models, &Clips::Some(vec![clip.clone()]), false))
                })
                .collect();
            let skinned: Vec<_> = p
                .parts
                .iter()
                .zip(&skins)
                .map(|(x, s)| {
                    sc.spawn(move || {
                        let (skin, bytes) = s.as_ref()?;
                        let clips: Vec<String> = x.clip.iter().cloned().collect();
                        glb.skinned(&x.model, *skin, bytes.as_deref(), &clips)
                    })
                })
                .collect();
            let early = loadout_resources(&planned_defs, read, glb);
            let early_sprites = sprites_of(&planned_defs, &early, glb);
            for w in warm {
                let _ = w.join();
            }
            let body = body.join().map_err(thread_error)?;
            let styled = styled.join().map_err(thread_error)?;
            let files = files.join().map_err(thread_error)?;
            let by_clip = by_clip.into_iter().map(|h| h.join().map_err(thread_error)).collect::<R<Vec<_>>>()?;
            let skinned = skinned.into_iter().map(|h| h.join().map_err(thread_error)).collect::<R<Vec<_>>>()?;
            Ok::<_, String>((body, styled, files, by_clip, skinned, early, early_sprites))
        });
        let (body_files, styled_body, files, clip_files, skinned, early, early_sprites) = exported?;
        let Some(body_file) = body_files.get(&p.body).cloned().flatten() else { return Ok(HeroModels::Not("no-body")) };
        let mut missing = Vec::new();
        let mut parts: Vec<ShownPart> = Vec::new();
        let mut inputs: Vec<Input> = vec![(styled_body.unwrap_or(body_file), p.body.clone(), p.body_skin)];
        let mut styles: Vec<f64> = vec![];
        let mut rigs: IndexMap<usize, (PathBuf, String)> = IndexMap::new();
        // each part of the plan's place among those that exported, -1 for one that did not
        let mut placed: Vec<i64> = Vec::new();
        for (i, x) in p.parts.iter().enumerate() {
            let found = skinned[i]
                .clone()
                .or_else(|| files.get(&x.model).cloned().flatten())
                .or_else(|| clip_files.iter().find_map(|got| got.get(&x.model).cloned().flatten()));
            let Some(f) = found else {
                missing.push(if x.name.is_empty() { x.model.clone() } else { x.name.clone() });
                placed.push(-1);
                continue;
            };
            let attachments = model_attachments_with(read(&compiled(&x.model)).as_deref(), &mut |p| read(p));
            inputs.push((f, x.model.clone(), x.skin));
            styles.push(x.style.unwrap_or(0.0));
            if let Some(rig) = x.crest_rig.clone().flatten() {
                if let Some(file) = files.get(&rig).cloned().flatten() {
                    rigs.insert(parts.len(), (file, rig));
                }
            }
            parts.push(ShownPart {
                slot: x.slot.clone(),
                name: x.name.clone(),
                glb: vec![],
                attachments,
                hidden: x.hidden.clone(),
            });
            placed.push(parts.len() as i64 - 1);
        }
        let same = placed.iter().enumerate().all(|(i, &at)| at == i as i64);
        let particles = for_parts(planned, &placed);
        let stand = pedestal.as_ref().and_then(|ped| files.get(ped).cloned().flatten());
        let key_of = |(file, model, skin): &Input| {
            crate::js::stringify(&json!([file.to_string_lossy(), model, crate::js::json_number(*skin)]), "")
        };
        let mut cached: IndexMap<String, Vec<u8>> = IndexMap::new();
        let mut pending: IndexMap<String, &Input> = IndexMap::new();
        {
            let prepared = self.prepared.lock().map_err(err)?;
            for input in &inputs {
                let key = key_of(input);
                match prepared.get(&key) {
                    Some(b) => {
                        cached.insert(key, b.clone());
                    }
                    None => {
                        pending.insert(key, input);
                    }
                }
            }
        }
        // with every part in, the resources fetched early are these; else they are made again for those that came
        let wanted: Vec<Wanted> = pending
            .values()
            .map(|(file, model, skin)| Wanted {
                file: file.clone(),
                model: model.clone(),
                skin: if *skin > 0.0 { *skin as usize } else { 0 },
            })
            .collect();
        let fresh = loadout_models(&wanted, read, glb, None)?;
        let mut resources = if same { early } else { loadout_resources(&defs_of(&particles), read, glb) };
        for (key, model) in pending.keys().zip(fresh) {
            cached.insert(key.clone(), model.ok_or("no model")?);
        }
        let ready: Vec<Vec<u8>> = {
            let mut prepared = self.prepared.lock().map_err(err)?;
            let ready = inputs
                .iter()
                .map(|input| {
                    let key = key_of(input);
                    let model = cached.get(&key).cloned().unwrap_or_default();
                    prepared.shift_remove(&key);
                    prepared.insert(key, model.clone());
                    model
                })
                .collect();
            let mut bytes: usize = prepared.values().map(Vec::len).sum();
            while bytes > PREPARED_BYTES {
                let Some((_, m)) = prepared.shift_remove_index(0) else { break };
                bytes -= m.len();
            }
            ready
        };
        let (body, wearables) = ready.split_first().ok_or("no body")?;
        for (index, part) in parts.iter_mut().enumerate() {
            let model = crate::model_style_meshes::select_style_meshes(&wearables[index], styles[index])?;
            let rig = rigs.get(&index);
            let on_rig = rig.and_then(|(file, _)| crate::razor_crest_preview::normal_crest_on_golden_rig(&model, file));
            let applied = on_rig.is_some();
            part.glb = on_rig.unwrap_or(model);
            if let Some((_, rig_model)) = rig {
                if std::env::var_os("MM_PREVIEW_FX").is_some_and(|v| !v.is_empty()) {
                    log(&format!("razor preview donor: {rig_model}, applied={applied}"));
                }
                if applied {
                    let donor = model_attachments_with(read(&format!("{rig_model}_c")).as_deref(), &mut |p| read(p));
                    part.attachments = crate::razor_crest_preview::merge_crest_attachments(&part.attachments, &donor);
                }
            }
        }
        if hero.strip_prefix("npc_dota_hero_").unwrap_or(hero) == "phantom_assassin" {
            let weapon = parts.iter().find(|x| x.slot.ends_with(":weapon")).map(|x| x.glb.as_slice());
            recover_arcana_snapshots(&mut resources, body, weapon)?;
        }
        let sprites = if same { early_sprites } else { sprites_of(&defs_of(&particles), &resources, glb) };
        let pedestal = crate::hero_pedestals::preview_glb(stand, &p.stage)?;
        let worn_models: Vec<String> = p.parts.iter().map(|x| x.model.clone()).collect();
        let others =
            crate::hero_companions::companion_models(read, game.has, hero, &p.body, &worn_models, summoned.as_deref());
        let companions = crate::hero_companions::companions(&others, read, glb);
        Ok(HeroModels::Shown(Box::new(Shown {
            body: crate::model_style_meshes::hide_preview_only_meshes(body)?,
            clip: p.clip.clone().unwrap_or_else(|| p.idle.clone()),
            model: p.body.clone(),
            motions: p.motions.clone(),
            stage: p.stage.clone(),
            pedestal,
            parts,
            missing,
            hidden: p.hidden.clone(),
            attachments: model_attachments_with(read(&compiled(&p.body)).as_deref(), &mut |p| read(p)),
            hitboxes: model_hitbox_sets_with(read(&compiled(&p.body)).as_deref(), &mut |p| read(p)),
            particles,
            sprites,
            resources,
            companions,
        })))
    }
}

/// Phantom Assassin's arcana snapshots, which the game ships under names it has not got: sampled
/// off her body and her blades instead.
fn recover_arcana_snapshots(resources: &mut Value, body: &[u8], weapon: Option<&[u8]>) -> R<()> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        Regex::new(r"^particles/models/heroes/phantom_assassin/pa_arcana(?:_weapon_[ab])?\.vsnap$").unwrap()
    });
    let missing: Vec<String> = resources
        .get("missing")
        .and_then(Value::as_array)
        .map(|a| a.iter().map(crate::js::string).collect())
        .unwrap_or_default();
    let mut recovered = std::collections::HashSet::new();
    for m in &missing {
        let key = m.to_lowercase();
        if !re.is_match(&key) {
            continue;
        }
        let from = if key.ends_with("pa_arcana.vsnap") { Some(body) } else { weapon };
        let Some(from) = from else { continue };
        let side = if key.ends_with("_weapon_a.vsnap") {
            Some("right")
        } else if key.ends_with("_weapon_b.vsnap") {
            Some("left")
        } else {
            None
        };
        let snapshot = crate::model_snapshot_fallback::snapshot_from_model(from, side, 192.0)?;
        if !snapshot.is_null() {
            if let Some(s) = resources.get_mut("snapshots").and_then(Value::as_object_mut) {
                s.insert(m.clone(), snapshot);
            }
            recovered.insert(m.clone());
        }
    }
    if !recovered.is_empty() {
        resources["missing"] = json!(missing.into_iter().filter(|m| !recovered.contains(m)).collect::<Vec<_>>());
    }
    Ok(())
}

/// Every clip of a body, as GLB bytes; None where it did not export.
pub fn motions(glb: &dyn Exporter, body: &str) -> Option<Vec<u8>> {
    let got = glb.glbs(&[body.to_string()], &Clips::All, false).get(body).cloned().flatten()?;
    std::fs::read(got).ok()
}

/// One model alone (a map prop, a tower look, a worn piece for look-pictures.mjs) as GLB, or None.
pub fn model(glb: &dyn Exporter, file: &str) -> R<Option<Vec<u8>>> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r"(?i)^models/[\w/.-]+\.vmdl$").unwrap());
    if !re.is_match(file) || file.split('/').any(|p| p == ".." || p == ".") {
        return Ok(None);
    }
    match glb.glbs(&[file.to_string()], &Clips::Some(vec![]), false).get(file).cloned().flatten() {
        Some(f) => crate::glb_embed::embed_glb(&f).map(Some),
        None => Ok(None),
    }
}

/// An effect the builder offers (one of its own, or the game's unusual-<n>) as its particle
/// system, with what it draws with, for its picture.
pub fn effect(
    text: &[u8],
    read: Option<crate::loadout_resources::Read>,
    glb: &dyn Exporter,
    id: &str,
) -> R<Option<EffectPicture>> {
    let Some(read) = read else { return Ok(None) };
    let Some(def) = effect_def(text, read, id)? else { return Ok(None) };
    let resources = loadout_resources(std::slice::from_ref(&def), read, glb);
    let sprites = sprites_of(std::slice::from_ref(&def), &resources, glb);
    Ok(Some(EffectPicture { def, sprites, resources }))
}

/// The particle system of an effect by its id, or of a particle of the game by its path.
pub fn effect_def(text: &[u8], read: crate::loadout_resources::Read, id: &str) -> R<Option<Value>> {
    // a particle of the game by its path (the Optimization window's scene), or an effect by its id
    let modifier = if id.starts_with("particles/") && id.ends_with(".vpcf") {
        Some(id.to_string())
    } else {
        match crate::data::item_effects().iter().find(|e| e.id == id) {
            Some(e) => Some(e.modifier.clone()),
            None => crate::unusual_effects::unusual_item_effect(text, id).map_err(err)?.map(|e| e.modifier),
        }
    };
    let Some(modifier) = modifier else { return Ok(None) };
    let mut r = |p: &str| read(p);
    Ok(crate::particle_spec::particle_def(&mut r, &modifier.to_lowercase(), &mut 128, 0, &Default::default()))
}

#[cfg(test)]
#[path = "hero_preview_model_tests.rs"]
mod model_tests;
