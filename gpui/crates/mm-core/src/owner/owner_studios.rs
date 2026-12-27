//! The small studios the app builds mods in (the map decor, the menu
//! background, the pumpkin, the hero grids, the map looks): each a state to draw and an install that puts one
//! generated record in My mods. The building itself lives in the services named below.

use serde_json::{json, Map, Value};

use crate::i18n::t;
use crate::owner::{arg, Core, Owner, R};

pub const CHANNELS: &[&str] = &[
    "hud:state",
    "hud:install",
    "decor:state",
    "decor:install",
    "background:state",
    "background:install",
    "menupanels:state",
    "menupanels:apply",
    "pumpkin:redeem",
    "grid:state",
    "grid:apply",
    "grid:remove",
    "grid:all",
    "cosmetics:wearLook",
    "cosmetics:pickMany",
];

pub fn handle(o: &Owner, channel: &str, args: &[Value]) -> Option<R> {
    CHANNELS.contains(&channel).then(|| Ok(answer(o, channel, args)))
}

/// `{ ok: true, ...state }`, or `{ error }`.
fn ok_with(r: Result<Value, String>) -> Value {
    match r {
        Ok(v) => {
            let mut out = Map::new();
            out.insert("ok".into(), Value::Bool(true));
            if let Some(o) = v.as_object() {
                out.extend(o.clone());
            }
            Value::Object(out)
        }
        Err(e) => json!({ "error": e }),
    }
}

/// An install's answer: the record, after the master switch had its say on the fresh files.
fn installed(o: &Owner, build: impl FnOnce(&mut Core, &mut dyn FnMut(String)) -> Result<Value, String>) -> Value {
    if let Some(stop) = o.blocked("install") {
        return stop;
    }
    let mut lines = Vec::new();
    let r = {
        let mut c = o.core();
        let r = build(&mut c, &mut |m| lines.push(m));
        if r.is_ok() {
            crate::owner_packs::after_deploy_master(&c);
        }
        r
    };
    for l in lines {
        o.diag(&l);
    }
    match r {
        Ok(record) => json!({ "ok": true, "record": record }),
        Err(e) => json!({ "error": e }),
    }
}

/// The menu's panels (looks/menu_panels.rs), titled in the app's language.
fn menu_panels<T>(
    settings: &crate::settings::Settings,
    game: &std::path::Path,
    f: impl FnOnce(crate::menu_panels::MenuPanels) -> T,
) -> T {
    let lang = if settings.get("uiLang").and_then(Value::as_str) == Some("ru") { "russian" } else { "english" };
    f(crate::menu_panels::MenuPanels { game, lang })
}

/// The panels' pak built again: it starts from the copies of the menu's files the mods have, so it
/// follows them. Called after the background's own pak is in step (owner_game.rs).
pub fn refresh_menu_panels(o: &Owner) {
    let mut lines = Vec::new();
    {
        let mut c = o.core();
        let Some(game) = c.game() else { return };
        let Core { installer, library, settings, .. } = &mut *c;
        menu_panels(settings, &game, |svc| svc.refresh(installer, library, &mut |m| lines.push(m)));
    }
    for l in lines {
        o.diag(&l);
    }
}

