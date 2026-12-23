//! Ground rings around placed Observer and Sentry wards: yellow at Observer vision radius (1600)
//! and blue at Sentry true-sight radius (1050), read from the game's unit and item scripts.
//!
//! Each ward carries a stock ambient particle (`ward.vpcf` for Observer, `ward_true_sight.vpcf` for
//! Sentry). We ship both stock files unchanged except for one extra child in `m_Children` pointing
//! at a ring particle built from `range_display_grnd.vpcf_c`. Because these are plain compiled
//! particles, they live in a generated pak in the language folder (`generated_pak.rs`) and need no
//! item-table patch.

use std::path::Path;

use indexmap::IndexMap;
use serde_json::{json, Value as Json};

use crate::generated_pak::{files_json, files_of, swap_pak, write_pak};
use crate::i18n::t;
use crate::installer::Installer;
use crate::kv::{self, Bounds};
use crate::kv3::{self, Block, Element, Node, Value};
use crate::library::Library;
use crate::resource;
use crate::vpk::{self, Entry};

pub const OBSERVER_WARD_PATH: &str = "particles/items2_fx/ward.vpcf_c";
pub const SENTRY_WARD_PATH: &str = "particles/items2_fx/ward_true_sight.vpcf_c";
pub const RING_TEMPLATE_PATH: &str = "particles/ui_mouseactions/range_display_grnd.vpcf_c";

pub const OBSERVER_RING_REF: &str = "particles/d2mm/ward_ring_observer.vpcf";
pub const OBSERVER_RING_PATH: &str = "particles/d2mm/ward_ring_observer.vpcf_c";
pub const SENTRY_RING_REF: &str = "particles/d2mm/ward_ring_sentry.vpcf";
pub const SENTRY_RING_PATH: &str = "particles/d2mm/ward_ring_sentry.vpcf_c";

pub const UNITS_SCRIPT_PATH: &str = "scripts/npc/npc_units.txt";
pub const ITEMS_SCRIPT_PATH: &str = "scripts/npc/items.txt";

pub const DEFAULT_OBSERVER_RADIUS: f64 = 1600.0;
pub const DEFAULT_SENTRY_RADIUS: f64 = 1050.0;

pub const OBSERVER_COLOR: [i32; 4] = [255, 214, 40, 85];
pub const SENTRY_COLOR: [i32; 4] = [60, 150, 255, 85];

/// Full width of the rope in world units (stock `C_OP_RenderRopes` keeps `m_flRadiusScale = 0.5`).
pub const RING_THICKNESS: f64 = 7.0;
/// Height above the ground so the depth-tested rope clears terrain bumps and map marks (8..11.5)
/// while staying below units and tree blocks.
pub const RING_GROUND_OFFSET: f64 = 12.0;

/// KV3 type tags matching Valve's compiled `vpcf45` particles.
const KV3_DOUBLE: u8 = 5;
const KV3_OBJECT: u8 = 9;
const KV3_ARRAY_TYPED: u8 = 10;
const KV3_INT32: u8 = 11;
const KV3_BOOL_TRUE: u8 = 13;
const KV3_RESOURCE_FLAG: u8 = 1;

fn io(e: std::io::Error) -> String {
    e.to_string()
}

fn kv_int32(v: i32) -> Node {
    Node::new(Value::Number { ty: KV3_INT32, cell: None, type_at: None, raw: Some(v.to_le_bytes().to_vec().into()) })
}

fn kv_f64(v: f64) -> Node {
    Node::new(Value::Number { ty: KV3_DOUBLE, cell: None, type_at: None, raw: Some(v.to_le_bytes().to_vec().into()) })
}

fn kv_bool_true() -> Node {
    Node::new(Value::Other { ty: KV3_BOOL_TRUE, value: None })
}

fn kv_literal(v: f64) -> Node {
    let mut m = IndexMap::new();
    m.insert("m_nType".to_string(), Node::new(Value::Str("PF_TYPE_LITERAL".into())));
    m.insert("m_flLiteralValue".to_string(), kv_f64(v));
    Node::new(Value::Object(m.into()))
}

fn kv_int32_array(vals: &[i32]) -> Node {
    Node::new(Value::Array {
        items: vals.iter().map(|&v| kv_int32(v)).collect(),
        element: Some(Element { ty: KV3_INT32, flag: 0 }),
        ty: KV3_ARRAY_TYPED,
    })
}

fn kv_f64_array(vals: &[f64]) -> Node {
    Node::new(Value::Array {
        items: vals.iter().map(|&v| kv_f64(v)).collect(),
        element: Some(Element { ty: KV3_DOUBLE, flag: 0 }),
        ty: KV3_ARRAY_TYPED,
    })
}

fn class_of(n: &Node) -> &str {
    n.get("_class").and_then(Node::as_str).unwrap_or("")
}

/// Number of orbit segments around a ring of `radius` units (~100 units per ground-snapped vertex).
pub fn ring_segments(radius: f64) -> i32 {
    (radius * 0.06).round().clamp(64.0, 128.0) as i32
}

