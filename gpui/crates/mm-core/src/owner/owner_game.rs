//! The state of the game and what shapes it: what the remote config says, the
//! search-path patch and its repair after a Dota update, the item table, free cosmetics, the
//! Source 2 toolchain, and the arcanas and map looks built out of the game's own files.

use std::path::Path;

use serde_json::{json, Map, Value};

use crate::i18n::t;
use crate::owner::{arg, Core, Owner, R};

pub const CHANNELS: &[&str] = &[
    "game:steamDownloads",
    "game:steamProperties",
    "config:state",
    "config:noticeSeen",
    "patch:state",
    "patch:repairState",
    "patch:repairNow",
    "patch:repairApp",
    "patch:repairSeen",
    "patch:setEnabled",
    "schema:refresh",
    "schema:cancel",
    "cosmetics:slots",
    "cosmetics:worn",
    "cosmetics:heroNames",
    "cosmetics:pedestals",
    "cosmetics:effects",
    "cosmetics:pick",
    "cosmetics:pickSet",
    "cosmetics:dressAll",
    "cosmetics:undressAll",
    "tools:state",
    "tools:install",
    "tools:remove",
    "arcana:state",
    "arcana:install",
    "map:state",
    "map:install",
];

pub fn handle(o: &Owner, channel: &str, args: &[Value]) -> Option<R> {
    CHANNELS.contains(&channel).then(|| Ok(answer(o, channel, args)))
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

fn ui_lang(c: &Core) -> &'static str {
    if c.settings.get("uiLang").and_then(Value::as_str) == Some("ru") {
        "ru"
    } else {
        "en"
    }
}

/// What Steam is doing to the game that a repair would land under, if anything.
fn steam_busy(game: Option<&Path>) -> Option<&'static str> {
    crate::steam_appstate::steam_work(crate::steam_appstate::read_app_state(game).as_ref())
}

/// The app's paks over the menu background and over the chat wheel's phrases, kept in step with the
/// mods and the game (looks/background_fit.rs, looks/chat_wheel_fit.rs). Not while the game is
/// held: the next start looks again.
pub fn fit_background(o: &Owner) {
    if o.blocked("install").is_some() {
        return;
    }
    let mut lines = Vec::new();
    let (done, wheel) = {
        let mut c = o.core();
        let c = &mut *c;
        let Some(game) = c.game() else { return };
        if steam_busy(Some(&game)).is_some() || c.installer.master_is_off().unwrap_or(false) {
            return;
        }
        let wheel = crate::chat_wheel_fit::sync(&c.installer, &mut c.library, &game, &mut |m| lines.push(m));
        (crate::background_fit::sync(&c.installer, &mut c.library, &game), wheel)
    };
    match wheel {
        Ok(true) => lines.push("chat wheel: a mod's phrases fitted to the game as it is now".into()),
        Ok(false) => {}
        Err(e) => lines.push(format!("chat wheel: could not fit a mod's phrases to the game: {e}")),
    }
    for l in lines {
        o.diag(&l);
    }
    match done {
        Ok(true) => o.diag("menu background: fitted to the game as it is now"),
        Ok(false) => {}
        Err(e) => o.diag(&format!("menu background: could not fit it to the game: {e}")),
    }
    crate::owner_studios::refresh_menu_panels(o);
}

/// The mods whose particles name a function the current game no longer has, marked
/// (game/particle_check.rs). The scan reads every particle the game has and then the mods', so it
/// runs off the lock: only the snapshot and the marks take the core. No game file is written, so
/// Dota running is no reason to skip; a Steam write over pak01 is, and the next pass looks again.
pub fn check_particles(o: &Owner) {
    if o.blocked("install").is_some() {
        return;
    }
    let Some(me) = o.me() else { return };
    let (game, user_data, lang, records) = {
        let c = o.core();
        let Some(game) = c.game() else { return };
        if steam_busy(Some(&game)).is_some() || c.installer.master_is_off().unwrap_or(false) {
            return;
        }
        (game, c.user_data.clone(), c.installer.lang_folder().ok(), c.library.list().to_vec())
    };
    let _ = std::thread::Builder::new().name("particle-check".into()).spawn(move || {
        let Some(lang) = lang else { return };
        let check = crate::particle_check::ParticleCheck {
            game: Some(game),
            store_file: Some(user_data.join("particle-classes.json")),
        };
        let Some(known) = check.known() else { return };
        let flags = crate::particle_check::flag_records(&records, &lang, &known);
        let newly = {
            let mut c = me.core();
            crate::particle_check::mark(&mut c.library, &flags)
        };
        for name in newly {
            me.diag(&format!("particle check: {name} names a function this game no longer has; it is marked"));
        }
    });
}