fn answer(o: &Owner, channel: &str, args: &[Value]) -> Value {
    let a0 = arg(args, 0);
    match channel {
        "hud:state" => {
            let c = o.core();
            ok_with(Ok(crate::hud_scale_service::HudScale::new(c.game()).state(&c.installer, &c.library)))
        }
        "hud:install" => installed(o, |c, log| {
            let svc = crate::hud_scale_service::HudScale::new(c.game());
            let Core { installer, library, .. } = c;
            svc.install(installer, library, &a0, log)
        }),
        "decor:state" => {
            // the slow half first and off the owner's lock: the map's lights and its scan, which a
            // first opening spent seconds on while every other channel queued behind it
            let lights = warm_map(o);
            let mut c = o.core();
            // the game's terrain and weather items, read out of the item table once per table: a
            // reading is the whole fifty megabytes, every opening of the window paid it
            let text = c.game().and_then(|g| c.schema.vanilla(&g).ok());
            let (terrains, weathers, plain) = match &text {
                Some(t) => decor_items(t),
                None => (vec![], vec![], Value::Null),
            };
            let map = crate::map_make::MapMake::state(&c.library);
            let line_style =
                crate::map_line_style::LineStyle::of(c.settings.get(crate::map_line_style::SETTING)).to_json();
            // the player's video settings, for the 3D map to draw what their Dota draws
            let video = crate::video_settings::video_settings(c.game().as_deref()).map_or(Value::Null, Value::Object);
            ok_with(crate::map_decor::MapDecor::new(c.game()).state(&c.installer, &c.library).map(|mut v| {
                v["map"] = map;
                v["lineStyle"] = line_style;
                v["weatherLight"] = lights;
                v["terrains"] = Value::Array(terrains);
                v["weathers"] = Value::Array(weathers);
                v["defaultWeather"] = plain;
                v["video"] = video;
                v
            }))
        }
        "decor:install" => {
            // a catalog terrain as the map's base: its archive downloaded as an install would, before
            // the build takes the app (the download reports its bar meanwhile)
            let names: Vec<String> =
                a0.as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect();
            let choice = crate::map_decor::MapChoice::of(names.iter().map(String::as_str));
            if let Some(crate::map_base::Base::Catalog(file)) = &choice.base {
                if let Err(e) = keep_terrain(o, file) {
                    return json!({ "error": e });
                }
            }
            decor_install(o, args, |g, log| {
                let mut compile = |job: &crate::resource_compiler::CompileJob| {
                    g.rc.compile(job, g.keeper.as_ref(), &mut crate::run_process::run, &mut |_| {})
                };
                crate::ground_build::faceted(&g.pak, &g.grounds, g.facets, &|t| g.glb.sprites(t), &mut compile, log)
            })
        }
        "background:state" => ok_with(Ok(crate::menu_background_service::MenuBackground::state(&o.core().library))),
        "menupanels:state" => {
            let c = o.core();
            let Some(game) = c.game() else {
                return json!({ "error": crate::i18n::t("Не указана папка игры", &[]) });
            };
            ok_with(menu_panels(&c.settings, &game, |svc| svc.state(&c.installer, &c.library)))
        }
        "menupanels:apply" => {
            let hidden: Vec<String> =
                a0.as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect();
            installed(o, |c, log| {
                let game = c.game().ok_or_else(|| crate::i18n::t("Не указана папка игры", &[]))?;
                let Core { installer, library, settings, .. } = c;
                menu_panels(settings, &game, |svc| svc.install(installer, library, &hidden, log))
            })
        }
        "background:install" => {
            let webm = match crate::owner::bytes_of(&a0) {
                Ok(b) => b,
                Err(e) => return json!({ "error": e }),
            };
            let none = Value::Null;
            let at = |i: usize| args.get(i).unwrap_or(&none);
            installed(o, |c, log| {
                let svc = crate::menu_background_service::MenuBackground::new(&c.user_data, c.game());
                let Core { installer, library, .. } = c;
                svc.install(installer, library, webm.as_deref(), (at(1), at(2), at(3)), log)
            })
        }
        "pumpkin:redeem" => pumpkin(o, &a0),
        "grid:state" => grids(o).state(),
        "grid:apply" | "grid:remove" | "grid:all" => {
            if (o.opts.dota_running)() {
                return json!({ "error": t("Закрой Dota 2: при выходе она перепишет файл сеток", &[]) });
            }
            let g = grids(o);
            ok_with(match channel {
                "grid:apply" => {
                    let kinds: Vec<String> = a0
                        .as_array()
                        .map(|a| a.iter().filter_map(Value::as_str).map(String::from).collect())
                        .unwrap_or_default();
                    g.apply(&kinds)
                }
                "grid:all" => g.set_all(a0.as_bool() == Some(true)),
                _ => g.remove(),
            })
        }
        // a saved look, or what the hero window's slots were given: the game written once for either
        "cosmetics:wearLook" | "cosmetics:pickMany" => {
            if let Some(stop) = o.blocked("cosmetics") {
                return stop;
            }
            let hero = a0.as_str().unwrap_or("").to_string();
            let worn = {
                let mut core = o.core();
                let c = &mut *core;
                let game = c.game();
                let schema = &mut c.schema;
                let text = move || -> Result<Vec<u8>, String> {
                    match game {
                        None => Err(crate::i18n::t("Путь к Dota 2 не задан", &[])),
                        Some(g) => schema.vanilla(&g).map(|b| b.0.clone()),
                    }
                };
                let picks = arg(args, 1);
                if channel == "cosmetics:pickMany" {
                    crate::schema_pick_many::pick_many(&mut c.library, &hero, &picks, &arg(args, 2), text)
                } else {
                    crate::schema_cosmetics::wear_look(&mut c.library, &hero, &picks, text)
                }
            };
            match worn {
                Ok((applied, picks)) => {
                    if applied > 0 {
                        crate::owner_game::picks_on(o);
                    }
                    let _ = o.refresh_schema_in_background().recv();
                    json!({ "ok": true, "applied": applied, "picks": picks })
                }
                Err(e) => json!({ "error": e }),
            }
        }
        _ => json!({ "error": format!("no handler for {channel}") }),
    }
}

