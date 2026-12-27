//! The items inside an installed hero pack, and the pack without some of them.
//!
//! A pack of cosmetics (a set from Effect Studio, another changer, or one an author compiled by
//! hand) puts items in two places: models at the paths of the hero's slots (`invoker_head.vmdl_c`
//! holding another head, or the invisible box that empties the slot), and items sewn into the
//! hero's body (model_merge.rs), often with a copy, or an empty box, left at the slot's path. Which
//! item a piece is comes from its materials: every item of the hero is read out of the game's pak01
//! and its model's materials are its signature. So one item can be in the body and in its slot at
//! once, and switching it off takes it out of both: its draw calls are cut out of every model of
//! the pack (model_parts.rs), a model at one of the game's own paths that has nothing left to draw
//! goes, so the game's own item is back there, and so does a slot's empty box once every item of
//! that slot is off.
//!
//! The pack in the game folder is rewritten, as dropping its item pictures does
//! (installer_repack.rs); the file as it was installed is kept in `userData/mod-parts/` the first
//! time, every change is built from that copy, and with everything on again the copy goes back in
//! byte for byte. The copy stays as long as the mod does, so a part can be switched back on at any
//! time; removing the mod removes it.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;

use serde::Serialize;
use serde_json::{json, Value};

use crate::ability_icons::{icon_file, icon_name_ok};
use crate::file_tx::FileTx;
use crate::hero_names::display_name;
use crate::i18n::t;
use crate::installer::Installer;
use crate::installer_files::MASTER_OFF;
use crate::item_builder_slots::{canonical_hero_id, item_heroes, slot_display_label};
use crate::library::Library;
use crate::model_merge::merged_model;
use crate::model_particles::{with_more_particles, without_particles};
use crate::model_parts::{materials_drawn, without_materials};
use crate::overlays::files_of;
use crate::schema::{inferred_item_slot, items_of, to_utf8, SchemaItem};
use crate::vpk::{self, Entry, Index};

/// The folder in userData that keeps each trimmed pack as it was installed.
pub const STASH_DIR: &str = "mod-parts";