/// Comment-aware `{ ... }` bounds for NPC scripts, which carry inline `//` comments that may contain braces.
fn script_block_bounds(text: &[u8], from: usize) -> Option<Bounds> {
    let mut i = kv::skip_gap(text, from);
    while i < text.len() && text[i] != b'{' {
        if text[i] == b'"' {
            let end = memchr::memchr(b'"', &text[i + 1..])?;
            i += end + 2;
        } else {
            i += 1;
        }
        i = kv::skip_gap(text, i);
    }
    if i >= text.len() || text[i] != b'{' {
        return None;
    }
    let open = i;
    let mut depth = 0i32;
    while i < text.len() {
        i = kv::skip_gap(text, i);
        if i >= text.len() {
            break;
        }
        match text[i] {
            b'"' => {
                let end = memchr::memchr(b'"', &text[i + 1..])?;
                i += end + 2;
            }
            b'{' => {
                depth += 1;
                i += 1;
            }
            b'}' => {
                depth -= 1;
                i += 1;
                if depth == 0 {
                    return Some((open, i));
                }
            }
            _ => i += 1,
        }
    }
    None
}

/// Walk direct children of a KV1 block, skipping `//` comments when matching nested block bounds.
fn script_find_child<'a>(text: &'a [u8], bounds: Bounds, want: &[u8]) -> Option<(Option<&'a [u8]>, Option<Bounds>)> {
    let mut i = bounds.0 + 1;
    let limit = bounds.1.saturating_sub(1);
    while i < limit {
        let Some((key, _, next)) = kv::read_token(text, i).ok()? else { break };
        let j = kv::skip_gap(text, next);
        if j >= limit {
            break;
        }
        if text[j] == b'{' {
            let body = script_block_bounds(text, j)?;
            if key.eq_ignore_ascii_case(want) {
                return Some((None, Some(body)));
            }
            i = body.1;
        } else {
            let Some((val, _, after)) = kv::read_token(text, j).ok()? else { break };
            if key.eq_ignore_ascii_case(want) {
                return Some((Some(val), None));
            }
            i = after;
        }
    }
    None
}

fn parse_positive(bytes: &[u8]) -> Option<f64> {
    let s = std::str::from_utf8(bytes).ok()?.trim();
    let v: f64 = s.split_whitespace().next()?.parse().ok()?;
    (v.is_finite() && v > 0.0).then_some(v)
}

/// Read an entry inside `AbilityValues`, accepting either `"key" "1050"` or `"key" { "value" "1050" }`.
fn ability_value(text: &[u8], item_key: &[u8], value_key: &[u8]) -> Option<f64> {
    let root = script_block_bounds(text, 0)?;
    let (_, item) = script_find_child(text, root, item_key)?;
    let (_, av) = script_find_child(text, item?, b"AbilityValues")?;
    let (val, sub) = script_find_child(text, av?, value_key)?;
    if let Some(v) = val {
        return parse_positive(v);
    }
    let (v, _) = script_find_child(text, sub?, b"value")?;
    parse_positive(v?)
}

/// Read a flat numeric property on a unit in `npc_units.txt`.
fn unit_value(text: &[u8], unit_key: &[u8], prop_key: &[u8]) -> Option<f64> {
    let root = script_block_bounds(text, 0)?;
    let (_, unit) = script_find_child(text, root, unit_key)?;
    let (val, _) = script_find_child(text, unit?, prop_key)?;
    parse_positive(val?)
}

/// Observer vision radius and Sentry true-sight radius read from the game's scripts, with defaults
/// when a script is missing or unreadable.
pub fn read_radii(read: &dyn Fn(&str) -> Option<Vec<u8>>) -> (f64, f64) {
    let units = read(UNITS_SCRIPT_PATH);
    let items = read(ITEMS_SCRIPT_PATH);
    let observer = units
        .as_deref()
        .and_then(|t| unit_value(t, b"npc_dota_observer_wards", b"VisionDaytimeRange"))
        .or_else(|| items.as_deref().and_then(|t| ability_value(t, b"item_ward_observer", b"vision_range_tooltip")))
        .unwrap_or(DEFAULT_OBSERVER_RADIUS);
    let sentry = items
        .as_deref()
        .and_then(|t| ability_value(t, b"item_ward_sentry", b"true_sight_range"))
        .unwrap_or(DEFAULT_SENTRY_RADIUS);
    (observer, sentry)
}

fn is_decay_operator(n: &Node) -> bool {
    class_of(n).ends_with("Decay")
}

fn is_lifespan_initializer(kv: &Block, n: &Node) -> bool {
    let cls = class_of(n);
    if cls == "C_INIT_RandomLifeTime" {
        return true;
    }
    cls == "C_INIT_InitFloat" && n.get("m_nOutputField").and_then(|f| kv.number_of(f)) == Some(1.0)
}

