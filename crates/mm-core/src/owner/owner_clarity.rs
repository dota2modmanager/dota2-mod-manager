//! The Clarity profile's channels (presets/clarity.rs decides, this does). Every change goes
//! through the channel the window would have called for it, mods:install, mods:setEnabled,
//! mods:remove and decor:install, so the slots, the shared pack, the master switch, the item table
//! and each write's transaction are theirs and not done twice.

use serde_json::{json, Value};

use crate::clarity::{Back, DecorChange, Have, Note, GROUPS, MODS};
use crate::i18n::t;
use crate::owner::{Owner, R};
use crate::preset_plan::CatalogIndex;

pub const CHANNELS: &[&str] = &["clarity:state", "clarity:apply", "clarity:revert"];

pub fn handle(o: &Owner, channel: &str, args: &[Value]) -> Option<R> {
    let _ = args;
    CHANNELS.contains(&channel).then(|| {
        Ok(match channel {
            "clarity:state" => state(o),
            "clarity:apply" => apply(o),
            _ => revert(o),
        })
    })
}

/// Another channel's answer, its `{ error }` as an error.
fn call(o: &Owner, channel: &str, args: &[Value]) -> Result<Value, String> {
    let v = o.invoke(channel, args).unwrap_or_else(|| Err(format!("no handler for {channel}")))?;
    match v.get("error").and_then(Value::as_str) {
        Some(e) => Err(e.to_string()),
        None => Ok(v),
    }
}

fn have_of(o: &Owner, category: &str, name: &str) -> Have {
    let c = o.core();
    let (cat, n) = (json!(category), json!(name));
    let rec = c.library.find_by_key(&cat, &n, None);
    crate::clarity::have(rec, crate::owner_packs::packed(&c.library, &cat, &n, None).is_some())
}

/// What the card draws: each mod as My mods has it, Optimization, what the note says the profile
/// did, and the player's video settings for the hints beside it.
fn state(o: &Owner) -> Value {
    let c = o.core();
    let note = Note::read(&c.user_data);
    let lib = c.library.list();
    let ours = |id: &str| note.as_ref().is_some_and(|n| n.installed.iter().chain(&n.switched_on).any(|x| x == id));
    let mods: Vec<Value> = MODS
        .iter()
        .map(|(cat, name)| {
            let (cv, nv) = (json!(cat), json!(name));
            let rec = c.library.find_by_key(&cv, &nv, None);
            let have = crate::clarity::have(rec, crate::owner_packs::packed(&c.library, &cv, &nv, None).is_some());
            let mine = rec.and_then(|r| r.get("id")).and_then(Value::as_str).is_some_and(ours);
            json!({
                "categoryId": cat, "name": name, "have": have.word(), "ours": mine,
                "takenBy": crate::clarity::taken_by(lib, cat, name),
            })
        })
        .collect();
    let decor = crate::clarity::decor_record(lib);
    let full = decor.as_ref().is_some_and(|(_, g, on)| *on && GROUPS.iter().all(|x| g.iter().any(|y| y == x)));
    let video = crate::video_settings::video_settings(c.game().as_deref()).map_or(Value::Null, Value::Object);
    json!({
        "applied": note.as_ref().map(|n| json!({ "at": crate::js::json_number(n.at) })),
        "mods": mods,
        "decor": {
            "groups": decor.as_ref().map(|(_, g, _)| g.clone()),
            "enabled": decor.as_ref().is_some_and(|(_, _, on)| *on),
            "full": full,
            "ours": note.as_ref().is_some_and(|n| n.decor.is_some()),
        },
        "groups": GROUPS,
        "video": video,
    })
}

/// The catalog by its install keys; read before any lock is taken, as presets do.
fn catalog_index(o: &Owner) -> CatalogIndex {
    let (catalog, net) = {
        let c = o.core();
        (c.catalog.clone(), c.net.clone())
    };
    CatalogIndex::new(catalog.load(&net, false).ok().as_ref())
}

