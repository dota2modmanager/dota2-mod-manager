//! Compiled `.vmdl_c` synthesis and `n0.vwnod_c` injection for high-ground boundary lines
//! (`highground.rs`): turns a `RibbonMesh` into a single static worldnode mesh model without
//! needing Valve's Workshop Tools compiler, clones and tints a solid stock material from pak01
//! when available, and registers the model in `maps/dota/worldnodes/n0.vwnod_c` and `dota.vmap_c`.

use super::highground::{build_ribbon_mesh, derive_edges, GridNav, HeightGrid, RibbonMesh, RIBBON_HALF_WIDTH};
use crate::kv3::{self, Block, Node, Value};
use crate::map_line_style::LineStyle;
use crate::resource;
use crate::vpk::{entry_at, Entry, Index};

/// Path of the generated ribbon model inside `maps/dota.vpk` (without `_c`).
pub const MODEL_PATH: &str = "maps/dota/worldnodes/mm_highground_line.vmdl";
/// Compiled path of the generated ribbon model inside `maps/dota.vpk`.
#[cfg(test)]
pub const MODEL_COMPILED: &str = "maps/dota/worldnodes/mm_highground_line.vmdl_c";
/// Dedicated material path written when cloning a solid stock material from pak01, so neither
/// custom terrain paks nor Optimization's decor groups overwrite or hide it.
pub const LINE_MATERIAL: &str = "materials/d2mm_highground_line.vmat";
/// Compiled path of the dedicated line material.
pub const LINE_MATERIAL_COMPILED: &str = "materials/d2mm_highground_line.vmat_c";
/// Fallback material guaranteed to exist in the game's default map when pak01 is absent (tests).
const FALLBACK_MATERIAL: &str = "materials/overlays/ground_edge001_tintable.vmat";

/// Red-orange hue for high-ground ramps (sRGB 0..1 before `LINE_TINT_SCALE` dimming).
pub(super) const LINE_SRGB: [f64; 3] = [0.95, 0.16, 0.12];
/// Uniform brightness factor applied to every map-line colour so lines blend into the terrain
/// without washing it out (the cloned stock white materials are opaque and ignore alpha).
pub const LINE_TINT_SCALE: f64 = 0.70;

/// Scale an sRGB colour uniformly by [`LINE_TINT_SCALE`], preserving its hue.
#[cfg(test)]
pub fn dim_srgb(srgb: [f64; 3]) -> [f64; 3] {
    srgb.map(|c| c * LINE_TINT_SCALE)
}

/// Source 2 `OptionallyCompressedTangentFram` (DXGI_FORMAT_R8G8B8A8_UNORM, 4 bytes) for an
/// upward-facing normal `(0, 0, +1)` — read directly from Valve's flat map overlays
/// (`n0_lr4_c4_s_mesh_overlay4.vmdl_c`) and verified via Source2Viewer-CLI glTF export.
const UP_NORMAL_BYTES: [u8; 4] = [56, 10, 32, 128];

/// Stock solid opaque materials in `pak01_dir.vpk` tried in order before scanning `materials/dev/`.
const STOCK_WHITE_MATERIALS: [&str; 10] = [
    "materials/dev/primary_white.vmat_c",
    "materials/dev/white.vmat_c",
    "materials/dev/reflectivity_90.vmat_c",
    "materials/dev/reflectivity_80.vmat_c",
    "materials/dev/reflectivity_70.vmat_c",
    "materials/dev/reflectivity_60.vmat_c",
    "materials/dev/reflectivity_50.vmat_c",
    "materials/dev/white_unlit.vmat_c",
    "materials/default/default.vmat_c",
    "materials/tools/toolswhite.vmat_c",
];

