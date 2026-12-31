//! Which material set an item's visuals wear its model in
//! (models/model_skin.rs makes a model wear it). Text is items_game's latin1 bytes.

use regex::bytes::Regex;
use std::sync::OnceLock;

use crate::kv::{self, latin1, KvError};

/// A path as the item builder compares it: lower case, forward slashes, no leading slash
/// (normalizeAssetPath in item_builder/item_builder_assets.rs).
pub fn normalize_asset_path(p: &str) -> String {
    p.to_lowercase().replace('\\', "/").trim_start_matches('/').to_string()
}

fn digits(v: &[u8]) -> Option<u64> {
    (!v.is_empty() && v.iter().all(u8::is_ascii_digit)).then(|| std::str::from_utf8(v).ok()?.parse().ok()).flatten()
}

/// The material set the first style's block names ("skin"), or None for none.
pub fn first_style_skin(visuals: &[u8]) -> Result<Option<Vec<u8>>, KvError> {
    let mut skin: Option<Vec<u8>> = None;
    let mut styles = Vec::new();
    kv::each_child(visuals, kv::block_bounds(visuals, 0)?, |c| {
        if c.key.eq_ignore_ascii_case(b"styles") {
            if let Some(body) = c.body {
                styles.push(body);
            }
        }
        true
    })?;
    for body in styles {
        for st in kv::children(visuals, body)? {
            if !st.is_block() || st.key != b"0" {
                continue;
            }
            kv::each_child(visuals, st.block_body()?, |f| {
                if !f.is_block() && f.key.eq_ignore_ascii_case(b"skin") && skin.is_none() {
                    skin = Some(f.value.unwrap_or(b"").to_vec());
                }
                true
            })?;
        }
    }
    Ok(skin)
}