/// The hero grids in Dota's own file, over OpenDota's numbers.
fn grids(o: &Owner) -> crate::hero_grid::HeroGrids {
    let c = o.core();
    let game = c.game();
    let now = o.opts.now;
    crate::hero_grid::HeroGrids {
        data_dir: c.user_data.join("hero-grid"),
        account_dir: {
            let game = game.clone();
            Box::new(move || crate::gamelang::steam_account_dir(game.as_deref()))
        },
        all_accounts: Box::new(move || crate::gamelang::steam_account_dirs(game.as_deref())),
        net: c.net.clone(),
        api: crate::hero_grid::HERO_STATS_API.into(),
        copy: Some(crate::hero_grid::HERO_STATS_COPY.into()),
        now: Box::new(now),
    }
}

const PUMPKIN_HOST: &str = "https://pumpkin.dota2modmanager.com";

/// The pumpkin's key: it opens the bloody theme (looks/pumpkin.rs).
fn pumpkin(o: &Owner, typed: &Value) -> Value {
    let mut lines = Vec::new();
    let out = {
        let mut c = o.core();
        let net = c.net.clone();
        let p = crate::pumpkin::Pumpkin { net: &net, host: PUMPKIN_HOST.into() };
        let text = typed.as_str().map(|s| crate::js::slice_utf16(s, 80)).unwrap_or_default();
        p.redeem(&json!(text), &mut c.settings, &mut |m| lines.push(m))
    };
    for l in lines {
        o.diag(&l);
    }
    out
}

/// What the ground's compile reads, gathered under the lock and carried to the off-lock compile:
/// the game's pak01, the map's grounds, the toolchain's pictures, the compiler and its keeper, and
/// the facet size asked for.
pub struct Ground {
    pak: std::sync::Arc<crate::vpk::Index>,
    grounds: Vec<String>,
    glb: std::sync::Arc<crate::model_glb::ModelGlb>,
    rc: crate::resource_compiler::ResourceCompiler,
    keeper: Option<crate::workshop_tools::ToolsKeeper>,
    facets: crate::ground_facets::Facets,
}

