//! Particles a model brings by itself, with no item table to create them.
//! A model's key values can list particles (`particle_cfg_list`): each row names a system and the
//! control point configuration to start it with, "preview" the one pointed at the model's
//! attachments. The key values are KV3 text in the model's DATA block, and a system named there
//! must also be in the file's reference list or the game does not load it.

use std::sync::OnceLock;

use regex::Regex;

use crate::kv3::{self, Node, Value};

/// JavaScript's \s.
const WS: &str = r"[\t\n\x0B\x0C\r \u{A0}\u{1680}\u{2000}-\u{200A}\u{2028}\u{2029}\u{202F}\u{205F}\u{3000}\u{FEFF}]";

fn list_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(&format!(r"(^|{WS}|[{{,])particle_cfg_list{WS}*={WS}*\[(?s:.)*?\n?{WS}*\]{WS}*,?")).unwrap()
    })
}

/// The key values' list of these systems, as the game's own models write it.
fn list_text(paths: &[&str]) -> String {
    let rows: String = paths
        .iter()
        .map(|p| format!("\t\t{{\n\t\t\tname = resource:\"{p}\"\n\t\t\tconfig = \"preview\"\n\t\t}},\n"))
        .collect();
    format!("particle_cfg_list = \n\t[\n{rows}\t]")
}

/// `text` with its particle list replaced by these systems; a text of the KV3 kind stays one.
pub fn key_values_with_particles(text: &str, paths: &[&str]) -> String {
    let list = list_text(paths);
    if let Some(c) = list_re().captures(text) {
        let (m, before) = (c.get(0).unwrap(), c.get(1).map_or("", |b| b.as_str()));
        return format!("{}{before}{list}{}", &text[..m.start()], &text[m.end()..]);
    }
    match text.rfind('}') {
        None => format!(
            "<!-- kv3 encoding:text:version{{e21c7f3c-8a33-41c5-9977-a76d3a32aa0d}} format:generic:version{{7412167c-06e9-4698-aff2-e63eb59037e7}} -->\n{{\n\t{list}\n}}\n"
        ),
        Some(open) => format!("{}\t{list}\n{}", &text[..open], &text[open..]),
    }
}

/// An ambient system a model's key values list.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Listed {
    pub path: String,
    pub config: String,
}