fn modifier_re() -> &'static [Regex; 4] {
    static RE: OnceLock<[Regex; 4]> = OnceLock::new();
    const WS: &str = r"[\t\n\x0B\x0C\r \xA0]";
    RE.get_or_init(|| {
        [
            Regex::new(&format!(r#"(?i-u)"asset_modifier[0-9]*"{WS}*\{{([^{{}}]*)\}}"#)).unwrap(),
            Regex::new(&format!(r#"(?i-u)"type"{WS}+"model_skin""#)).unwrap(),
            Regex::new(&format!(r#"(?i-u)"asset"{WS}+"([^"]+)""#)).unwrap(),
            Regex::new(&format!(r#"(?i-u)"skin"{WS}+"([0-9]+)""#)).unwrap(),
        ]
    })
}

fn style_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r#"(?i-u)"style"[\t\n\x0B\x0C\r \xA0]+"([0-9]+)""#).unwrap())
}

/// The "skin" that stands in the visuals by itself.
pub fn plain_skin(visuals: &[u8]) -> Result<Option<u64>, KvError> {
    let mut out = None;
    kv::each_child(visuals, kv::block_bounds(visuals, 0)?, |f| {
        if !f.is_block() && f.key.eq_ignore_ascii_case(b"skin") {
            out = f.value.and_then(digits).or(out);
        }
        true
    })?;
    Ok(out)
}

/// The material set of an item that has a model: what its style or its visuals say of it. A
/// "model_skin" that names nothing is for the hero's body then: the Bone Coil belts have sets of
/// their own (0, 2 and 3), and all of them paint Beastmaster in his set 1.
pub fn own_skin(visuals: &[u8]) -> Result<u64, KvError> {
    if visuals.is_empty() {
        return Ok(0);
    }
    if let Some(n) = first_style_skin(visuals)?.as_deref().and_then(digits) {
        return Ok(n);
    }
    plain_skin(visuals)?.map_or_else(|| worn_skin(visuals, 0, None), Ok)
}

/// The set an item with no model puts the hero's body in: what its "model_skin" for the style picked
/// says, whatever number the style itself has. Monkey King's arcana numbers its styles 0 to 3 and the
/// body's sets 1 to 4, and the body wore the look of the style before the one picked.
pub fn body_skin(visuals: &[u8]) -> Result<u64, KvError> {
    let [modifier, model_skin, asset, skin] = modifier_re();
    let number = |re: &Regex, body: &[u8]| re.captures(body).and_then(|c| digits(c.get(1).unwrap().as_bytes()));
    let said = modifier.captures_iter(visuals).find_map(|m| {
        let body = m.get(1).unwrap().as_bytes();
        let mine = model_skin.is_match(body) && !asset.is_match(body) && number(style_re(), body).unwrap_or(0) == 0;
        mine.then(|| number(skin, body)).flatten()
    });
    said.map_or_else(|| worn_skin(visuals, 0, None), Ok)
}

/// The material set an item wears its model in, 0 for the first: what its style says, or a
/// "model_skin" modifier for the style picked. `visuals` has the picked style made its first
/// (with_style); `model`, where given, is the model it is asked for.
pub fn worn_skin(visuals: &[u8], fallback: u64, model: Option<&str>) -> Result<u64, KvError> {
    if visuals.is_empty() {
        return Ok(fallback);
    }
    if let Some(n) = first_style_skin(visuals)?.as_deref().and_then(digits) {
        return Ok(n);
    }
    // an item with a model says its own set apart from the one it puts the hero's body in (own_skin)
    if model.is_some_and(|m| !m.is_empty()) {
        if let Some(n) = plain_skin(visuals)? {
            return Ok(n);
        }
    }
    let [modifier, model_skin, asset, skin] = modifier_re();
    for m in modifier.captures_iter(visuals) {
        let body = m.get(1).unwrap().as_bytes();
        if !model_skin.is_match(body) {
            continue;
        }
        let named = asset.captures(body).map(|c| latin1(c.get(1).unwrap().as_bytes())).unwrap_or_default();
        let target = normalize_asset_path(&named);
        let target = target.strip_suffix("_c").unwrap_or(&target);
        if let Some(model) = model {
            if (target.starts_with("npc_dota_hero_") || target.starts_with("models/")) && target != model {
                continue;
            }
        }
        let style = style_re().captures(body).and_then(|c| digits(c.get(1).unwrap().as_bytes())).unwrap_or(0);
        if let Some(n) = skin.captures(body).and_then(|c| digits(c.get(1).unwrap().as_bytes())) {
            if style == 0 {
                return Ok(n);
            }
        }
    }
    Ok(plain_skin(visuals)?.unwrap_or(fallback))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Monkey King's arcana, 2026-12-29: with the item table on his body stayed a style behind.
    #[test]
    fn a_body_wears_the_set_named_for_it_and_not_the_styles_own_number() {
        let arcana = br#""visuals" { "styles" { "0" { "skin" "1" } }
            "asset_modifier" { "type" "model_skin" "skin" "1" "style" "7" }
            "asset_modifier" { "type" "model_skin" "skin" "2" "style" "0" } }"#;
        assert_eq!(body_skin(arcana).unwrap(), 2);
        let plain = br#""visuals" { "styles" { "0" { "skin" "1" } } }"#;
        assert_eq!(body_skin(plain).unwrap(), 1);
    }

    /// Beastmaster's belts, 2026-12-28: the app wore each of them in the body's set 1.
    #[test]
    fn a_belts_own_set_is_not_the_one_it_paints_the_hero_in() {
        let belt = br#""visuals" { "skin" "2" "asset_modifier" { "type" "model_skin" "skin" "1" } }"#;
        assert_eq!(own_skin(belt).unwrap(), 2);
        assert_eq!(worn_skin(belt, 0, Some("models/belt.vmdl")).unwrap(), 2);
        // a costume has no model: the number that puts the hero in his set is the modifier's
        assert_eq!(worn_skin(belt, 0, None).unwrap(), 1);
    }
}
