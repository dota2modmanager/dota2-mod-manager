//! What the native window's 3D views read out of the core: the hero staged in his items, a
//! recolour's layers, an effect's plan, the map's light copy and its light, and the pedestal
//! pictures the window keeps. The work runs without the state's lock, which it holds only to read
//! what it needs.

use std::collections::HashSet;
use std::sync::Arc;

use base64::Engine;
use serde_json::{json, Value};
use sha1::{Digest, Sha1};

use crate::hero_preview::Game;
use crate::owner::{arg, Owner, R};
use crate::worn_mods::{Without, WornMods};

pub const CHANNELS: &[&str] = &["preview3d:pedestalPicture", "preview3d:keepPedestalPicture"];

pub fn handle(o: &Owner, channel: &str, args: &[Value]) -> Option<R> {
    CHANNELS.contains(&channel).then(|| Ok(answer(o, channel, args)))
}

/// What the 3D map shows besides the game's own map.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MapLook {
    /// The terrain by its name in the record (map_base.rs): "catalog:LowPoly.zip".
    pub terrain: Option<String>,
    /// The archive of the catalog's trees.
    pub trees: Option<String>,
}

/// How many looks of the map stay made; the game's own map is not among them.
const LOOKS_KEPT: usize = 4;

/// The light copy of the map in `look` and the archive that lights it, None for the game's own. What
/// is not there yet is downloaded as an install would and made.
fn world_of(o: &Owner, look: &MapLook) -> Result<(std::path::PathBuf, Option<std::path::PathBuf>), String> {
    let failed = || crate::i18n::t("Не получилось собрать 3D-карту", &[]);
    let (glb, ud, game) = {
        let c = o.core();
        (c.glb.clone(), c.user_data.clone(), c.game())
    };
    let base = look.terrain.as_deref().and_then(crate::map_base::Base::parse);
    if base.is_none() && look.trees.is_none() {
        return Ok((glb.map_world(None).ok_or_else(failed)?, None));
    }
    let game = game.ok_or_else(|| crate::i18n::t("Не найдена папка игры", &[]))?;
    if let Some(crate::map_base::Base::Catalog(f)) = &base {
        crate::owner_studios::keep_terrain(o, f)?;
    }
    let map = crate::map_base::base_file(&game, &ud, base.as_ref()).ok_or_else(failed)?;
    let trees = match &look.trees {
        None => None,
        Some(f) => Some((f, crate::owner_mods::download(o, "trees", f, f)?)),
    };
    // a new upload of either is another look
    let of = |p: &std::path::Path| crate::mod_look::stamp_of(p);
    let mut name = format!("{:?} {}", base, of(&map));
    if let Some(crate::map_base::Base::Catalog(f)) = &base {
        name += &of(&crate::map_base::catalog_pak(&ud, f));
    }
    if let Some((f, zip)) = &trees {
        name += &format!(" {f} {}", of(zip));
    }
    let key = format!("map-look-{}", &hex::encode(Sha1::digest(name.as_bytes()))[..12]);
    if let Some(kept) = glb.map_kept(&key) {
        return Ok((kept, Some(map)));
    }
    let mut over = crate::map_base::catalog_entries(&ud, base.as_ref());
    if let Some((f, zip)) = &trees {
        let root = glb.loose_root(&format!("trees {f}")).ok_or_else(failed)?;
        let files = crate::mod_look::unpack(zip, &root, &game.join("dota"))?;
        let mod_files = crate::mod_look::Look::new(&root, files.clone());
        over.extend(files.iter().filter_map(|p| Some(crate::vpk::entry_at(p, mod_files.read(p)?.into()))));
        crate::model_glb::remove_soon(&root);
    }
    let made = if over.is_empty() {
        glb.map_world_at(&map, &key)
    } else {
        // the game's map with the mods' files in it is a quarter of a gigabyte, needed only to read from
        let whole = ud.join("map-bases").join(format!("{key}.vpk"));
        std::fs::create_dir_all(ud.join("map-bases")).map_err(|e| e.to_string())?;
        let written = crate::map_base::map_with(&map, over, &whole);
        let made = written.map(|()| glb.map_world_at(&whole, &key));
        let _ = std::fs::remove_file(&whole);
        made?
    };
    glb.drop_old_maps("map-look-", LOOKS_KEPT);
    Ok((made.ok_or_else(failed)?, Some(map)))
}