fn io(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn norm(p: &str) -> String {
    p.replace('\\', "/").trim().to_lowercase()
}

/// `models/x.vmdl` as the pack holds it, `models/x.vmdl_c`.
fn compiled(model: &str) -> String {
    let m = norm(model);
    if m.ends_with("_c") {
        m
    } else {
        format!("{m}_c")
    }
}

fn is_model(path: &str) -> bool {
    path.ends_with(".vmdl_c") || path.ends_with(".vmesh_c")
}

/// `models/heroes/x/` of a model path, the folder a hero's body and stock items share.
fn hero_folder(path: &str) -> Option<&str> {
    let rest = path.strip_prefix("models/heroes/")?;
    let end = rest.find('/')?;
    Some(&path[..14 + end + 1])
}

/// A hero's body (or a persona's): `models/heroes/x/x.vmdl`, the file named after its folder.
fn is_body_model(path: &str) -> bool {
    let p = norm(path);
    let Some(folder) = hero_folder(&p) else { return false };
    let stem = p[folder.len()..].trim_end_matches("_c").trim_end_matches(".vmdl");
    !stem.contains('/') && folder.trim_end_matches('/').ends_with(&format!("/{stem}"))
}

/// One item of the hero as the game's table has it.
#[derive(Debug, Clone)]
struct Known {
    id: String,
    name: String,
    slot: String,
    image: String,
    hero: String,
    /// its heroes as the table names them (npc_dota_hero_x)
    heroes: Vec<String>,
    /// its model, `.vmdl_c`, or empty
    model: String,
}

impl Known {
    fn of(i: &SchemaItem, heroes: &[String]) -> Known {
        Known {
            id: i.id.clone(),
            name: to_utf8(&i.name),
            slot: inferred_item_slot(i),
            image: i.image.clone(),
            hero: heroes.first().map(|h| display_name(&canonical_hero_id(h))).unwrap_or_default(),
            heroes: heroes.to_vec(),
            model: if i.model.is_empty() { String::new() } else { compiled(&i.model) },
        }
    }
}

/// Every material a model can be drawn with: its draw calls' and those of its other material
/// sets (an item's styles), lowercased and without the `_c`.
fn materials_of(model: &[u8]) -> Vec<String> {
    let mut out = materials_drawn(model).unwrap_or_default();
    for r in crate::resource::references(model).unwrap_or_default() {
        let r = norm(&r);
        let r = r.strip_suffix("_c").unwrap_or(&r).to_string();
        if r.ends_with(".vmat") && !out.contains(&r) {
            out.push(r);
        }
    }
    out
}

/// A material of a hero's own folder that the game's table does not give an item: the body's.
fn bodily(material: &str) -> bool {
    material.starts_with("materials/models/heroes/") || material.starts_with("models/heroes/")
}

/// What the game says about the items of the heroes a pack is about.
struct Game {
    /// an item's material -> the item
    by_material: HashMap<String, usize>,
    /// a model path (`.vmdl_c`) -> the item it is the model of
    by_model: HashMap<String, usize>,
    /// materials of the heroes' bodies: never an item
    body: HashSet<String>,
    items: Vec<Known>,
    /// a game file an item puts its own in place of (an ability's effect, its icon) -> the items
    /// that do, each with the file it puts there
    swaps: HashMap<String, Vec<(usize, String)>>,
    /// a particle an item creates on the hero (`particle_create`, its model's own list) -> the item
    creates: HashMap<String, Vec<usize>>,
    /// a hero folder (`models/heroes/x/`) -> the hero whose items are kept there
    folder_hero: HashMap<String, String>,
}

/// The particles an item creates on the hero it is worn by (`"type" "particle_create"`), as
/// `.vpcf` paths: a pack made without the item table lists them on a model of the hero
/// (`particle_cfg_list`).
fn creates_of(table: &[u8], id: &str) -> Vec<String> {
    let Ok(Some(v)) = crate::item_visuals::item_visuals(table, id) else { return Vec::new() };
    v.modifiers
        .into_iter()
        .filter(|m| m.ty.eq_ignore_ascii_case("particle_create"))
        .map(|m| norm(&m.modifier))
        .map(|m| m.strip_suffix("_c").map(String::from).unwrap_or(m))
        .filter(|m| m.ends_with(".vpcf"))
        .collect()
}

/// The game files an item's visuals put its own in place of, as (the game's file, the item's):
/// an ability's particle (`"type" "particle"`) and an ability's icon (`"type" "ability_icon"`). A
/// pack made without the item table carries the item's file at the game's path.
fn swaps_of(table: &[u8], id: &str) -> Vec<(String, String)> {
    let Ok(Some(v)) = crate::item_visuals::item_visuals(table, id) else { return Vec::new() };
    let mut out = Vec::new();
    for m in v.modifiers {
        let (asset, modifier) = (norm(&m.asset), norm(&m.modifier));
        if asset.is_empty() || modifier.is_empty() || asset == modifier {
            continue;
        }
        match m.ty.to_lowercase().as_str() {
            "particle" if asset.ends_with(".vpcf") || asset.ends_with(".vpcf_c") => {
                out.push((compiled(&asset), compiled(&modifier)));
            }
            "ability_icon" if icon_name_ok(&asset) && icon_name_ok(&modifier) => {
                out.push((icon_file(&asset), icon_file(&modifier)));
            }
            _ => {}
        }
    }
    out
}

/// The heroes a pack's models belong to, as the table names them (npc_dota_hero_x): the heroes
/// of an item whose model it carries, and of the stock items kept in the folder of a body it carries.
fn heroes_of(table: &[u8], items: &[SchemaItem], paths: &[String]) -> Result<Vec<String>, String> {
    let models: HashSet<&str> = paths.iter().map(String::as_str).filter(|p| is_model(p)).collect();
    let folders: HashSet<&str> = models.iter().filter_map(|p| hero_folder(p)).collect();
    let mut out: Vec<String> = Vec::new();
    for i in items.iter().filter(|i| !i.model.is_empty()) {
        let m = compiled(&i.model);
        let hit = models.contains(m.as_str())
            || (i.prefab == "default_item" && hero_folder(&m).is_some_and(|f| folders.contains(f)));
        if !hit {
            continue;
        }
        for h in item_heroes(table, i.start).map_err(io)? {
            if !out.contains(&h) {
                out.push(h);
            }
        }
    }
    Ok(out)
}

impl Game {
    fn read(table: &[u8], pak01: &Index, paths: &[String]) -> Result<Game, String> {
        let all = items_of(table).map_err(io)?;
        let heroes = heroes_of(table, &all, paths)?;
        let mut game = Game {
            by_material: HashMap::new(),
            by_model: HashMap::new(),
            body: HashSet::new(),
            items: Vec::new(),
            swaps: HashMap::new(),
            creates: HashMap::new(),
            folder_hero: HashMap::new(),
        };
        // the bodies of the heroes, and of every hero folder the pack writes into (a persona's)
        let mut folders: Vec<String> =
            heroes.iter().map(|h| format!("models/heroes/{}/", h.trim_start_matches("npc_dota_hero_"))).collect();
        folders.extend(paths.iter().filter_map(|p| hero_folder(p)).map(String::from));
        for folder in folders {
            let name = folder.trim_end_matches('/').rsplit('/').next().unwrap_or_default();
            if let Ok(Some(b)) = pak01.read(&format!("{folder}{name}.vmdl_c")) {
                game.body.extend(materials_of(&b));
            }
        }
        let mine: Vec<&SchemaItem> = all
            .iter()
            .filter(|i| !i.model.is_empty() || i.has_visuals)
            .filter(|i| item_heroes(table, i.start).is_ok_and(|hs| hs.iter().any(|h| heroes.contains(h))))
            .collect();
        // stock items first: a material a paid item shares with the stock one is the stock one's
        let mut order: Vec<&&SchemaItem> = mine.iter().collect();
        order.sort_by_key(|i| i.prefab != "default_item");
        for i in order {
            let at = game.items.len();
            game.items.push(Known::of(i, &item_heroes(table, i.start).unwrap_or_default()));
            if i.prefab != "default_item" && i.has_visuals {
                for (theirs, own) in swaps_of(table, &i.id) {
                    game.swaps.entry(theirs).or_default().push((at, own));
                }
                for p in creates_of(table, &i.id) {
                    game.creates.entry(p).or_default().push(at);
                }
            }
            if i.model.is_empty() {
                continue;
            }
            let model = compiled(&i.model);
            game.by_model.entry(model.clone()).or_insert(at);
            if let (Some(folder), Some(h)) = (hero_folder(&model), game.items[at].heroes.first()) {
                game.folder_hero.entry(folder.to_string()).or_insert_with(|| h.clone());
            }
            let Ok(Some(bytes)) = pak01.read(&model) else { continue };
            if i.prefab != "default_item" {
                for l in crate::model_particles::model_particle_entries(Some(&bytes)) {
                    game.creates.entry(l.path).or_default().push(at);
                }
            }
            if is_body_model(&model) {
                // a persona's body is the hero, not an item on him
                game.body.extend(materials_of(&bytes));
                continue;
            }
            for m in materials_of(&bytes) {
                game.by_material.entry(m).or_insert(at);
            }
        }
        Ok(game)
    }
}

/// An item inside a pack, for the window: switched on or off as one.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Part {
    /// `item:<id>`, `mat:<folder>` for a piece the game has no item for, `empty:<slot>` for a slot
    /// the pack only empties
    pub key: String,
    pub item_id: Option<String>,
    pub name: String,
    pub slot: String,
    pub slot_label: String,
    pub image: String,
    /// the hero it is worn by, for a pack of several
    pub hero: String,
    /// sewn into a hero's body
    pub in_body: bool,
    /// a model of its own: at its slot's path, its item's, or one the pack adds
    pub in_slot: bool,
    /// the game's files of abilities it puts its own in place of, and effects it creates on the hero
    pub fx: usize,
    pub on: bool,
    /// its model in the game (`.vmdl_c`), to sew it into a body again
    #[serde(skip)]
    pub model: Option<String>,
}

