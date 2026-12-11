//! The studios that read the game's own pictures, sounds and effects. Their services keep indexes worth
//! keeping between calls, so [`Kept`] holds them until the game folder or the language changes.

use base64::Engine;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use serde_json::{json, Map, Value};

use crate::ability_icons_service::AbilityIconsService;
use crate::effect_edit_service::{EffectEdit, Finder};
use crate::effect_finder::EffectFinder;
use crate::owner::{arg, Core, Owner, R};
use crate::rank_look_service::RankLookService;
use crate::wine::RunProcess;

pub const CHANNELS: &[&str] = &[
    "sounds:heroes",
    "sounds:hero",
    "sounds:add",
    "sounds:remove",
    "icons:heroes",
    "icons:hero",
    "icons:pictures",
    "icons:set",
    "icons:clear",
    "fx:search",
    "fx:heroes",
    "fx:hero",
    "fx:load",
    "fx:preview",
    "fx:install",
    "rank:state",
    "rank:pictures",
    "rank:install",
    "paint:state",
    "paint:icons",
    "paint:parts",
    "paint:install",
    "paint:art",
    "paint:art:base",
    "paint:art:save",
];

/// The services with indexes of their own, for one game folder and one language.
#[derive(Default)]
pub struct Kept {
    key: Option<(Option<PathBuf>, &'static str)>,
    effect: Option<EffectEdit>,
    finder: EffectFinder,
    icons: Option<AbilityIconsService>,
    rank: Option<RankLookService>,
    arcana: Option<crate::arcana_service::ArcanaService>,
}

impl Kept {
    /// Everything dropped when the game or the language is not the one they were made for.
    fn fit(&mut self, game: &Option<PathBuf>) {
        let key = (game.clone(), crate::i18n::lang().code());
        if self.key.as_ref() != Some(&key) {
            *self = Kept { key: Some(key), ..Kept::default() };
        }
    }

    /// The arcana window's service for this game (it keeps what it read of the game's files).
    pub fn arcana(&mut self, game: &Option<PathBuf>) -> &mut crate::arcana_service::ArcanaService {
        self.fit(game);
        self.arcana.get_or_insert_with(|| {
            crate::arcana_service::ArcanaService::new(game.clone(), Some(crate::schema_service::builder_stamp()))
        })
    }
}

pub fn handle(o: &Owner, channel: &str, args: &[Value]) -> Option<R> {
    CHANNELS.contains(&channel).then(|| Ok(answer(o, channel, args)))
}

fn lang() -> &'static str {
    crate::i18n::lang().code()
}