/// Build a compiled ground-ring `.vpcf_c` from the stock `range_display_grnd.vpcf_c`:
/// fixed literal radius, colour, raised ground-snapped point count closed back onto point 0,
/// readable line thickness, expanded bounds so the ring does not pop out when the ward is off-screen,
/// and no decay/lifespan so it lasts as long as its parent ward system.
pub fn build_ring(template: &[u8], radius: f64, color: [i32; 4]) -> Result<Vec<u8>, String> {
    if !radius.is_finite() || radius <= 0.0 {
        return Err(format!("ward rings: invalid radius {radius}"));
    }
    let data = resource::data_block(template).map_err(|e| e.to_string())?;
    let mut kv = kv3::read(data).map_err(|e| e.to_string())?;
    let segments = ring_segments(radius);
    // One extra point closes the rope: with m_bEvenDistribution, particle `segments` lands at 2*pi == 0.
    let points = segments + 1;

    let mut root = std::mem::replace(&mut kv.root, Node::new(Value::Other { ty: 1, value: None }));
    let res = (|| -> Result<(), String> {
        let Value::Object(map) = &mut root.value else {
            return Err("ward rings: template root is not an object".into());
        };
        map.insert("m_nMaxParticles".into(), kv_int32(points));
        map.insert("m_flConstantRadius".into(), kv_f64(RING_THICKNESS));
        map.insert("m_ConstantColor".into(), kv_int32_array(&color));
        // An observer ring is 3200 units across; keep it from frustum-culling when the ward sits off-screen.
        let bound = radius + 64.0;
        map.insert("m_flCullRadius".into(), kv_f64(-1.0));
        map.insert("m_BoundingBoxMin".into(), kv_f64_array(&[-bound, -bound, -512.0]));
        map.insert("m_BoundingBoxMax".into(), kv_f64_array(&[bound, bound, 512.0]));

        if let Some(Node { value: Value::Array { items, .. }, .. }) = map.get_mut("m_Operators") {
            items.retain(|n| !is_decay_operator(n));
            for op in items.iter_mut() {
                if class_of(op) == "C_OP_MovementPlaceOnGround" {
                    if let Value::Object(m) = &mut op.value {
                        // Reach from high ward cliffs all the way down to river elevation, sitting
                        // just above ground bumps and map marks so depth testing keeps units on top.
                        m.insert("m_flOffset".into(), kv_f64(RING_GROUND_OFFSET));
                        m.insert("m_flMaxTraceLength".into(), kv_f64(1536.0));
                        m.insert("m_flTraceOffset".into(), kv_f64(768.0));
                    }
                }
            }
        }

        // The template darkens the ground (MOD2X) with Z-buffering disabled so it draws on top of
        // everything. Clearing both gives an alpha-blended ring that depth-tests under heroes and
        // props (matching stock ground rings like `sentry_ward_range` and `ward_true_sight_b`).
        if let Some(Node { value: Value::Array { items, .. }, .. }) = map.get_mut("m_Renderers") {
            for r in items.iter_mut() {
                if let Value::Object(m) = &mut r.value {
                    m.shift_remove("m_nOutputBlendMode");
                    m.shift_remove("m_bDisableZBuffering");
                }
            }
        }

        let mut saw_ring_wave = false;
        if let Some(Node { value: Value::Array { items, .. }, .. }) = map.get_mut("m_Initializers") {
            items.retain(|n| !is_lifespan_initializer(&kv, n));
            for init in items.iter_mut() {
                if class_of(init) == "C_INIT_RingWave" {
                    saw_ring_wave = true;
                    if let Value::Object(m) = &mut init.value {
                        m.insert("m_bEvenDistribution".into(), kv_bool_true());
                        m.insert("m_flParticlesPerOrbit".into(), kv_f64(f64::from(segments)));
                        m.insert("m_flInitialRadius".into(), kv_literal(radius));
                        // Drop stock CP1 reads: ward.vpcf and ward_true_sight.vpcf write their own CP1.
                        m.insert("m_flThickness".into(), kv_literal(0.0));
                        m.insert("m_flInitialSpeedMin".into(), kv_literal(0.0));
                        m.insert("m_flInitialSpeedMax".into(), kv_literal(0.0));
                    }
                }
            }
        }
        if !saw_ring_wave {
            return Err("ward rings: template has no C_INIT_RingWave".into());
        }

        let mut saw_emitter = false;
        if let Some(Node { value: Value::Array { items, .. }, .. }) = map.get_mut("m_Emitters") {
            for em in items.iter_mut() {
                if class_of(em) == "C_OP_InstantaneousEmitter" {
                    saw_emitter = true;
                    if let Value::Object(m) = &mut em.value {
                        m.insert("m_nParticlesToEmit".into(), kv_literal(f64::from(points)));
                    }
                }
            }
        }
        if !saw_emitter {
            return Err("ward rings: template has no C_OP_InstantaneousEmitter".into());
        }
        Ok(())
    })();
    kv.root = root;
    res?;

    let next = kv3::write(&kv).map_err(|e| e.to_string())?;
    resource::replace(template, "DATA", 0, &next).map_err(|e| e.to_string())
}

