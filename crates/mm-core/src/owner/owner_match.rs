//! Match mode: the item builder's looks left out of the game while it is on, so every other player
//! keeps the cosmetics they chose (schema/match_hold.rs). The switch is in the status bar
//! (renderer/shell/MatchPill.tsx).
//!
//! Dota holds its paks open while it runs, and a pak written under it is worse than a wrong look,
//! so the rebuild never happens then. With Dota closed the switch builds at once; with it open the
//! switch is kept and the build waits for Dota to close (`on_running`), or for the next Play or
//! start of the app, which build whatever is pending the way they always have (`schemaPending`).

use serde_json::{json, Map, Value};

use crate::owner::{arg, Owner, R};

pub const CHANNELS: &[&str] = &["match:state", "match:setEnabled"];

pub fn handle(o: &Owner, channel: &str, args: &[Value]) -> Option<R> {
    CHANNELS.contains(&channel).then(|| {
        Ok(match channel {
            "match:setEnabled" => set_enabled(o, crate::js::truthy(&arg(args, 0))),
            _ => state(o),
        })
    })
}

/// What the owner keeps between the switch and Dota closing.
#[derive(Debug, Default)]
pub struct MatchWatch {
    /// a build that waits for Dota to close: the pak is open in the game until then
    owed: bool,
}

/// What the pill and the dialog draw from: the switch, whether its build is still to come, and
/// whether the player has turned it on before (the dialog that explains it opens only until then).
fn state_of(on: bool, owed: bool, seen: bool) -> Value {
    json!({ "on": on, "pending": owed, "seen": seen })
}

fn state(o: &Owner) -> Value {
    let c = o.core();
    let seen = c.settings.get("matchNoticeSeen").is_some_and(crate::js::truthy);
    state_of(crate::match_hold::on(&c.settings), c.match_watch.owed, seen)
}

fn tell(o: &Owner) -> Value {
    let s = state(o);
    o.shell.event("match:changed", vec![s.clone()]);
    s
}

/// `{ ok: true, ...state }`, or `{ error }`.
fn answer(r: Result<Value, String>) -> Value {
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

/// The looks built again for what match mode now holds back: at once with Dota closed, and when it
/// closes otherwise. `schemaPending` also has the next Play and the next start build it, should the
/// app close first.
fn rebuild(o: &Owner) {
    if (o.opts.dota_running)() {
        let mut c = o.core();
        c.match_watch.owed = true;
        let _ = c.settings.set("schemaPending", json!(true));
        drop(c);
        o.diag("match mode: the looks are built again once Dota closes");
    } else {
        o.core().match_watch.owed = false;
        drop(o.refresh_schema_in_background());
    }
}

fn set_enabled(o: &Owner, on: bool) -> Value {
    {
        let mut c = o.core();
        let _ = c.settings.set("matchMode", json!(on));
        // the dialog that explains it has done its work once the player has turned it on
        if on {
            let _ = c.settings.set("matchNoticeSeen", json!(true));
        }
    }
    o.diag(&format!("match mode: {}", if on { "on" } else { "off" }));
    rebuild(o);
    answer(Ok(tell(o)))
}

/// Dota opened or closed, as the game watch saw it (owner_watch.rs): when it closes, the build the
/// switch was waiting for is made.
pub fn on_running(o: &Owner, open: bool) {
    if open {
        return;
    }
    let owed = std::mem::take(&mut o.core().match_watch.owed);
    if owed {
        drop(o.refresh_schema_in_background());
        tell(o);
    }
}

#[cfg(test)]
#[path = "owner_match_tests.rs"]
mod tests;