/// The Optimization pak and the map built (map_decor.rs), the ground's pictures in polygons
/// compiled first when they are asked for (ground_build.rs).
/// decor:install: Optimization's groups (map_decor.rs), or with "map" fourth the map of one's own
/// (map_make.rs). A map built anew is a new map under Optimization, which is built again on it.
/// The ground's compile runs with the core's lock let go (`compile`), so the window is not held
/// behind the compiler; the channel passes the real compile over Valve's compiler, a test a
/// blocking stand-in. The map record is re-read when the result is installed.
pub fn decor_install(
    o: &Owner,
    args: &[Value],
    compile: impl FnOnce(&Ground, &mut dyn FnMut(String)) -> Result<Vec<crate::vpk::Entry>, String>,
) -> Value {
    let a0 = arg(args, 0);
    let is_map = args.get(3).and_then(Value::as_str) == Some("map");
    if !is_map {
        // Optimization's groups: no compile, under the lock as before
        return installed(o, |c, log| {
            let ud = c.user_data.clone();
            let line_style = crate::map_line_style::LineStyle::of(c.settings.get(crate::map_line_style::SETTING));
            let make = crate::map_make::MapMake::new(c.game(), &ud).with_line_style(line_style);
            let decor = crate::map_decor::MapDecor::new(c.game()).with_user_data(&ud);
            {
                let Core { installer, library, .. } = &mut *c;
                make.adopt_legacy(installer, library, log)?;
            }
            let Core { installer, library, .. } = c;
            let bushes = crate::map_decor::hides_bushes(library);
            let r = decor.install(installer, library, &a0, log);
            // the map of one's own hides the bushes itself (map_decor.rs hides_bushes): built again
            if r.is_ok() && crate::map_decor::hides_bushes(library) != bushes {
                make.rebuild_now(installer, library, log);
            }
            r
        });
    }
    if let Some(stop) = o.blocked("install") {
        return stop;
    }
    // the ground's look: its tint ("rrggbb") and polygons, kept in the record beside the rest
    let mut names: Vec<String> =
        a0.as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect();
    for (k, i) in [("tint", 1), ("facets", 2)] {
        let v = args.get(i).and_then(Value::as_str).unwrap_or("");
        if !v.is_empty() {
            names.push(format!("{k}:{v}"));
        }
    }
    let style = crate::ground_facets::Style::of(names.iter().map(String::as_str));
    let mut lines = Vec::new();
    // prepare under the lock: the legacy record adopted, and what the ground's compile reads
    let prep: Result<(crate::map_make::MapMake, crate::map_decor::MapDecor, Option<Ground>), String> = (|| {
        let mut c = o.core();
        let ud = c.user_data.clone();
        let line_style = crate::map_line_style::LineStyle::of(c.settings.get(crate::map_line_style::SETTING));
        let make = crate::map_make::MapMake::new(c.game(), &ud).with_line_style(line_style);
        let decor = crate::map_decor::MapDecor::new(c.game()).with_user_data(&ud);
        {
            let Core { installer, library, .. } = &mut *c;
            make.adopt_legacy(installer, library, &mut |m| lines.push(m))?;
        }
        let ground = match style.facets {
            Some(f) => {
                let pak = c
                    .game()
                    .and_then(|g| crate::vpk_shared::shared_index(&g.join("dota").join("pak01_dir.vpk")).ok())
                    .ok_or_else(|| crate::i18n::t("Не указана папка игры", &[]))?;
                Some(Ground {
                    pak,
                    grounds: make.grounds(&a0),
                    glb: c.glb.clone(),
                    rc: crate::owner_compiler::compiler(&c),
                    keeper: crate::owner_compiler::keeper(&c),
                    facets: f,
                })
            }
            None => None,
        };
        Ok((make, decor, ground))
    })();
    let (make, decor, ground) = match prep {
        Ok(p) => p,
        Err(e) => {
            for l in lines {
                o.diag(&l);
            }
            return json!({ "error": e });
        }
    };
    // the ground in polygons, compiled with nothing held (ground_build.rs)
    let extra = match ground {
        Some(g) => match compile(&g, &mut |m| lines.push(m)) {
            Ok(x) => x,
            Err(e) => {
                for l in lines {
                    o.diag(&l);
                }
                return json!({ "error": e });
            }
        },
        None => vec![],
    };
    // install under the lock again: the map record re-read as it is now, Optimization built on it
    let r = {
        let mut c = o.core();
        let Core { installer, library, .. } = &mut *c;
        let r = make.put(installer, library, &names, extra, false).inspect(|_| {
            // Optimization took its files off the map that was on: it is built again on this one
            decor.rebuild_now(installer, library, &mut |m| lines.push(m));
        });
        if r.is_ok() {
            crate::owner_packs::after_deploy_master(&c);
        }
        r
    };
    for l in lines {
        o.diag(&l);
    }
    match r {
        Ok(record) => json!({ "ok": true, "record": record }),
        Err(e) => json!({ "error": e }),
    }
}