/// The catalog mods whose interface files are older than the game lose them
/// (game/stale_interface.rs), and the window is told as after a patch. Not while Dota or Steam
/// holds the game: the next start looks again.
pub fn carry_stale_mods(o: &Owner, marks: Value) {
    let Some(marks) = marks.get("marks").filter(|m| m.as_object().is_some_and(|m| !m.is_empty())) else { return };
    if (o.opts.dota_running)() {
        return;
    }
    let now = (o.opts.now)();
    let mut lines: Vec<String> = Vec::new();
    let sent = {
        let mut core = o.core();
        let c = &mut *core;
        let Some(game) = c.game() else { return };
        if steam_busy(Some(&game)).is_some() {
            return;
        }
        let mut diag: Vec<String> = Vec::new();
        let mut log = |m: String| lines.push(m);
        let mut deployed = |_: std::collections::HashSet<String>| {};
        let done = {
            let mut ctx = crate::schema_service::Ctx {
                inst: &c.installer,
                lib: &mut c.library,
                settings: &mut c.settings,
                log: &mut log,
                on_deployed: &mut deployed,
            };
            crate::stale_interface::carry_stale(&mut ctx, &game, marks, &mut |m| diag.push(m))
        };
        lines.extend(diag);
        let mods: Vec<Value> = done.carried.iter().chain(&done.off).cloned().collect();
        (!mods.is_empty()).then(|| {
            let touched = json!({
                "build": crate::patch_watch::client_version(&game), "mods": mods,
                "carried": done.carried, "off": done.off,
            });
            c.upkeep.repair.set_patch_repair(json!({
                "state": "done", "healed": [], "error": null,
                "at": crate::js::json_number(now), "touched": touched,
            }))
        })
    };
    for l in lines {
        o.diag(&l);
    }
    if let Some(sent) = sent {
        o.shell.event("patch-repair", vec![sent]);
    }
}

/// Repair after a patch (game/game_repair.rs repairAfterPatch): the window is told what came of it,
/// and while Dota or Steam holds the game the repair looks again in a while.
pub fn repair_after_patch(o: &Owner, reason: Value) {
    let running = (o.opts.dota_running)();
    let now = (o.opts.now)();
    let mut lines: Vec<String> = Vec::new();
    let (after, gen, later) = {
        let mut core = o.core();
        let c = &mut *core;
        c.repair_gen += 1;
        let gen = c.repair_gen;
        let steam = if running { None } else { steam_busy(c.game().as_deref()) };
        let mut log = |m: String| lines.push(m);
        let mut diag: Vec<String> = Vec::new();
        let mut deployed = |_: std::collections::HashSet<String>| {};
        let game = c.game();
        let note = c.impact();
        let impact = crate::game_repair::Impact {
            note: &note,
            build: game.as_deref().and_then(crate::patch_watch::client_version),
        };
        let mut later = Vec::new();
        let mut built: Vec<String> = Vec::new();
        let after = {
            let (kept, user_data) = (&mut c.kept, &c.user_data);
            let mut rebuild = |inst: &crate::installer::Installer,
                               lib: &mut crate::library::Library,
                               ids: &[String]| {
                crate::owner_tools::rebuild_generated(kept, &game, user_data, inst, lib, ids, &mut later, &mut |m| {
                    built.push(m)
                })
            };
            let mut ctx = crate::schema_service::Ctx {
                inst: &c.installer,
                lib: &mut c.library,
                settings: &mut c.settings,
                log: &mut log,
                on_deployed: &mut deployed,
            };
            c.upkeep.repair.repair_after_patch(
                &mut c.schema,
                &mut ctx,
                Some(&impact),
                Some(&mut rebuild),
                Some(reason.clone()),
                (running, steam),
                now,
                &mut |m| diag.push(m),
            )
        };
        lines.extend(built);
        lines.extend(diag);
        (after, gen, later)
    };
    for l in lines {
        o.diag(&l);
    }
    if let Some(sent) = &after.sent {
        o.shell.event("patch-repair", vec![sent.clone()]);
    }
    o.after_repair(later, after.rebuild);
    if !after.retry {
        fit_background(o);
        check_particles(o);
    }
    if after.retry {
        if let Some(me) = o.me() {
            let _ = crate::owner::core_watch::spawn_named("repair-retry", move || {
                std::thread::sleep(std::time::Duration::from_millis(crate::game_repair::REPAIR_RETRY_MS));
                // a repair asked for since then took this one's place
                if me.core().repair_gen == gen {
                    repair_after_patch(&me, reason);
                }
            });
        }
    }
}

fn set_patch_repair(o: &Owner, next: Value) -> Value {
    let sent = o.core().upkeep.repair.set_patch_repair(next);
    o.shell.event("patch-repair", vec![sent.clone()]);
    sent
}

fn patch_repair(o: &Owner) -> Value {
    o.core().upkeep.repair.patch_repair().clone()
}

fn state_of(v: &Value) -> &str {
    v.get("state").and_then(Value::as_str).unwrap_or("")
}