/// The light copy of the map in `look`, made first when there is none yet, with the light of its
/// zones: the native window's 3D map reads it here, with no base64 on the way.
pub fn map_world(o: &Owner, look: &MapLook) -> Result<(Vec<u8>, Value), String> {
    let (path, map) = world_of(o, look)?;
    let own = map_light(o);
    // a whole map lights itself, a pak of materials lies in the game's light
    let light = map.map(|m| crate::owner_studios::map_lights(&m)).filter(|v| !v.is_null()).unwrap_or(own);
    Ok((std::fs::read(path).map_err(|e| e.to_string())?, light))
}

/// The light of the zones of the game's map, each weather's and the everyday one (map_build.rs
/// weather_lights), which the native window's 3D map is lit by; null with no game.
pub fn map_light(o: &Owner) -> Value {
    crate::owner_studios::warm_map(o)
}

/// The same read from a game folder, for the renderer's command line.
pub fn map_light_of(game: &std::path::Path) -> Value {
    crate::owner_studios::map_lights(&game.join("dota").join("maps").join("dota.vpk"))
}

/// What the preview reads, taken under the lock: the item table, the library, the game's pak01.
struct Inputs {
    text: Option<Arc<(Vec<u8>, String)>>,
    library: Vec<Value>,
    index: Option<Arc<crate::vpk::Index>>,
}

fn inputs(o: &Owner) -> Inputs {
    let mut core = o.core();
    let c = &mut *core;
    let game = c.game();
    let text = game.as_deref().and_then(|g| c.schema.vanilla(g).ok());
    let index =
        game.as_deref().and_then(|g| crate::vpk_shared::shared_index(&g.join("dota").join("pak01_dir.vpk")).ok());
    Inputs { text, library: c.library.list().to_vec(), index }
}

pub(crate) fn pack(o: &Owner, v: Value) -> Value {
    let now = (o.opts.now)();
    o.core().large.pack(v, now)
}

/// What the hero wears in `slots`, who can stand next to him, and the files to read it all from.
pub struct StagedHero {
    pub plan: crate::hero_preview::Plan,
    pub beside: Vec<crate::hero_companions::Beside>,
    pub files: GameFiles,
}

/// The game's files with those of the mods that are on over them.
pub struct GameFiles {
    mods: WornMods,
    pak: Arc<crate::vpk::Index>,
}

impl GameFiles {
    pub fn read(&self, path: &str) -> Option<Vec<u8>> {
        self.mods.read(path).or_else(|| self.pak.read(path).ok().flatten())
    }
}

/// The worn items these picks go in place of.
type Replaced<'a> = dyn Fn(&[Value]) -> Result<HashSet<String>, crate::kv::KvError> + 'a;

/// The library with what the hero wears in Dota beside his picks: under them where the app writes
/// the player's look over it, and over them where it does not, as the game draws it. What is tried
/// on in `slots` is seen either way.
fn with_worn(
    library: Vec<Value>,
    slots: &[Value],
    mut worn: Vec<Value>,
    over: Option<&Replaced>,
) -> Result<Vec<Value>, crate::kv::KvError> {
    let tried = |r: &Value| slots.iter().find(|s| s["slot"] == r["slot"]).and_then(|s| s.get("tryOn"));
    let Some(over) = over else {
        worn.retain(|w| tried(w).is_none_or(|t| !crate::js::truthy(&t["itemId"])));
        worn.extend(library);
        return Ok(worn);
    };
    // the picks as they would be with what is tried on
    let mut picks: Vec<Value> = library.iter().filter(|r| tried(r).is_none()).cloned().collect();
    for s in slots.iter().filter(|s| crate::js::truthy(&s["tryOn"]["itemId"])) {
        let t = &s["tryOn"];
        picks.push(json!({
            "categoryId": "cosmetic", "slot": s["slot"], "itemId": crate::js::string(&t["itemId"]), "targetItemId": t["targetItemId"],
        }));
    }
    let gone = over(&picks)?;
    // a look tried on over a chosen item is no replacement of the worn one to `over`, and is seen all the same
    let in_place_of = |w: &Value| tried(w).is_some_and(|t| crate::js::truthy(&t["itemId"]) && crate::js::truthy(&t["targetItemId"]));
    worn.retain(|w| !gone.contains(w["itemId"].as_str().unwrap_or("")) && !in_place_of(w));
    Ok(library.into_iter().chain(worn).collect())
}