/// `{ ok: true, ...value }`, or `{ error }`.
fn spread(r: Result<Value, String>) -> Value {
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

fn vrf(c: &Core) -> Option<PathBuf> {
    crate::toolchain::Toolchain::new(&c.user_data, None).path_of("vrf")
}

/// The game's item table as text, for the services that read it.
fn table(c: &mut Core) -> Option<Arc<(Vec<u8>, String)>> {
    let game = c.game()?;
    c.schema.vanilla(&game).ok()
}

/// An install's answer: the record built, the master switch's off state put back.
fn installed(o: &Owner, build: impl FnOnce(&mut Core, &mut dyn FnMut(String)) -> Result<Value, String>) -> Value {
    if let Some(stop) = o.blocked("install") {
        return stop;
    }
    built(o, build)
}

fn built(o: &Owner, build: impl FnOnce(&mut Core, &mut dyn FnMut(String)) -> Result<Value, String>) -> Value {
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

/// The one compile turn. Every resourcecompiler run writes the install's asset list and its own
/// addon folder (resource_compiler.rs), so only one may run at a time. The channels that compile
/// take it across their whole prepare-compile-install turn ([`compiled_install`]) and the off-lock
/// rebuild takes it across [`build_later`]; both take it with the core let go, so the window stays
/// free during a compile. This is the compiler's one-at-a-time rule, not a second install gate:
/// [`Owner::blocked`] remains the only gate.
pub static COMPILE_TURN: Mutex<()> = Mutex::new(());

/// Take the compile turn; the caller must not hold the core while it waits.
pub fn compile_turn() -> MutexGuard<'static, ()> {
    COMPILE_TURN.lock().unwrap_or_else(|e| e.into_inner())
}

/// The prepare-compile-finish turn with the window free across the compile: `prepare` reads what the
/// compile needs under the core, `compile` runs with the core let go (the long part), `finish` writes
/// the result under the core again. The whole turn takes [`COMPILE_TURN`], so it never compiles beside
/// another install or the off-lock rebuild, and the turn is taken before the core is ever locked
/// (never the other way). The diag lines are sent once, after the turn. This is the one copy of the
/// shape: [`compiled_install`] wraps it for the install channels, and the compiler's own check
/// (owner_compiler.rs) wraps it for a run that is not an install.
pub(crate) fn compiled_turn<A, B>(
    o: &Owner,
    prepare: impl FnOnce(&mut Core, &mut dyn FnMut(String)) -> Result<A, String>,
    compile: impl FnOnce(A, &mut dyn FnMut(String)) -> Result<B, String>,
    finish: impl FnOnce(&mut Core, B, &mut dyn FnMut(String)) -> Result<Value, String>,
) -> Result<Value, String> {
    let _turn = compile_turn();
    let mut lines = Vec::new();
    let r = (|| {
        let a = {
            let mut c = o.core();
            prepare(&mut c, &mut |m| lines.push(m))?
        };
        let b = compile(a, &mut |m| lines.push(m))?;
        let mut c = o.core();
        finish(&mut c, b, &mut |m| lines.push(m))
    })();
    for l in lines {
        o.diag(&l);
    }
    r
}

/// An install whose build compiles, run so the window is not held (see [`compiled_turn`]). `install`
/// re-reads the record it updates: a record removed beside the compile drops the result. The gate
/// ([`Owner::blocked`]) answers first, as for any install, and a landed install puts the master
/// switch back.
fn compiled_install<A, B>(
    o: &Owner,
    prepare: impl FnOnce(&mut Core, &mut dyn FnMut(String)) -> Result<A, String>,
    compile: impl FnOnce(A, &mut dyn FnMut(String)) -> Result<B, String>,
    install: impl FnOnce(&mut Core, B, &mut dyn FnMut(String)) -> Result<Value, String>,
) -> Value {
    if let Some(stop) = o.blocked("install") {
        return stop;
    }
    let r = compiled_turn(o, prepare, compile, |c, b, log| {
        let r = install(c, b, log);
        if r.is_ok() {
            crate::owner_packs::after_deploy_master(c);
        }
        r
    });
    match r {
        Ok(record) => json!({ "ok": true, "record": record }),
        Err(e) => json!({ "error": e }),
    }
}

/// The icon service, made once per game and language over the game's item table.
fn icons(c: &mut Core) -> Result<&mut AbilityIconsService, String> {
    let game = c.game();
    c.kept.fit(&game);
    if c.kept.icons.is_none() {
        let base = table(c).map(|b| b.0.clone()).unwrap_or_default();
        let has_vrf = vrf(c).is_some();
        c.kept.icons = Some(AbilityIconsService::new(game, base, lang(), has_vrf)?);
    }
    Ok(c.kept.icons.as_mut().expect("made above"))
}

fn rank(c: &mut Core) -> &mut RankLookService {
    let game = c.game();
    c.kept.fit(&game);
    c.kept.rank.get_or_insert_with(|| RankLookService::new(game))
}

/// The rank look built again when its pak carries another build's script; whether it was.
pub fn rank_script_again(c: &mut Core, log: &mut dyn FnMut(String)) -> bool {
    rank(c);
    let Core { kept, installer, library, .. } = &mut *c;
    let rank = kept.rank.as_mut().expect("made above");
    let built = rank.refresh_script(library, log).is_some() && rank.rebuild_now(installer, library, log);
    if built {
        crate::owner_packs::after_deploy_master(c);
    }
    built
}

fn sounds(c: &Core) -> crate::ability_sounds_service::AbilitySoundsService {
    crate::ability_sounds_service::AbilitySoundsService::new(c.game(), &c.user_data)
}

fn pak01(game: &Option<PathBuf>) -> Result<Arc<crate::vpk::Index>, String> {
    let g = game.as_ref().ok_or_else(|| crate::i18n::t("Не указана папка игры", &[]))?;
    crate::vpk_shared::shared_index(&g.join("dota").join("pak01_dir.vpk")).map_err(|e| e.to_string())
}

/// The heroes the sounds studio knows, by their npc names, in its order.
fn hero_names(c: &Core) -> Vec<String> {
    sounds(c)
        .heroes()
        .ok()
        .and_then(|v| v.as_array().cloned())
        .map(|a| a.iter().filter_map(|h| h.get("hero").and_then(Value::as_str).map(String::from)).collect())
        .unwrap_or_default()
}

/// One effect studio call, with the finder and the item table at hand.
fn with_effects<T>(
    c: &mut Core,
    f: impl FnOnce(&mut EffectEdit, Option<Finder>, &crate::installer::Installer, &mut crate::library::Library) -> T,
) -> T {
    let game = c.game();
    c.kept.fit(&game);
    let text = table(c).map(|b| crate::kv::latin1(&b.0));
    let Core { kept, installer, library, .. } = c;
    let effect = kept.effect.get_or_insert_with(|| EffectEdit::new(game));
    let finder = Some(Finder { finder: &mut kept.finder, lang: lang(), table: text.as_deref() });
    f(effect, finder, installer, library)
}

/// What a sounds install reads under the core, and what its compile made: the service, the hero's
/// edits, the record they replace, and the pak (none when the last sound was taken off).
struct SoundsPrep {
    svc: crate::ability_sounds_service::AbilitySoundsService,
    edits: Vec<crate::ability_sounds::SoundEdit>,
    old: Option<Value>,
    sound: String,
    rc: crate::resource_compiler::ResourceCompiler,
    keeper: Option<crate::workshop_tools::ToolsKeeper>,
}

struct SoundsBuilt {
    svc: crate::ability_sounds_service::AbilitySoundsService,
    edits: Vec<crate::ability_sounds::SoundEdit>,
    old: Option<Value>,
    sound: String,
    vpk: Option<Vec<u8>>,
}

/// What a paint install reads under the core (the library is a snapshot for the off-lock build),
/// and what its compile made.
struct PaintPrep {
    svc: crate::hero_paint_service::HeroPaintService,
    vanilla: Vec<u8>,
    lib: crate::library::Library,
    hero: String,
    label: String,
    colors: Map<String, Value>,
    worn: Vec<String>,
    old: Option<Value>,
    kit: PaintKit,
}

struct PaintBuilt {
    svc: crate::hero_paint_service::HeroPaintService,
    build: crate::hero_paint_service::PaintBuild,
    hero: String,
    old: Option<Value>,
}

fn answer(o: &Owner, channel: &str, args: &[Value]) -> Value {
    let a = |i: usize| arg(args, i);
    let s = |i: usize| crate::js::string(&arg(args, i));
    match channel {
        "sounds:heroes" => spread(sounds(&o.core()).heroes().map(|h| json!({ "heroes": h }))),
        "sounds:hero" => {
            let c = o.core();
            spread(sounds(&c).hero(&c.library, &s(0)))
        }
        "sounds:add" => {
            let wav = match crate::owner::bytes_of(&a(4)) {
                Ok(w) => w.unwrap_or_default(),
                Err(e) => return json!({ "error": e }),
            };
            let label = if crate::js::truthy(&a(5)) { s(5) } else { String::new() };
            let volume = crate::js::to_number(&a(3));
            let (hero, event, mode) = (s(0), s(1), s(2));
            compiled_install(
                o,
                |c, _log| {
                    let svc = sounds(c);
                    let (edits, old, sound) =
                        svc.prepare_add(&c.library, (&hero, &event, &mode, volume, &wav, &label))?;
                    Ok(SoundsPrep {
                        svc,
                        edits,
                        old,
                        sound,
                        rc: crate::owner_compiler::compiler(c),
                        keeper: crate::owner_compiler::keeper(c),
                    })
                },
                |p, log| {
                    let mut compile = |job: &crate::resource_compiler::CompileJob| {
                        p.rc.compile(job, p.keeper.as_ref(), &mut crate::run_process::run, &mut |_| {})
                    };
                    let vpk = p.svc.build(&hero, &p.edits, &mut compile, log)?;
                    Ok(SoundsBuilt { svc: p.svc, edits: p.edits, old: p.old, sound: p.sound, vpk: Some(vpk) })
                },
                |c, b, log| {
                    // removed or changed beside the compile: the edits it built are stale, drop them
                    if crate::ability_sounds_service::AbilitySoundsService::record_of(&c.library, &hero) != b.old {
                        return Ok(Value::Null);
                    }
                    let n = b.edits.len();
                    let Core { installer, library, .. } = c;
                    let rec = b.svc.install_build(installer, library, &hero, b.edits, b.vpk)?;
                    log(format!("sounds: {hero}: {event} {mode} with {}, {n} in all", &b.sound[..8]));
                    Ok(rec)
                },
            )
        }
        "sounds:remove" => {
            let (hero, event) = (s(0), s(1));
            compiled_install(
                o,
                |c, _log| {
                    let svc = sounds(c);
                    let (edits, old) = svc.prepare_remove(&c.library, &hero, &event);
                    Ok(SoundsPrep {
                        svc,
                        edits,
                        old,
                        sound: String::new(),
                        rc: crate::owner_compiler::compiler(c),
                        keeper: crate::owner_compiler::keeper(c),
                    })
                },
                |p, log| {
                    let vpk = if p.edits.is_empty() {
                        None
                    } else {
                        let mut compile = |job: &crate::resource_compiler::CompileJob| {
                            p.rc.compile(job, p.keeper.as_ref(), &mut crate::run_process::run, &mut |_| {})
                        };
                        Some(p.svc.build(&hero, &p.edits, &mut compile, log)?)
                    };
                    Ok(SoundsBuilt { svc: p.svc, edits: p.edits, old: p.old, sound: p.sound, vpk })
                },
                |c, b, _log| {
                    if crate::ability_sounds_service::AbilitySoundsService::record_of(&c.library, &hero) != b.old {
                        return Ok(Value::Null);
                    }
                    let Core { installer, library, .. } = c;
                    b.svc.install_build(installer, library, &hero, b.edits, b.vpk)
                },
            )
        }
        "icons:heroes" => {
            let mut c = o.core();
            spread(icons(&mut c).and_then(|svc| svc.heroes()).map(|h| json!({ "heroes": h })))
        }
        "icons:hero" => {
            let mut c = o.core();
            let r = icons(&mut c).map(|_| ());
            let Core { kept, library, .. } = &mut *c;
            spread(r.and_then(|_| kept.icons.as_ref().expect("made above").hero(library, &s(0))))
        }
        "icons:pictures" | "paint:icons" => pictures(o, &a(0)),
        "icons:set" => {
            let icon = a(2).as_str().map(String::from);
            installed(o, |c, log| {
                icons(c)?;
                let Core { kept, installer, library, .. } = c;
                kept.icons.as_ref().expect("made above").set(installer, library, (&s(0), &s(1), icon.as_deref()), log)
            })
        }
        "icons:clear" => built(o, |c, log| {
            icons(c)?;
            let Core { kept, installer, library, .. } = c;
            kept.icons.as_ref().expect("made above").clear(installer, library, &s(0), log)
        }),
        "fx:search" => {
            let mut c = o.core();
            let heroes = hero_names(&c);
            let game = c.game();
            let query = s(0);
            let r = (|| -> Result<Value, String> {
                let paths = with_effects(&mut c, |e, _, _, _| e.search(&query))?;
                let ix = pak01(&game)?;
                let abilities = c.kept.finder.abilities(&ix, lang(), &heroes, &query);
                Ok(
                    json!({ "ok": true, "paths": paths, "abilities": abilities, "saved": EffectEdit::saved(&c.library) }),
                )
            })();
            r.unwrap_or_else(|e| json!({ "error": e }))
        }
        "fx:heroes" => {
            let c = o.core();
            match sounds(&c).heroes() {
                Ok(list) => {
                    let heroes: Vec<Value> = list
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(|h| json!({ "hero": h.get("hero"), "name": h.get("name") }))
                        .collect();
                    json!({ "ok": true, "heroes": heroes })
                }
                Err(e) => json!({ "error": e }),
            }
        }
        "fx:hero" => {
            let mut c = o.core();
            let game = c.game();
            c.kept.fit(&game);
            match pak01(&game) {
                Ok(ix) => json!({ "ok": true, "groups": c.kept.finder.hero(&ix, lang(), &s(0)) }),
                Err(e) => json!({ "error": e }),
            }
        }
        "fx:load" => spread(with_effects(&mut o.core(), |e, f, _, lib| e.load(lib, &a(0), f))),
        "fx:preview" => match with_effects(&mut o.core(), |e, f, _, _| e.preview(&a(0), &a(1), f)) {
            Ok(defs) => json!({ "ok": true, "defs": defs }),
            Err(e) => json!({ "error": e }),
        },
        "fx:install" => {
            let items = a(2) == Value::Bool(true);
            installed(o, |c, log| {
                with_effects(c, |e, f, inst, lib| e.install(inst, lib, (&a(0), &a(1), items), f, log))
            })
        }
        "rank:state" => {
            let mut c = o.core();
            let has_vrf = vrf(&c).is_some();
            rank(&mut c);
            let Core { kept, library, .. } = &mut *c;
            spread(Ok(kept.rank.as_mut().expect("made above").state(library, has_vrf)))
        }
        "rank:pictures" => {
            let mut lines = Vec::new();
            let r = {
                let mut c = o.core();
                let exe = vrf(&c).map(|p| p.to_string_lossy().into_owned());
                rank(&mut c)
                    .pictures(exe.as_deref(), &mut crate::vrf::run, &std::env::temp_dir(), &mut |m| lines.push(m))
            };
            for l in lines {
                o.diag(&l);
            }
            spread(r)
        }
        "rank:install" => installed(o, |c, log| {
            rank(c);
            let Core { kept, installer, library, .. } = c;
            kept.rank.as_ref().expect("made above").install(installer, library, &a(0), log)
        }),
        "paint:state" => {
            let mut c = o.core();
            let has_vrf = vrf(&c).is_some();
            let base = table(&mut c).map(|b| b.0.clone()).unwrap_or_default();
            let svc = crate::hero_paint_service::HeroPaintService::new(c.game(), lang());
            spread(svc.state(&c.library, &base, &s(0), &a(1), has_vrf))
        }
        "paint:parts" => {
            let (game, exe, data) = {
                let c = o.core();
                (c.game(), vrf(&c), c.user_data.clone())
            };
            let svc = crate::hero_paint_service::HeroPaintService::new(game, lang()).with_art(&data);
            let tmp = std::env::temp_dir();
            let mut decode = |f: &[u8]| match &exe {
                Some(exe) => crate::hero_paint_service::vrf_png(&exe.to_string_lossy(), f, &tmp, &mut crate::vrf::run),
                None => Err("no ValveResourceFormat".to_string()),
            };
            let mut lines = Vec::new();
            let out = svc.part_pictures(&a(0), (&s(1), &s(2)), &mut decode, &mut |m| lines.push(m));
            for l in lines {
                o.diag(&l);
            }
            out
        }
        "paint:art" => {
            let data = o.core().user_data.clone();
            Value::Object(crate::paint_art::all(&data, &s(0)))
        }
        // a part's texture whole: what the window draws on
        "paint:art:base" => {
            let (game, exe) = {
                let c = o.core();
                (c.game(), vrf(&c))
            };
            let svc = crate::hero_paint_service::HeroPaintService::new(game, lang());
            let tmp = std::env::temp_dir();
            let mut decode = |f: &[u8]| match &exe {
                Some(exe) => crate::hero_paint_service::vrf_png(&exe.to_string_lossy(), f, &tmp, &mut crate::vrf::run),
                None => Err("no ValveResourceFormat".to_string()),
            };
            spread(svc.art_base(&s(0), &mut decode).map(|p| json!({ "picture": p })))
        }
        "paint:art:save" => {
            let data = o.core().user_data.clone();
            let url = a(2);
            let png = match url.as_str() {
                Some(u) => u
                    .strip_prefix("data:image/png;base64,")
                    .and_then(|b| base64::engine::general_purpose::STANDARD.decode(b).ok())
                    .map(Some)
                    .ok_or_else(|| "not a PNG".to_string()),
                None => Ok(None),
            };
            spread(
                png.and_then(|p| crate::paint_art::save(&data, &s(0), &s(1), p.as_deref()))
                    .map(|()| json!({ "ok": true })),
            )
        }
        "paint:install" => {
            let (hero, colors, label, items) = (a(0), a(1), a(2), a(3));
            compiled_install(
                o,
                |c, _log| {
                    let svc = crate::hero_paint_service::HeroPaintService::new(c.game(), lang()).with_art(&c.user_data);
                    let plan = svc.prepare_install(&c.library, (&hero, &colors, &label, &items))?;
                    Ok(PaintPrep {
                        svc,
                        vanilla: table(c).map(|b| b.0.clone()).unwrap_or_default(),
                        lib: c.library.clone(),
                        hero: plan.hero,
                        label: plan.label,
                        colors: plan.colors,
                        worn: plan.worn,
                        old: plan.old,
                        kit: PaintKit::of(c),
                    })
                },
                |p, log| {
                    let build = p.kit.with(|tools| {
                        p.svc.build_vp(&p.lib, &p.vanilla, &p.hero, &p.label, &p.colors, &p.worn, tools, log)
                    })?;
                    Ok(PaintBuilt { svc: p.svc, build, hero: p.hero, old: p.old })
                },
                |c, b, log| {
                    // the record removed beside the compile: nothing to update, and the window
                    // reads the record off the answer, so say so rather than hand back a null one
                    if crate::hero_paint_service::HeroPaintService::mine(&c.library, &b.hero).is_none()
                        && b.old.is_some()
                    {
                        return Err(crate::i18n::t("Запись перекраски удалена, пока шла сборка", &[]));
                    }
                    let Core { installer, library, .. } = c;
                    b.svc.install_vp(installer, library, &b.hero, b.build, false, log)
                },
            )
        }
        _ => json!({ "error": format!("no handler for {channel}") }),
    }
}

/// Abilities' icons out of the game, as data URIs; nothing for a list it could not read.
fn pictures(o: &Owner, names: &Value) -> Value {
    let (icons, game, exe) = {
        let c = o.core();
        (c.game_icons.clone(), c.game(), vrf(&c))
    };
    let list = names.as_array().cloned().unwrap_or_default();
    let mut lines = Vec::new();
    let out = icons.ability_icons(game.as_deref(), exe.as_deref().map(Path::new), &list, &mut |m| lines.push(m));
    for l in lines {
        o.diag(&l);
    }
    json!(out)
}

/// What hero paint's tools are made of, read off the core before its library is lent out.
struct PaintKit {
    vrf: Option<String>,
    compiler: crate::resource_compiler::ResourceCompiler,
    keeper: Option<crate::workshop_tools::ToolsKeeper>,
}

impl PaintKit {
    fn of(c: &Core) -> Self {
        PaintKit {
            vrf: vrf(c).map(|p| p.to_string_lossy().into_owned()),
            compiler: crate::owner_compiler::compiler(c),
            keeper: crate::owner_compiler::keeper(c),
        }
    }

    /// The decoder, the painter and the compiler, for one call.
    fn with<T>(&self, f: impl FnOnce(&mut crate::hero_paint_service::Tools) -> T) -> T {
        let mut compile = |job: &crate::resource_compiler::CompileJob| {
            self.compiler.compile(job, self.keeper.as_ref(), &mut crate::run_process::run, &mut |_| {})
        };
        let tmp = std::env::temp_dir();
        let mut decode =
            |exe: &str, vtex: &[u8]| crate::hero_paint_service::vrf_png(exe, vtex, &tmp, &mut crate::vrf::run);
        let mut tools = crate::hero_paint_service::Tools {
            vrf: self.vrf.clone(),
            repaint: &crate::png_paint::repaint,
            decode: &mut decode,
            compile: Some(&mut compile),
        };
        f(&mut tools)
    }
}

/// After a Dota update, inside the repair: the mods among `ids` the app built out of the game's
/// files, which get no mark of the patch. The arcana, the map's looks and the menu background are
/// built again here. The HUD layout, effect edits, rank looks, hero paint and ability icons read
/// the item table, which the repair holds, and the map without its decor reads the whole map, so
/// they land in `later` for [`build_later`].
#[allow(clippy::too_many_arguments)]
pub fn rebuild_generated(
    kept: &mut Kept,
    game: &Option<PathBuf>,
    user_data: &Path,
    inst: &crate::installer::Installer,
    lib: &mut crate::library::Library,
    ids: &[String],
    later: &mut Vec<String>,
    log: &mut dyn FnMut(String),
) -> Vec<String> {
    let mut done = kept.arcana(game).rebuild(inst, lib, ids, log);
    done.extend(crate::map_looks_service::MapLooks::new(game.clone()).rebuild(inst, lib, ids, log));
    done.extend(
        crate::menu_background_service::MenuBackground::new(user_data, game.clone()).rebuild(inst, lib, ids, log),
    );
    done.extend(crate::ward_rings::rebuild(game.as_deref(), inst, lib, ids, log));
    if let Some(game) = game {
        let panels = crate::menu_panels::MenuPanels { game, lang: if lang() == "ru" { "russian" } else { "english" } };
        done.extend(panels.rebuild(inst, lib, ids, log));
    }
    let rank = kept.rank.get_or_insert_with(|| RankLookService::new(game.clone()));
    let mut owed: Vec<String> = crate::hud_scale_service::HudScale::due(lib, ids).into_iter().collect();
    owed.extend(EffectEdit::due(lib, ids));
    owed.extend(rank.due(lib, ids));
    owed.extend(crate::hero_paint_service::HeroPaintService::new(game.clone(), lang()).due(lib, ids));
    owed.extend(AbilityIconsService::due(lib, ids));
    owed.extend(crate::map_make::MapMake::due(lib, ids));
    owed.extend(crate::map_decor::MapDecor::due(lib, ids));
    owed.extend(crate::ability_sounds_service::AbilitySoundsService::due(lib, ids).into_iter().map(|(id, _)| id));
    owed.extend(crate::own_music_service::OwnMusic::due(lib, ids));
    for id in owed {
        if !done.contains(&id) && !later.contains(&id) {
            later.push(id);
        }
    }
    done.extend(later.iter().cloned());
    done
}

/// The rest of [`rebuild_generated`], once the repair has answered: each of `ids` built again
/// from the game's new files. Answers whether anything was.
///
/// The caller runs this over a snapshot of the state with the core let go (owner/mod.rs
/// `rebuild_later`), so the compiles and map builds here never hold the window's lock. `run` and
/// `run_low` are the process runners the compiles use; the shell passes the real ones, a test a
/// stand-in that can block to prove the core is free meanwhile.
pub fn build_later(
    c: &mut Core,
    ids: &[String],
    log: &mut dyn FnMut(String),
    run: RunProcess,
    run_low: RunProcess,
) -> bool {
    if ids.is_empty() {
        return false;
    }
    // the same compile turn the install channels take, so a rebuild never compiles beside one
    let _turn = compile_turn();
    let game = c.game();
    c.kept.fit(&game);
    let mut any = false;
    if crate::hud_scale_service::HudScale::due(&c.library, ids).is_some() {
        let hud = crate::hud_scale_service::HudScale::new(game.clone());
        any |= hud.rebuild_now(&c.installer, &mut c.library, log).is_some();
    }
    for id in EffectEdit::due(&c.library, ids) {
        any |= with_effects(c, |e, finder, inst, lib| e.rebuild_now(inst, lib, &id, finder, log));
    }
    rank(c);
    let Core { kept, installer, library, .. } = c;
    let rank = kept.rank.as_mut().expect("made above");
    if !rank.due(library, ids).is_empty() {
        any |= rank.rebuild_now(installer, library, log);
    }
    let paint = crate::hero_paint_service::HeroPaintService::new(game.clone(), lang()).with_art(&c.user_data);
    let painted = paint.due(&c.library, ids);
    if !painted.is_empty() {
        let base = table(c).map(|b| b.0.clone()).unwrap_or_default();
        let kit = PaintKit::of(c);
        let Core { installer, library, .. } = c;
        kit.with(|tools| {
            for id in &painted {
                any |= paint.rebuild_now(installer, library, &base, id, tools, log);
            }
        });
    }
    if !AbilityIconsService::due(&c.library, ids).is_empty() {
        match icons(c) {
            Ok(_) => {
                let Core { kept, installer, library, .. } = c;
                let svc = kept.icons.as_ref().expect("made above");
                any |= !svc.rebuild(installer, library, ids, log).is_empty();
            }
            Err(e) => log(format!("ability icons: could not build again after the update: {e}")),
        }
    }
    // the map first: Optimization reads whatever map is on
    if crate::map_make::MapMake::due(&c.library, ids).is_some() {
        let line_style = crate::map_line_style::LineStyle::of(c.settings.get(crate::map_line_style::SETTING));
        let make = crate::map_make::MapMake::new(game.clone(), &c.user_data).with_line_style(line_style);
        any |= make.rebuild_now(&c.installer, &mut c.library, log).is_some();
    }
    if crate::map_decor::MapDecor::due(&c.library, ids).is_some() {
        let decor = crate::map_decor::MapDecor::new(game.clone()).with_user_data(&c.user_data);
        any |= decor.rebuild_now(&c.installer, &mut c.library, log).is_some();
    }
    let heroes = crate::ability_sounds_service::AbilitySoundsService::due(&c.library, ids);
    if !heroes.is_empty() {
        let svc = sounds(c);
        let (rc, k) = (crate::owner_compiler::compiler(c), crate::owner_compiler::keeper(c));
        let mut compile =
            |job: &crate::resource_compiler::CompileJob| rc.compile(job, k.as_ref(), &mut *run, &mut |_| {});
        let Core { installer, library, .. } = c;
        for (_, hero) in &heroes {
            match svc.rebuild(installer, library, hero, &mut compile, log) {
                Ok(_) => any = true,
                Err(e) => log(format!("sounds: {hero}: could not build again after the update: {e}")),
            }
        }
    }
    // the music's pak carries every music pack's events: frozen past an update, they are the
    // game's old ones (own_music_service.rs)
    if crate::own_music_service::OwnMusic::due(&c.library, ids).is_some() {
        let svc = crate::own_music_service::OwnMusic::new(&c.user_data, game.clone());
        let (rc, k) = (crate::owner_compiler::compiler(c), crate::owner_compiler::keeper(c));
        let mut compile = |job: &crate::resource_compiler::CompileJob| {
            rc.compile_together(job, k.as_ref(), &mut *run_low, &mut |_| {})
        };
        let Core { installer, library, .. } = c;
        match svc.rebuild(installer, library, &mut compile, log) {
            Ok(_) => any = true,
            Err(e) => log(format!("music: could not build again after the update: {e}")),
        }
    }
    if any {
        crate::owner_packs::after_deploy_master(c);
    }
    any
}

// sounds:add, sounds:remove and paint:install all run through `compiled_install`: prepare under the
// core, the compile with it let go, install under it again. The channels hardcode run_process::run,
// so the blocking stand-in compile is injected here at the shared helper, as owner_rebuild_tests
// injects it into rebuild_later. Elsewhere the compiler needs Wine, which a CI runner has not.
#[cfg(all(test, windows))]
mod tool_compile_tests {
    use super::*;
    use crate::owner::{Options, Shell};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};

    struct Told;
    impl Shell for Told {
        fn event(&self, _: &str, _: Vec<Value>) {}
        fn request(&self, _: &str, _: Vec<Value>) -> Result<Value, String> {
            Ok(Value::Null)
        }
    }

    struct Fixture {
        o: Arc<Owner>,
        root: std::path::PathBuf,
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            self.o.settled();
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    /// An owner over a sandbox game with an empty pak01, a gameinfo.gi and a stand-in compiler.
    fn fixture() -> Fixture {
        let root = std::env::temp_dir().join(format!("mm-tool-{}", uuid::Uuid::new_v4().simple()));
        let (ud, game) = (root.join("ud"), root.join("game"));
        std::fs::create_dir_all(game.join("dota")).unwrap();
        std::fs::create_dir_all(game.join("bin").join("win64")).unwrap();
        std::fs::write(game.join("dota").join("gameinfo.gi"), b"").unwrap();
        std::fs::write(game.join("dota").join("pak01_dir.vpk"), crate::vpk::build(&[])).unwrap();
        std::fs::write(game.join("bin").join("win64").join("resourcecompiler.exe"), b"").unwrap();
        std::fs::create_dir_all(&ud).unwrap();
        std::fs::write(ud.join("settings.json"), json!({ "dotaGamePath": game.to_string_lossy() }).to_string())
            .unwrap();
        let o = Owner::start(
            Options {
                user_data: ud.clone(),
                app_version: "9.9.9".into(),
                app_root: ud.clone(),
                downloads: ud.clone(),
                uninstall: false,
                system_languages: None,
                find_game: Box::new(|| None),
                dota_running: Box::new(|| false),
                now: crate::net_fetch::now_ms,
            },
            Arc::new(Told),
        );
        Fixture { o, root }
    }

    #[test]
    fn the_core_is_free_while_a_tool_install_compiles() {
        let f = fixture();
        let entered = Arc::new(AtomicBool::new(false));
        let seen = entered.clone();
        let (tx, rx) = std::sync::mpsc::channel::<()>();

        let o = f.o.clone();
        let worker = std::thread::spawn(move || {
            compiled_install(
                &o,
                // prepare: read under the core what the compile needs
                |c, _log| Ok(c.library.list().len()),
                // compile: the long part, the core let go; blocks until the test lets go
                move |n: usize, _log| {
                    seen.store(true, Ordering::SeqCst);
                    let _ = rx.recv();
                    Ok(vec![n as u8])
                },
                // install: write the result under the core again
                |c, vpk: Vec<u8>, _log| {
                    let made =
                        c.library.add(&json!({ "name": "tool", "files": [] }), None).map_err(|e| e.to_string())?;
                    c.library
                        .update(&made["id"], &json!({ "generated": { "built": vpk.len() } }), None)
                        .map_err(|e| e.to_string())?;
                    Ok(made)
                },
            )
        });

        // wait until the compile is blocking
        let until = Instant::now() + Duration::from_secs(10);
        while !entered.load(Ordering::SeqCst) {
            assert!(Instant::now() < until, "the tool install never reached the compile");
            std::thread::sleep(Duration::from_millis(5));
        }

        // the core is free while the compile blocks: the old `built` held it here and this failed
        assert!(f.o.core.try_lock().is_ok(), "the tool install held the core across the compile");
        // the one compile turn is held, so no second compile runs beside it
        assert!(COMPILE_TURN.try_lock().is_err(), "the compile turn was not held");
        // a tool install is not the rebuild gate: other installs are not told to wait
        assert!(f.o.blocked("install").is_none());

        tx.send(()).unwrap();
        let answer = worker.join().unwrap();
        assert_eq!(answer["ok"], json!(true));
        f.o.settled();
        let c = f.o.core();
        assert!(c.library.list().iter().any(|r| r["name"] == json!("tool")), "the install never landed");
    }
}