/// Settings' "Repair the app": the patch, the mod files, the pictures, a line each.
fn repair_app(o: &Owner) -> Value {
    let mut steps = Vec::new();
    repair_after_patch(o, json!("manual"));
    let r = patch_repair(o);
    let game = match state_of(&r) {
        "waiting" => json!({ "ok": false, "text": t("Dota 2 запущена: закрой игру и нажми ещё раз", &[]) }),
        "failed" => {
            let err = r.get("error").filter(|e| crate::js::truthy(e)).map(crate::js::string);
            json!({ "ok": false, "text": err.unwrap_or_else(|| t("Не удалось вернуть патч игры", &[])) })
        }
        _ => {
            let healed = r.get("healed").and_then(Value::as_array).is_some_and(|h| !h.is_empty());
            json!({ "ok": true, "text": if healed { t("Патч игры возвращён", &[]) } else { t("Патч игры на месте", &[]) } })
        }
    };
    steps.push(with_id("game", game));

    let missing: Vec<Value> = {
        let c = o.core();
        c.library
            .list()
            .iter()
            .filter(|r| r.get("enabled") != Some(&Value::Bool(false)))
            .filter(|r| {
                r.get("files").and_then(Value::as_array).is_some_and(|fs| {
                    fs.iter().any(|f| {
                        f.get("root").and_then(Value::as_str) == Some("lang")
                            && f.get("relPath").and_then(Value::as_str).is_some_and(|rel| {
                                !c.installer.lang_file_on_disk(rel).map(|p| p.exists()).unwrap_or(false)
                            })
                    })
                })
            })
            .map(|r| r.get("name").cloned().unwrap_or(Value::Null))
            .collect()
    };
    steps.push(with_id(
        "files",
        if missing.is_empty() {
            json!({ "ok": true, "text": t("Файлы всех модов на месте", &[]) })
        } else {
            json!({
                "ok": false,
                "text": t("Файлов нет в папке модов: {0}. Удали и поставь их заново", &[json!(missing.len())]),
                "mods": missing,
            })
        },
    ));

    {
        let c = o.core();
        // the catalog's pictures, the game's and the mods' previews all live under icons/
        let dir = c.user_data.join("icons");
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(&dir);
        c.game_icons.clear();
        c.wiki.clear();
    }
    steps.push(with_id(
        "caches",
        json!({ "ok": true, "text": t("Картинки и превью очищены, приложение соберёт их заново", &[]) }),
    ));

    // its lines are the news: a banner in My mods saying it again would be about a patch that did not happen
    if state_of(&patch_repair(o)) == "done" {
        set_patch_repair(o, json!({ "state": "idle" }));
    }
    json!(steps)
}

fn with_id(id: &str, step: Value) -> Value {
    let mut out = Map::new();
    out.insert("id".into(), json!(id));
    if let Some(s) = step.as_object() {
        out.extend(s.clone());
    }
    Value::Object(out)
}

fn set_enabled(o: &Owner, on: bool) -> Value {
    // turning it OFF is always allowed: a switch that traps people in the state it broke is
    // worse than the problem it was flipped for
    if on {
        if let Some(note) = o.remote.off("item_table", None, crate::owner::note_lang_now()) {
            return crate::owner::off_answer(note);
        }
        if let Some(r) = o.required() {
            let mut a = crate::owner::off_answer(crate::js::string(&r["text"]));
            a["required"] = r;
            return a;
        }
        if let Some(stop) = o.blocked("cosmetics") {
            return stop;
        }
    }
    if o.core().game().is_none() {
        return json!({ "error": t("Путь к Dota 2 не задан", &[]) });
    }
    // the game holds gameinfo open while it runs, so writing it would fail half-way
    if (o.opts.dota_running)() {
        return json!({ "error": t("Закрой Dota 2 перед изменением файлов игры", &[]) });
    }
    let mut lines: Vec<String> = Vec::new();
    let out = {
        let mut core = o.core();
        let c = &mut *core;
        let mut log = |m: String| lines.push(m);
        let mut deployed = |_: std::collections::HashSet<String>| {};
        let mut ctx = crate::schema_service::Ctx {
            inst: &c.installer,
            lib: &mut c.library,
            settings: &mut c.settings,
            log: &mut log,
            on_deployed: &mut deployed,
        };
        c.schema.set_enabled(&mut ctx, on)
    };
    // a folder of the user's own is read by our line alone, which came or went just now
    o.keep_mod_folder();
    for l in lines {
        o.diag(&l);
    }
    out
}

/// The toolchain with the app's downloads at hand: `f` gets it, the download, and whether GitHub's
/// raw host is stood down; the lines it logs land in the app's log. The lock is not held: the
/// toolchain lives in its own folder.
fn with_tools<T>(
    o: &Owner,
    f: impl FnOnce(&crate::toolchain::Toolchain, crate::toolchain::Get, bool, &mut dyn FnMut(String)) -> T,
) -> T {
    let (ud, net) = {
        let c = o.core();
        (c.user_data.clone(), c.net.clone())
    };
    let tc = crate::toolchain::Toolchain::new(&ud, None);
    let now = (o.opts.now)();
    let github_down = net.chain().stood_down("raw.githubusercontent.com", now);
    let mut get = |url: &str, dest: &Path, sha: &str, on: &mut dyn FnMut(u64, u64)| -> Result<(u64, String), String> {
        let d = net
            .download_file(
                url,
                dest,
                crate::net_fetch::DownloadOptions {
                    on_progress: Some(on),
                    expect_sha256: (!sha.is_empty()).then(|| sha.to_string()),
                    from_published_list: false,
                    log: None,
                },
            )
            .map_err(|e| e.message)?;
        Ok((d.bytes, d.sha256))
    };
    let mut lines = Vec::new();
    let r = f(&tc, &mut get, github_down, &mut |m| lines.push(m));
    for l in lines {
        o.diag(&l);
    }
    r
}