#[cfg(test)]
#[path = "owner_studios_tests.rs"]
mod tests;

/// The light of each weather in a map's zones (map_build.rs weather_lights), by the map's path,
/// read once per map file: the window lights its 3D map from them.
type Lights = std::collections::HashMap<std::path::PathBuf, (String, Value)>;
static WEATHER_LIGHTS: std::sync::Mutex<Option<Lights>> = std::sync::Mutex::new(None);

/// What the map windows read of the map in force, read now if it was not: the weather zones' light
/// and the scan of the map's decor. Only the paths are taken under the owner's lock; the reading is
/// off it. Called by the window's state, and once after start so the first opening finds it ready
/// (owner_start.rs). The light, or null with no game.
pub fn warm_map(o: &Owner) -> Value {
    let (game, map, kept) = {
        let mut c = o.core();
        let game = c.game();
        let map = crate::map_decor::MapDecor::new(game.clone()).map_in_force(&c.installer);
        // from now on the start gets the map ready ahead (`warm_at_start`)
        if game.is_some() && c.settings.get(MAP_SEEN) != Some(&Value::Bool(true)) {
            let _ = c.settings.set(MAP_SEEN, Value::Bool(true));
        }
        (game, map, c.user_data.join("map-scan.json"))
    };
    let Some(game) = game else { return Value::Null };
    let lights = weather_lights(&game);
    if let Some(map) = map {
        if let Err(e) = crate::map_decor::MapDecor::new(Some(game)).warm(&map, &kept) {
            o.diag(&format!("map decor: could not read the map ahead: {e}"));
        }
    }
    lights
}

/// The setting that says a map window, or a 3D map, was opened in this copy at least once.
const MAP_SEEN: &str = "mapSeen";

/// Once after start (owner_start.rs), for a player who has opened a map window: what [`warm_map`] reads, and the 3D view of the map the two
/// map windows draw, exported by the toolchain the first time (a minute or more) and kept, so the
/// windows do not wait on it either. Off the owner's lock throughout; nothing without the toolchain.
/// Whoever never did is spared it: every core for seconds at each start, and a minute or more
/// after each update of the game.
pub fn warm_at_start(o: &Owner) {
    if o.core().settings.get(MAP_SEEN) != Some(&Value::Bool(true)) {
        return;
    }
    warm_map(o);
    let glb = o.core().glb.clone();
    let started = std::time::Instant::now();
    if glb.map_world(None).is_some() {
        o.diag(&format!("map 3D view ready ahead in {} ms", started.elapsed().as_millis()));
    }
}

