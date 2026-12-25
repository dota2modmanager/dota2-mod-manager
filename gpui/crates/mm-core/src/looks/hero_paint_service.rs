//! A hero recoloured part by part, as one record in My mods (issue
//! #422; what the parts are is recolor_layers.rs). The window lists the hero's layers and sends a
//! colour for each one that is on; the pak is built from the game's own pak01, a file at a time,
//! and goes early in the load order with the hero items, so it wins over a catalog mod of the hero.
//!
//! Particles take the colour through recolor.rs. A picture is a compiled texture: one with a PNG
//! inside (vtex.rs) is repainted and put back behind the same header; a block-compressed one is
//! read out as a PNG by ValveResourceFormat (`Decode`), repainted, and built again by Valve's
//! compiler (`Compile`), as the child of a stylesheet that names it, or as the colour of a material
//! of the hero shader for the body's textures. The repaint is the shell's image codec (`Repaint`).
//! A build is seconds of work: the shell runs it off the main thread, and a rebuild after a Dota
//! update is `due` and then `rebuild_now`.
//!
//! A model layer can be finer than one colour (paint_recipe.rs): a part of the model, a colour zone
//! of its texture, and the material. The material is the hero shader's masks: those of the
//! materials drawn from a painted texture are read out, set where the recipe says, and built
//! again by the compiler from their channels, as a material of the hero shader packs them.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use indexmap::IndexMap;
use regex::bytes::Regex;
use serde_json::{json, Map, Value};

use crate::ability_icons::icon_modifiers;
use crate::ability_sounds_service::Compile;
use crate::generated_pak::{files_json, swap_pak, write_pak};
use crate::hero_paint_parts::{materials_by_color, parts_view};
use crate::i18n::t;
use crate::icon_paint::widen_icon_layers;
use crate::installer::Installer;
use crate::library::Library;
use crate::particle_points::{painted, with_points, Point};
use crate::paint_recipe::{parse_look, part_of, split_key, Recipe};
use crate::recolor_layers::{
    hero_abilities, hero_layers, hero_model_folder, item_model_paths, model_color_textures, with_children, with_shares,
    RecolorLayer, WornItem,
};
use crate::resource_compiler::{CompileJob, SourceFile};
use crate::vpk::{Entry, Index};

/// What one file of the game gets.
pub struct FilePaint {
    pub recipe: Recipe,
    /// The player's drawing on it, as a PNG.
    pub art: Option<Vec<u8>>,
}

/// What each file gets, by compiled path.
pub type FilePaints = IndexMap<String, FilePaint>;

/// A mask that takes the material of the recipe its colour texture has.
pub struct MaskPaint {
    /// Which of the hero shader's two it is.
    pub kind: u8,
    pub color: String,
}

/// The files a hero's paint changes, by compiled path.
pub struct Painted {
    pub files: FilePaints,
    pub masks: IndexMap<String, MaskPaint>,
}

/// A PNG painted by a recipe; the shell's image codec in the app, a fake in tests.
pub type Repaint<'a> = &'a dyn Fn(&[u8], &Recipe) -> Result<Vec<u8>, String>;

/// A compressed picture read out as a PNG by ValveResourceFormat (its program, the texture).
pub type Decode<'a> = &'a mut dyn FnMut(&str, &[u8]) -> Result<Vec<u8>, String>;

/// The tools a build may use: ValveResourceFormat's program when it is downloaded, the reader of a
/// compressed picture, and Valve's compiler.
pub struct Tools<'a> {
    pub vrf: Option<String>,
    pub repaint: Repaint<'a>,
    pub decode: Decode<'a>,
    pub compile: Option<Compile<'a>>,
}

/// The materials a costume puts on the hero. It has no model of its own: it wears the hero's body
/// and stock items in another of their material sets (Mars's Diretide one), and painting it found
/// nothing to paint.
fn costume_materials(
    table: &[u8],
    item: &[u8],
    hero: &str,
    read: &mut dyn FnMut(&str) -> Option<Vec<u8>>,
) -> Result<Vec<String>, String> {
    let skin = crate::item_skin::worn_skin(item, 0, None).map_err(|e| e.to_string())? as usize;
    if skin == 0 {
        return Ok(vec![]);
    }
    let mut models = crate::item_builder_slots::stock_models(table, &[format!("npc_dota_hero_{hero}")]).map_err(|e| e.to_string())?;
    let script = read(&format!("scripts/npc/heroes/npc_dota_hero_{hero}.txt")).unwrap_or_default();
    let body = Regex::new(r#"(?i-u)"Model"[\t-\r \xA0]+"(models/[^"]+\.vmdl)""#).expect("a fixed pattern");
    models.extend(body.captures(&script).map(|c| latin1(&c[1])));
    let mut out = indexmap::IndexSet::new();
    for m in models {
        let file = read(&format!("{}_c", m.to_lowercase()));
        out.extend(crate::model_skin::model_skin_materials(file.as_deref(), skin).into_values());
    }
    Ok(out.into_iter().collect())
}

fn io(e: std::io::Error) -> String {
    e.to_string()
}

fn is_hero(h: &str) -> bool {
    (2..=40).contains(&h.len()) && h.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
}

/// The worn items as the window hands them: item ids, no more than a hero has slots for.
pub fn worn_of(items: &Value) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for x in items.as_array().into_iter().flatten() {
        if let Some(s) = x.as_str().filter(|s| (1..=9).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_digit())) {
            if !out.iter().any(|o| o == s) {
                out.push(s.to_string());
            }
        }
    }
    out.truncate(24);
    out
}

fn lang_file(lang: &str) -> &'static str {
    crate::i18n::valve_language(lang)
}

fn latin1(b: &[u8]) -> String {
    b.iter().map(|&c| c as char).collect()
}

/// A compressed picture still to do: the game's file, what it gets, and the masks of the materials
/// drawn from it when the recipe sets a material (path, file, which: 1 or 2).
struct Picture {
    path: String,
    file: Vec<u8>,
    recipe: Recipe,
    masks: Vec<(String, Vec<u8>, u8)>,
    /// the player's drawing on the game's picture, under the paint (paint_art.rs)
    art: Option<Vec<u8>>,
}