/// What switching parts off does to the files of the pack.
#[derive(Debug, Default)]
struct Plan {
    parts: Vec<Part>,
    /// part -> (model, material) pieces
    pieces: HashMap<String, Vec<(String, String)>>,
    /// slot -> empty models at that slot's paths
    empties: HashMap<String, Vec<String>>,
    /// slot -> the hero whose slot an empty model empties
    empty_hero: HashMap<String, String>,
    /// part -> files of the pack that go with it (an ability's effect or icon it replaces)
    files: HashMap<String, Vec<String>>,
    /// part -> (model, particle) rows of a model's particle list that are the item's effect
    cfg: HashMap<String, Vec<(String, String)>>,
    /// part (an arcana that changes the body) -> the bodies drawn as that arcana's
    bodies: HashMap<String, Vec<String>>,
}

/// A slot as the person reads it; a persona's (`armor_persona_1`) as the plain slot, marked.
pub fn slot_label(slot: &str) -> String {
    match slot.rsplit_once("_persona_") {
        Some((base, n)) if !base.is_empty() && n.bytes().all(|c| c.is_ascii_digit()) => {
            t("{0} · персона", &[json!(slot_display_label(base))])
        }
        _ => slot_display_label(slot),
    }
}

fn folder_of(material: &str) -> String {
    let p = material.rsplit_once('/').map(|(f, _)| f).unwrap_or(material);
    p.rsplit('/').next().unwrap_or(p).to_string()
}

/// The part an item of the table is, with nothing found of it yet.
fn item_part(k: &Known) -> Part {
    Part {
        key: format!("item:{}", k.id),
        item_id: Some(k.id.clone()),
        name: k.name.clone(),
        slot: k.slot.clone(),
        slot_label: slot_label(&k.slot),
        image: k.image.clone(),
        hero: k.hero.clone(),
        in_body: false,
        in_slot: false,
        fx: 0,
        on: true,
        model: (!k.model.is_empty()).then(|| k.model.clone()),
    }
}