/// Return `ward_vpcf` unchanged except for one more child in `m_Children` pointing to `child_ref`
/// (without `_c`), registered in `RERL`. Idempotent when `child_ref` is already listed.
pub fn attach_child(ward_vpcf: &[u8], child_ref: &str) -> Result<Vec<u8>, String> {
    let child_ref = child_ref.strip_suffix("_c").unwrap_or(child_ref);
    let data = resource::data_block(ward_vpcf).map_err(|e| e.to_string())?;
    let mut kv = kv3::read(data).map_err(|e| e.to_string())?;

    let Value::Object(map) = &mut kv.root.value else {
        return Err("ward rings: ward particle root is not an object".into());
    };
    let flag = map
        .get("m_Children")
        .and_then(|c| c.items().iter().find_map(|x| x.get("m_ChildRef").map(|r| r.flag)))
        .filter(|&f| f != 0)
        .unwrap_or(KV3_RESOURCE_FLAG);

    let already = map
        .get("m_Children")
        .is_some_and(|c| c.items().iter().any(|x| x.get("m_ChildRef").and_then(Node::as_str) == Some(child_ref)));
    if !already {
        let mut entry = IndexMap::new();
        entry.insert("m_ChildRef".to_string(), Node { value: Value::Str(child_ref.to_string()), flag });
        let child_node = Node::new(Value::Object(entry.into()));
        match map.get_mut("m_Children") {
            Some(Node { value: Value::Array { items, .. }, .. }) => items.push(child_node),
            _ => {
                map.insert(
                    "m_Children".into(),
                    Node::new(Value::Array {
                        items: vec![child_node],
                        element: Some(Element { ty: KV3_OBJECT, flag: 0 }),
                        ty: KV3_ARRAY_TYPED,
                    }),
                );
            }
        }
    }

    let next = kv3::write(&kv).map_err(|e| e.to_string())?;
    let replaced = resource::replace(ward_vpcf, "DATA", 0, &next).map_err(|e| e.to_string())?;
    resource::with_references(&replaced, &[child_ref]).map_err(|e| e.to_string())
}

/// Build the four compiled particle files (two rings + two ward parents) from `read`.
pub fn build_files(read: &dyn Fn(&str) -> Option<Vec<u8>>) -> Result<Vec<(String, Vec<u8>)>, String> {
    let missing = |p: &str| t("В игре нет файла {0}", &[json!(p)]);
    let template = read(RING_TEMPLATE_PATH).ok_or_else(|| missing(RING_TEMPLATE_PATH))?;
    let obs_ward_raw = read(OBSERVER_WARD_PATH).ok_or_else(|| missing(OBSERVER_WARD_PATH))?;
    let sen_ward_raw = read(SENTRY_WARD_PATH).ok_or_else(|| missing(SENTRY_WARD_PATH))?;

    let (obs_radius, sen_radius) = read_radii(read);
    let obs_ring = build_ring(&template, obs_radius, OBSERVER_COLOR)?;
    let sen_ring = build_ring(&template, sen_radius, SENTRY_COLOR)?;
    let obs_ward = attach_child(&obs_ward_raw, OBSERVER_RING_REF)?;
    let sen_ward = attach_child(&sen_ward_raw, SENTRY_RING_REF)?;

    Ok(vec![
        (OBSERVER_RING_PATH.to_string(), obs_ring),
        (SENTRY_RING_PATH.to_string(), sen_ring),
        (OBSERVER_WARD_PATH.to_string(), obs_ward),
        (SENTRY_WARD_PATH.to_string(), sen_ward),
    ])
}

/// Pack the four ward-ring files into a single VPK.
pub fn build_vpk(read: &dyn Fn(&str) -> Option<Vec<u8>>) -> Result<Vec<u8>, String> {
    let files = build_files(read)?;
    let entries: Vec<Entry> = files.into_iter().map(|(p, b)| vpk::entry_at(&p, b.into())).collect();
    Ok(vpk::build(&entries))
}

/// Whether a library record is the generated ward-rings pak.
pub fn is_record(rec: &Json) -> bool {
    rec.get("generated").and_then(|g| g.get("wardRings")) == Some(&Json::Bool(true))
}

fn mine(lib: &Library) -> Option<Json> {
    lib.list().iter().find(|r| is_record(r)).cloned()
}

fn build_from_game(game: &Path) -> Result<Vec<u8>, String> {
    let ix = crate::vpk_shared::shared_index(&game.join("dota").join("pak01_dir.vpk")).map_err(|e| e.to_string())?;
    build_vpk(&|p| ix.read(p).ok().flatten())
}

fn put(game: &Path, inst: &Installer, lib: &mut Library, keep_off: bool) -> Result<Json, String> {
    let vpk = build_from_game(game)?;
    let name = t("Кольца обзора у вардов", &[]);
    let g = json!({ "wardRings": true });
    if let Some(old) = mine(lib) {
        let off = keep_off && old.get("enabled") == Some(&Json::Bool(false));
        let files = swap_pak(inst, &old, &vpk, off)?;
        let fields = json!({
            "name": name, "files": files_json(&files), "generated": g, "enabled": !off,
            "updatedAt": crate::js::json_number(crate::library::now()),
        });
        return Ok(lib.update(&old["id"], &fields, None).map_err(io)?.unwrap_or(Json::Null));
    }
    let files = write_pak(inst, &vpk)?;
    let new = json!({
        "name": name, "categoryId": "imported", "styleLabel": null, "fileRef": null, "preview": null,
        "files": files_json(&files),
    });
    let made = lib.add(&new, None).map_err(io)?;
    Ok(lib.update(&made["id"], &json!({ "generated": g }), None).map_err(io)?.unwrap_or(Json::Null))
}

