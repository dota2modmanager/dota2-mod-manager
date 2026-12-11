//! The fog of war's edge for the Optimization window (map_optimize.rs, group "fowEdge"): the frame's
//! last pass swapped for the game's own pass that draws the fog's edge as a line, its blur at 0.

use crate::vpk::Index;
use crate::{kv3, resource};

/// The material the game draws the frame's last pass with, the fog of war among it: on
/// deferred_post_process.vfx, whose fog's edge is fixed in the shader.
pub const FOW_MATERIAL: &str = "materials/dev/deferred_post_process.vmat_c";
/// The game's material on the pass that draws the fog's edge as a line, with numbers for its blur
/// and wobble (the Aghanim's Labyrinth's, a starfield behind the fog).
pub(crate) const FOW_FROM: &str = "materials/dev/deferred_post_process_aghanim.vmat_c";
/// Its numbers for a fog that looks like the game's own: dark, no stars, no vignette, a thin line
/// at its edge. The blur over the next cells and the line's slow wobble at 0: the dark ends where
/// vision ends, as near a straight line as the game's vision texture allows. (The squares of
/// `fow_client_nofiltering 1` are the client's own, before any shader, and that console variable
/// is a cheat: benched 2026-12-11.)
pub(crate) const FOW_FLOATS: [(&str, f64); 11] = [
    ("g_flBackgroundBrightness", 20.0),
    ("g_flBoundarySeparation", 1.0),
    ("g_flBoundaryStrength", 8.0),
    ("g_flBoundaryWobbleSpeed", 1.0),
    ("g_flBoundaryWobbleStrength", 0.0),
    ("g_flFOWDarkening", 0.4),
    ("g_flFOWSoftness", 0.0),
    ("g_flHeightFadeDistance", 500.0),
    ("g_flHeightFadeStart", -1000.0),
    ("g_flSparklyBrightness", 0.05),
    ("g_flVignetteStrength", 0.0),
];
/// The starfield and the nebula as the game's plain black, its alpha 1 (black_color is grey with alpha 0, and glows white along
/// the edge).
pub(crate) const FOW_TEXTURES: [(&str, &str); 2] = [
    ("g_tFog", "materials/dev/primary_black_color_tga_8d793cce.vtex"),
    ("g_Nebula", "materials/dev/primary_black_color_tga_8d793cce.vtex"),
];

/// The frame's last pass on the fog of war's line, its edge sharp: the game's Aghanim material
/// with FOW_FLOATS and FOW_TEXTURES, named as the pass's own material.
pub fn sharp_fow(pak: &Index) -> Result<Vec<u8>, String> {
    let file = pak.read(FOW_FROM).map_err(|e| e.to_string())?.ok_or_else(|| format!("no {FOW_FROM}"))?;
    for (_, t) in FOW_TEXTURES {
        if !pak.has(&format!("{t}_c")) {
            return Err(format!("no {t}_c"));
        }
    }
    let mut kv = kv3::read(resource::data(&file, "DATA", 0).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let mut root = std::mem::replace(&mut kv.root, kv3::Node::new(kv3::Value::Other { ty: 1, value: None }));
    let name_of = |p: &kv3::Node| p.get("m_name").and_then(kv3::Node::as_str).map(str::to_string);
    let mut set = 0;
    if let Some(kv3::Value::Array { items, .. }) = root.get_mut("m_floatParams").map(|n| &mut n.value) {
        for p in items.iter_mut() {
            let Some(v) = name_of(p).and_then(|n| FOW_FLOATS.iter().find(|(f, _)| *f == n).map(|(_, v)| *v)) else {
                continue;
            };
            // the value's key differs between material versions, as loadout_material.rs reads it
            for key in ["m_flValue", "m_value"] {
                if let Some(x) = p.get_mut(key) {
                    if kv.number_of(x).is_some() && kv.set_number(x, v).map_err(|e| e.to_string())? {
                        set += 1;
                    }
                }
            }
        }
    }
    if let Some(kv3::Value::Array { items, .. }) = root.get_mut("m_vectorParams").map(|n| &mut n.value) {
        for p in items.iter_mut().filter(|p| name_of(p).as_deref() == Some("g_vSparklyColor")) {
            for key in ["m_value", "m_vValue"] {
                if let Some(kv3::Value::Array { items: v, .. }) = p.get_mut(key).map(|n| &mut n.value) {
                    for x in v.iter_mut() {
                        if kv.number_of(x).is_some() {
                            kv.set_number(x, 1.0).map_err(|e| e.to_string())?;
                        }
                    }
                }
            }
        }
    }
    let mut gone: Vec<String> = Vec::new();
    if let Some(kv3::Value::Array { items, .. }) = root.get_mut("m_textureParams").map(|n| &mut n.value) {
        for p in items.iter_mut() {
            let Some(to) = name_of(p).and_then(|n| FOW_TEXTURES.iter().find(|(t, _)| *t == n).map(|(_, to)| *to))
            else {
                continue;
            };
            for key in ["m_pValue", "m_value"] {
                if let Some(n) = p.get_mut(key) {
                    if let kv3::Value::Str(old) = &n.value {
                        gone.push(old.strip_suffix("_c").unwrap_or(old).to_string());
                        n.value = kv3::Value::Str(if old.ends_with("_c") { format!("{to}_c") } else { to.to_string() });
                    }
                }
            }
        }
    }
    if let Some(n) = root.get_mut("m_materialName") {
        n.value = kv3::Value::Str(FOW_MATERIAL.trim_end_matches("_c").to_string());
    }
    kv.root = root;
    if set != FOW_FLOATS.len() || gone.len() != FOW_TEXTURES.len() {
        return Err(format!("{FOW_FROM}: {set} numbers and {} pictures of the fog found", gone.len()));
    }
    let data = kv3::write(&kv).map_err(|e| e.to_string())?;
    let out = resource::replace(&file, "DATA", 0, &data).map_err(|e| e.to_string())?;
    let mut names: Vec<String> = resource::references(&out).map_err(|e| e.to_string())?;
    names.retain(|n| !gone.contains(n));
    for (_, t) in FOW_TEXTURES {
        if !names.iter().any(|n| n == t) {
            names.push(t.to_string());
        }
    }
    resource::set_references(&out, &names).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The fog of war's material comes out of the game's Aghanim one with the edge's blur and wobble at
    /// 0, the starfield gone and the pictures it names named in its references.
    #[test]
    fn the_fog_of_war_material_comes_out_with_a_sharp_edge() {
        let Ok(dir) = std::env::var("MM_TEST_PAK01") else { return };
        let pak = crate::vpk::Index::open(std::path::Path::new(&dir)).unwrap();
        let out = sharp_fow(&pak).unwrap();
        let m = crate::loadout_material::read_loadout_material(Some(&out)).unwrap();
        assert_eq!(m.shader, "deferred_post_process_aghanim.vfx");
        for (f, v) in FOW_FLOATS {
            assert!((m.floats[f] - v).abs() < 1e-6, "{f} {}", m.floats[f]);
        }
        for (t, to) in FOW_TEXTURES {
            assert_eq!(m.textures[t], to);
        }
        let refs = crate::resource::references(&out).unwrap();
        assert!(FOW_TEXTURES.iter().all(|(_, to)| refs.iter().any(|r| r == to)), "{refs:?}");
        assert!(!refs.iter().any(|r| r.contains("starfield") || r.contains("nebula")), "{refs:?}");
    }
}