impl Picture {
    fn painted(&self) -> bool {
        self.recipe.has_color() || self.art.is_some()
    }

    /// The files it should come back as.
    fn outputs(&self) -> Vec<&str> {
        let own = self.painted().then_some(self.path.as_str());
        own.into_iter().chain(self.masks.iter().map(|m| m.0.as_str())).collect()
    }
}

/// What a build made: the files that took the colour, and the compressed pictures still to do.
struct Built {
    entries: IndexMap<String, Entry>,
    compressed: Vec<Picture>,
}

/// The pak a paint build made and what its record carries, before anything is written: the compile
/// half of [`HeroPaintService::put`], so the channel can run it with the core let go.
pub struct PaintBuild {
    pub vpk: Vec<u8>,
    pub generated: Map<String, Value>,
    pub icons: Vec<String>,
    pub name: String,
}

/// What [`HeroPaintService::prepare_install`] reads under the core before the compile: the validated
/// hero, label, colours and worn items, and the record they replace.
pub struct PaintPlan {
    pub hero: String,
    pub label: String,
    pub colors: Map<String, Value>,
    pub worn: Vec<String>,
    pub old: Option<Value>,
}

/// The inputs of the hero shader a mask is packed from, channel by channel, and a short name for each.
const MASK_INPUTS: [[(&str, &str); 4]; 2] = [
    [
        ("TextureDetailMask", "detail"),
        ("TextureDiffuseWarpMask", "warp"),
        ("TextureMetalnessMask", "metal"),
        ("TextureSelfIllumMask", "illum"),
    ],
    [
        ("TextureSpecularMask", "spec"),
        ("TextureRimMask", "rim"),
        ("TextureTintByBaseMask", "tint"),
        ("TextureSpecularExponent", "exp"),
    ],
];

/// A model layer's textures and their copies: the textures in the same folder that are the same
/// part (one name, another hash), each once, in the order met.
fn with_copies(files: &[String], by_part: &IndexMap<(String, String), Vec<String>>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for f in files {
        let key = (crate::hero_paint_parts::dir_of(f).to_string(), part_of(f));
        for p in std::iter::once(f).chain(by_part.get(&key).into_iter().flatten()) {
            if !out.contains(p) {
                out.push(p.clone());
            }
        }
    }
    out
}

/// The service the paint:* channels call.
pub struct HeroPaintService {
    pub game: Option<PathBuf>,
    /// the app's language, for the ability names
    pub lang: String,
    /// the app's data, where the player's drawings are; none: no drawings
    data: Option<PathBuf>,
}

impl HeroPaintService {
    pub fn new(game: Option<PathBuf>, lang: &str) -> Self {
        HeroPaintService { game, lang: lang.into(), data: None }
    }

    /// With the drawings kept under the app's data (paint_art.rs).
    pub fn with_art(mut self, data: &Path) -> Self {
        self.data = Some(data.to_path_buf());
        self
    }

    fn pak01(&self) -> Result<Arc<Index>, String> {
        let g = self.game.as_ref().ok_or_else(|| t("Не указана папка игры", &[]))?;
        crate::vpk_shared::shared_index(&g.join("dota").join("pak01_dir.vpk")).map_err(|e| e.to_string())
    }

    pub fn mine(lib: &Library, hero: &str) -> Option<Value> {
        lib.list().iter().find(|r| r["generated"]["paint"].as_str() == Some(hero)).cloned()
    }

    /// The pak a hero's switched-on recolour is in: its own, or its copy inside a pack.
    pub fn pak_of(inst: &Installer, records: &[Value], hero: &str) -> Option<PathBuf> {
        let on = |r: &&Value| r.get("enabled") != Some(&Value::Bool(false));
        let his = |r: &&Value| r["generated"]["paint"].as_str() == Some(hero);
        if let Some(r) = records.iter().filter(on).find(his) {
            return inst.lang_file_on_disk(r["files"][0]["relPath"].as_str()?).ok().filter(|p| p.is_file());
        }
        records.iter().filter(on).find_map(|pack| {
            let member = pack["members"].as_array()?.iter().filter(on).find(his)?;
            Some(inst.pack_member_file(pack["id"].as_str()?, member["id"].as_str()?)).filter(|p| p.is_file())
        })
    }