/// A catalog terrain's archive downloaded as an install would and its map or pak kept, unless the
/// copy kept is the upload the catalog has now.
pub(crate) fn keep_terrain(o: &Owner, file: &str) -> Result<(), String> {
    let ud = o.core().user_data.clone();
    let to = crate::map_base::catalog_map(&ud, file);
    let kept = crate::map_base::catalog_kept(&ud, file);
    // A kept copy is the upload it was taken from, and the author may have re-uploaded
    // since — the terrains rebuilt for a new map are exactly that. The published hash
    // says which upload the copy is; one kept before notes existed has no hash and is
    // taken again once, to get one. The hash comes from the catalog's cached answer,
    // so this costs no network until the download itself.
    let published = o.core().catalog.published_hash("terrains", file);
    let outdated = kept
        && published
            .as_deref()
            .is_some_and(|p| crate::map_base::kept_sha(&ud, file).is_none_or(|k| !k.eq_ignore_ascii_case(p)));
    if kept && !outdated {
        return Ok(());
    }
    let got = crate::owner_mods::download(o, "terrains", file, file).and_then(|zip| {
        let at = crate::terrain_age::map_time_in_archive(&zip);
        crate::map_base::take_catalog_map(&zip, &to)
            .map(|()| crate::map_base::note_kept(&ud, file, published.as_deref(), at))
    });
    match got {
        // the kept copy still builds a map: offline with a re-upload pending, the
        // old base is what there is, and the build says how old it is
        Err(e) if outdated => {
            o.diag(&format!("decor: keeping the old map base for {file}: {e}"));
            Ok(())
        }
        r => r,
    }
}

fn weather_lights(game: &std::path::Path) -> Value {
    map_lights(&game.join("dota").join("maps").join("dota.vpk"))
}

/// The light of a map's zones, each weather's and the everyday one, read out of its entity lumps:
/// the default map's, or a catalog terrain's whole map, which lights itself (TI5 Desert's ambient
/// is a third of the default map's, and the window lit it as bright as the default one). Null
/// when the map cannot be read.
pub fn map_lights(map: &std::path::Path) -> Value {
    let key = std::fs::metadata(map).map(|m| format!("{}|{:?}", m.len(), m.modified().ok())).unwrap_or_default();
    let mut kept = WEATHER_LIGHTS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((k, v)) = kept.get_or_insert_with(Default::default).get(map) {
        if *k == key {
            return v.clone();
        }
    }
    let Ok(ix) = crate::vpk::Index::open(map) else { return Value::Null };
    let lumps: Vec<Vec<u8>> =
        ix.paths().filter(|p| p.ends_with(".vents_c")).filter_map(|p| ix.read(p).ok().flatten()).collect();
    let v = crate::map_build::weather_lights(&lumps, &crate::map_decor::WEATHER_KEYS);
    kept.get_or_insert_with(Default::default).insert(map.to_path_buf(), (key, v.clone()));
    v
}

/// The terrain items, the weather items and the default weather, kept for the table they were read from.
type DecorItems = (Vec<Value>, Vec<Value>, Value);
static DECOR_ITEMS: std::sync::Mutex<Option<(usize, usize, DecorItems)>> = std::sync::Mutex::new(None);

fn decor_items(t: &std::sync::Arc<(Vec<u8>, String)>) -> DecorItems {
    let key = (std::sync::Arc::as_ptr(t) as usize, t.0.len());
    let mut kept = DECOR_ITEMS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((p, n, items)) = kept.as_ref() {
        if (*p, *n) == key {
            return items.clone();
        }
    }
    let terrains: Vec<Value> = crate::map_ground::terrain_items(&t.0)
        .into_iter()
        .map(|(id, name, map)| json!({ "id": id, "name": name, "map": map }))
        .collect();
    let (weathers, plain) = crate::map_ground::weather_items(&t.0);
    let weathers: Vec<Value> =
        weathers.into_iter().map(|(id, name, key)| json!({ "id": id, "name": name, "key": key })).collect();
    let plain = plain.map_or(Value::Null, |(id, name)| json!({ "id": id, "name": name }));
    let items = (terrains, weathers, plain);
    *kept = Some((key.0, key.1, items.clone()));
    items
}