/// The tools on disk brought up to their pins, a while after start: the app takes whatever
/// version is there, so without this an installed tool would never move to a newer pin.
pub fn catch_up_tools(o: &Owner) {
    if o.feature_off("workshop") || o.feature_off("install") {
        return;
    }
    let r = with_tools(o, |tc, get, down, log| tc.catch_up(get, down, &mut |evt| o.progress(evt), log));
    if let Err(e) = r {
        o.diag(&format!("toolchain: could not update: {e}"));
    }
}

/// The tool fetched, the bar counting it.
fn install_tool(o: &Owner, name: &str) -> Value {
    let r = with_tools(o, |tc, get, down, log| {
        tc.ensure(name, get, down, &mut |evt| o.progress(evt), log).map(|_| tc.state())
    });
    match r {
        Ok(tools) => json!({ "ok": true, "tools": tools }),
        Err(e) => json!({ "error": e }),
    }
}

fn tool_name(v: &Value) -> String {
    if crate::js::truthy(v) {
        crate::js::string(v)
    } else {
        "vrf".into()
    }
}

fn answer(o: &Owner, channel: &str, args: &[Value]) -> Value {
    let a0 = arg(args, 0);
    match channel {
        "game:steamDownloads" | "game:steamProperties" => {
            let to =
                if channel == "game:steamDownloads" { "steam://open/downloads" } else { "steam://gameproperties/570" };
            let _ = o.shell.request("shell.openExternal", vec![json!(to)]);
            json!({ "ok": true })
        }
        "config:state" => {
            let c = o.core();
            let lang = ui_lang(&c);
            let mut features = Map::new();
            for n in crate::remote_config::SWITCHABLE {
                let (off, note) = c.remote.feature(n, lang);
                features.insert((*n).into(), json!({ "off": off, "note": note }));
            }
            let (notices, issues) = (c.remote.notices(lang), c.remote.issues(lang));
            let seen = c.settings.get("seenNotices").filter(|v| crate::js::truthy(v)).cloned().unwrap_or(json!([]));
            drop(c);
            // the window's list of what is off, and the minimum version when it locks this copy
            let switches = o.switch_state();
            json!({
                "features": features,
                "notices": notices,
                "issues": issues,
                "seen": seen,
                "off": switches["off"],
                "required": switches["required"],
            })
        }
        "config:noticeSeen" => {
            let mut c = o.core();
            let mut seen: Vec<String> = Vec::new();
            for v in c.settings.get("seenNotices").and_then(Value::as_array).cloned().unwrap_or_default() {
                let s = crate::js::string(&v);
                if !seen.contains(&s) {
                    seen.push(s);
                }
            }
            let id = crate::js::string(&a0);
            if !seen.contains(&id) {
                seen.push(id);
            }
            // an id list that only grows is a settings file that only grows
            let kept: Vec<String> = seen[seen.len().saturating_sub(50)..].to_vec();
            let _ = c.settings.set("seenNotices", json!(kept));
            json!(seen)
        }
        "patch:state" => {
            let c = o.core();
            crate::schema_service::state(&c.installer, &c.library, &c.settings, true)
        }
        "patch:repairState" => patch_repair(o),
        "patch:repairNow" => {
            repair_after_patch(o, json!("manual"));
            patch_repair(o)
        }
        "patch:repairApp" => repair_app(o),
        "patch:repairSeen" => {
            let now = patch_repair(o);
            if matches!(state_of(&now), "done" | "failed") {
                set_patch_repair(o, json!({ "state": "idle" }));
            }
            patch_repair(o)
        }
        "patch:setEnabled" => set_enabled(o, crate::js::truthy(&a0)),
        "schema:refresh" => o.refresh_schema_in_background().recv().unwrap_or(Value::Null),
        "schema:cancel" => {
            let _back = o.cancelling.lock().unwrap_or_else(|e| e.into_inner());
            // the build stops first: it holds the state until it does
            let stopped = o.cancel_builds();
            let mut lines = Vec::new();
            let (r, lists) = {
                let mut core = o.core();
                let c = &mut *core;
                let r =
                    c.undo.cancel(&c.installer, &mut c.library, &mut c.settings, || stopped, &mut |m| lines.push(m));
                // the shuffle's lists go back with the looks, under the same hold of the state
                let undone = matches!(r, Ok(crate::build_undo::Undone::Done { .. }));
                (r, undone && crate::owner::owner_shuffle::cancelled(o, c))
            };
            for l in lines {
                o.diag(&l);
            }
            if lists {
                crate::owner::owner_shuffle::tell_all(o);
            }
            match r {
                Ok(u) => serde_json::to_value(u).unwrap_or(Value::Null),
                Err(e) => json!({ "ok": false, "reason": "failed", "error": e }),
            }
        }
        "cosmetics:slots" => slots(o),
        "cosmetics:worn" => worn(o).unwrap_or_else(|e| json!({ "error": e })),
        "cosmetics:heroNames" => {
            let game = o.core().game();
            let names = |g: std::path::PathBuf| crate::cosmetic_names::hero_names(&g, crate::i18n::lang().code());
            json!(game.map(names).unwrap_or_default())
        }
        "cosmetics:pedestals" => pedestals(o),
        "cosmetics:effects" => {
            let wanted: Vec<String> = a0.as_array().into_iter().flatten().map(crate::js::string).collect();
            effects(o, &wanted)
        }
        "cosmetics:pick" => {
            if let Some(stop) = o.blocked("cosmetics") {
                return stop;
            }
            let effect = arg(args, 3);
            let (slot, item) = (crate::js::string(&a0), crate::js::string(&arg(args, 1)));
            let picked = {
                let mut core = o.core();
                let c = &mut *core;
                let game = c.game();
                let schema = &mut c.schema;
                let text = move || -> Result<Vec<u8>, String> {
                    match game {
                        None => Err(t("Путь к Dota 2 не задан", &[])),
                        Some(g) => schema.vanilla(&g).map(|b| b.0.clone()),
                    }
                };
                crate::item_replacement::checked_target(text, &slot, &item, args.get(4)).and_then(|target| {
                    crate::schema_cosmetics::pick_cosmetic(
                        &mut c.library,
                        &slot,
                        &item,
                        arg(args, 2).as_str(),
                        Some(&effect),
                        &target,
                    )
                })
            };
            match picked {
                Ok(rec) => {
                    picks_on(o);
                    let _ = o.refresh_schema_in_background().recv();
                    json!({ "ok": true, "record": rec })
                }
                Err(e) => json!({ "error": e }),
            }
        }
        "cosmetics:pickSet" => {
            if let Some(stop) = o.blocked("cosmetics") {
                return stop;
            }
            let style = crate::js::to_number(&arg(args, 1));
            let picked = {
                let mut core = o.core();
                let c = &mut *core;
                match c.game() {
                    None => Err(t("Путь к Dota 2 не задан", &[])),
                    Some(g) => c.schema.vanilla(&g).and_then(|b| {
                        crate::schema_cosmetics::pick_set(
                            &mut c.library,
                            &b.0,
                            &crate::js::string(&a0),
                            if style.is_finite() { style } else { 0.0 },
                        )
                    }),
                }
            };
            match picked {
                Ok((applied, pieces)) => {
                    picks_on(o);
                    let _ = o.refresh_schema_in_background().recv();
                    json!({ "ok": true, "applied": applied, "pieces": pieces })
                }
                Err(e) => json!({ "error": e }),
            }
        }
        // a random whole set on every hero, in one go (schema_cosmetics::dress_all); a hero already
        // wearing a pick keeps it unless the window says otherwise
        "cosmetics:dressAll" => {
            if let Some(stop) = o.blocked("cosmetics") {
                return stop;
            }
            let keep_worn = arg(args, 0) != Value::Bool(false);
            let any = arg(args, 1) == Value::Bool(true);
            let seed = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos() as u64)
                .unwrap_or(1);
            let dressed = {
                let mut core = o.core();
                let c = &mut *core;
                match c.game() {
                    None => Err(t("Путь к Dota 2 не задан", &[])),
                    Some(g) => c.schema.vanilla(&g).and_then(|b| {
                        let text = &b.0;
                        c.library
                            .batch(|lib| crate::schema_cosmetics::dress_all(lib, text, keep_worn, any, seed))
                            .map_err(|e| e.to_string())
                            .and_then(|r| r)
                    }),
                }
            };
            match dressed {
                Ok(d) => {
                    picks_on(o);
                    let _ = o.refresh_schema_in_background().recv();
                    json!({ "ok": true, "heroes": d.heroes, "kept": d.kept, "arcanas": d.arcanas, "immortals": d.immortals })
                }
                Err(e) => json!({ "error": e }),
            }
        }
        // what "dress all" put on and the player left as it was, off again (schema_cosmetics::undress_all)
        "cosmetics:undressAll" => {
            if let Some(stop) = o.blocked("cosmetics") {
                return stop;
            }
            let undressed =
                o.core().library.batch(crate::schema_cosmetics::undress_all).map_err(|e| e.to_string()).and_then(|r| r);
            match undressed {
                Ok(heroes) => {
                    if heroes > 0 {
                        let _ = o.refresh_schema_in_background().recv();
                    }
                    json!({ "ok": true, "heroes": heroes })
                }
                Err(e) => json!({ "error": e }),
            }
        }
        "tools:state" => {
            let c = o.core();
            let tc = crate::toolchain::Toolchain::new(&c.user_data, None);
            let previews = crate::folder_size::folder_size(&crate::mod_preview::dir(&c.user_data));
            json!({ "tools": tc.state(), "iconCacheBytes": c.game_icons.size() + previews })
        }
        "tools:install" => install_tool(o, &tool_name(&a0)),
        "tools:remove" => {
            let c = o.core();
            let tc = crate::toolchain::Toolchain::new(&c.user_data, None);
            let _ = tc.remove(&tool_name(&a0));
            // the pictures it produced are only reachable through it
            c.game_icons.clear();
            let _ = std::fs::remove_dir_all(crate::mod_preview::dir(&c.user_data));
            json!({ "ok": true, "tools": tc.state() })
        }
        "arcana:state" => {
            let mut lines = Vec::new();
            let s = {
                let mut core = o.core();
                let c = &mut *core;
                let game = c.game();
                c.kept.arcana(&game).state(&c.library, &mut |m| lines.push(m))
            };
            for l in lines {
                o.diag(&l);
            }
            spread(Ok(s))
        }
        "arcana:install" => {
            arcana_install(o, (&a0, &arg(args, 1), &arg(args, 2)), crate::arcana_service::ArcanaService::build_plan)
        }
        "map:state" => {
            let mut lines = Vec::new();
            let s = {
                let c = o.core();
                crate::map_looks_service::MapLooks::new(c.game()).state(&c.library, &mut |m| lines.push(m))
            };
            for l in lines {
                o.diag(&l);
            }
            spread(Ok(s))
        }
        "map:install" => {
            map_install(o, (&a0, &arg(args, 1), &arg(args, 2)), |svc, args, log| svc.build_install(args, log))
        }
        _ => json!({ "error": format!("no handler for {channel}") }),
    }
}