fn clear(inst: &Installer, lib: &mut Library) -> Result<(), String> {
    let Some(rec) = mine(lib) else { return Ok(()) };
    let files = files_of(&rec);
    let id = rec.get("id").map(crate::js::string);
    inst.remove(&files, id.as_deref(), rec.get("enabled") != Some(&Json::Bool(false)))?;
    lib.remove_record(&rec["id"], None).map_err(io)
}

/// Apply the `wardRings` setting: write/enable the generated pak when `on`, remove it when off.
pub fn sync(
    game: Option<&Path>,
    inst: &Installer,
    lib: &mut Library,
    on: bool,
    log: &mut dyn FnMut(String),
) -> Result<(), String> {
    if !on {
        clear(inst, lib)?;
        log("ward rings: off".into());
        return Ok(());
    }
    let game = game.ok_or_else(|| t("Не указана папка игры", &[]))?;
    put(game, inst, lib, false)?;
    log("ward rings: on".into());
    Ok(())
}

/// Reconcile a deferred toggle from while Dota was running or before the game path was set.
/// Leaves a manually disabled record alone when the setting is off.
pub fn reconcile(
    game: Option<&Path>,
    inst: &Installer,
    lib: &mut Library,
    on: bool,
    log: &mut dyn FnMut(String),
) -> Result<(), String> {
    let existing = mine(lib);
    let active = existing.as_ref().is_some_and(|r| r.get("enabled") != Some(&Json::Bool(false)));
    match (on, active) {
        (true, false) if game.is_some() => sync(game, inst, lib, true, log),
        (false, true) => sync(game, inst, lib, false, log),
        _ => Ok(()),
    }
}