fn plan(entries: &[Entry], game: &Game, pak01: &Index) -> Plan {
    let mut plan = Plan::default();
    let mut index: HashMap<String, usize> = HashMap::new();
    let mut add = |plan: &mut Plan, part: Part| -> usize {
        *index.entry(part.key.clone()).or_insert_with(|| {
            plan.parts.push(part);
            plan.parts.len() - 1
        })
    };
    // bodies that draw what is not the hero's and no item's: an arcana's own body
    let mut foreign: HashSet<String> = HashSet::new();
    for e in entries {
        let path = e.path();
        if !is_model(&path) {
            continue;
        }
        let Ok(mats) = materials_drawn(&e.data) else { continue };
        let own = game.by_model.get(&path).copied();
        let body = is_body_model(&path);
        if mats.is_empty() {
            // the invisible box a slot is emptied with, at one of the game's own slot paths
            if let Some(i) = own.filter(|_| pak01.has(&path)) {
                let k = &game.items[i];
                plan.empties.entry(k.slot.clone()).or_default().push(path.clone());
                plan.empty_hero.entry(k.slot.clone()).or_insert_with(|| k.hero.clone());
            }
            continue;
        }
        for m in mats {
            if game.body.contains(&m) {
                continue;
            }
            // a body, or a model that is no item's (a particle's, a prop's), only gives up the items
            // it carries: what else a body draws is the body, an arcana's own torso among it
            // (Bladeform Legacy's, Demon Eater's), which no item of the table names
            if !game.by_material.contains_key(&m) && (bodily(&m) || body || own.is_none()) {
                if body && !bodily(&m) {
                    foreign.insert(path.clone());
                }
                continue;
            }
            let part = match game.by_material.get(&m) {
                Some(&i) => item_part(&game.items[i]),
                // a material of the author's own: its folder names it, the slot the model's path says
                None => {
                    let slot = own.map(|i| game.items[i].slot.clone()).unwrap_or_default();
                    let folder = folder_of(&m);
                    Part {
                        key: format!("mat:{folder}"),
                        item_id: None,
                        name: folder.replace('_', " "),
                        slot_label: if slot.is_empty() { t("Своё", &[]) } else { slot_label(&slot) },
                        slot,
                        image: String::new(),
                        hero: own.map(|i| game.items[i].hero.clone()).unwrap_or_default(),
                        in_body: false,
                        in_slot: false,
                        fx: 0,
                        on: true,
                        model: None,
                    }
                }
            };
            let at = add(&mut plan, part);
            let p = &mut plan.parts[at];
            if body {
                p.in_body = true;
            } else {
                p.in_slot = true;
            }
            plan.pieces.entry(p.key.clone()).or_default().push((path.clone(), m));
        }
    }
    // the effects an item creates, listed on a model of the hero (particle_cfg_list): of the items
    // that create one, the item in the pack whose own piece that model carries, else the one item
    // of them in the pack, else the only one there is; a row many items could have put there and
    // none of them in the pack is left as it is
    for e in entries {
        let path = e.path();
        if !is_model(&path) {
            continue;
        }
        for l in crate::model_particles::model_particle_entries(Some(&e.data)) {
            let Some(cands) = game.creates.get(&l.path) else { continue };
            let key_of = |i: usize| format!("item:{}", game.items[i].id);
            let mut cands = cands.clone();
            cands.dedup();
            let here: Vec<usize> = cands
                .iter()
                .copied()
                .filter(|&i| plan.pieces.get(&key_of(i)).is_some_and(|v| v.iter().any(|(m, _)| m == &path)))
                .collect();
            let there: Vec<usize> =
                cands.iter().copied().filter(|&i| plan.parts.iter().any(|p| p.key == key_of(i))).collect();
            let pick = if here.len() == 1 {
                Some(here[0])
            } else if there.len() == 1 {
                Some(there[0])
            } else {
                (cands.len() == 1).then(|| cands[0])
            };
            let Some(i) = pick else { continue };
            let at = add(&mut plan, item_part(&game.items[i]));
            plan.parts[at].fx += 1;
            let key = plan.parts[at].key.clone();
            plan.cfg.entry(key).or_default().push((path.clone(), l.path));
        }
    }
    // an ability's effect or icon at the game's path: the item's whose file it is, by its bytes,
    // else the one item that swaps that file and is in the pack already
    for e in entries {
        let path = e.path();
        let Some(cands) = game.swaps.get(&path) else { continue };
        let by_bytes = cands.iter().find(|(_, own)| pak01.crc(own) == Some(e.crc)).map(|c| c.0);
        let mut there: Vec<usize> = cands
            .iter()
            .map(|c| c.0)
            .filter(|&i| plan.parts.iter().any(|p| p.item_id.as_deref() == Some(game.items[i].id.as_str())))
            .collect();
        there.dedup();
        let pick = by_bytes.or((there.len() == 1).then(|| there[0]));
        let Some(i) = pick else { continue };
        let at = add(&mut plan, item_part(&game.items[i]));
        plan.parts[at].fx += 1;
        let key = plan.parts[at].key.clone();
        plan.files.entry(key).or_default().push(path);
    }
    // an arcana's own body: the hero's arcana that changes the body (slot hero_base), the one in the
    // pack, else the only one the hero has; switched off, the hero's own body is back
    let mut foreign: Vec<String> = foreign.into_iter().collect();
    foreign.sort();
    for body in foreign {
        let Some(hero) = hero_folder(&body).and_then(|f| game.folder_hero.get(f)) else { continue };
        let arcanas: Vec<usize> = (0..game.items.len())
            .filter(|&i| game.items[i].slot == "hero_base" && game.items[i].heroes.contains(hero))
            .collect();
        let present: Vec<usize> = arcanas
            .iter()
            .copied()
            .filter(|&i| plan.parts.iter().any(|p| p.item_id.as_deref() == Some(game.items[i].id.as_str())))
            .collect();
        let pick = if present.len() == 1 { Some(present[0]) } else { (arcanas.len() == 1).then(|| arcanas[0]) };
        let Some(i) = pick else { continue };
        if !pak01.has(&body) {
            continue;
        }
        let at = add(&mut plan, item_part(&game.items[i]));
        plan.parts[at].in_body = true;
        let key = plan.parts[at].key.clone();
        plan.bodies.entry(key).or_default().push(body);
    }
    // a slot only emptied, with no item of the pack in it: a part of its own
    let slots: HashSet<String> = plan.parts.iter().map(|p| p.slot.clone()).collect();
    let mut lone: Vec<&String> = plan.empties.keys().filter(|s| !slots.contains(*s)).collect();
    lone.sort();
    for slot in lone {
        plan.parts.push(Part {
            key: format!("empty:{slot}"),
            item_id: None,
            name: t("Пустой слот", &[]),
            slot: slot.clone(),
            slot_label: slot_label(slot),
            image: String::new(),
            hero: plan.empty_hero.get(slot).cloned().unwrap_or_default(),
            in_body: false,
            in_slot: true,
            fx: 0,
            on: true,
            model: None,
        });
    }
    plan.parts.sort_by(|a, b| a.slot.cmp(&b.slot).then_with(|| a.name.cmp(&b.name)));
    plan
}