/// arcana:install, split so the pak build runs with the core's lock let go: recolouring hundreds
/// of files out of pak01 takes seconds, and holding the lock froze every other channel. `build` is
/// the off-lock step; the channel passes `ArcanaService::build_plan`, a test a blocking stand-in.
pub(crate) fn arcana_install(
    o: &Owner,
    args: (&Value, &Value, &Value),
    build: impl FnOnce(&crate::arcana_service::InstallPlan, &mut dyn FnMut(String)) -> Result<Vec<u8>, String>,
) -> Value {
    if let Some(stop) = o.blocked("install") {
        return stop;
    }
    let mut lines = Vec::new();
    let r = (|| {
        let plan = {
            let mut core = o.core();
            let c = &mut *core;
            let game = c.game();
            c.kept.arcana(&game).prepare_install(&c.library, args)?
        };
        let vpk = build(&plan, &mut |m| lines.push(m))?;
        let mut core = o.core();
        let c = &mut *core;
        let game = c.game();
        let svc = c.kept.arcana(&game);
        let r = svc.install_built(&c.installer, &mut c.library, plan, &vpk, &mut |m| lines.push(m));
        if r.is_ok() {
            crate::owner_packs::after_deploy_master(c);
        }
        r
    })();
    for l in lines {
        o.diag(&l);
    }
    match r {
        Ok(record) => {
            // the window does not wait on the table, the bar at the bottom counts it
            drop(o.refresh_schema_in_background());
            json!({ "ok": true, "record": record })
        }
        Err(e) => json!({ "error": e }),
    }
}