/// Rebuild the ward-rings pak after a Dota update or missing/stale generated file.
pub fn rebuild(
    game: Option<&Path>,
    inst: &Installer,
    lib: &mut Library,
    ids: &[String],
    log: &mut dyn FnMut(String),
) -> Vec<String> {
    let Some(rec) = mine(lib) else { return Vec::new() };
    let id = rec.get("id").map(crate::js::string).unwrap_or_default();
    if !ids.contains(&id) {
        return Vec::new();
    }
    let Some(game) = game else { return Vec::new() };
    match put(game, inst, lib, true) {
        Ok(_) => {
            log("ward rings: rebuilt from game files".into());
            vec![id]
        }
        Err(e) => {
            log(format!("ward rings: could not rebuild: {e}"));
            Vec::new()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn make_rerl(names: &[&str]) -> Vec<u8> {
        let mut base = resource::made(&[("RERL", vec![8, 0, 0, 0, 0, 0, 0, 0]), ("DATA", vec![])]);
        let list: Vec<String> = names.iter().map(|s| (*s).to_string()).collect();
        base = resource::set_references(&base, &list).unwrap();
        resource::data(&base, "RERL", 0).unwrap().to_vec()
    }

    /// Minimal compiled particle shaped like stock `range_display_grnd.vpcf_c`.
    fn synthetic_range_template() -> Vec<u8> {
        let mut cp_param = IndexMap::new();
        cp_param.insert("m_nType".into(), Node::new(Value::Str("PF_TYPE_CONTROL_POINT_COMPONENT".into())));
        cp_param.insert("m_nControlPoint".into(), kv_int32(1));
        cp_param.insert("m_nVectorComponent".into(), kv_int32(0));
        let cp_node = Node::new(Value::Object(cp_param.into()));

        let mut ring_wave = IndexMap::new();
        ring_wave.insert("_class".into(), Node::new(Value::Str("C_INIT_RingWave".into())));
        ring_wave.insert("m_bEvenDistribution".into(), kv_bool_true());
        ring_wave.insert("m_flParticlesPerOrbit".into(), kv_f64(23.0));
        ring_wave.insert("m_flInitialRadius".into(), cp_node.clone());
        ring_wave.insert("m_flThickness".into(), cp_node.clone());
        ring_wave.insert("m_flInitialSpeedMin".into(), cp_node.clone());
        ring_wave.insert("m_flInitialSpeedMax".into(), cp_node);

        let mut life_init = IndexMap::new();
        life_init.insert("_class".into(), Node::new(Value::Str("C_INIT_InitFloat".into())));
        life_init.insert("m_nOutputField".into(), kv_int32(1));

        let mut decay = IndexMap::new();
        decay.insert("_class".into(), Node::new(Value::Str("C_OP_Decay".into())));
        decay.insert("m_nOpEndCapState".into(), Node::new(Value::Str("PARTICLE_ENDCAP_ENDCAP_ON".into())));

        let mut ground = IndexMap::new();
        ground.insert("_class".into(), Node::new(Value::Str("C_OP_MovementPlaceOnGround".into())));
        ground.insert("m_flOffset".into(), kv_f64(5.0));
        ground.insert("m_flMaxTraceLength".into(), kv_f64(768.0));
        ground.insert("m_flTraceOffset".into(), kv_f64(384.0));

        let mut basic = IndexMap::new();
        basic.insert("_class".into(), Node::new(Value::Str("C_OP_BasicMovement".into())));

        let mut lock = IndexMap::new();
        lock.insert("_class".into(), Node::new(Value::Str("C_OP_PositionLock".into())));

        let mut emitter = IndexMap::new();
        emitter.insert("_class".into(), Node::new(Value::Str("C_OP_InstantaneousEmitter".into())));
        emitter.insert("m_nParticlesToEmit".into(), kv_literal(24.0));

        let mut renderer = IndexMap::new();
        renderer.insert("_class".into(), Node::new(Value::Str("C_OP_RenderRopes".into())));
        renderer.insert("m_flRadiusScale".into(), kv_f64(0.5));
        renderer.insert("m_bDisableZBuffering".into(), kv_bool_true());
        renderer.insert("m_nOutputBlendMode".into(), Node::new(Value::Str("PARTICLE_OUTPUT_BLEND_MODE_MOD2X".into())));

        let obj_arr = |items: Vec<Node>| {
            Node::new(Value::Array { items, element: Some(Element { ty: KV3_OBJECT, flag: 0 }), ty: KV3_ARRAY_TYPED })
        };

        let mut root = IndexMap::new();
        root.insert("_class".into(), Node::new(Value::Str("CParticleSystemDefinition".into())));
        root.insert("m_nMaxParticles".into(), kv_int32(32));
        root.insert("m_flConstantRadius".into(), kv_f64(6.0));
        root.insert("m_ConstantColor".into(), kv_int32_array(&[76, 193, 82, 255]));
        root.insert("m_Renderers".into(), obj_arr(vec![Node::new(Value::Object(renderer.into()))]));
        root.insert(
            "m_Operators".into(),
            obj_arr(vec![
                Node::new(Value::Object(basic.into())),
                Node::new(Value::Object(lock.into())),
                Node::new(Value::Object(decay.into())),
                Node::new(Value::Object(ground.into())),
            ]),
        );
        root.insert(
            "m_Initializers".into(),
            obj_arr(vec![Node::new(Value::Object(ring_wave.into())), Node::new(Value::Object(life_init.into()))]),
        );
        root.insert("m_Emitters".into(), obj_arr(vec![Node::new(Value::Object(emitter.into()))]));

        let data = kv3::write(&Block::made(Node::new(Value::Object(root.into())))).unwrap();
        resource::made(&[("RERL", make_rerl(&["materials/particle/beam_generic_2.vtex"])), ("DATA", data)])
    }

    /// Minimal compiled ward particle with one stock child in `m_Children`.
    fn synthetic_ward(stock_children: &[&str]) -> Vec<u8> {
        let children: Vec<Node> = stock_children
            .iter()
            .map(|c| {
                let mut m = IndexMap::new();
                m.insert("m_ChildRef".into(), Node { value: Value::Str((*c).to_string()), flag: KV3_RESOURCE_FLAG });
                Node::new(Value::Object(m.into()))
            })
            .collect();
        let mut root = IndexMap::new();
        root.insert("_class".into(), Node::new(Value::Str("CParticleSystemDefinition".into())));
        root.insert(
            "m_Children".into(),
            Node::new(Value::Array {
                items: children,
                element: Some(Element { ty: KV3_OBJECT, flag: 0 }),
                ty: KV3_ARRAY_TYPED,
            }),
        );
        let data = kv3::write(&Block::made(Node::new(Value::Object(root.into())))).unwrap();
        resource::made(&[("RERL", make_rerl(stock_children)), ("DATA", data)])
    }

    fn verify_ring(bytes: &[u8], expected_radius: f64, expected_color: [i32; 4]) {
        let kv = kv3::read(resource::data_block(bytes).unwrap()).unwrap();
        let segments = ring_segments(expected_radius);
        let points = segments + 1;

        assert_eq!(kv.number_of(kv.root.get("m_nMaxParticles").unwrap()), Some(f64::from(points)));
        let thickness = kv.number_of(kv.root.get("m_flConstantRadius").unwrap()).unwrap();
        assert!((6.0..=8.0).contains(&thickness), "unexpected thickness {thickness}");
        let color: Vec<i32> =
            kv.root.get("m_ConstantColor").unwrap().items().iter().map(|n| kv.number_of(n).unwrap() as i32).collect();
        assert_eq!(color, expected_color);
        assert_eq!(kv.number_of(kv.root.get("m_flCullRadius").unwrap()), Some(-1.0));

        let renderers = kv.root.get("m_Renderers").unwrap().items();
        assert!(!renderers.is_empty(), "ring must keep its renderer");
        for r in renderers {
            assert!(r.get("m_bDisableZBuffering").is_none(), "ring renderer must depth-test under units");
            assert!(r.get("m_nOutputBlendMode").is_none(), "ring renderer must clear MOD2X blend");
        }

        let ops = kv.root.get("m_Operators").unwrap().items();
        assert!(!ops.iter().any(is_decay_operator), "ring must have no decay operator");
        let ground = ops.iter().find(|o| class_of(o) == "C_OP_MovementPlaceOnGround").expect("MovementPlaceOnGround");
        assert_eq!(kv.number_of(ground.get("m_flOffset").unwrap()), Some(RING_GROUND_OFFSET));

        let inits = kv.root.get("m_Initializers").unwrap().items();
        assert!(!inits.iter().any(|i| is_lifespan_initializer(&kv, i)), "ring must have no lifespan initializer");
        let rw = inits.iter().find(|i| class_of(i) == "C_INIT_RingWave").expect("RingWave");
        assert_eq!(kv.number_of(rw.get("m_flParticlesPerOrbit").unwrap()), Some(f64::from(segments)));
        let rad = rw.get("m_flInitialRadius").unwrap();
        assert_eq!(rad.get("m_nType").and_then(Node::as_str), Some("PF_TYPE_LITERAL"));
        assert_eq!(kv.number_of(rad.get("m_flLiteralValue").unwrap()), Some(expected_radius));

        let em = kv
            .root
            .get("m_Emitters")
            .unwrap()
            .items()
            .iter()
            .find(|e| class_of(e) == "C_OP_InstantaneousEmitter")
            .expect("InstantaneousEmitter");
        let emit_n = em.get("m_nParticlesToEmit").unwrap();
        assert_eq!(emit_n.get("m_nType").and_then(Node::as_str), Some("PF_TYPE_LITERAL"));
        assert_eq!(kv.number_of(emit_n.get("m_flLiteralValue").unwrap()), Some(f64::from(points)));
    }

    #[test]
    fn builds_ring_with_literal_radius_color_no_decay_and_closed_orbit() {
        let tpl = synthetic_range_template();
        let obs = build_ring(&tpl, 1600.0, OBSERVER_COLOR).unwrap();
        verify_ring(&obs, 1600.0, OBSERVER_COLOR);

        let sen = build_ring(&tpl, 1050.0, SENTRY_COLOR).unwrap();
        verify_ring(&sen, 1050.0, SENTRY_COLOR);
    }

    #[test]
    fn attach_child_appends_ring_and_updates_rerl_idempotently() {
        let stock = synthetic_ward(&["particles/items2_fx/ward_b.vpcf"]);
        let patched = attach_child(&stock, OBSERVER_RING_REF).unwrap();
        let kv = kv3::read(resource::data_block(&patched).unwrap()).unwrap();
        let children: Vec<(&str, u8)> = kv
            .root
            .get("m_Children")
            .unwrap()
            .items()
            .iter()
            .map(|c| {
                let r = c.get("m_ChildRef").unwrap();
                (r.as_str().unwrap(), r.flag)
            })
            .collect();
        assert_eq!(
            children,
            vec![("particles/items2_fx/ward_b.vpcf", KV3_RESOURCE_FLAG), (OBSERVER_RING_REF, KV3_RESOURCE_FLAG),]
        );
        let refs = resource::references(&patched).unwrap();
        assert!(refs.iter().any(|r| r == "particles/items2_fx/ward_b.vpcf"));
        assert!(refs.iter().any(|r| r == OBSERVER_RING_REF));

        // Attaching the same child twice does not duplicate it.
        let again = attach_child(&patched, OBSERVER_RING_REF).unwrap();
        let kv2 = kv3::read(resource::data_block(&again).unwrap()).unwrap();
        assert_eq!(kv2.root.get("m_Children").unwrap().items().len(), 2);
    }

    #[test]
    fn reads_radii_from_scripts_with_fallbacks() {
        let units = br#""DOTAUnits"
{
	// comment with { stray brace
	"npc_dota_observer_wards"
	{
		"VisionDaytimeRange" "1750"
	}
}"#;
        let items = br#""DOTAAbilities"
{
	"item_ward_sentry"
	{
		"AbilityValues"
		{
			"true_sight_range"
			{
				"value" "1125"
			}
		}
	}
}"#;
        let read = |p: &str| match p {
            UNITS_SCRIPT_PATH => Some(units.to_vec()),
            ITEMS_SCRIPT_PATH => Some(items.to_vec()),
            _ => None,
        };
        assert_eq!(read_radii(&read), (1750.0, 1125.0));
        assert_eq!(read_radii(&|_| None), (DEFAULT_OBSERVER_RADIUS, DEFAULT_SENTRY_RADIUS));
    }

    #[test]
    fn sync_writes_rebuilds_and_clears_generated_pak() {
        let root = std::env::temp_dir().join(format!("mm-ward-rings-{}", uuid::Uuid::new_v4().simple()));
        let game = root.join("game");
        let ud = root.join("ud");
        std::fs::create_dir_all(game.join("dota")).unwrap();
        std::fs::create_dir_all(game.join("dota_russian")).unwrap();

        let pak01 = vpk::build(&[
            vpk::entry_at(RING_TEMPLATE_PATH, synthetic_range_template().into()),
            vpk::entry_at(OBSERVER_WARD_PATH, synthetic_ward(&["particles/items2_fx/ward_b.vpcf"]).into()),
            vpk::entry_at(SENTRY_WARD_PATH, synthetic_ward(&["particles/items2_fx/ward_true_sight_b.vpcf"]).into()),
        ]);
        std::fs::write(game.join("dota").join("pak01_dir.vpk"), pak01).unwrap();

        let inst = Installer::new(Some(game.clone()), "russian");
        let mut lib = Library::new(&ud);
        let mut logs = Vec::new();

        sync(Some(&game), &inst, &mut lib, true, &mut |m| logs.push(m)).unwrap();
        let rec = mine(&lib).expect("ward rings record created");
        assert!(is_record(&rec));
        let rel = rec["files"][0]["relPath"].as_str().unwrap().to_string();
        let pak_path = game.join("dota_russian").join(&rel);
        assert!(pak_path.is_file());

        let built = vpk::Index::open(&pak_path).unwrap();
        verify_ring(&built.read(OBSERVER_RING_PATH).unwrap().unwrap(), 1600.0, OBSERVER_COLOR);
        verify_ring(&built.read(SENTRY_RING_PATH).unwrap().unwrap(), 1050.0, SENTRY_COLOR);
        assert!(built.has(OBSERVER_WARD_PATH));
        assert!(built.has(SENTRY_WARD_PATH));

        // Rebuild keeps the same record id and slot.
        let id = rec["id"].as_str().unwrap().to_string();
        let rebuilt = rebuild(Some(&game), &inst, &mut lib, std::slice::from_ref(&id), &mut |_| {});
        assert_eq!(rebuilt, vec![id]);
        assert!(pak_path.is_file());

        // Turning off clears both pak and record.
        sync(Some(&game), &inst, &mut lib, false, &mut |_| {}).unwrap();
        assert!(mine(&lib).is_none());
        assert!(!pak_path.exists());

        // Reconcile applies a deferred turn-on, leaves a manually disabled record alone when off,
        // and clears a still-enabled record if the setting was turned off while Dota ran.
        reconcile(Some(&game), &inst, &mut lib, true, &mut |_| {}).unwrap();
        let rec = mine(&lib).expect("reconcile created record");
        lib.set_enabled(&rec["id"], false, None).unwrap();
        reconcile(Some(&game), &inst, &mut lib, false, &mut |_| {}).unwrap();
        assert!(mine(&lib).is_some(), "disabled record kept when setting is off");
        reconcile(Some(&game), &inst, &mut lib, true, &mut |_| {}).unwrap();
        assert_eq!(mine(&lib).unwrap().get("enabled"), Some(&json!(true)));
        reconcile(Some(&game), &inst, &mut lib, false, &mut |_| {}).unwrap();
        assert!(mine(&lib).is_none(), "active record removed when setting is off");

        let _ = std::fs::remove_dir_all(&root);
    }

    fn game_ro_pak01() -> Option<PathBuf> {
        let candidates = [
            std::env::var("MM_GAME_RO_PAK01").ok().map(PathBuf::from),
            Some(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../out/game-ro/pak01")),
            Some(PathBuf::from("out/game-ro/pak01")),
        ];
        candidates.into_iter().flatten().find(|p| p.is_dir())
    }

    #[test]
    fn real_game_files_build_valid_rings_and_ward_children() {
        let Some(base) = game_ro_pak01() else { return };
        let read = |rel: &str| std::fs::read(base.join(rel)).ok();
        let (obs_r, sen_r) = read_radii(&read);
        assert_eq!(obs_r, 1600.0);
        assert_eq!(sen_r, 1050.0);

        let files = build_files(&read).unwrap();
        assert_eq!(files.len(), 4);
        let by_path = |p: &str| files.iter().find(|(k, _)| k == p).map(|(_, v)| v.as_slice()).unwrap();

        verify_ring(by_path(OBSERVER_RING_PATH), obs_r, OBSERVER_COLOR);
        verify_ring(by_path(SENTRY_RING_PATH), sen_r, SENTRY_COLOR);

        let obs_kv = kv3::read(resource::data_block(by_path(OBSERVER_WARD_PATH)).unwrap()).unwrap();
        let obs_children: Vec<&str> = obs_kv
            .root
            .get("m_Children")
            .unwrap()
            .items()
            .iter()
            .filter_map(|c| c.get("m_ChildRef").and_then(Node::as_str))
            .collect();
        assert_eq!(obs_children, vec!["particles/items2_fx/ward_b.vpcf", OBSERVER_RING_REF]);
        assert!(resource::references(by_path(OBSERVER_WARD_PATH)).unwrap().iter().any(|r| r == OBSERVER_RING_REF));

        let sen_kv = kv3::read(resource::data_block(by_path(SENTRY_WARD_PATH)).unwrap()).unwrap();
        let sen_children: Vec<&str> = sen_kv
            .root
            .get("m_Children")
            .unwrap()
            .items()
            .iter()
            .filter_map(|c| c.get("m_ChildRef").and_then(Node::as_str))
            .collect();
        assert_eq!(
            sen_children,
            vec![
                "particles/items2_fx/ward_true_sight_b.vpcf",
                "particles/items2_fx/ward_true_sight_true_sight.vpcf",
                "particles/items2_fx/ward_true_sight_stickglow.vpcf",
                SENTRY_RING_REF,
            ]
        );
        assert!(resource::references(by_path(SENTRY_WARD_PATH)).unwrap().iter().any(|r| r == SENTRY_RING_REF));
    }
}