/// The pack's entries with the parts in `off` taken out.
fn trimmed(entries: &[Entry], plan: &Plan, off: &HashSet<String>, pak01: &Index) -> Result<Vec<Entry>, String> {
    let mut cut: HashMap<&str, HashSet<String>> = HashMap::new();
    for key in off {
        for (model, material) in plan.pieces.get(key).map(Vec::as_slice).unwrap_or_default() {
            cut.entry(model.as_str()).or_default().insert(material.clone());
        }
    }
    let mut dropped: HashSet<String> = HashSet::new();
    for key in off {
        dropped.extend(plan.files.get(key).into_iter().flatten().cloned());
    }
    for (slot, files) in &plan.empties {
        let parts: Vec<&Part> = plan.parts.iter().filter(|p| &p.slot == slot).collect();
        if !parts.is_empty() && parts.iter().all(|p| off.contains(&p.key)) {
            dropped.extend(files.iter().cloned());
        }
    }
    let mut unlisted: HashMap<&str, Vec<&str>> = HashMap::new();
    for key in off {
        for (model, particle) in plan.cfg.get(key).map(Vec::as_slice).unwrap_or_default() {
            unlisted.entry(model.as_str()).or_default().push(particle.as_str());
        }
    }
    let reborn: HashSet<&str> =
        off.iter().flat_map(|k| plan.bodies.get(k).into_iter().flatten()).map(String::as_str).collect();
    let mut out = Vec::with_capacity(entries.len());
    for e in entries {
        let path = e.path();
        if dropped.contains(&path) {
            continue;
        }
        let reborn_here = reborn.contains(path.as_str());
        let mut data: Vec<u8> = if reborn_here {
            match own_body(&path, plan, off, pak01) {
                Some(b) => b,
                None => continue,
            }
        } else {
            e.data.to_vec()
        };
        let mut changed = reborn_here;
        if !reborn_here {
            if let Some(mats) = cut.get(path.as_str()) {
                if let Some(next) = without_materials(&data, mats)? {
                    // nothing of it left to draw at one of the game's paths: the game's own file is back
                    if materials_drawn(&next)?.is_empty() && pak01.has(&path) {
                        continue;
                    }
                    data = next;
                    changed = true;
                }
            }
            if let Some(next) = unlisted.get(path.as_str()).and_then(|d| without_particles(&data, d)) {
                data = next;
                changed = true;
            }
        }
        if !changed {
            out.push(e.clone());
            continue;
        }
        let mut e = e.clone();
        e.crc = vpk::crc32(&data);
        e.data = data.into();
        out.push(e);
    }
    Ok(out)
}