/// map:install, split so reading pak01/items_game and building the pak run with the core's lock
/// let go: parsing the 50 MB item table and packing tower or tree assets held every other channel
/// behind it. `build` is the off-lock step; the channel passes `MapLooks::build_install`, a test a
/// blocking stand-in.
pub(crate) fn map_install(
    o: &Owner,
    args: (&Value, &Value, &Value),
    build: impl FnOnce(
        &crate::map_looks_service::MapLooks,
        (&Value, &Value, &Value),
        &mut dyn FnMut(String),
    ) -> Result<crate::map_looks_service::Built, String>,
) -> Value {
    if let Some(stop) = o.blocked("install") {
        return stop;
    }
    let mut lines = Vec::new();
    let r = (|| {
        let svc = crate::map_looks_service::MapLooks::new(o.core().game());
        let built = build(&svc, args, &mut |m| lines.push(m))?;
        let mut core = o.core();
        let c = &mut *core;
        let r = svc.install_built(&c.installer, &mut c.library, built, &mut |m| lines.push(m));
        if r.is_ok() {
            crate::owner_packs::after_deploy_master(c);
        }
        r
    })();
    for l in lines {
        o.diag(&l);
    }
    match r {
        Ok(record) => json!({ "ok": true, "record": record }),
        Err(e) => json!({ "error": e }),
    }
}

/// The item builder's slots, the last answer kept for its inputs, without each slot's effects:
/// those were 1.4 of the answer's 5 MB, read by the window in one go at start and after every
/// pick, and only the hero's window shows them (`effects`).
/// Every pedestal of the game, for a hero's own (hero_pedestals.rs): {options} or {error}.
pub fn pedestals(o: &Owner) -> Value {
    let read = || -> Result<Value, String> {
        let mut core = o.core();
        let c = &mut *core;
        let game = c.game().ok_or_else(|| t("Путь к Dota 2 не задан", &[]))?;
        let text = c.schema.vanilla(&game)?;
        let ix =
            crate::vpk_shared::shared_index(&game.join("dota").join("pak01_dir.vpk")).map_err(|e| e.to_string())?;
        let options = crate::hero_pedestals::pedestal_options(&text.0, ix.paths());
        Ok(json!({ "options": options }))
    };
    read().unwrap_or_else(|e| json!({ "error": e }))
}