fn apply(o: &Owner) -> Value {
    if let Some(stop) = o.blocked("install") {
        return stop;
    }
    let ud = o.core().user_data.clone();
    let mut note = Note::read(&ud).unwrap_or_default();
    let (mut errors, mut kept) = (Vec::<String>::new(), Vec::<Value>::new());
    let mut index: Option<CatalogIndex> = None;
    for (cat, name) in MODS {
        let have = have_of(o, cat, name);
        if matches!(have, Have::On | Have::Packed) {
            continue;
        }
        // the player's own shader stays: two on at once and only the lower slot shows
        if let Some(other) = crate::clarity::taken_by(o.core().library.list(), cat, name) {
            kept.push(json!({ "name": name, "by": other }));
            continue;
        }
        let done = match have {
            Have::Off(id) => call(o, "mods:setEnabled", &[json!(id), json!(true)]).map(|_| note.switched_on.push(id)),
            _ => {
                let index = index.get_or_insert_with(|| catalog_index(o));
                match index.lookup(Some(&json!(cat)), Some(&json!(name)), None) {
                    None => Err(t("Мода «{0}» нет в каталоге", &[json!(name)])),
                    Some(payload) => call(o, "mods:install", std::slice::from_ref(payload)).map(|v| {
                        if let Some(id) = v.get("record").and_then(|r| r.get("id")).and_then(Value::as_str) {
                            note.installed.push(id.to_string());
                        }
                    }),
                }
            }
        };
        if let Err(e) = done {
            errors.push(format!("{name}: {e}"));
        }
        // written after each step: a step that fails later must not lose what the ones before did
        if let Err(e) = note.write(&ud) {
            errors.push(e);
        }
    }
    let now = crate::clarity::decor_record(o.core().library.list());
    let target = crate::clarity::decor_target(now.as_ref().map(|(_, g, on)| (g.as_slice(), *on)));
    if let Some(groups) = target {
        match call(o, "decor:install", &[json!(groups)]) {
            Ok(_) => {
                let before = match note.decor.take() {
                    Some(d) => d.before,
                    None => now.map(|(_, g, on)| (g, on)),
                };
                // the groups as the record keeps them: map_decor.rs expands the old names and drops
                // the dark look, and going back compares with the record, not with what was asked
                let after = crate::clarity::decor_record(o.core().library.list()).map_or(groups, |(_, g, _)| g);
                note.decor = Some(DecorChange { before, after });
            }
            Err(e) => errors.push(format!("{}: {e}", t("Оптимизация", &[]))),
        }
    }
    if !note.is_empty() {
        note.at = crate::library::now();
    }
    if let Err(e) = note.write(&ud) {
        errors.push(e);
    }
    o.diag(&format!(
        "clarity: on, {} installed, {} switched on, decor {}, {} error(s)",
        note.installed.len(),
        note.switched_on.len(),
        note.decor.is_some(),
        errors.len()
    ));
    json!({ "ok": errors.is_empty(), "errors": errors, "kept": kept, "state": state(o) })
}

fn revert(o: &Owner) -> Value {
    if let Some(stop) = o.blocked("install") {
        return stop;
    }
    let ud = o.core().user_data.clone();
    let Some(mut note) = Note::read(&ud) else {
        return json!({ "error": t("Профиль не применён: возвращать нечего", &[]) });
    };
    let (steps, mut left) = crate::clarity::going_back(&note, o.core().library.list());
    // a later install may have folded a mod the profile put on into the shared pack: it is still
    // in the game, the note's id is gone, and only My mods can take it out of the pack now
    let lost = {
        let c = o.core();
        let lib = c.library.list();
        let gone = note.installed.iter().any(|i| !lib.iter().any(|r| r.get("id").and_then(Value::as_str) == Some(i)));
        gone && MODS
            .iter()
            .any(|(cat, name)| crate::owner_packs::packed(&c.library, &json!(cat), &json!(name), None).is_some())
    };
    if lost {
        left.push("pack".into());
    }
    let mut errors = Vec::<String>::new();
    for step in steps {
        let r = match &step {
            Back::Remove(id) | Back::DecorRemove(id) => call(o, "mods:remove", &[json!(id)]).map(|_| ()),
            Back::SwitchOff(id) => call(o, "mods:setEnabled", &[json!(id), json!(false)]).map(|_| ()),
            Back::Decor { groups, enabled } => call(o, "decor:install", &[json!(groups)]).and_then(|_| {
                let id = crate::clarity::decor_record(o.core().library.list()).map(|(id, _, _)| id);
                match (enabled, id) {
                    (false, Some(id)) => call(o, "mods:setEnabled", &[json!(id), json!(false)]).map(|_| ()),
                    _ => Ok(()),
                }
            }),
        };
        match r {
            // done: out of the note, so a retry after a failure does only what is left
            Ok(()) => match step {
                Back::Remove(id) => note.installed.retain(|x| *x != id),
                Back::SwitchOff(id) => note.switched_on.retain(|x| *x != id),
                Back::Decor { .. } | Back::DecorRemove(_) => note.decor = None,
            },
            Err(e) => errors.push(e),
        }
    }
    // what the player removed or switched off themselves needs nothing more from the note
    if errors.is_empty() {
        note = Note::default();
    }
    if let Err(e) = note.write(&ud) {
        errors.push(e);
    }
    o.diag(&format!("clarity: off, {} error(s), {} left as the player set it", errors.len(), left.len()));
    json!({ "ok": errors.is_empty(), "errors": errors, "left": left, "state": state(o) })
}