/// The hero's own body in place of an arcana's, from the game, with the items of the pack that are
/// still on and were sewn into the arcana's body sewn into it again (model_merge.rs) and their
/// effects listed on it; None when the game has no such body, and then the pack's goes.
fn own_body(path: &str, plan: &Plan, off: &HashSet<String>, pak01: &Index) -> Option<Vec<u8>> {
    let mut body = pak01.read(path).ok()??;
    for p in plan.parts.iter().filter(|p| !off.contains(&p.key)) {
        let sewn = plan.pieces.get(&p.key).is_some_and(|v| v.iter().any(|(m, _)| m == path));
        let Some(model) = p.model.as_deref().filter(|_| sewn) else { continue };
        let Some(item) = pak01.read(model).ok().flatten() else { continue };
        if let Ok(Some(next)) = merged_model(&body, &item) {
            body = next;
        }
    }
    let effects: Vec<&str> = plan
        .parts
        .iter()
        .filter(|p| !off.contains(&p.key))
        .flat_map(|p| plan.cfg.get(&p.key).into_iter().flatten())
        .filter(|(m, _)| m == path)
        .map(|(_, e)| e.as_str())
        .collect();
    if !effects.is_empty() {
        if let Some(next) = with_more_particles(&body, &effects) {
            body = next;
        }
    }
    Some(body)
}

/// A pack's parts with their switches, read from the pack as it was installed.
pub fn parts_of(entries: &[Entry], table: &[u8], pak01: &Index, off: &HashSet<String>) -> Result<Vec<Part>, String> {
    let paths: Vec<String> = entries.iter().map(Entry::path).collect();
    let game = Game::read(table, pak01, &paths)?;
    let mut parts = plan(entries, &game, pak01).parts;
    for p in parts.iter_mut() {
        p.on = !off.contains(&p.key);
    }
    Ok(parts)
}

/// The keys of a record's parts that are off.
pub fn parts_off(rec: &Value) -> HashSet<String> {
    rec.get("partsOff")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).map(String::from).collect())
        .unwrap_or_default()
}

/// A record's pack as it was installed, and where it is now.
struct Original {
    /// the pak in the language folder
    pak: PathBuf,
    bytes: Vec<u8>,
    entries: Vec<Entry>,
    /// the parts off in the file there now
    off: HashSet<String>,
    /// read from the language folder, not from the kept copy: it is to be kept
    fresh: bool,
}

fn safe_name(id: &str) -> String {
    id.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect()
}

impl Installer {
    /// Where a trimmed record's pack is kept as it was installed.
    pub fn parts_stash(&self, rec: &Value) -> PathBuf {
        let id = rec.get("id").map(crate::js::string).unwrap_or_default();
        self.user_data.join(STASH_DIR).join(format!("{}.vpk", safe_name(&id)))
    }

    /// The record's one pak in the language folder, wherever its switch has it.
    fn parts_pak(&self, rec: &Value) -> Result<PathBuf, String> {
        if rec.get("kind").and_then(Value::as_str) == Some("pack") {
            return Err(t("Это общий пак нескольких модов: предметы в нём не разбираются", &[]));
        }
        let files = files_of(rec.get("files").unwrap_or(&Value::Null));
        let mut paks = files.iter().filter(|f| f.root == "lang" && f.rel_path.to_lowercase().ends_with("_dir.vpk"));
        let (Some(one), None) = (paks.next(), paks.next()) else {
            return Err(t("У мода не один пак: предметы в нём не разбираются", &[]));
        };
        let lang = self.lang_folder()?;
        let base = lang.join(&one.rel_path);
        ["", ".off", MASTER_OFF]
            .iter()
            .map(|s| crate::installer::with_suffix(&base, s))
            .find(|p| p.exists())
            .ok_or_else(|| t("Файл мода не найден", &[]))
    }

    /// The record's pack as it was installed (the kept copy once one was made), and the parts that
    /// are off in the file there now. A file that is not the one this wrote last (the mod was
    /// updated, or put back by hand) is the pack as installed again, with every part on; the next
    /// change keeps it in place of the old copy.
    fn parts_original(&self, rec: &Value) -> Result<Original, String> {
        let pak = self.parts_pak(rec)?;
        let stash = self.parts_stash(rec);
        let wrote = rec.get("partsCrc").and_then(Value::as_u64);
        let ours =
            stash.exists() && wrote.is_some() && wrote == Some(u64::from(vpk::crc32(&fs::read(&pak).map_err(io)?)));
        let from = if ours { stash } else { pak.clone() };
        let off = if ours { parts_off(rec) } else { HashSet::new() };
        let buf = fs::read(&from).map_err(io)?;
        let entries = vpk::read_entries(&buf, &from, None).map_err(io)?;
        Ok(Original { pak, bytes: buf, entries, off, fresh: !ours })
    }

    fn pak01(&self) -> Result<std::sync::Arc<Index>, String> {
        let game = self.game.as_ref().ok_or_else(|| t("Путь к Dota 2 не задан", &[]))?;
        crate::vpk_shared::shared_index(&game.join("dota").join("pak01_dir.vpk")).map_err(io)
    }