/// Convert `f32` to IEEE 754 binary16 (`DXGI_FORMAT_R16G16_FLOAT`).
fn f32_to_f16(v: f32) -> u16 {
    let bits = v.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exp = ((bits >> 23) & 0xff) as i32;
    let mant = bits & 0x007f_ffff;
    if exp == 0xff {
        return sign | 0x7c00 | if mant != 0 { 0x0200 } else { 0 };
    }
    let e = exp - 127 + 15;
    if e >= 31 {
        return sign | 0x7c00;
    }
    if e <= 0 {
        if e < -10 {
            return sign;
        }
        let m = (mant | 0x0080_0000) >> (1 - e);
        return sign | ((m + 0x1000) >> 13) as u16;
    }
    sign | ((e as u16) << 10) | ((mant + 0x1000) >> 13) as u16
}

fn set_bool(node: &mut Node, v: bool) {
    match &mut node.value {
        Value::Other { ty, value } => {
            if *ty == 2 {
                *value = Some(u8::from(v));
            } else {
                *ty = if v { 13 } else { 14 };
                *value = None;
            }
        }
        _ => {
            node.value = Value::Other { ty: if v { 13 } else { 14 }, value: None };
        }
    }
}

fn set_num(kv: &mut Block, node: &mut Node, v: f64) -> Result<(), String> {
    let Value::Number { ty, cell, type_at, raw } = &mut node.value else {
        return Err("highground: expected KV3 number node".into());
    };
    if cell.is_some() {
        kv.set_number(node, v).map_err(|e| e.to_string())?;
        return Ok(());
    }
    // Detached nodes (from kv.detached) and type-only 0/1 tags carry no buffer cell; write their
    // raw bytes directly so kv3::write emits the new value without touching the original template.
    let (next_ty, bytes) = match *ty {
        19 => (19, (v as f32).to_le_bytes().to_vec()),
        5 | 17 | 18 => (5, v.to_le_bytes().to_vec()),
        11 => (11, (v as i32).to_le_bytes().to_vec()),
        12 | 26 | 27 => (12, (v as u32).to_le_bytes().to_vec()),
        3 | 15 | 16 => (3, (v as i64).to_le_bytes().to_vec()),
        4 => (4, (v as u64).to_le_bytes().to_vec()),
        20 => (20, (v as i16).to_le_bytes().to_vec()),
        21 => (21, (v as u16).to_le_bytes().to_vec()),
        22 => (22, (v as i8).to_le_bytes().to_vec()),
        23 => (23, (v as u8).to_le_bytes().to_vec()),
        other => return Err(format!("highground: unsupported KV3 number type {other}")),
    };
    *ty = next_ty;
    *type_at = None;
    *raw = Some(bytes.into());
    Ok(())
}

fn set_vec3(kv: &mut Block, node: &mut Node, vals: [f64; 3]) -> Result<(), String> {
    if let Value::Array { items, .. } = &mut node.value {
        for (item, v) in items.iter_mut().zip(vals) {
            set_num(kv, item, v)?;
        }
    }
    Ok(())
}

