//! The items inside an installed pack, each with a switch: `mods:parts` reads them, `mods:setParts`
//! writes the pack again without the ones switched off (install/mod_parts.rs).

use std::collections::HashSet;

use serde_json::{json, Value};

use crate::i18n::t;
use crate::owner::{arg, Core, Owner, R};

pub const CHANNELS: &[&str] = &["mods:parts", "mods:setParts"];

pub fn handle(o: &Owner, channel: &str, args: &[Value]) -> Option<R> {
    CHANNELS.contains(&channel).then(|| {
        Ok(match channel {
            "mods:parts" => parts(o, &arg(args, 0)),
            _ => set_parts(o, &arg(args, 0), &arg(args, 1)),
        })
    })
}

fn answer(r: Result<Vec<crate::mod_parts::Part>, String>) -> Value {
    match r {
        Ok(parts) => json!({ "ok": true, "parts": parts }),
        Err(e) => json!({ "error": e }),
    }
}

fn parts(o: &Owner, id: &Value) -> Value {
    let c = o.core();
    let Some(rec) = c.library.find(id).cloned() else { return json!({ "error": t("Мод не найден", &[]) }) };
    c.installer.sweep_parts_stash(&c.library);
    answer(c.installer.mod_parts(&rec))
}

fn set_parts(o: &Owner, id: &Value, off: &Value) -> Value {
    if let Some(stop) = o.blocked("toggle") {
        return stop;
    }
    let off: HashSet<String> =
        off.as_array().map(|a| a.iter().filter_map(Value::as_str).map(String::from).collect()).unwrap_or_default();
    let mut c = o.core();
    let Some(rec) = c.library.find(id).cloned() else { return json!({ "error": t("Мод не найден", &[]) }) };
    let Core { installer, library, .. } = &mut *c;
    answer(installer.set_mod_parts(library, &rec, &off))
}
