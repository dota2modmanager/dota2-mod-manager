//! What the end-to-end run does in each window of the app, as the lists the app's own hands go
//! through (`gpui/app/src/hands_steps.rs`): every click is the mouse's, on what is drawn. The
//! names after `what` are the ones the window gives its elements; `e2e/tests.rs` holds the two
//! sides to each other. A row of a list is there only while it is in sight, so it is `seek`ed:
//! with the wheel, when the screen is too small for it.

use serde_json::{json, Value};

use super::sandbox::{MOD_CATEGORY_ID, MOD_FILE, MOD_HERO, MOD_NAME};

pub fn mod_key() -> String {
    format!("{MOD_CATEGORY_ID}|{MOD_NAME}")
}

fn row(part: &str) -> String {
    format!("{part}:{MOD_NAME}")
}

/// The first launch, with the catalog open on heroes.
pub fn install_steps() -> Value {
    let key = mod_key();
    json!([
        { "do": "wait", "what": format!("hero:{MOD_HERO}"), "ms": 60000, "name": "its hero is on the heroes grid" },
        { "do": "gone", "what": "dialog*", "ms": 0, "name": "no dialog stands in front of the catalog" },
        { "do": "click", "what": format!("hero:{MOD_HERO}"), "name": "the hero is clicked" },
        { "do": "wait", "what": format!("card:{key}"), "ms": 20000, "name": "the fixture mod is in the catalog" },
        { "do": "click", "what": format!("card:{key}"), "name": "its card is clicked" },
        { "do": "wait", "what": "mod-install", "name": "its card opens with an Install button" },
        { "do": "click", "what": "mod-install", "name": "Install is pressed" },
        { "do": "wait", "what": "mod-remove", "ms": 90000, "name": "Install finishes and the card shows the installed state" },
        { "do": "picture" },
        { "do": "click", "what": "mod-close", "name": "the mod's window is closed" },
        { "do": "gone", "what": "mod-window", "name": "and is gone" },
        { "do": "click", "what": "t-library", "name": "My mods is opened" },
        { "do": "wait", "what": row("row"), "seek": true, "on": true, "ms": 15000, "name": "My mods lists it, switched on" },
        { "do": "set", "what": row("row-switch"), "seek": true, "on": false, "ms": 30000, "name": "switching it off takes effect" },
    ])
}

/// The second launch, with My mods open.
pub fn remove_steps() -> Value {
    json!([
        { "do": "wait", "what": row("row"), "seek": true, "on": false, "ms": 60000, "name": "after a restart My mods still lists it, switched off" },
        // The fixture's preview cannot be drawn, so the row's picture fails, and it has to fail into
        // the row's own small box. Issue #243: a failed picture took the whole row, and the name was left
        // a column a word wide.
        { "do": "wait", "what": row("row-picture"), "seek": true, "on": false, "minWidth": 1, "maxWidth": 100, "soft": true, "name": "a picture that does not load keeps to its box" },
        { "do": "wait", "what": row("row-name"), "seek": true, "minWidth": 200, "soft": true, "name": "and leaves the name its room" },
        { "do": "gone", "what": "dialog*", "ms": 0, "name": "no dialog stands in front of My mods" },
        { "do": "set", "what": row("row-switch"), "seek": true, "on": true, "ms": 30000, "name": "switching it back on takes effect" },
        { "do": "click", "what": row("row-remove"), "seek": true, "name": "Remove is pressed" },
        { "do": "wait", "what": "dialog", "text": MOD_NAME, "ms": 5000, "name": "Remove asks for confirmation, naming the mod" },
        // the run's check of itself: were a click under a dialog let through here, it would be anywhere
        { "do": "covered", "what": row("row-switch"), "name": "the question stands between the pointer and the row" },
        { "do": "picture" },
        { "do": "click", "what": "dialog-yes", "name": "the removal is confirmed" },
        { "do": "gone", "what": row("row"), "ms": 30000, "name": "confirming removes it from My mods" },
        { "do": "version", "name": "the app says its version" },
    ])
}

