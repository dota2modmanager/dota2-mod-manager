//! The everyday light of a map without an everyday zone, read from its global light and fog
//! (map_build.rs weather_lights takes it when no zone is the everyday one).

use super::map_build::{entity_of, numbers};
use crate::kv3;

/// The way the first entity of a class is turned (pitch, yaw, roll), which look_json leaves out (OWN).
fn angles_of(default_entities: &[Vec<u8>], class: &str) -> Option<serde_json::Value> {
    for file in default_entities {
        let Ok(data) = crate::resource::data(file, "DATA", 0) else { continue };
        let Ok(kv) = kv3::read(data) else { continue };
        for e in kv.root.get("m_entityKeyValues").map(|n| n.items()).unwrap_or(&[]) {
            let Some(values) = e.get("keyValues3Data").and_then(|d| d.get("values")) else { continue };
            if values.get("classname").and_then(kv3::Node::as_str) != Some(class) {
                continue;
            }
            let a: Vec<f64> = match values.get("angles").map(|n| &n.value) {
                Some(kv3::Value::Array { items, .. }) => items.iter().filter_map(|i| kv.number_of(i)).collect(),
                Some(kv3::Value::Str(t)) => t.split_whitespace().filter_map(|x| x.parse().ok()).collect(),
                _ => Vec::new(),
            };
            return (a.len() >= 2).then(|| serde_json::json!(a));
        }
    }
    None
}

/// The everyday light of a map without an everyday zone, from its global light and fog, in a
/// zone's words. Dota+ Winter has zones only for its weathers (1 to 9): with none of them on, the
/// game lights the map by env_global_light and env_fog_controller, whose numbers are the zone's
/// own on the default map (its default_RF: color, ambientcolor1, ambientcolor2 and 3, groundscale).
/// Without this the window lit Winter with nothing and drew it black under a cyan fog.
pub fn global_look(default_entities: &[Vec<u8>]) -> serde_json::Value {
    let light = entity_of(default_entities, "env_global_light");
    let fog = entity_of(default_entities, "env_fog_controller");
    global_look_of(&light, &fog, angles_of(default_entities, "env_global_light"))
}

/// [`global_look`] of the two entities' values (look_json) and the global light's angles.
fn global_look_of(
    light: &serde_json::Value,
    fog: &serde_json::Value,
    angles: Option<serde_json::Value>,
) -> serde_json::Value {
    let mut out = serde_json::Map::new();
    let pairs = [
        (light, "color", "color_day"),
        (light, "lightscale", "light_scale_day"),
        (light, "ambientcolor1", "ambient_color_day"),
        (light, "ambientscale1", "ambient_scale_day"),
        (light, "ambientangles", "ambient_direction_day"),
        (light, "ambientcolor2", "shadow_color_day"),
        (light, "ambientscale2", "shadow_scale_day"),
        (light, "ambientcolor3", "shadow_secondary_color_day"),
        (light, "groundscale", "shadow_ground_scale_day"),
        (light, "specularcolor", "specular_color_day"),
        (light, "specularindependence", "specular_independence_day"),
        (light, "specularangles", "specular_direction_day"),
        (light, "specularpower", "specular_power_day"),
        (fog, "fogcolor", "fog_color_day"),
        (fog, "fogstart", "fog_start_day"),
        (fog, "fogend", "fog_end_day"),
    ];
    for (from, key, name) in pairs {
        if let Some(v) = from.get(key).and_then(numbers) {
            out.insert(name.into(), v);
        }
    }
    if out.is_empty() {
        return serde_json::Value::Null;
    }
    if let Some(a) = angles {
        out.insert("light_direction_day".into(), a);
    }
    serde_json::Value::Object(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A map without an everyday zone (Dota+ Winter has zones only for its weathers) takes its
    /// everyday light from its global light and fog, in a zone's words: the default map's numbers
    /// below are its default_RF zone's own.
    #[test]
    fn a_map_without_an_everyday_zone_is_lit_by_its_global_light() {
        let light = serde_json::json!({
            "color": [216.0, 208.0, 207.0], "lightscale": "5", "ambientcolor1": [63.0, 144.0, 169.0],
            "ambientscale1": "5", "ambientangles": [0.0, 23.0, 0.0], "ambientcolor2": [230.0, 175.0, 177.0],
            "ambientscale2": "1", "ambientcolor3": [230.0, 175.0, 177.0], "groundscale": "1",
            "specularpower": "28",
        });
        let fog = serde_json::json!({ "fogcolor": [149.0, 239.0, 255.0], "fogstart": "1250", "fogend": "4500" });
        let v = global_look_of(&light, &fog, Some(serde_json::json!([66.0, 0.0, 0.0])));
        assert_eq!(v["color_day"], serde_json::json!([216.0, 208.0, 207.0]));
        assert_eq!(v["light_scale_day"], 5.0);
        assert_eq!(v["ambient_color_day"], serde_json::json!([63.0, 144.0, 169.0]));
        assert_eq!(v["ambient_direction_day"], serde_json::json!([0.0, 23.0, 0.0]));
        assert_eq!(v["shadow_secondary_color_day"], serde_json::json!([230.0, 175.0, 177.0]));
        assert_eq!(v["shadow_ground_scale_day"], 1.0);
        assert_eq!(v["light_direction_day"], serde_json::json!([66.0, 0.0, 0.0]));
        assert_eq!(v["fog_color_day"], serde_json::json!([149.0, 239.0, 255.0]));
        assert_eq!(v["fog_end_day"], 4500.0);
        assert!(global_look_of(&serde_json::Value::Null, &serde_json::Value::Null, None).is_null());
        // the real Winter (MM_TEST_WINTER is maps/dota_winter.vpk): its everyday light is lilac, not none
        let Ok(map) = std::env::var("MM_TEST_WINTER") else { return };
        let ix = crate::vpk::Index::open(std::path::Path::new(&map)).unwrap();
        let lumps: Vec<Vec<u8>> =
            ix.paths().filter(|p| p.ends_with(".vents_c")).filter_map(|p| ix.read(p).ok().flatten()).collect();
        let v = super::super::map_build::weather_lights(&lumps, &["snow"]);
        assert_eq!(v["plain"]["color_day"], serde_json::json!([147.0, 138.0, 212.0]));
        assert_eq!(v["plain"]["fog_color_day"], serde_json::json!([211.0, 161.0, 255.0]));
        assert!(v["snow"].is_object());
    }
}