/// The hero for a renderer that needs no exported models, in the mods that are on. `repainted`: the
/// recolour he has on is left out, as the window is about to show another.
pub fn staged_for(o: &Owner, hero: &str, slots: &[Value], repainted: bool) -> Result<StagedHero, String> {
    let i = inputs(o);
    let (paks, table_on, worn, own, pets) = {
        let c = o.core();
        crate::hero_pedestals::set_preview_ask(crate::hero_pedestals::PedestalAsk::of(&c.settings));
        let table_on = c.settings.get("schemaPatch").is_some_and(crate::js::truthy);
        let paks = |w| crate::worn_mods::paks(&c.installer, &i.library, w);
        let worn = c.game().map(|g| crate::worn_in_dota::read(&g)).unwrap_or_default();
        let replaces = c.settings.get("replaceWorn").is_some_and(crate::js::truthy) && !worn.is_empty();
        let without = if repainted { Without::RecolourOf(hero) } else { Without::Nothing };
        (paks(without), table_on, worn, replaces.then(|| paks(Without::Recolours)), c.settings.get("preview3d").is_none_or(|p| p["pets"] != false))
    };
    let (Some(text), Some(pak)) = (i.text, i.index) else { return Err("no game".into()) };
    let log = |m: &str| o.diag(m);
    let text = if table_on { crate::worn_mods::table(&text, &i.library)? } else { text };
    let files = GameFiles { mods: WornMods::open(&paks, &log), pak };
    let game = Game {
        read: &|p| files.read(p),
        has: &|p| files.mods.has(p) || files.pak.has(p),
        paths: &|| files.mods.paths().chain(files.pak.paths()).map(String::from).collect(),
        table: table_on,
    };
    let short = hero.strip_prefix("npc_dota_hero_").unwrap_or(hero);
    let mut worn = crate::worn_in_dota::records(&text.0, &worn).map_err(|e| e.to_string())?;
    worn.retain(|w| w["slot"].as_str().is_some_and(|s| crate::match_hold::slot_heroes(s).contains(&short)));
    let own = own.filter(|_| !worn.is_empty()).map(|p| WornMods::open(&p, &log));
    let all = worn.clone();
    let over = own.as_ref().map(|own| {
        |picks: &[Value]| crate::worn_in_dota::replaced(&text.0, &all, picks, &|p| own.has(p), game.read)
    });
    let over = over.as_ref().map(|f| f as &Replaced);
    let library = with_worn(i.library, slots, worn, over).map_err(|e| e.to_string())?;
    let (plan, _) = crate::hero_preview_staged::staged(&text.0, &game, &library, hero, slots, &log)?;
    let mut beside = crate::hero_companions::beside(&text.0, &game, &library, hero, slots, &plan)?;
    beside.retain(|b| pets || !b.pet);
    Ok(StagedHero { plan, beside, files })
}

/// The layers of a hero a colour can be picked for. Finding them reads hundreds of files, a colour
/// changes none of them.
pub struct PaintLayers {
    svc: crate::hero_paint_service::HeroPaintService,
    hero: String,
    layers: Vec<crate::recolor_layers::RecolorLayer>,
}