    fn game_table(&self) -> Result<Vec<u8>, String> {
        let game = self.game.as_ref().ok_or_else(|| t("Путь к Dota 2 не задан", &[]))?;
        Ok(crate::schema::read_game_schema(game)?.0)
    }

    /// The items inside a record's pack and which of them are on.
    pub fn mod_parts(&self, rec: &Value) -> Result<Vec<Part>, String> {
        let o = self.parts_original(rec)?;
        let pak01 = self.pak01()?;
        parts_of(&o.entries, &self.game_table()?, &pak01, &o.off)
    }

    /// The record's pack written again with the parts in `off` taken out; with none, the pack as it
    /// was installed. The pack and the record change together. The copy as installed stays in
    /// userData with every part on again too, so any part can come back at any time; it goes only
    /// with the mod (owner_library.rs remove_one, and sweep_parts_stash for any left over).
    pub fn set_mod_parts(&self, lib: &mut Library, rec: &Value, off: &HashSet<String>) -> Result<Vec<Part>, String> {
        let Original { pak, bytes: original, entries, fresh, .. } = self.parts_original(rec)?;
        let pak01 = self.pak01()?;
        let table = self.game_table()?;
        let paths: Vec<String> = entries.iter().map(Entry::path).collect();
        let game = Game::read(&table, &pak01, &paths)?;
        let plan = plan(&entries, &game, &pak01);
        let known: HashSet<&str> = plan.parts.iter().map(|p| p.key.as_str()).collect();
        let off: HashSet<String> = off.iter().filter(|k| known.contains(k.as_str())).cloned().collect();
        let stash = self.parts_stash(rec);
        let id = rec.get("id").cloned().unwrap_or(Value::Null);
        let mut keys: Vec<&String> = off.iter().collect();
        keys.sort();
        let bytes =
            if off.is_empty() { original.clone() } else { vpk::build(&trimmed(&entries, &plan, &off, &pak01)?) };
        if fresh || !stash.exists() {
            crate::atomic_file::write_file_atomic(&stash, &original).map_err(io)?;
        }
        let crc = json!(vpk::crc32(&bytes));
        FileTx::run(self.journal_dir.as_deref(), self.tx_log(), |tx| {
            tx.write(&pak, &bytes).map_err(io)?;
            lib.update(&id, &json!({ "partsOff": keys, "partsCrc": crc }), Some(tx)).map_err(io).map(|_| ())
        })?;
        let mut parts = plan.parts;
        for p in parts.iter_mut() {
            p.on = !off.contains(&p.key);
        }
        Ok(parts)
    }

