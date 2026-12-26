//! Walking `mods.json`, whichever shape a category arrived in.
//!
//! Most categories are arrays of mods and five are `{ groups: [ { id, name, mods: [...] } ] }`.
//! Walking recursively by looking for objects that carry a string `file` field survives both
//! shapes and any future nesting without skipping mods.

use serde_json::{Map, Value};

/// Every mod in `mods_data`, with the category id it belongs to, skipping any category in `skip`.
pub fn iter_mods<'a>(
    mods_data: &'a Value,
    skip: &[&str],
) -> Vec<(&'a str, &'a Map<String, Value>)> {
    let Some(obj) = mods_data.as_object() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (category_id, data) in obj {
        if skip.contains(&category_id.as_str()) {
            continue;
        }
        let mut found = Vec::new();
        mods_under(data, &mut found);
        for m in found {
            out.push((category_id.as_str(), m));
        }
    }
    out
}

/// All mods inside one category value, whichever shape it arrived in.
pub fn mods_under<'a>(node: &'a Value, out: &mut Vec<&'a Map<String, Value>>) {
    match node {
        Value::Array(arr) => {
            for item in arr {
                mods_under(item, out);
            }
        }
        Value::Object(map) => {
            // A mod is an object that says which file it ships as; anything else is scaffolding.
            if map.get("file").is_some_and(Value::is_string) {
                out.push(map);
                return;
            }
            for value in map.values() {
                mods_under(value, out);
            }
        }
        _ => {}
    }
}