/// Gives the app the fixture mod, and optionally a favourite, by its channels rather than its
/// screens: the app may be the release before this one, whose screens may differ.
pub fn seeding_steps(off: bool, favorite: bool) -> Value {
    let key = mod_key();
    let mut steps = vec![
        json!({ "do": "wait", "what": format!("hero:{MOD_HERO}"), "ms": 60000, "name": "the catalog is in" }),
        json!({
            "do": "call",
            "channel": "mods:install",
            "args": [{ "categoryId": MOD_CATEGORY_ID, "name": MOD_NAME, "styleLabel": Value::Null, "fileRef": MOD_FILE }],
            "name": "the app installs the fixture mod through its own channels"
        }),
    ];
    if off {
        steps.push(json!({
            "do": "call",
            "channel": "mods:setEnabled",
            "args": [{ "$from": "/record/id" }, false],
            "name": "and switches it off"
        }));
    }
    if favorite {
        steps.push(json!({
            "do": "call",
            "channel": "settings:set",
            "args": ["favorites", [key]],
            "name": "a favourite is saved"
        }));
    }
    steps.push(json!({ "do": "version", "name": "the app says its version" }));
    Value::Array(steps)
}

/// What a start after an update brings up.
pub fn ordinary_window_steps() -> Value {
    json!([
        { "do": "wait", "what": "t-library", "ms": 60000, "name": "an update gets the ordinary window" },
        { "do": "gone", "what": "uninstall*", "ms": 0, "name": "and not the removal one" },
    ])
}

/* The removal window, only looked at. It opened once where it should not have, in the middle of an
update, with the destructive boxes ticked, for everybody who updated to 2.6.1; what made that
frightening rather than merely wrong was the ticks. */
pub fn removal_window_steps() -> Value {
    json!([
        { "do": "wait", "what": "optData", "ms": 60000, "name": "the removal window is up, with its questions" },
        { "do": "check", "what": "optMods", "on": false, "soft": true, "name": "deleting the mods is not ticked for the person" },
        { "do": "check", "what": "optData", "on": false, "soft": true, "name": "deleting the app data is not ticked for the person" },
        { "do": "check", "what": "optRevert", "on": true, "optional": true, "soft": true, "name": "putting the game back is ticked, because nothing else can do it later" },
        // counted by the core from the real folder: a window that draws and is told nothing shows here
        { "do": "check", "what": "optData", "digit": true, "soft": true, "name": "it says how much it is talking about" },
        { "do": "picture" },
    ])
}

/// The removal window answered as a person would; its last click ends the app with the answer.
pub fn answering_steps(mods: bool, data: bool, revert: bool, cancel: bool) -> Value {
    let mut steps = vec![json!({
        "do": "wait", "what": "optData", "ms": 60000, "name": "the removal window is up"
    })];
    if mods {
        steps.push(json!({
            "do": "check", "what": "optMods", "text": "1", "name": "it counts the one mod"
        }));
    }
    steps.push(json!({
        "do": "set", "what": "optMods", "on": mods,
        "name": format!("delete the mods: {}", if mods { "yes" } else { "no" })
    }));
    steps.push(json!({
        "do": "set", "what": "optData", "on": data,
        "name": format!("delete the app data: {}", if data { "yes" } else { "no" })
    }));
    steps.push(json!({
        "do": "set", "what": "optRevert", "on": revert, "optional": true,
        "name": format!("put the game back: {}", if revert { "yes" } else { "no" })
    }));
    steps.push(json!({
        "do": "click",
        "what": if cancel { "uninstallNo" } else { "uninstallYes" },
        "name": if cancel { "Cancel is pressed" } else { "Remove is pressed" }
    }));
    Value::Array(steps)
}

/// The same seeding for a release that is still Electron, as a script for its window (`MM_EVAL`).
pub fn electron_seeding() -> String {
    let install = json!({
        "categoryId": MOD_CATEGORY_ID,
        "name": MOD_NAME,
        "styleLabel": Value::Null,
        "fileRef": MOD_FILE
    });
    let key = serde_json::to_string(&mod_key()).unwrap_or_default();
    format!(
        "\n  const out = {{ steps: [] }};\n  const step = (name, ok, detail) => {{ out.steps.push({{ name, ok: Boolean(ok), detail: ok ? '' : String(detail || '') }}); return Boolean(ok); }};\n  await new Promise((r) => setTimeout(r, 1000));\n  const r = await window.api.mods.install({install});\n  if (!step('the app installs the fixture mod through its own channels', r && r.ok && r.record, JSON.stringify(r).slice(0, 300))) return out;\n  const s = await window.api.mods.setEnabled(r.record.id, false);\n  step('and switches it off', s && s.ok, JSON.stringify(s).slice(0, 300));\n  const saved = await window.api.settings.set('favorites', [{key}]);\n  step('a favourite is saved', (saved && saved.favorites || []).includes({key}), JSON.stringify(saved && saved.favorites));\n  out.version = await window.api.update.version();\n  return out;\n"
    )
}