    /// Kept copies of packs whose record is gone.
    pub fn sweep_parts_stash(&self, lib: &Library) {
        let dir = self.user_data.join(STASH_DIR);
        let Ok(list) = fs::read_dir(&dir) else { return };
        let kept: HashSet<PathBuf> = lib.list().iter().map(|r| self.parts_stash(r)).collect();
        for f in list.flatten() {
            if !kept.contains(&f.path()) {
                let _ = fs::remove_file(f.path());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_body_is_the_model_named_after_its_folder() {
        assert!(is_body_model("models/heroes/invoker/invoker.vmdl_c"));
        assert!(is_body_model("models/heroes/invoker_kid/invoker_kid.vmdl"));
        assert!(!is_body_model("models/heroes/invoker/invoker_head.vmdl_c"));
        assert!(!is_body_model("models/items/invoker/magus_apex/magus_apex.vmdl_c"));
        assert_eq!(hero_folder("models/heroes/invoker/invoker_cape.vmdl_c"), Some("models/heroes/invoker/"));
    }

    /// A pack and the game, when MM_TEST_PARTS_VPK names a hero pack and MM_TEST_PAK01 the game's pak01.
    fn real() -> Option<(Vec<Entry>, Vec<u8>, Index)> {
        let pak = PathBuf::from(std::env::var("MM_TEST_PARTS_VPK").ok()?);
        let pak01 = PathBuf::from(std::env::var("MM_TEST_PAK01").ok()?);
        let buf = fs::read(&pak).ok()?;
        let entries = vpk::read_entries(&buf, &pak, None).ok()?;
        let table = vpk::read_entry_file(&pak01, "scripts/items/items_game.txt").ok()??.0;
        Some((entries, table, Index::open(&pak01).ok()?))
    }

    #[test]
    fn every_part_of_a_real_pack_goes_out_of_the_body_and_its_slot() {
        let Some((entries, table, pak01)) = real() else { return };
        let paths: Vec<String> = entries.iter().map(Entry::path).collect();
        let game = Game::read(&table, &pak01, &paths).unwrap();
        let plan = plan(&entries, &game, &pak01);
        for p in &plan.parts {
            let at: Vec<String> = plan
                .pieces
                .get(&p.key)
                .map(|v| v.iter().map(|x| format!("{} {}", x.0, x.1)).collect())
                .unwrap_or_default();
            eprintln!(
                "PART {} | {} | {} | body {} slot {} fx {} | {at:?} cfg {:?} bodies {:?}",
                p.key,
                p.name,
                p.slot,
                p.in_body,
                p.in_slot,
                p.fx,
                plan.cfg.get(&p.key),
                plan.bodies.get(&p.key)
            );
        }
        eprintln!("EMPTIES {:?}", plan.empties);
        assert!(!plan.parts.is_empty());
        let off: HashSet<String> = plan.parts.iter().map(|p| p.key.clone()).collect();
        let left = trimmed(&entries, &plan, &off, &pak01).unwrap();
        let bodies: HashSet<&String> = plan.bodies.values().flatten().collect();
        for e in &left {
            let path = e.path();
            if !is_model(&path) {
                continue;
            }
            let mats = materials_drawn(&e.data).unwrap();
            for (key, pieces) in &plan.pieces {
                for (_, m) in pieces {
                    assert!(!mats.contains(m), "{key} {m} is still drawn by {path}");
                }
            }
            let listed = crate::model_particles::model_particle_entries(Some(&e.data));
            for (key, rows) in &plan.cfg {
                for (_, fx) in rows {
                    assert!(listed.iter().all(|l| &l.path != fx), "{key} {fx} is still listed on {path}");
                }
            }
            // an arcana's body switched off is the game's own body again
            if bodies.contains(&path) {
                assert_eq!(&e.data[..], &pak01.read(&path).unwrap().unwrap()[..], "{path} is not the game's body");
            }
        }
    }

    /// One arcana off and the rest on: its body is the game's again, with the items that are still
    /// on sewn into it.
    #[test]
    fn an_arcana_off_brings_the_heros_own_body_with_the_rest_sewn_in() {
        let Some((entries, table, pak01)) = real() else { return };
        let paths: Vec<String> = entries.iter().map(Entry::path).collect();
        let game = Game::read(&table, &pak01, &paths).unwrap();
        let plan = plan(&entries, &game, &pak01);
        for (key, bodies) in &plan.bodies {
            let off: HashSet<String> = [key.clone()].into();
            let left = trimmed(&entries, &plan, &off, &pak01).unwrap();
            for body in bodies {
                let e = left.iter().find(|e| &e.path() == body).expect("the body stays");
                let mats = materials_drawn(&e.data).unwrap();
                let own = materials_drawn(&pak01.read(body).unwrap().unwrap()).unwrap();
                assert!(own.iter().all(|m| mats.contains(m)), "{body} lost its own materials");
                eprintln!("{key} off: {body} draws {mats:?}");
            }
        }
    }
}

#[cfg(test)]
mod swap_tests {
    use super::*;

    /// A pack as a changer writes one without the item table: a hero item's model at its own path,
    /// and every ability effect and icon the item swaps, its own file put at the game's path.
    #[test]
    fn an_items_ability_effects_and_icons_go_with_it() {
        let Some(pak01) = std::env::var("MM_TEST_PAK01").ok().map(PathBuf::from) else { return };
        let index = Index::open(&pak01).unwrap();
        let table = vpk::read_entry_file(&pak01, "scripts/items/items_game.txt").unwrap().unwrap().0;
        let items = items_of(&table).unwrap();
        // a Slark item with a model that swaps at least one particle and one icon
        let pick = items
            .iter()
            .filter(|i| !i.model.is_empty() && i.prefab != "default_item")
            .filter(|i| item_heroes(&table, i.start).is_ok_and(|h| h.contains(&"npc_dota_hero_slark".to_string())))
            .find(|i| {
                let s = swaps_of(&table, &i.id);
                s.iter().any(|(a, _)| a.ends_with(".vpcf_c")) && s.iter().any(|(a, _)| a.ends_with(".vtex_c"))
            })
            .expect("a Slark item that swaps an effect and an icon");
        let model = compiled(&pick.model);
        let mut entries = vec![vpk::entry_at(&model, index.read(&model).unwrap().unwrap().into())];
        let swaps: Vec<(String, String)> =
            swaps_of(&table, &pick.id).into_iter().filter(|(_, own)| index.has(own)).collect();
        for (theirs, own) in &swaps {
            entries.push(vpk::entry_at(theirs, index.read(own).unwrap().unwrap().into()));
        }
        let paths: Vec<String> = entries.iter().map(Entry::path).collect();
        let game = Game::read(&table, &index, &paths).unwrap();
        let plan = plan(&entries, &game, &index);
        let key = format!("item:{}", pick.id);
        let part = plan.parts.iter().find(|p| p.key == key).expect("the item is a part");
        eprintln!("{} ({}): {} files {:?}", pick.name, pick.id, part.fx, plan.files.get(&key));
        assert_eq!(part.fx, swaps.len());
        let left = trimmed(&entries, &plan, &[key].into(), &index).unwrap();
        for (theirs, _) in &swaps {
            assert!(left.iter().all(|e| &e.path() != theirs), "{theirs} stayed");
        }
    }
}