    /// The items picked for the hero in the item builder, and the stock ones the window says he
    /// wears, with the particles they name and their model's colour textures.
    fn picked(&self, lib: &Library, vanilla: &[u8], hero: &str, worn: &[String]) -> Result<Vec<WornItem>, String> {
        let mut ids: Vec<String> = Vec::new();
        let prefix = format!("item:{hero}:");
        for r in lib.list() {
            let slot = r.get("slot").filter(|s| crate::js::truthy(s)).map(crate::js::string).unwrap_or_default();
            if r["categoryId"].as_str() == Some("cosmetic")
                && r.get("enabled") != Some(&Value::Bool(false))
                && slot.starts_with(&prefix)
                && r.get("itemId").is_some_and(crate::js::truthy)
            {
                let id = crate::js::string(&r["itemId"]);
                if !ids.contains(&id) {
                    ids.push(id);
                }
            }
        }
        for w in worn {
            if !ids.contains(w) {
                ids.push(w.clone());
            }
        }
        if ids.is_empty() {
            return Ok(vec![]);
        }
        let index = self.pak01()?;
        let items = crate::schema::items_of(vanilla).map_err(|e| e.to_string())?;
        let name_re = Regex::new(r#"(?-u)"name"[\t-\r \xA0]+"([^"]+)""#).expect("a fixed pattern");
        let particle_re =
            Regex::new(r#"(?i-u)"(?:modifier|asset)"[\t-\r \xA0]+"(particles/[^"]+\.vpcf)""#).expect("a fixed pattern");
        let mut out = Vec::new();
        for id in ids {
            let range = match items.iter().find(|i| i.id == id) {
                Some(i) => Some((i.start, i.end)),
                None => crate::schema::find_item(vanilla, &id, None).map_err(|e| e.to_string())?,
            };
            let Some((start, end)) = range else { continue };
            let block = &vanilla[start..end];
            let name = name_re.captures(block).map(|c| latin1(&c[1]));
            let mut read = |p: &str| index.read(p).ok().flatten();
            let mut models = item_model_paths(&latin1(block));
            if models.is_empty() {
                models = costume_materials(vanilla, block, hero, &mut read)?;
            }
            let textures = model_color_textures(&models, &mut read);
            out.push(WornItem {
                name: name.filter(|n| !n.is_empty()).unwrap_or_else(|| id.clone()),
                id,
                particles: particle_re.captures_iter(block).map(|c| latin1(&c[1])).collect(),
                textures: Some(textures),
            });
        }
        Ok(out)
    }

    /// What the hero's picks set on their own effects, by the effect's file: a painted copy goes over the
    /// one the picks' pak has, so it says the same.
    fn points(lib: &Library, vanilla: &[u8], hero: &str) -> Result<IndexMap<String, Vec<Point>>, String> {
        let prefix = format!("item:{hero}:");
        let text = |r: &Value, key: &str| r.get(key).filter(|s| crate::js::truthy(s)).map(crate::js::string);
        let mut out: IndexMap<String, Vec<Point>> = IndexMap::new();
        for r in lib.list().iter().filter(|r| r["categoryId"].as_str() == Some("cosmetic")) {
            let Some(id) = text(r, "itemId").filter(|_| text(r, "slot").is_some_and(|s| s.starts_with(&prefix))) else {
                continue;
            };
            let found = crate::schema::find_item(vanilla, &id, None).map_err(|e| e.to_string())?;
            if let Some((start, end)) = found.filter(|_| r.get("enabled") != Some(&Value::Bool(false))) {
                let style = crate::item_builder_styles::style_of(&text(r, "effectId").unwrap_or_default());
                for (at, point) in crate::item_files::points_in_style(&vanilla[start..end], style)? {
                    out.entry(at).or_default().push(point);
                }
            }
        }
        Ok(out)
    }

    /// The colours the paints among `records` give the effects of the picks, by the effect's file: the item
    /// table sets an effect's points over the painted file, so it has to say them too.
    pub(crate) fn effect_colors(vanilla: &[u8], records: &[Value]) -> Result<HashMap<String, [f64; 3]>, String> {
        let on = |r: &&Value| r.get("enabled") != Some(&Value::Bool(false));
        let mut out = HashMap::new();
        for paint in records.iter().filter(on) {
            let of = &paint["generated"];
            let (Some(hero), Some(colors)) = (of["paint"].as_str(), of["layers"].as_object()) else { continue };
            let prefix = format!("item:{hero}:");
            for pick in records.iter().filter(on).filter(|r| r["categoryId"].as_str() == Some("cosmetic")) {
                if !pick["slot"].as_str().is_some_and(|s| s.starts_with(&prefix)) {
                    continue;
                }
                let id = crate::js::string(&pick["itemId"]);
                let Some((color, _)) = Recipe::of(colors, &format!("item:{id}"), "").base.color else { continue };
                let Some((start, end)) = crate::schema::find_item(vanilla, &id, None).map_err(|e| e.to_string())? else {
                    continue;
                };
                let style = crate::item_builder_styles::style_of(pick["effectId"].as_str().unwrap_or_default());
                for (at, _) in crate::item_files::points_in_style(&vanilla[start..end], style)? {
                    out.insert(at, color);
                }
            }
        }
        Ok(out)
    }

    pub(crate) fn layers(&self, lib: &Library, vanilla: &[u8], hero: &str, worn: &[String]) -> Result<Vec<RecolorLayer>, String> {
        Ok(self.layers_from(lib, vanilla, hero, worn)?.0)
    }

    /// The layers, and the file each painted icon is read from where that is another (icon_paint.rs).
    fn layers_from(
        &self,
        lib: &Library,
        vanilla: &[u8],
        hero: &str,
        worn: &[String],
    ) -> Result<(Vec<RecolorLayer>, IndexMap<String, String>), String> {
        let no_hero = || t("Нет такого героя: {0}", &[json!(hero)]);
        if !is_hero(hero) {
            return Err(no_hero());
        }
        let index = self.pak01()?;
        let script = index
            .read(&format!("scripts/npc/heroes/npc_dota_hero_{hero}.txt"))
            .map_err(|e| e.to_string())?
            .ok_or_else(no_hero)?;
        let text = String::from_utf8_lossy(&script).into_owned();
        let paths: Vec<&str> = index.paths().collect();
        let items = self.picked(lib, vanilla, hero, worn)?;
        let mut all = hero_layers(&paths, hero, &hero_abilities(&text), &items, hero_model_folder(&text).as_deref());
        let picks = crate::ability_icons_service::AbilityIconsService::picks_of(lib, hero);
        let from = widen_icon_layers(&mut all, &icon_modifiers(vanilla), &picks, &|p| index.has(p));
        // an item's particles create others: those are its effect too
        let mut refs = |p: &str| -> Vec<String> {
            let Some(file) = index.read(p).ok().flatten() else { return vec![] };
            crate::resource::references(&file)
                .map(|r| {
                    r.iter()
                        .map(|r| {
                            let l = r.to_lowercase();
                            if l.ends_with("_c") {
                                l
                            } else {
                                format!("{l}_c")
                            }
                        })
                        .collect()
                })
                .unwrap_or_default()
        };
        for l in all.iter_mut().filter(|l| l.kind == "item") {
            l.files = with_children(&l.files, &mut refs)
                .into_iter()
                .filter(|p| index.read(p).ok().flatten().is_some())
                .collect();
        }
        // a model's texture has copies of the same name for other materials of the item: the
        // armory's and the dissolve's (an arcana's landing_page_*_dissolve materials drew its shoulders
        // from one the build had left as the game has it)
        let models: Vec<&mut RecolorLayer> =
            all.iter_mut().filter(|l| l.kind == "body" || l.kind == "itemModel").collect();
        if !models.is_empty() {
            let dirs: std::collections::HashSet<String> = models
                .iter()
                .flat_map(|l| l.files.iter().map(|f| crate::hero_paint_parts::dir_of(f).to_string()))
                .collect();
            let mut by_part: IndexMap<(String, String), Vec<String>> = IndexMap::new();
            for p in
                paths.iter().filter(|p| p.ends_with(".vtex_c") && dirs.contains(crate::hero_paint_parts::dir_of(p)))
            {
                by_part
                    .entry((crate::hero_paint_parts::dir_of(p).to_string(), part_of(p)))
                    .or_default()
                    .push(p.to_string());
            }
            for l in models {
                l.files = with_copies(&l.files, &by_part);
            }
        }
        Ok((all, from))
    }

    /// Ability names in the app's language, out of the game's abilities_*.txt.
    fn ability_names(&self) -> IndexMap<String, String> {
        let file = format!("resource/localization/abilities_{}.txt", lang_file(&self.lang));
        self.pak01()
            .ok()
            .and_then(|ix| ix.read(&file).ok().flatten())
            .map(|d| crate::cosmetic_names::localization_tokens(&d))
            .unwrap_or_default()
    }

    /// What each file gets, a later layer's winning, as an item's own colour over the body's.
    fn file_paints(&self, hero: &str, layers: &[RecolorLayer], colors: &Map<String, Value>) -> FilePaints {
        let mut paints = IndexMap::new();
        for layer in layers {
            let model = layer.kind == "body" || layer.kind == "itemModel";
            for p in &layer.files {
                let part = if model { part_of(p) } else { String::new() };
                let recipe = Recipe::of(colors, &layer.id, &part);
                let art = self.data.as_ref().filter(|_| model);
                let art = art.and_then(|d| crate::paint_art::load(d, hero, &format!("{}@{part}", layer.id)));
                if !recipe.is_empty() || art.is_some() {
                    paints.insert(p.clone(), FilePaint { recipe, art });
                }
            }
        }
        paints
    }

    /// The files a build would change and how, for the 3D preview to make the same of them.
    pub(crate) fn painted(
        &self,
        hero: &str,
        layers: &[RecolorLayer],
        colors: &Map<String, Value>,
    ) -> Result<Painted, String> {
        let files = self.file_paints(hero, layers, colors);
        let with_mats: Vec<String> =
            files.iter().filter(|(_, f)| f.recipe.has_mats()).map(|(p, _)| p.clone()).collect();
        let mut masks = IndexMap::new();
        if !with_mats.is_empty() {
            for (color, mats) in materials_by_color(&*self.pak01()?, &with_mats) {
                for m in mats {
                    for (kind, path) in [(1, m.masks1), (2, m.masks2)] {
                        if let Some(path) = path {
                            masks.entry(path).or_insert_with(|| MaskPaint { kind, color: color.clone() });
                        }
                    }
                }
            }
        }
        Ok(Painted { files, masks })
    }

    #[allow(clippy::too_many_arguments)]
    fn build_files(
        &self,
        lib: &Library,
        vanilla: &[u8],
        hero: &str,
        colors: &Map<String, Value>,
        worn: &[String],
        repaint: Repaint,
        log: &mut dyn FnMut(String),
    ) -> Result<Built, String> {
        let index = self.pak01()?;
        let mut built = Built { entries: IndexMap::new(), compressed: Vec::new() };
        let (layers, from) = self.layers_from(lib, vanilla, hero, worn)?;
        let points = Self::points(lib, vanilla, hero)?;
        let plans = self.file_paints(hero, &layers, colors);
        let with_mats: Vec<String> =
            plans.iter().filter(|(_, f)| f.recipe.has_mats()).map(|(p, _)| p.clone()).collect();
        let mats = if with_mats.is_empty() { IndexMap::new() } else { materials_by_color(&index, &with_mats) };
        for (p, FilePaint { recipe, art }) in plans {
            let Some(file) = index.read(from.get(&p).unwrap_or(&p)).ok().flatten() else { continue };
            let made = (|| -> Result<(), String> {
                if p.ends_with(".vpcf_c") {
                    let Some((color, _)) = recipe.base.color else { return Ok(()) };
                    let o = crate::recolor::Options { own: Some(true), ..Default::default() };
                    let (out, n) = crate::recolor::recolor_resource(&file, color, &o)?;
                    let own = points.get(&p);
                    let set = own.map(|v| painted(v, color));
                    if n.changed > 0 || set.as_ref() != own {
                        let out = set.and_then(|v| with_points(&out, &v).ok()).unwrap_or(out);
                        built.entries.insert(p.clone(), crate::vpk::entry_at(&p, out.into()));
                    }
                } else if let Some(png) = crate::vtex::png_from_vtex(&file) {
                    if recipe.has_color() || art.is_some() {
                        let mut out = file[..file.len() - png.len()].to_vec();
                        out.extend(match &art {
                            Some(a) => repaint(&crate::paint_art::compose(png, a)?, &recipe)?,
                            None => repaint(png, &recipe)?,
                        });
                        built.entries.insert(p.clone(), crate::vpk::entry_at(&p, out.into()));
                    }
                } else {
                    let mut masks: Vec<(String, Vec<u8>, u8)> = Vec::new();
                    for m in mats.get(&p).into_iter().flatten() {
                        for (kind, mp) in [(1u8, &m.masks1), (2u8, &m.masks2)] {
                            let Some(mp) = mp.as_ref().filter(|mp| !masks.iter().any(|x| &x.0 == *mp)) else {
                                continue;
                            };
                            if let Some(f) = index.read(mp).ok().flatten() {
                                masks.push((mp.clone(), f, kind));
                            }
                        }
                    }
                    if recipe.has_mats() && masks.is_empty() {
                        log(format!("hero paint: {p}: no material with masks is drawn from it, its material stays"));
                    }
                    if recipe.has_color() || art.is_some() || !masks.is_empty() {
                        built.compressed.push(Picture { path: p.clone(), file, recipe, masks, art });
                    }
                }
                Ok(())
            })();
            if let Err(e) = made {
                log(format!("hero paint: {p} left as it is: {e}"));
            }
        }
        Ok(built)
    }

    /// The compressed pictures, read out, repainted and compiled again; none without both tools,
    /// and then why, in words for the player.
    fn pictures(list: &[Picture], tools: &mut Tools, log: &mut dyn FnMut(String)) -> (Vec<Entry>, Option<String>) {
        // the pictures are read by the app's own decoder; the tool is the spare for a format it does not know
        let exe = tools.vrf.clone().unwrap_or_default();
        let Some(compile) = tools.compile.as_mut() else {
            if list.is_empty() {
                return (vec![], None);
            }
            log(format!("hero paint: {} compressed picture(s) left as they are, no compiler", list.len()));
            return (vec![], Some(crate::resource_compiler::need_workshop_tools()));
        };
        if list.is_empty() {
            return (vec![], None);
        }
        let made = (|| -> Result<Vec<Entry>, String> {
            let mut files: Vec<SourceFile> = Vec::new();
            let mut rules: Vec<String> = Vec::new();
            let mut compile_list: Vec<String> = Vec::new();
            // a model's texture comes back under a name of the compiler's: put it under the game's
            let mut textures: IndexMap<String, String> = IndexMap::new();
            // a material's mask comes back under the name of its first channel: put it under the game's
            let mut masks: IndexMap<String, String> = IndexMap::new();
            for pic in list {
                let mut decoded = (tools.decode)(&exe, &pic.file)?;
                // the drawing first: the paint, the zones and the masks all see the picture with it
                if let Some(art) = &pic.art {
                    decoded = crate::paint_art::compose(&decoded, art)?;
                }
                Self::masks_of(pic, &decoded, &exe, &mut *tools.decode, &mut masks, &mut files, &mut compile_list)?;
                if !pic.painted() {
                    continue;
                }
                let p = &pic.path;
                let png = (tools.repaint)(&decoded, &pic.recipe)?;
                if p.starts_with("panorama/images/") {
                    let source = match p.strip_suffix("_png.vtex_c") {
                        Some(s) => format!("{s}.png"),
                        None => p.clone(),
                    };
                    rules.push(format!(
                        ".p{} {{ background-image: url(\"file://{{images}}/{}\"); }}",
                        rules.len(),
                        &source["panorama/images/".len()..]
                    ));
                    files.push(SourceFile { path: source, data: png });
                } else {
                    // a model's texture compiles as the colour of a material of the hero shader
                    let n = textures.len();
                    let source = format!("materials/d2mm_paint/t{n}.png");
                    let vmat = format!("materials/d2mm_paint/t{n}.vmat");
                    let mat = format!("Layer0\n{{\n\tshader \"hero.vfx\"\n\tTextureColor \"{source}\"\n}}\n");
                    files.push(SourceFile { path: source, data: png });
                    files.push(SourceFile { path: vmat.clone(), data: mat.into_bytes() });
                    compile_list.push(vmat);
                    textures.insert(format!("t{n}"), p.clone());
                }
            }
            // Panorama compiles a picture as the child of a style that names it
            if !rules.is_empty() {
                let css = "panorama/styles/d2mm_hero_paint.css".to_string();
                files.push(SourceFile { path: css.clone(), data: rules.join("\n").into_bytes() });
                compile_list.push(css);
            }
            let job = CompileJob { id: "hero_paint".into(), files, compile: compile_list };
            // Valve's compiler now and then dies after it has written its output: one more try
            let out = match compile(&job) {
                Ok(o) => o,
                Err(e) => {
                    log(format!("hero paint: compiling again after: {}", crate::js::slice_utf16(&e, 200)));
                    compile(&job)?
                }
            };
            let own =
                regex::Regex::new(r"^materials/d2mm_paint/(t\d+)_png_[0-9a-f]+\.vtex_c$").expect("a fixed pattern");
            let mask = regex::Regex::new(r"^materials/d2mm_paint/(m\d+_(?:detail|spec))_png_[0-9a-f]+\.vtex_c$")
                .expect("a fixed pattern");
            Ok(out
                .into_iter()
                .filter_map(|e| {
                    let p = e.path();
                    if let Some(c) = own.captures(&p) {
                        return textures.get(&c[1]).map(|to| crate::vpk::entry_at(to, e.data.clone()));
                    }
                    if let Some(c) = mask.captures(&p) {
                        return masks.get(&c[1]).map(|to| crate::vpk::entry_at(to, e.data.clone()));
                    }
                    list.iter().any(|l| l.path == p).then_some(e)
                })
                .collect())
        })();
        match made {
            Ok(entries) => (entries, None),
            Err(e) => {
                // no Workshop Tools, or the tool failed: the particles still go in
                log(format!("hero paint: {} compressed picture(s) left as they are: {e}", list.len()));
                (vec![], Some(e))
            }
        }
    }

    /// A picture's masks, set by its recipe and staged as a material of the hero shader that packs
    /// them again from their channels: `masks` gets the name the compiler will give each.
    fn masks_of(
        pic: &Picture,
        decoded: &[u8],
        exe: &str,
        decode: Decode,
        masks: &mut IndexMap<String, String>,
        files: &mut Vec<SourceFile>,
        compile_list: &mut Vec<String>,
    ) -> Result<(), String> {
        if pic.masks.is_empty() {
            return Ok(());
        }
        let (color, cw, _) = crate::png_paint::decode_rgba(decoded)?;
        for (path, file, kind) in &pic.masks {
            if masks.values().any(|m| m == path) {
                continue;
            }
            let (mut px, mw, mh) = crate::png_paint::decode_rgba(&decode(exe, file)?)?;
            crate::paint_recipe::edit_mask(&mut px, mw as usize, *kind, &color, cw as usize, &pic.recipe);
            let n = masks.len();
            let inputs = &MASK_INPUTS[(*kind as usize).clamp(1, 2) - 1];
            let mut vmat = format!("Layer0\n{{\n\tshader \"hero.vfx\"\n\tF_MASKS_{kind} 1\n");
            for (ch, (input, short)) in inputs.iter().enumerate() {
                let source = format!("materials/d2mm_paint/m{n}_{short}.png");
                files.push(SourceFile { path: source.clone(), data: crate::png_paint::channel_png(&px, mw, mh, ch)? });
                vmat.push_str(&format!("\t{input} \"{source}\"\n"));
            }
            vmat.push_str("}\n");
            let name = format!("materials/d2mm_paint/m{n}.vmat");
            files.push(SourceFile { path: name.clone(), data: vmat.into_bytes() });
            compile_list.push(name);
            masks.insert(format!("m{n}_{}", inputs[0].1), path.clone());
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn put(
        &self,
        inst: &Installer,
        lib: &mut Library,
        vanilla: &[u8],
        (hero, label, colors): (&str, &str, &Map<String, Value>),
        keep_off: bool,
        worn: &[String],
        tools: &mut Tools,
        log: &mut dyn FnMut(String),
    ) -> Result<Value, String> {
        let built = self.build_vp(lib, vanilla, hero, label, colors, worn, tools, log)?;
        self.install_vp(inst, lib, hero, built, keep_off, log)
    }

    /// The compile half of [`Self::put`]: the pak and the record's fields, with no installer or
    /// library write. The channel runs this with the core let go (the VRF reads and the compiler
    /// are the long part); `lib` is the snapshot it read under the core.
    #[allow(clippy::too_many_arguments)]
    pub fn build_vp(
        &self,
        lib: &Library,
        vanilla: &[u8],
        hero: &str,
        label: &str,
        colors: &Map<String, Value>,
        worn: &[String],
        tools: &mut Tools,
        log: &mut dyn FnMut(String),
    ) -> Result<PaintBuild, String> {
        let Built { mut entries, compressed } =
            self.build_files(lib, vanilla, hero, colors, worn, tools.repaint, log)?;
        let (pictures, why) = Self::pictures(&compressed, tools, log);
        for e in pictures {
            entries.insert(e.path(), e);
        }
        if entries.is_empty() {
            // the player is told what stood in the way (issue: "no file took the colour" alone,
            // when the reason in the log was the missing Workshop Tools)
            return Err(match why {
                Some(why) => t("Ни один файл не взял цвет: {0}", &[json!(why)]),
                None => t("Ни один файл не взял цвет", &[]),
            });
        }
        let list: Vec<Entry> = entries.values().cloned().collect();
        let vpk = crate::vpk::build(&list);
        let count = entries.len();
        // pictures the tools could not build again stay as the game has them; the window says how many
        let left = compressed.iter().filter(|c| c.outputs().iter().any(|o| !entries.contains_key(*o))).count();
        let mut g = Map::new();
        g.insert("paint".into(), json!(hero));
        g.insert("label".into(), json!(label));
        g.insert("layers".into(), Value::Object(colors.clone()));
        if !worn.is_empty() {
            g.insert("items".into(), json!(worn));
        }
        if left > 0 {
            g.insert("left".into(), json!(left));
        }
        let name = t("Перекраска: {0}", &[json!(label)]);
        log(format!("hero paint: {hero}, {} layer(s), {count} file(s)", colors.len()));
        let icons: Vec<String> =
            entries.keys().filter(|p| p.starts_with("panorama/images/spellicons/")).cloned().collect();
        Ok(PaintBuild { vpk, generated: g, icons, name })
    }

    /// The install half of [`Self::put`]: the pak [`Self::build_vp`] made written and the record
    /// updated. The caller re-reads the record before this when the compile ran with the core let go.
    pub fn install_vp(
        &self,
        inst: &Installer,
        lib: &mut Library,
        hero: &str,
        built: PaintBuild,
        keep_off: bool,
        log: &mut dyn FnMut(String),
    ) -> Result<Value, String> {
        let PaintBuild { vpk, generated: g, icons, name } = built;
        let rec = if let Some(old) = Self::mine(lib, hero) {
            let off = keep_off && old.get("enabled") == Some(&Value::Bool(false));
            let files = swap_pak(inst, &old, &vpk, off)?;
            let fields = json!({
                "name": name, "files": files_json(&files), "generated": g, "enabled": !off,
                "updatedAt": crate::js::json_number(crate::library::now()),
            });
            lib.update(&old["id"], &fields, None).map_err(io)?.unwrap_or(Value::Null)
        } else {
            let files = write_pak(inst, &vpk)?;
            let new = json!({
                "name": name, "categoryId": "hero-items", "styleLabel": null, "fileRef": null, "preview": null,
                "files": files_json(&files),
            });
            let made = lib.add(&new, None).map_err(io)?;
            lib.update(&made["id"], &json!({ "generated": g }), None).map_err(io)?.unwrap_or(Value::Null)
        };
        let rec = crate::item_files_service::paint_first(inst, lib, rec, log)?;
        if icons.is_empty() {
            return Ok(rec);
        }
        // the hero's Ability icons record copies its picks over these same files: the paint goes first
        let his_icons = |o: &Value| o["generated"]["abilityIcons"].as_str() == Some(hero);
        crate::ability_icons_service::AbilityIconsService::move_ahead(inst, lib, rec, &icons, &his_icons, log)
    }

    /// The hero's layers and the colours on now (`vrf`: whether ValveResourceFormat is here).
    pub fn state(&self, lib: &Library, vanilla: &[u8], hero: &str, items: &Value, vrf: bool) -> Result<Value, String> {
        let names = self.ability_names();
        let rec = Self::mine(lib, hero);
        let g = rec.as_ref().and_then(|r| r.get("generated")).filter(|g| g.is_object());
        let mut worn: Vec<Value> = worn_of(items).into_iter().map(Value::String).collect();
        worn.extend(g.and_then(|g| g.get("items")).and_then(Value::as_array).cloned().unwrap_or_default());
        let layers = self.layers(lib, vanilla, hero, &worn_of(&Value::Array(worn)))?;
        let model_files: Vec<String> = layers
            .iter()
            .filter(|l| l.kind == "body" || l.kind == "itemModel")
            .flat_map(|l| l.files.iter().cloned())
            .collect();
        let mats = match self.pak01() {
            Ok(ix) if !model_files.is_empty() => materials_by_color(&ix, &model_files),
            _ => IndexMap::new(),
        };
        let views: Vec<Value> = with_shares(&layers)
            .into_iter()
            .map(|s| {
                let l = s.layer;
                let mut v = Map::new();
                v.insert("id".into(), json!(l.id));
                v.insert("kind".into(), json!(l.kind));
                v.insert("files".into(), json!(l.files.len()));
                if !s.shares.is_empty() {
                    v.insert("shares".into(), json!(s.shares));
                }
                let name = if l.kind == "item" || l.kind == "itemModel" {
                    l.name.clone().map(Value::String)
                } else {
                    Some(match &l.name {
                        Some(n) if !n.is_empty() => json!(names
                            .get(&format!("dota_tooltip_ability_{n}"))
                            .filter(|s| !s.is_empty())
                            .unwrap_or(n)),
                        _ => Value::Null,
                    })
                };
                if let Some(n) = name {
                    v.insert("name".into(), n);
                }
                if l.kind == "item" || l.kind == "effects" {
                    v.insert("particles".into(), json!(l.files.iter().take(400).collect::<Vec<_>>()));
                }
                if l.kind == "body" || l.kind == "itemModel" {
                    v.insert("parts".into(), parts_view(&l.files, &mats));
                }
                Value::Object(v)
            })
            .collect();
        let installed = match (&rec, g) {
            (Some(r), Some(g)) => json!({
                "id": r["id"], "layers": g.get("layers").cloned().unwrap_or(Value::Null),
                "enabled": r.get("enabled") != Some(&Value::Bool(false)),
            }),
            _ => Value::Null,
        };
        Ok(json!({ "layers": views, "installed": installed, "vrf": vrf }))
    }

    /// What the paint:install channel reads before the compile: the hero, his label, the colours
    /// that parse (one '#rrggbb' or '#rrggbb:mode' per layer on), the items he wears, and the record
    /// they replace. No installer or library write.
    pub fn prepare_install(
        &self,
        lib: &Library,
        (hero, colors, label, items): (&Value, &Value, &Value, &Value),
    ) -> Result<PaintPlan, String> {
        let Some(hero) = hero.as_str().filter(|h| is_hero(h)) else {
            return Err(t("Нет такого героя: {0}", &[json!(crate::js::string(hero))]));
        };
        let picked: Map<String, Value> = colors
            .as_object()
            .into_iter()
            .flatten()
            .filter(|(k, v)| split_key(k).is_some() && parse_look(v).is_some())
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        let drawn = self.data.as_ref().is_some_and(|d| !crate::paint_art::all(d, hero).is_empty());
        if picked.is_empty() && !drawn {
            return Err(t("Выбери цвет хотя бы для одного слоя", &[]));
        }
        let label = match label.as_str().map(crate::js::trim).filter(|l| !l.is_empty()) {
            Some(l) => crate::js::slice_utf16(l, 80),
            None => hero.to_string(),
        };
        Ok(PaintPlan {
            hero: hero.to_string(),
            label,
            colors: picked,
            worn: worn_of(items),
            old: Self::mine(lib, hero),
        })
    }

    /// One part's texture whole, as the game has it: what the window draws on (paint_art.rs).
    pub fn art_base(&self, file: &str, decode: &mut crate::hero_paint_parts::DecodeOne<'_>) -> Result<String, String> {
        if !file.starts_with("materials/") || !file.ends_with(".vtex_c") {
            return Err("not a texture".into());
        }
        let data = self.pak01()?.read(file).map_err(|e| e.to_string())?.ok_or("not in the game")?;
        let png = match crate::vtex::png_from_vtex(&data) {
            Some(p) => p.to_vec(),
            None => decode(&data)?,
        };
        Ok(crate::vtex::data_url(&png))
    }

    /// The model's colour textures named in `files` as small pictures with their colour zones
    /// (hero_paint_parts.rs); `decode` reads out a compressed one.
    pub fn part_pictures(
        &self,
        files: &Value,
        drawn: (&str, &str),
        decode: &mut crate::hero_paint_parts::DecodeOne<'_>,
        log: &mut dyn FnMut(String),
    ) -> Value {
        let Ok(index) = self.pak01() else { return json!({}) };
        let files: Vec<String> =
            files.as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect();
        let (hero, layer) = drawn;
        let art = |file: &str| {
            let data = self.data.as_ref()?;
            crate::paint_art::load(data, hero, &format!("{layer}@{}", part_of(file)))
        };
        crate::hero_paint_parts::part_pictures(&index, &files, &art, decode, log)
    }

    /// After a Dota update: the records among `ids` to build again, which the app does with
    /// `rebuild_now`, out of the way of the start.
    pub fn due(&self, lib: &Library, ids: &[String]) -> Vec<String> {
        lib.list()
            .iter()
            .filter(|r| {
                ids.contains(&crate::js::string(&r["id"])) && r["generated"].get("paint").is_some_and(crate::js::truthy)
            })
            .map(|r| crate::js::string(&r["id"]))
            .collect()
    }

    /// One record built again with its colours; whether it was.
    pub fn rebuild_now(
        &self,
        inst: &Installer,
        lib: &mut Library,
        vanilla: &[u8],
        id: &str,
        tools: &mut Tools,
        log: &mut dyn FnMut(String),
    ) -> bool {
        let Some(rec) = lib.list().iter().find(|r| crate::js::string(&r["id"]) == id).cloned() else { return false };
        let g = &rec["generated"];
        let hero = crate::js::string(&g["paint"]);
        let label =
            g.get("label").filter(|l| crate::js::truthy(l)).map(crate::js::string).unwrap_or_else(|| hero.clone());
        let colors = g.get("layers").and_then(Value::as_object).cloned().unwrap_or_default();
        let worn = worn_of(g.get("items").unwrap_or(&Value::Null));
        match self.put(inst, lib, vanilla, (&hero, &label, &colors), true, &worn, tools, log) {
            Ok(_) => true,
            Err(e) => {
                log(format!("hero paint: could not build again after the update: {e}"));
                false
            }
        }
    }
}

/// A compressed picture as a PNG: the own decoder first, the tool (when there is one) for what it cannot read.
pub fn native_or_vrf(exe: Option<&str>, vtex: &[u8], tmp: &Path, run: crate::rank_look_service::Run) -> Result<Vec<u8>, String> {
    match (crate::vtex_decode::png_of(vtex), exe) {
        (Ok(png), _) => Ok(png),
        (Err(_), Some(exe)) => vrf_png(exe, vtex, tmp, run),
        (Err(e), None) => Err(t(
            "Эту картинку встроенный декодер не читает ({0}), а ValveResourceFormat не скачан: скачай его в Настройках",
            &[json!(e)],
        )),
    }
}

/// A compressed picture read out as a PNG: by formats/vtex_decode.rs, and where that cannot, by
/// ValveResourceFormat, in a folder of its own that goes after.
pub fn vrf_png(exe: &str, vtex: &[u8], tmp: &Path, run: crate::rank_look_service::Run) -> Result<Vec<u8>, String> {
    if let Ok(png) = crate::vtex_decode::png_of(vtex) {
        return Ok(png);
    }
    let dir = tmp.join(format!("d2mm-paint-{}-{}", std::process::id(), crate::library::now() as u64));
    std::fs::create_dir_all(&dir).map_err(io)?;
    let done = (|| {
        let src = dir.join("picture.vtex_c");
        let out = dir.join("picture.png");
        std::fs::write(&src, vtex).map_err(io)?;
        let args = ["-i", &src.to_string_lossy(), "-o", &out.to_string_lossy(), "-d"].map(String::from).to_vec();
        run(exe, &args)?;
        std::fs::read(&out).map_err(io)
    })();
    let _ = std::fs::remove_dir_all(&dir);
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    /// On the game's own files (MM_TEST_PAK01): every costume that is only a material set, Mars's
    /// Diretide one among them, names pictures to paint.
    #[test]
    fn a_costume_brings_the_pictures_of_its_material_set() {
        let Ok(pak) = std::env::var("MM_TEST_PAK01") else { return };
        let index = Index::open(Path::new(&pak)).unwrap();
        let table = index.read("scripts/items/items_game.txt").unwrap().unwrap();
        let (mut mars, mut bare) = (Vec::new(), Vec::new());
        for i in crate::schema::items_of(&table).unwrap().iter() {
            let block = &table[i.start..i.end];
            let text = latin1(block);
            if !text.contains("\"costume\"") || !text.contains("model_skin") || !item_model_paths(&text).is_empty() {
                continue;
            }
            for npc in crate::item_builder_slots::item_heroes(&table, i.start).unwrap() {
                let hero = npc.trim_start_matches("npc_dota_hero_");
                let mut read = |p: &str| index.read(p).ok().flatten();
                let materials = costume_materials(&table, block, hero, &mut read).unwrap();
                let pictures = model_color_textures(&materials, &mut read);
                match hero {
                    "mars" => mars = pictures,
                    _ if pictures.is_empty() => bare.push(i.name.clone()),
                    _ => {}
                }
            }
        }
        assert!(mars.iter().any(|p| p.contains("/fall20/mars/")), "{mars:?}");
        assert!(bare.is_empty(), "{bare:?}");
    }

    fn one_picture() -> Vec<Picture> {
        vec![Picture {
            path: "materials/models/heroes/axe/axe_color_psd_1.vtex_c".into(),
            file: vec![1, 2, 3],
            recipe: Recipe::plain([1.0, 0.0, 0.0], "tint"),
            masks: vec![],
            art: None,
        }]
    }

    fn quiet(_: String) {}

    // The armory drew an arcana's shoulders from a copy of their texture the build had not painted.
    #[test]
    fn a_texture_brings_its_copies_of_the_same_name() {
        let mut by_part = IndexMap::new();
        by_part.insert(
            ("materials/a/".to_string(), "x_shoulders_color".to_string()),
            vec![
                "materials/a/x_shoulders_color_tga_1.vtex_c".to_string(),
                "materials/a/x_shoulders_color_tga_2.vtex_c".to_string(),
            ],
        );
        let files = vec![
            "materials/a/x_shoulders_color_tga_1.vtex_c".to_string(),
            "materials/a/x_belt_color_tga_3.vtex_c".to_string(),
        ];
        assert_eq!(
            with_copies(&files, &by_part),
            vec![
                "materials/a/x_shoulders_color_tga_1.vtex_c".to_string(),
                "materials/a/x_shoulders_color_tga_2.vtex_c".to_string(),
                "materials/a/x_belt_color_tga_3.vtex_c".to_string(),
            ]
        );
    }

    // Players saw only "none of the files took the colour" while the log said Workshop Tools were missing.
    #[test]
    fn a_picture_left_unpainted_says_why() {
        let repaint = |png: &[u8], _: &Recipe| Ok(png.to_vec());
        let mut decode = |_: &str, f: &[u8]| Ok(f.to_vec());

        let mut tools = Tools { vrf: Some("vrf.exe".into()), repaint: &repaint, decode: &mut decode, compile: None };
        let (built, why) = HeroPaintService::pictures(&one_picture(), &mut tools, &mut quiet);
        assert!(built.is_empty());
        assert_eq!(why, Some(crate::resource_compiler::need_workshop_tools()), "no compiler is the Workshop Tools");

        let mut decode = |_: &str, f: &[u8]| Ok(f.to_vec());
        let mut tools = Tools { vrf: None, repaint: &repaint, decode: &mut decode, compile: None };
        let (_, why) = HeroPaintService::pictures(&one_picture(), &mut tools, &mut quiet);
        assert_eq!(why, Some(crate::resource_compiler::need_workshop_tools()), "no tool is not what stops the paint");

        let file = [1u8, 2, 3];
        let said = native_or_vrf(None, &file, &std::env::temp_dir(), &mut |_: &str, _: &[String]| Ok(())).unwrap_err();
        assert!(said.contains("ValveResourceFormat"), "a file only the tool reads says so: {said}");

        let mut decode = |_: &str, f: &[u8]| Ok(f.to_vec());
        let mut failing = |_: &CompileJob| -> Result<Vec<Entry>, String> { Err("the compiler fell over".into()) };
        let mut tools =
            Tools { vrf: Some("vrf.exe".into()), repaint: &repaint, decode: &mut decode, compile: Some(&mut failing) };
        let (_, why) = HeroPaintService::pictures(&one_picture(), &mut tools, &mut quiet);
        assert_eq!(why.as_deref(), Some("the compiler fell over"));

        let mut decode = |_: &str, f: &[u8]| Ok(f.to_vec());
        let mut tools = Tools { vrf: None, repaint: &repaint, decode: &mut decode, compile: None };
        let (built, why) = HeroPaintService::pictures(&[], &mut tools, &mut quiet);
        assert!(built.is_empty() && why.is_none(), "nothing to paint, nothing to say");
    }
}