/// Build a compiled `.vmdl_c` carrying `mesh` by patching a template embedded-mesh worldnode
/// `.vmdl_c` from the map (20-byte `POSITION + TEXCOORD + NORMAL` vertex layout).
pub fn make_line_vmdl(
    template: &[u8],
    mesh: &RibbonMesh,
    model_name: &str,
    material: &str,
    tint_linear: [f64; 3],
    up_normal: [u8; 4],
) -> Result<Vec<u8>, String> {
    if mesh.positions.is_empty() || mesh.indices.is_empty() {
        return Err("highground: empty ribbon mesh".into());
    }
    let mut mvtx = Vec::with_capacity(mesh.positions.len() * 20);
    for (p, uv) in mesh.positions.iter().zip(&mesh.uvs) {
        for c in p {
            mvtx.extend_from_slice(&c.to_le_bytes());
        }
        mvtx.extend_from_slice(&f32_to_f16(uv[0]).to_le_bytes());
        mvtx.extend_from_slice(&f32_to_f16(uv[1]).to_le_bytes());
        mvtx.extend_from_slice(&up_normal);
    }
    let wide = mesh.positions.len() > u16::MAX as usize;
    let idx_stride = if wide { 4usize } else { 2usize };
    let mut midx = Vec::with_capacity(mesh.indices.len() * idx_stride);
    if wide {
        for &idx in &mesh.indices {
            midx.extend_from_slice(&idx.to_le_bytes());
        }
    } else {
        for &idx in &mesh.indices {
            midx.extend_from_slice(&(idx as u16).to_le_bytes());
        }
    }

    let mut ctrl =
        kv3::read(resource::data(template, "CTRL", 0).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let mut ctrl_root = std::mem::replace(&mut ctrl.root, Node::new(Value::Other { ty: 1, value: None }));
    {
        let em = ctrl_root
            .get_mut("embedded_meshes")
            .and_then(|n| match &mut n.value {
                Value::Array { items, .. } => items.first_mut(),
                _ => None,
            })
            .ok_or("highground: template CTRL has no embedded_meshes")?;
        let vb = em
            .get_mut("m_vertexBuffers")
            .and_then(|n| match &mut n.value {
                Value::Array { items, .. } => items.first_mut(),
                _ => None,
            })
            .ok_or("highground: template CTRL has no vertex buffer")?;
        if let Some(n) = vb.get_mut("m_nElementCount") {
            set_num(&mut ctrl, n, mesh.positions.len() as f64)?;
        }
        if let Some(n) = vb.get_mut("m_nElementSizeInBytes") {
            set_num(&mut ctrl, n, 20.0)?;
        }
        if let Some(n) = vb.get_mut("m_bMeshoptCompressed") {
            set_bool(n, false);
        }
        let ib = em
            .get_mut("m_indexBuffers")
            .and_then(|n| match &mut n.value {
                Value::Array { items, .. } => items.first_mut(),
                _ => None,
            })
            .ok_or("highground: template CTRL has no index buffer")?;
        if let Some(n) = ib.get_mut("m_nElementCount") {
            set_num(&mut ctrl, n, mesh.indices.len() as f64)?;
        }
        if let Some(n) = ib.get_mut("m_nElementSizeInBytes") {
            set_num(&mut ctrl, n, idx_stride as f64)?;
        }
        if let Some(n) = ib.get_mut("m_bMeshoptCompressed") {
            set_bool(n, false);
        }
    }
    ctrl.root = ctrl_root;
    let ctrl_bytes = kv3::write(&ctrl).map_err(|e| e.to_string())?;

    let mut mdat =
        kv3::read(resource::data(template, "MDAT", 0).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let mut mdat_root = std::mem::replace(&mut mdat.root, Node::new(Value::Other { ty: 1, value: None }));
    {
        let so = mdat_root
            .get_mut("m_sceneObjects")
            .and_then(|n| match &mut n.value {
                Value::Array { items, .. } => items.first_mut(),
                _ => None,
            })
            .ok_or("highground: template MDAT has no sceneObjects")?;
        if let Some(n) = so.get_mut("m_vMinBounds") {
            set_vec3(&mut mdat, n, mesh.min.map(f64::from))?;
        }
        if let Some(n) = so.get_mut("m_vMaxBounds") {
            set_vec3(&mut mdat, n, mesh.max.map(f64::from))?;
        }
        if let Some(Value::Array { items, .. }) = so.get_mut("m_drawCalls").map(|n| &mut n.value) {
            items.truncate(1);
            let dc = items.first_mut().ok_or("highground: template MDAT has no drawCalls")?;
            if let Some(n) = dc.get_mut("m_vTintColor") {
                set_vec3(&mut mdat, n, tint_linear)?;
            }
            if let Some(n) = dc.get_mut("m_flAlpha") {
                set_num(&mut mdat, n, 1.0)?;
            }
            if let Some(n) = dc.get_mut("m_nBaseVertex") {
                set_num(&mut mdat, n, 0.0)?;
            }
            if let Some(n) = dc.get_mut("m_nVertexCount") {
                set_num(&mut mdat, n, mesh.positions.len() as f64)?;
            }
            if let Some(n) = dc.get_mut("m_nStartIndex") {
                set_num(&mut mdat, n, 0.0)?;
            }
            if let Some(n) = dc.get_mut("m_nIndexCount") {
                set_num(&mut mdat, n, mesh.indices.len() as f64)?;
            }
            if let Some(n) = dc.get_mut("m_material") {
                n.value = Value::Str(material.to_string());
                n.flag = 1;
            }
            if let Some(Value::Array { items: bvh, .. }) = dc.get_mut("m_rootBvhNodes").map(|n| &mut n.value) {
                bvh.clear();
            }
        }
        if let Some(Value::Array { items: db, .. }) = so.get_mut("m_drawBounds").map(|n| &mut n.value) {
            db.clear();
        }
    }
    mdat.root = mdat_root;
    let mdat_bytes = kv3::write(&mdat).map_err(|e| e.to_string())?;

    let mut data_kv =
        kv3::read(resource::data(template, "DATA", 0).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    if let Some(n) = data_kv.root.get_mut("m_name") {
        n.value = Value::Str(model_name.to_string());
    }
    let data_bytes = kv3::write(&data_kv).map_err(|e| e.to_string())?;

    let out = resource::replace(template, "MVTX", 0, &mvtx).map_err(|e| e.to_string())?;
    let out = resource::replace(&out, "MIDX", 0, &midx).map_err(|e| e.to_string())?;
    let out = resource::replace(&out, "MDAT", 0, &mdat_bytes).map_err(|e| e.to_string())?;
    let out = resource::replace(&out, "CTRL", 0, &ctrl_bytes).map_err(|e| e.to_string())?;
    let out = resource::replace(&out, "DATA", 0, &data_bytes).map_err(|e| e.to_string())?;
    resource::set_references(&out, &[material.to_string()]).map_err(|e| e.to_string())
}

/// Check whether `file` is a valid single-drawcall 20-byte embedded-mesh worldnode `.vmdl_c`
/// template (`PosXyz` + `LowPrecisionUv` + `NORMAL`).
fn is_good_template(file: &[u8]) -> bool {
    let Ok(ctrl_raw) = resource::data(file, "CTRL", 0) else { return false };
    let Ok(ctrl) = kv3::read(ctrl_raw) else { return false };
    let Some(em) = ctrl.root.get("embedded_meshes").and_then(|n| n.items().first()) else { return false };
    let Some(vb) = em.get("m_vertexBuffers").and_then(|n| n.items().first()) else { return false };
    let Some(ib) = em.get("m_indexBuffers").and_then(|n| n.items().first()) else { return false };
    if vb.get("m_nElementSizeInBytes").and_then(|n| ctrl.number_of(n)).map(|v| v as usize) != Some(20) {
        return false;
    }
    let Some(fields) = vb.get("m_inputLayoutFields").map(Node::items) else { return false };
    if fields.len() != 3 {
        return false;
    }
    let sem = |i: usize| fields[i].get("m_pSemanticName").and_then(Node::as_str);
    let off = |i: usize| fields[i].get("m_nOffset").and_then(|n| ctrl.number_of(n)).map(|v| v as usize);
    sem(0) == Some("POSITION")
        && sem(1) == Some("TEXCOORD")
        && sem(2) == Some("NORMAL")
        && off(0) == Some(0)
        && off(1) == Some(12)
        && off(2) == Some(16)
        && ib.get("m_nBlockIndex").is_some()
        && resource::data(file, "MDAT", 0).is_ok()
}

/// Append a scene object referencing `model_path` to `maps/dota/worldnodes/n0.vwnod_c`.
/// Uses `overlay = true` for `F_OVERLAY` materials (`OBJECT_TYPE_OVERLAY`) and `overlay = false`
/// for solid opaque materials (cloning a non-shadow-casting static effect scene object).
pub fn inject_into_worldnode(vwnod: &[u8], model_path: &str, overlay: bool) -> Result<Vec<u8>, String> {
    let mut kv = kv3::read(resource::data(vwnod, "DATA", 0).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let mut root = std::mem::replace(&mut kv.root, Node::new(Value::Other { ty: 1, value: None }));
    {
        let so_items = match root.get_mut("m_sceneObjects").map(|n| &mut n.value) {
            Some(Value::Array { items, .. }) => items,
            _ => return Err("highground: worldnode has no m_sceneObjects".into()),
        };
        let want_overlay = |o: &Node| {
            o.get("m_nObjectTypeFlags").and_then(|n| match &n.value {
                Value::Str(s) => Some(s == "OBJECT_TYPE_OVERLAY"),
                Value::Number { .. } => kv.number_of(n).map(|v| (v as i64) == 512),
                _ => None,
            }) == Some(true)
        };
        let want_static_noshadow = |o: &Node| {
            o.get("m_nObjectTypeFlags").and_then(|n| match &n.value {
                Value::Number { .. } => kv.number_of(n).map(|v| (v as i64) == 1032),
                _ => None,
            }) == Some(true)
        };
        let want_cubemap = |o: &Node| {
            o.get("m_nObjectTypeFlags").and_then(|n| match &n.value {
                Value::Number { .. } => kv.number_of(n).map(|v| (v as i64) == 8),
                Value::Str(s) => Some(s == "OBJECT_TYPE_RENDER_TO_CUBEMAPS"),
                _ => None,
            }) == Some(true)
        };
        let template_so = if overlay {
            so_items.iter().find(|o| want_overlay(o)).or_else(|| so_items.first())
        } else {
            so_items
                .iter()
                .find(|o| want_static_noshadow(o))
                .or_else(|| so_items.iter().find(|o| want_cubemap(o)))
                .or_else(|| so_items.first())
        }
        .ok_or("highground: worldnode m_sceneObjects is empty")?;

        let mut obj = kv.detached(template_so);
        if let Some(tf) = obj.get_mut("m_vTransform") {
            let ident = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0];
            if let Value::Array { items: rows, .. } = &mut tf.value {
                if rows.len() == 3 && matches!(rows[0].value, Value::Array { .. }) {
                    for (r, row) in rows.iter_mut().enumerate() {
                        if let Value::Array { items: cols, .. } = &mut row.value {
                            for (c, cell) in cols.iter_mut().take(4).enumerate() {
                                set_num(&mut kv, cell, ident[r * 4 + c])?;
                            }
                        }
                    }
                } else if rows.len() == 12 {
                    for (k, cell) in rows.iter_mut().enumerate() {
                        set_num(&mut kv, cell, ident[k])?;
                    }
                }
            }
        }
        if let Some(n) = obj.get_mut("m_flFadeStartDistance") {
            set_num(&mut kv, n, 0.0)?;
        }
        if let Some(n) = obj.get_mut("m_flFadeEndDistance") {
            set_num(&mut kv, n, 0.0)?;
        }
        if let Some(n) = obj.get_mut("m_vLightingOrigin") {
            // FLT_MAX tells Source 2 to sample world lighting at each vertex rather than a fixed point.
            set_vec3(&mut kv, n, [f64::from(f32::MAX); 3])?;
        }
        if let Some(Value::Array { items: tint, .. }) = obj.get_mut("m_vTintColor").map(|n| &mut n.value) {
            for c in tint.iter_mut() {
                set_num(&mut kv, c, 1.0)?;
            }
        }
        if let Some(n) = obj.get_mut("m_skin") {
            n.value = Value::Str(String::new());
        }
        if let Some(n) = obj.get_mut("m_renderableModel") {
            n.value = Value::Str(model_path.to_string());
            n.flag = 1;
        }
        so_items.push(obj);

        // Keep parallel layer-index array in sync (layer 0 = world_layer_base, visible at spawn).
        if let Some(Value::Array { items: layers, .. }) =
            root.get_mut("m_sceneObjectLayerIndices").map(|n| &mut n.value)
        {
            if let Some(first) = layers.first().cloned() {
                let mut zero = kv.detached(&first);
                let _ = set_num(&mut kv, &mut zero, 0.0);
                layers.push(zero);
            }
        }
    }
    kv.root = root;
    let data = kv3::write(&kv).map_err(|e| e.to_string())?;
    let out = resource::replace(vwnod, "DATA", 0, &data).map_err(|e| e.to_string())?;
    resource::with_references(&out, &[model_path]).map_err(|e| e.to_string())
}

/// Convert sRGB (0..1) to linear RGB for MDAT `m_vTintColor`.
pub fn srgb_to_linear(srgb: [f64; 3]) -> [f64; 3] {
    srgb.map(|c| if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) })
}

/// Set every `g_vColorTint` parameter of a material to `srgb` (0..1), returning `Ok(true)` if a
/// tint parameter was written.
fn set_material_color(file: &[u8], mat_name: &str, srgb: [f64; 3]) -> Result<(Vec<u8>, bool), String> {
    if resource::blocks(file).map_err(|e| e.to_string())?.iter().any(|b| b.name == "NTRO") {
        let mut data = resource::data(file, "DATA", 0).map_err(|e| e.to_string())?.to_vec();
        let mut any = false;
        for (name, at) in crate::loadout_material::ntro_vectors(file)? {
            if !name.starts_with("g_vColorTint") {
                continue;
            }
            for (c, &val) in srgb.iter().enumerate() {
                let p = at + c * 4;
                if data.get(p..p + 4).is_some() {
                    data[p..p + 4].copy_from_slice(&(val as f32).to_le_bytes());
                    any = true;
                }
            }
        }
        if !any {
            return Ok((file.to_vec(), false));
        }
        return Ok((resource::replace(file, "DATA", 0, &data).map_err(|e| e.to_string())?, true));
    }
    let mut kv = kv3::read(resource::data(file, "DATA", 0).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let mut root = std::mem::replace(&mut kv.root, Node::new(Value::Other { ty: 1, value: None }));
    let mut any = false;
    if let Some(Value::Array { items, .. }) = root.get_mut("m_vectorParams").map(|n| &mut n.value) {
        for p in items.iter_mut() {
            if p.get("m_name").and_then(Node::as_str).is_some_and(|n| n.starts_with("g_vColorTint")) {
                if let Some(Value::Array { items: v, .. }) = p.get_mut("m_value").map(|n| &mut n.value) {
                    for (c, x) in v.iter_mut().take(3).enumerate() {
                        if kv.number_of(x).is_some() {
                            any |= kv.set_number(x, srgb[c]).map_err(|e| e.to_string())?;
                        }
                    }
                }
            }
        }
    }
    if let Some(n) = root.get_mut("m_materialName") {
        n.value = Value::Str(mat_name.to_string());
    }
    kv.root = root;
    let data = kv3::write(&kv).map_err(|e| e.to_string())?;
    Ok((resource::replace(file, "DATA", 0, &data).map_err(|e| e.to_string())?, any))
}

/// Prepared material for a ground ribbon mesh.
#[derive(Debug, Clone)]
pub struct LineMaterial {
    /// Material path referenced by the ribbon `.vmdl_c` (without `_c`).
    pub path: String,
    /// Optional compiled `.vmat_c` bytes to bundle inside `maps/dota.vpk` (and companion pak).
    pub bytes: Option<Vec<u8>>,
    /// Whether the material expects `OBJECT_TYPE_OVERLAY` (`F_OVERLAY = 1`).
    pub overlay: bool,
    /// Linear RGB tint written to `MDAT` drawcall `m_vTintColor` (white if material already tinted).
    pub tint_linear: [f64; 3],
}

/// Pick a solid opaque white/neutral stock material from `pak01_dir.vpk` and clone it to
/// `mat_path` (without `_c`) tinted to already-scaled `tinted_srgb`.
pub fn pick_tinted_material(
    pak: &Index,
    mat_path: &str,
    tinted_srgb: [f64; 3],
    fallback_linear: [f64; 3],
) -> Option<LineMaterial> {
    let accept = |raw: &[u8]| -> Option<(bool, bool)> {
        let m = crate::loadout_material::read_loadout_material(Some(raw))?;
        let shader = m.shader.to_lowercase();
        if shader.contains("dota_fow") || shader.contains("water") || shader.contains("sky") {
            return None;
        }
        if m.ints.get("F_TRANSLUCENT").is_some_and(|v| *v != 0.0) {
            return None;
        }
        let overlay = m.ints.get("F_OVERLAY").is_some_and(|v| *v != 0.0);
        let simple = shader.contains("simple") || shader.contains("generic") || shader.contains("unlit") || overlay;
        Some((simple, overlay))
    };

    let mut chosen: Option<(Vec<u8>, bool)> = None;
    for path in STOCK_WHITE_MATERIALS {
        if let Ok(Some(raw)) = pak.read(path) {
            if let Some((_, overlay)) = accept(&raw) {
                chosen = Some((raw, overlay));
                break;
            }
        }
    }
    if chosen.is_none() {
        let candidates: Vec<String> = pak
            .paths()
            .filter(|p| {
                p.ends_with(".vmat_c")
                    && (p.starts_with("materials/dev/") || p.starts_with("materials/default/"))
                    && !["black", "transparent", "nodraw", "clip", "fog", "shadow", "checker", "grid", "error"]
                        .iter()
                        .any(|bad| p.contains(bad))
            })
            .map(str::to_string)
            .collect();
        for path in candidates {
            let Ok(Some(raw)) = pak.read(&path) else { continue };
            let Some((simple, overlay)) = accept(&raw) else { continue };
            if simple {
                chosen = Some((raw, overlay));
                break;
            }
        }
    }
    let (raw, overlay) = chosen?;
    let (tinted_bytes, tinted_in_mat) = set_material_color(&raw, mat_path, tinted_srgb).unwrap_or((raw, false));
    Some(LineMaterial {
        path: mat_path.to_string(),
        bytes: Some(tinted_bytes),
        overlay,
        tint_linear: if tinted_in_mat { [1.0, 1.0, 1.0] } else { fallback_linear },
    })
}

/// Pick a solid opaque white/neutral stock material from `pak01_dir.vpk` and clone it to our own
/// path (`materials/d2mm_highground_line.vmat_c`) tinted per `style` (muted crimson-red by default).
pub fn pick_line_material(pak: &Index, style: &LineStyle) -> Option<LineMaterial> {
    let tinted = style.tint(crate::map_make::HIGHGROUND_LINE, LINE_SRGB);
    pick_tinted_material(pak, LINE_MATERIAL, tinted, srgb_to_linear(tinted))
}

/// Inject any `RibbonMesh` as its own compiled `.vmdl_c` static worldnode mesh into `entries`,
/// registering it in `maps/dota/worldnodes/n0.vwnod_c` and `maps/dota.vmap_c`.
pub fn inject_ribbon_layer(
    entries: &mut Vec<Entry>,
    mesh: &RibbonMesh,
    model_path: &str,
    material: Option<&LineMaterial>,
    fallback_linear: [f64; 3],
) -> Result<(), String> {
    let template = entries
        .iter()
        .filter(|e| {
            e.path().starts_with("maps/dota/worldnodes/")
                && e.path().contains("mesh_overlay")
                && e.path().ends_with(".vmdl_c")
        })
        .find(|e| is_good_template(&e.data))
        .or_else(|| {
            entries
                .iter()
                .filter(|e| e.path().starts_with("maps/dota/worldnodes/") && e.path().ends_with(".vmdl_c"))
                .find(|e| is_good_template(&e.data))
        })
        .map(|e| e.data.to_vec())
        .ok_or("highground: no compatible worldnode mesh template found in map")?;

    let fallback =
        LineMaterial { path: FALLBACK_MATERIAL.to_string(), bytes: None, overlay: true, tint_linear: fallback_linear };
    let mat = material.unwrap_or(&fallback);
    let vmdl = make_line_vmdl(&template, mesh, model_path, &mat.path, mat.tint_linear, UP_NORMAL_BYTES)?;

    let vwnod_idx = entries
        .iter()
        .position(|e| e.path().eq_ignore_ascii_case("maps/dota/worldnodes/n0.vwnod_c"))
        .ok_or("highground: maps/dota/worldnodes/n0.vwnod_c not found")?;
    let patched_vwnod = inject_into_worldnode(&entries[vwnod_idx].data, model_path, mat.overlay)?;
    entries[vwnod_idx] = entry_at("maps/dota/worldnodes/n0.vwnod_c", patched_vwnod.into());

    if let Some(vmap_idx) = entries.iter().position(|e| e.path().eq_ignore_ascii_case("maps/dota.vmap_c")) {
        if let Ok(patched_vmap) = resource::with_references(&entries[vmap_idx].data, &[model_path]) {
            entries[vmap_idx] = entry_at("maps/dota.vmap_c", patched_vmap.into());
        }
    }

    let model_compiled = format!("{model_path}_c");
    entries.retain(|e| !e.path().eq_ignore_ascii_case(&model_compiled));
    entries.push(entry_at(&model_compiled, vmdl.into()));
    if let Some(mat_bytes) = &mat.bytes {
        let compiled_mat = format!("{}_c", mat.path);
        entries.retain(|e| !e.path().eq_ignore_ascii_case(&compiled_mat));
        entries.push(entry_at(&compiled_mat, mat_bytes.clone().into()));
    }
    Ok(())
}

/// Inject the derived high-ground boundary ribbons into the map entries being built by `build_map`.
/// Reads `maps/dota.vhcg` and `maps/dota.gnv` from the built map (falling back to `default_map`
/// when a custom terrain archive lacks them), builds `mm_highground_line.vmdl_c`, and adds it to
/// `maps/dota/worldnodes/n0.vwnod_c` and `maps/dota.vmap_c`. Returns how many polylines were drawn.
pub fn add_highground_line(
    entries: &mut Vec<Entry>,
    default_map: &Index,
    material: Option<&LineMaterial>,
    style: &LineStyle,
) -> Result<usize, String> {
    let read_entry = |entries: &[Entry], path: &str| -> Option<Vec<u8>> {
        entries
            .iter()
            .find(|e| e.path().eq_ignore_ascii_case(path))
            .map(|e| e.data.to_vec())
            .or_else(|| default_map.read(path).ok().flatten())
    };
    let vhcg_bytes = read_entry(entries, "maps/dota.vhcg").ok_or("highground: maps/dota.vhcg not found")?;
    let gnv_bytes = read_entry(entries, "maps/dota.gnv").ok_or("highground: maps/dota.gnv not found")?;
    let vhcg = HeightGrid::parse(&vhcg_bytes)?;
    let gnv = GridNav::parse(&gnv_bytes)?;
    let lines = derive_edges(&vhcg, &gnv);
    if lines.is_empty() {
        return Ok(0);
    }
    let mesh = build_ribbon_mesh(&lines, &vhcg, style.half_width(RIBBON_HALF_WIDTH));
    let fallback_linear = srgb_to_linear(style.tint(crate::map_make::HIGHGROUND_LINE, LINE_SRGB));
    inject_ribbon_layer(entries, &mesh, MODEL_PATH, material, fallback_linear)?;
    Ok(lines.len())
}