pub fn slots(o: &Owner) -> Value {
    without_effects(whole_slots(o))
}

/// The effects each of these slots offers, by slot; a slot with none is left out.
pub fn effects(o: &Owner, wanted: &[String]) -> Value {
    let whole = whole_slots(o);
    let mut out = serde_json::Map::new();
    for slot in whole.get("slots").and_then(Value::as_array).into_iter().flatten() {
        let Some(id) = slot.get("slot").and_then(Value::as_str) else { continue };
        if !wanted.iter().any(|w| w == id) {
            continue;
        }
        if let Some(fx) = slot.get("effects") {
            out.insert(id.to_string(), fx.clone());
        }
    }
    Value::Object(out)
}

/// The answer as `slots` answers it: each slot without its effects.
fn without_effects(mut whole: Value) -> Value {
    for slot in whole.get_mut("slots").and_then(Value::as_array_mut).into_iter().flatten() {
        if let Some(o) = slot.as_object_mut() {
            o.shift_remove("effects");
        }
    }
    whole
}

/// The whole answer, effects and all. It is read off the whole item table and
/// took two seconds; under the state's lock that held every other call of the window, the
/// catalog's at start among them. Only what it reads is taken under the lock.
fn whole_slots(o: &Owner) -> Value {
    // one reading of the table at a time: the window asking while the start's warm-up reads it
    // waits for that one (most of two seconds) instead of reading it a second time beside it
    let _one = READING.lock().unwrap_or_else(|e| e.into_inner());
    let (game, lib, user_data) = {
        let c = o.core();
        (
            c.game(),
            crate::library::Library { file: c.library.file.clone(), data: c.library.data.clone(), deferred: false },
            c.user_data.clone(),
        )
    };
    let Some(game) = game else { return json!({ "slots": [], "sets": [] }) };
    let lang = crate::i18n::lang().code();
    let key = slots_key(&game, &lib, lang);
    let file = user_data.join(SLOTS_FILE);
    let keep = |text: Option<Vec<u8>>| *SLOTS.lock().unwrap_or_else(|e| e.into_inner()) = text.map(std::sync::Arc::new);
    // the answer for this table, these picks and this language, kept in memory and on disk: the
    // table took most of two seconds to read on every start of the app
    if let Some(k) = &key {
        let held = SLOTS.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if let Some(answer) = held.and_then(|text| answer_in(&text, k)) {
            return answer;
        }
        if let Ok(text) = std::fs::read(&file) {
            if let Some(answer) = answer_in(&text, k) {
                keep(Some(text));
                return answer;
            }
        }
    }
    let text = {
        let mut core = o.core();
        match core.schema.vanilla(&game) {
            Err(e) => return json!({ "slots": [], "sets": [], "error": e }),
            Ok(b) => b,
        }
    };
    let answer = crate::schema_cosmetics::cosmetic_slots(&lib, Some(&game), &text.0, lang);
    // a failure may be the disk's for a moment: asked again, it reads again
    match key.filter(|_| answer.get("error").is_none()) {
        Some(k) => {
            let mut whole = json!({ "key": k, "answer": answer });
            let text = serde_json::to_vec(&whole).unwrap_or_default();
            let _ = std::fs::write(&file, &text);
            keep(Some(text));
            whole["answer"].take()
        }
        None => {
            keep(None);
            answer
        }
    }
}

/// Where the cosmetic slots' last answer is kept, with the key it was made for.
const SLOTS_FILE: &str = "cosmetic-slots.json";

/// The kept answer when it was made for `key`.
fn answer_in(text: &[u8], key: &str) -> Option<Value> {
    let mut kept: Value = serde_json::from_slice(text).ok()?;
    (kept.get("key")?.as_str()? == key).then(|| kept.get_mut("answer").map(Value::take)).flatten()
}

/// What the file holds, as text: parsed it takes ten times the memory, and it is asked for a few times a run.
type Kept = Option<std::sync::Arc<Vec<u8>>>;
static SLOTS: std::sync::Mutex<Kept> = std::sync::Mutex::new(None);
static READING: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// What the slots' answer is made of besides the item table: the game folder and its build (the
/// game's own words and pak01 are read by it), the language, and the picks that are on.
/// What the player's heroes wear in Dota (game/worn_in_dota.rs): `[{ slot, itemId }]`.
fn worn(o: &Owner) -> Result<Value, String> {
    let (worn, text) = {
        let mut core = o.core();
        let Some(game) = core.game() else { return Ok(json!([])) };
        let worn = crate::worn_in_dota::read(&game);
        if worn.is_empty() {
            return Ok(json!([]));
        }
        (worn, core.schema.vanilla(&game)?)
    };
    let of = |r: Value| json!({ "slot": r["slot"], "itemId": r["itemId"] });
    let records = crate::worn_in_dota::records(&text.0, &worn).map_err(|e| e.to_string())?;
    Ok(records.into_iter().map(of).collect())
}