/// The authored ambient list, read out of the model's KV3 text.
pub fn key_value_particles(text: &str) -> Vec<Listed> {
    static ROW: OnceLock<Regex> = OnceLock::new();
    static NAME: OnceLock<Regex> = OnceLock::new();
    static CONFIG: OnceLock<Regex> = OnceLock::new();
    let row = ROW.get_or_init(|| Regex::new(r"\{([^{}]*)\}").unwrap());
    let name = NAME.get_or_init(|| {
        Regex::new(&format!(
            r#"(?i)(?-u:\b)name{WS}*={WS}*(?:resource{WS}*:{WS}*)?"([^"\r\n]+\.vpcf)""#
        ))
        .unwrap()
    });
    let config = CONFIG.get_or_init(|| Regex::new(&format!(r#"(?i)(?-u:\b)config{WS}*={WS}*"([^"]*)""#)).unwrap());
    let list = list_re().find(text).map_or("", |m| m.as_str());
    row.captures_iter(list)
        .filter_map(|c| {
            let r = c.get(1).map_or("", |m| m.as_str());
            let path = name.captures(r)?.get(1)?.as_str().to_lowercase();
            let config = config.captures(r).and_then(|c| c.get(1)).map_or("", |m| m.as_str()).to_string();
            Some(Listed { path, config })
        })
        .collect()
}

/// A system a model hangs on a place of its own (`particles_list`): which place, as the item table
/// names one for `bind_item_particle`.
#[derive(Debug, Clone, PartialEq)]
pub struct Hung {
    pub path: String,
    pub place: serde_json::Value,
}

/// The second list of the key values: each row a system and the attachment it follows.
pub fn key_value_hung(text: &str) -> Vec<Hung> {
    static LIST: OnceLock<Regex> = OnceLock::new();
    static ROW: OnceLock<Regex> = OnceLock::new();
    static FIELD: OnceLock<Regex> = OnceLock::new();
    let list = LIST.get_or_init(|| Regex::new(r"(?-u:\b)particles_list\s*=\s*\[").unwrap());
    // a row has a list of its own in it, its offset, so the whole ends at the bracket of its depth
    let row = ROW.get_or_init(|| Regex::new(r"\{([^{}]*)\}|[\[\]]").unwrap());
    let field = FIELD.get_or_init(|| Regex::new(r#"(\w+)\s*=\s*(?:resource\s*:\s*)?"([^"]*)""#).unwrap());
    let Some(m) = list.find(text) else { return Vec::new() };
    let rows = row.captures_iter(&text[m.end()..]).take_while(|c| &c[0] != "]").filter_map(|c| c.get(1));
    rows.filter_map(|r| {
        let of = |name: &str| field.captures_iter(r.as_str()).find(|c| &c[1] == name).map(|c| c[2].to_string());
        let path = of("name").filter(|p| p.ends_with(".vpcf"))?.to_lowercase();
        let (kind, at) = (of("attachment_type").unwrap_or_default(), of("attachment_point").unwrap_or_default());
        // a point without a name is the model's own place
        let kind = if at.is_empty() { "absorigin_follow".into() } else { kind };
        Some(Hung { path, place: serde_json::json!({ "attachType": kind, "attachment": at }) })
    })
    .collect()
}

/// The systems a compiled model hangs on its attachments.
pub fn model_hung_particles(model: Option<&[u8]>) -> Vec<Hung> {
    let kv = model.and_then(|m| crate::resource::data_block(m).ok()).and_then(|d| kv3::read(d).ok());
    kv.as_ref().and_then(|kv| key_value_text(&kv.root)).map(key_value_hung).unwrap_or_default()
}

fn key_value_text(root: &Node) -> Option<&str> {
    root.get("m_modelInfo")?.get("m_keyValueText")?.as_str()
}

/// The ambient systems authored on a compiled model.
pub fn model_particle_entries(model: Option<&[u8]>) -> Vec<Listed> {
    let Some(model) = model else { return Vec::new() };
    let Ok(kv) = crate::ntro::read_data(model) else { return Vec::new() };
    key_value_text(&kv.root).map(key_value_particles).unwrap_or_default()
}

/// `model` with these particle systems of its own (`.vpcf` paths; the ones listed before are
/// replaced), or None for a model whose block this cannot change.
pub fn with_particles(model: &[u8], paths: &[&str]) -> Option<Vec<u8>> {
    with_text(model, paths, key_values_with_particles)
}

/// `text` with these systems after the ones its list has already (a hero's body keeps its own
/// ambients); a system it lists already is not listed twice.
pub fn key_values_with_more_particles(text: &str, paths: &[&str]) -> String {
    let had: Vec<String> = key_value_particles(text).into_iter().map(|l| l.path).collect();
    let new: Vec<&str> = paths.iter().copied().filter(|p| !had.contains(&p.to_lowercase())).collect();
    let Some(m) = list_re().find(text) else { return key_values_with_particles(text, &new) };
    if new.is_empty() {
        return text.to_string();
    }
    let Some(close) = m.as_str().rfind(']').map(|i| m.start() + i) else { return text.to_string() };
    let rows: String = new
        .iter()
        .map(|p| format!("\t\t{{\n\t\t\tname = resource:\"{p}\"\n\t\t\tconfig = \"preview\"\n\t\t}},\n"))
        .collect();
    // a last row the list wrote without a comma gets one, or the next row would not be read
    let before = text[..close].trim_end();
    let comma = if before.ends_with('}') { "," } else { "" };
    format!("{before}{comma}\n{rows}\t{}", &text[close..])
}

/// `model` with these systems added to the ones it lists (with_particles keeps none), or None for a
/// model whose block this cannot change.
pub fn with_more_particles(model: &[u8], paths: &[&str]) -> Option<Vec<u8>> {
    with_text(model, paths, key_values_with_more_particles)
}

/// `text` without the rows of its particle list that name one of `drop` (lowercased `.vpcf`
/// paths); every other row is left as it was written.
pub fn key_values_without_particles(text: &str, drop: &[&str]) -> String {
    static ROW: OnceLock<Regex> = OnceLock::new();
    let row = ROW.get_or_init(|| Regex::new(&format!(r"\{{[^{{}}]*\}}{WS}*,?")).unwrap());
    let Some(m) = list_re().find(text) else { return text.to_string() };
    let list = row.replace_all(m.as_str(), |c: &regex::Captures<'_>| {
        let r = c.get(0).map_or("", |x| x.as_str());
        let named = key_value_particles(&format!("particle_cfg_list = [ {} ]", r.trim_end_matches(',')));
        if named.iter().any(|l| drop.contains(&l.path.as_str())) {
            String::new()
        } else {
            r.to_string()
        }
    });
    format!("{}{}{}", &text[..m.start()], list, &text[m.end()..])
}

/// `model` without these particle systems in its list, or None when it lists none of them.
pub fn without_particles(model: &[u8], drop: &[&str]) -> Option<Vec<u8>> {
    let listed = model_particle_entries(Some(model));
    if !listed.iter().any(|l| drop.contains(&l.path.as_str())) {
        return None;
    }
    let mut kv = kv3::read(crate::resource::data_block(model).ok()?).ok()?;
    let node = kv.root.get_mut("m_modelInfo")?.get_mut("m_keyValueText")?;
    let Value::Str(text) = &node.value else { return None };
    node.value = Value::Str(key_values_without_particles(text, drop));
    let next = kv3::write(&kv).ok()?;
    crate::resource::replace(model, "DATA", 0, &next).ok()
}

fn with_text(model: &[u8], paths: &[&str], edit: fn(&str, &[&str]) -> String) -> Option<Vec<u8>> {
    let mut kv = kv3::read(crate::resource::data_block(model).ok()?).ok()?;
    let node = kv.root.get_mut("m_modelInfo")?.get_mut("m_keyValueText")?;
    let Value::Str(text) = &node.value else { return None };
    node.value = Value::Str(edit(text, paths));
    let next = kv3::write(&kv).ok()?;
    let out = crate::resource::replace(model, "DATA", 0, &next).ok()?;
    crate::resource::with_references(&out, paths).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const BODY: &str = "{\n\tparticle_cfg_list = \n\t[\n\t\t{\n\t\t\tname = resource:\"particles/units/heroes/hero_x/x_ambient.vpcf\"\n\t\t\tconfig = \"ambient\"\n\t\t}\n\t]\n\tother = 1\n}\n";

    #[test]
    fn a_hung_system_follows_the_place_its_row_names() {
        let row = |name: &str, at: &str| {
            format!("{{\n name = resource:\"particles/{name}.vpcf\"\n attachment_point = {at}\n attachment_type = \"point_follow\"\n attachment_offset = [ 0.0, 0.0, 0.0 ]\n}},\n")
        };
        let text = format!(
            "{{ particles_list = \n[\n{}{}]\n other = [ {} ] }}",
            row("Eye", "\"attach_eye\""),
            row("all", "null"),
            row("not_one", "\"x\"")
        );
        let got = key_value_hung(&text);
        assert_eq!(got.len(), 2);
        assert_eq!(got[0].path, "particles/eye.vpcf");
        assert_eq!(got[0].place, serde_json::json!({ "attachType": "point_follow", "attachment": "attach_eye" }));
        assert_eq!(got[1].place["attachType"], "absorigin_follow");
        assert!(key_value_particles(&text).is_empty() && key_value_hung("{ particles_list = [").is_empty());
    }

    #[test]
    fn a_body_keeps_its_own_ambient_and_takes_the_items_effect_after_it() {
        let out = key_values_with_more_particles(BODY, &["particles/mm_fx/ab12/econ/fire.vpcf"]);
        let listed = key_value_particles(&out);
        let paths: Vec<&str> = listed.iter().map(|l| l.path.as_str()).collect();
        assert_eq!(paths, ["particles/units/heroes/hero_x/x_ambient.vpcf", "particles/mm_fx/ab12/econ/fire.vpcf"]);
        assert_eq!(listed[0].config, "ambient");
        assert!(out.contains("other = 1"));
        // the same effect again is not listed twice
        assert_eq!(key_values_with_more_particles(&out, &["particles/mm_fx/ab12/econ/fire.vpcf"]), out);
    }

    #[test]
    fn a_dropped_system_leaves_the_list_and_the_others_stay() {
        let two = key_values_with_more_particles(BODY, &["particles/econ/items/x/x_hat_ambient.vpcf"]);
        let out = key_values_without_particles(&two, &["particles/econ/items/x/x_hat_ambient.vpcf"]);
        let listed = key_value_particles(&out);
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].path, "particles/units/heroes/hero_x/x_ambient.vpcf");
        assert_eq!(listed[0].config, "ambient");
        assert!(out.contains("other = 1"));
        let none = key_values_without_particles(&out, &["particles/units/heroes/hero_x/x_ambient.vpcf"]);
        assert!(key_value_particles(&none).is_empty());
        assert!(none.contains("other = 1"));
    }

    #[test]
    fn a_system_in_a_folder_of_the_mods_own_is_listed_too() {
        let text = BODY.replace("particles/units/heroes", "some_mod/Particles");
        assert_eq!(key_value_particles(&text)[0].path, "some_mod/particles/hero_x/x_ambient.vpcf");
    }

    #[test]
    fn a_body_without_a_list_gets_one() {
        let out = key_values_with_more_particles("{\n\tother = 1\n}\n", &["particles/a.vpcf"]);
        assert_eq!(key_value_particles(&out).len(), 1);
    }
}