/// A hero's layers, `items` as the recolour window sends them to `paint:state`.
pub fn paint_layers_for(o: &Owner, hero: &str, items: &Value) -> Result<PaintLayers, String> {
    let (text, library, svc) = {
        let mut core = o.core();
        let c = &mut *core;
        let game = c.game();
        let text = game.as_deref().and_then(|g| c.schema.vanilla(g).ok()).ok_or("no game")?;
        let svc = crate::hero_paint_service::HeroPaintService::new(game, crate::i18n::lang().code());
        (text, c.library.clone(), svc.with_art(&c.user_data))
    };
    let layers = svc.layers(&library, &text.0, hero, &crate::hero_paint_service::worn_of(items))?;
    Ok(PaintLayers { svc, hero: hero.into(), layers })
}

impl PaintLayers {
    /// The files these colours would change, `colors` as the window sends them to `paint:install`.
    pub fn painted(
        &self,
        colors: &serde_json::Map<String, Value>,
    ) -> Result<crate::hero_paint_service::Painted, String> {
        self.svc.painted(&self.hero, &self.layers, colors)
    }
}

/// The game's pak, for a renderer that reads its files itself.
pub fn game_files(o: &Owner) -> Option<Arc<crate::vpk::Index>> {
    inputs(o).index
}

/// An effect by its id or its path and the pak it draws from; None when the game has no such one.
pub fn planned_effect(
    o: &Owner,
    id: &str,
) -> Result<Option<(crate::hero_preview_fx::PlannedFx, Arc<crate::vpk::Index>)>, String> {
    let i = inputs(o);
    let (Some(text), Some(ix)) = (i.text, i.index) else { return Err("no game".into()) };
    let def = crate::hero_preview::effect_def(&text.0, &|p| ix.read(p).ok().flatten(), id)?;
    Ok(def.map(|def| (crate::hero_preview_fx::PlannedFx { part: -1, def }, ix)))
}

fn answer(o: &Owner, channel: &str, args: &[Value]) -> Value {
    let a0 = arg(args, 0);
    match channel {
        // a pedestal's picture the window drew before, kept in the app's folder
        "preview3d:pedestalPicture" => {
            let dir = o.core().user_data.clone();
            match crate::hero_pedestals::kept_picture(&dir, &crate::js::string(&a0)) {
                Some(b) => {
                    json!(format!("data:image/webp;base64,{}", base64::engine::general_purpose::STANDARD.encode(b)))
                }
                None => Value::Null,
            }
        }
        "preview3d:keepPedestalPicture" => {
            let dir = o.core().user_data.clone();
            let kept = crate::owner::bytes_of(&arg(args, 1)).and_then(|b| {
                crate::hero_pedestals::keep_picture(&dir, &crate::js::string(&a0), &b.unwrap_or_default())
            });
            match kept {
                Ok(()) => json!({ "ok": true }),
                Err(e) => json!({ "error": e }),
            }
        }
        _ => json!({ "error": format!("no handler for {channel}") }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Discord, 2026-12-27: with the arcana worn in Dota chosen as the item to replace, the preview
    /// went on showing the arcana.
    #[test]
    fn a_look_tried_on_over_the_worn_item_is_the_one_seen() {
        let worn = || vec![json!({ "slot": "item:drow_ranger:head", "itemId": "13", "inDota": true })];
        let seen = |try_on: Value| {
            let slots = [json!({ "slot": "item:drow_ranger:head", "stock": "13", "tryOn": try_on })];
            // worn_in_dota::replaced leaves the picks with a chosen target out
            let over = |picks: &[Value]| -> Result<HashSet<String>, crate::kv::KvError> {
                let plain = picks.iter().any(|p| !p["targetItemId"].as_str().is_some_and(|t| !t.is_empty()));
                Ok(if plain { HashSet::from(["13".to_string()]) } else { HashSet::new() })
            };
            with_worn(vec![], &slots, worn(), Some(&over)).unwrap().len()
        };
        assert_eq!(seen(json!({ "itemId": "7", "targetItemId": "13" })), 0);
        assert_eq!(seen(json!({ "itemId": "7" })), 0);
        // nothing is tried on: what is worn stays
        assert_eq!(with_worn(vec![], &[], worn(), Some(&|_: &[Value]| Ok(HashSet::new()))).unwrap().len(), 1);
    }
}