/// The bought cursor set worn in Dota, which can hide a cursor mod; null for none. It only words a hint:
/// what cannot be read is none.
pub(crate) fn worn_cursor(o: &Owner) -> Value {
    let read = || {
        let (worn, text) = {
            let mut core = o.core();
            let game = core.game()?;
            let worn = crate::worn_in_dota::read(&game);
            (worn, core.schema.vanilla(&game).ok()?)
        };
        crate::worn_in_dota::cursor_set(&text.0, &worn).ok()?
    };
    read().map_or(Value::Null, Value::String)
}

fn slots_key(game: &Path, lib: &crate::library::Library, lang: &str) -> Option<String> {
    let stamp = crate::pak_stamp::game_schema_stamp(game).ok()?;
    let picks: Vec<&Value> =
        lib.list().iter().filter(|r| r.get("categoryId").and_then(Value::as_str) == Some("cosmetic")).collect();
    Some(format!("{SLOTS_SHAPE}|{}|{stamp}|{lang}|{}", game.display(), serde_json::to_string(&picks).ok()?))
}

/// The shape of the answer the app makes: raised when a new version answers differently for the
/// same table, so the answer kept on disk by the version before is made again (2: heroes with
/// only stock items, Largo; 3: the form of the hero a slot dresses, Tiny; 4: Roshan, the Ancient,
/// map effects and emblems; 5: the styles of the looks of the world;
/// 6: what changes the hero's pictures).
const SLOTS_SHAPE: u32 = 6;

#[cfg(test)]
mod slots_kept {
    use super::slots_key;
    use crate::library::Library;
    use serde_json::{json, Value};

    fn lib(installed: Value) -> Library {
        let Value::Object(data) = json!({ "installed": installed, "presets": [] }) else { unreachable!() };
        Library { file: std::path::PathBuf::from("manifest.json"), data, deferred: false }
    }

    #[test]
    fn a_kept_answer_is_for_the_same_picks_language_and_game_build() {
        let game = std::env::temp_dir().join(format!("mm-slots-key-{}", std::process::id()));
        std::fs::create_dir_all(game.join("dota")).unwrap();
        std::fs::write(game.join("dota").join("pak01_dir.vpk"), b"pak").unwrap();
        let pick = |on: bool| json!({ "id": "a", "categoryId": "cosmetic", "slot": "item:axe:head", "itemId": "1", "enabled": on });
        let other = |on: bool| json!({ "id": "b", "categoryId": "imported", "name": "x", "enabled": on });
        let key = |installed: Value, lang: &str| slots_key(&game, &lib(installed), lang).unwrap();
        let base = key(json!([pick(true), other(true)]), "ru");
        assert_eq!(base, key(json!([pick(true), other(true)]), "ru"));
        // a mod that is not a pick does not show in the slots
        assert_eq!(base, key(json!([pick(true), other(false)]), "ru"));
        assert_ne!(base, key(json!([pick(false), other(true)]), "ru"));
        assert_ne!(base, key(json!([pick(true), other(true)]), "en"));
        // the game updated: pak01 is another size
        std::fs::write(game.join("dota").join("pak01_dir.vpk"), b"pak, patched").unwrap();
        assert_ne!(base, key(json!([pick(true), other(true)]), "ru"));
        std::fs::remove_dir_all(&game).unwrap();
    }
}

/// The pak of the picks on again, for an item the player has just put on a hero.
pub(crate) fn picks_on(o: &Owner) {
    let done = {
        let mut c = o.core();
        let Core { installer, library, .. } = &mut *c;
        crate::item_files_service::ItemFilesPak::turn_on(installer, library)
    };
    if let Err(e) = done {
        o.diag(&format!("item files: the pak stayed off: {e}"));
    }
}

#[cfg(test)]
mod slots_tests {
    use super::*;

    #[test]
    fn the_slots_answer_leaves_the_effects_out_and_keeps_everything_else() {
        let whole = json!({
            "slots": [
                { "slot": "item:axe:head", "options": [{ "id": "1" }], "effects": [{ "id": "fire", "name": "Fire" }] },
                { "slot": "item:axe:weapon", "options": [] },
            ],
            "sets": [{ "id": "9" }],
            "heroAttrs": { "axe": "str" },
        });
        let slim = without_effects(whole.clone());
        assert_eq!(slim["slots"][0], json!({ "slot": "item:axe:head", "options": [{ "id": "1" }] }));
        assert_eq!(slim["slots"][1], whole["slots"][1]);
        assert_eq!(slim["sets"], whole["sets"]);
        assert_eq!(slim["heroAttrs"], whole["heroAttrs"]);
    }
}

#[cfg(test)]
#[path = "owner_game_tests.rs"]
mod install_tests;
