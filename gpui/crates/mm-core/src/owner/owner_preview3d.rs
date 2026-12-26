//! What the native window's 3D views read out of the core: the hero staged in his items, a
//! recolour's layers, an effect's plan, the map's light copy and its light, and the pedestal
//! pictures the window keeps. The work runs without the state's lock, which it holds only to read
//! what it needs.

use std::sync::Arc;

use base64::Engine;
use serde_json::{json, Value};

use crate::hero_preview::Game;
use crate::owner::{arg, Owner, R};
use crate::worn_mods::WornMods;

pub const CHANNELS: &[&str] = &["preview3d:pedestalPicture", "preview3d:keepPedestalPicture"];

pub fn handle(o: &Owner, channel: &str, args: &[Value]) -> Option<R> {
    CHANNELS.contains(&channel).then(|| Ok(answer(o, channel, args)))
}

/// The light copy of a map the window shows: the default one, a game terrain's ("winter" or
/// "game:winter"), or a catalog terrain's ("catalog:LowPoly.zip"), downloaded as an install would
/// the first time.
fn world_of(o: &Owner, a0: &Value) -> Option<std::path::PathBuf> {
    let name = Some(crate::js::string(a0)).filter(|w| !w.is_empty() && w != "undefined" && w != "null");
    let (glb, ud, game) = {
        let c = o.core();
        (c.glb.clone(), c.user_data.clone(), c.game())
    };
    let base = name
        .as_deref()
        .map(|n| crate::map_base::Base::parse(n).unwrap_or_else(|| crate::map_base::Base::Game(n.to_string())));
    match base {
        None => glb.map_world(None),
        Some(crate::map_base::Base::Game(w)) => glb.map_world(Some(&w)),
        Some(crate::map_base::Base::Catalog(f)) => {
            let file = crate::map_base::catalog_map(&ud, &f);
            if !crate::map_base::catalog_kept(&ud, &f) {
                let got = crate::owner_mods::download(o, "terrains", &f, &f)
                    .and_then(|zip| crate::map_base::take_catalog_map(&zip, &file));
                if let Err(e) = got {
                    o.diag(&format!("decor scene: {e}"));
                    return None;
                }
            }
            let game = game?;
            crate::map_base::point_at_game(&game, &ud, &f);
            // "2": the copies made before the gameinfo.gi had no materials
            let key = format!("map-cat2-{}", file.parent()?.file_name()?.to_string_lossy());
            // a pak of materials draws on the default map, in its materials
            if !file.is_file() {
                let preview = crate::map_base::catalog_preview(&game, &ud, &f)?;
                return glb.map_world_at(&preview, &key);
            }
            glb.map_world_at(&file, &key)
        }
    }
}

/// The light copy of a map's world, made first when there is none yet: the native window's 3D map
/// reads it here, with no base64 on the way.
pub fn map_world(o: &Owner, name: &str) -> Result<Vec<u8>, String> {
    let path = world_of(o, &json!(name)).ok_or("the map could not be exported")?;
    std::fs::read(path).map_err(|e| e.to_string())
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

/// The hero for a renderer that needs no exported models, in the mods that are on. `repainted`: the
/// recolour he has on is left out, as the window is about to show another.
pub fn staged_for(o: &Owner, hero: &str, slots: &[Value], repainted: bool) -> Result<StagedHero, String> {
    let i = inputs(o);
    let (paks, table_on) = {
        let c = o.core();
        crate::hero_pedestals::set_preview_ask(crate::hero_pedestals::PedestalAsk::of(&c.settings));
        let table_on = c.settings.get("schemaPatch").is_some_and(crate::js::truthy);
        (crate::worn_mods::paks(&c.installer, &i.library, repainted.then_some(hero)), table_on)
    };
    let (Some(text), Some(pak)) = (i.text, i.index) else { return Err("no game".into()) };
    let log = |m: &str| o.diag(m);
    let text = if table_on { crate::worn_mods::table(&text, &i.library)? } else { text };
    let files = GameFiles { mods: WornMods::open(&paks, &log), pak };
    let game = Game {
        read: &|p| files.read(p),
        has: &|p| files.mods.has(p) || files.pak.has(p),
        paths: &|| files.mods.paths().chain(files.pak.paths()).map(String::from).collect(),
    };
    let (plan, _) = crate::hero_preview_staged::staged(&text.0, &game, &i.library, hero, slots, &log)?;
    let beside = crate::hero_companions::beside(&text.0, &game, &i.library, hero, slots, &plan)?;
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
