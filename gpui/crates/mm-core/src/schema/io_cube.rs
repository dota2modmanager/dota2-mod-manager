//! Io's arcana, the Benevolent Companion. The ball of light every Io has comes from an item of his own
//! (536, his ambient effects), and the game draws no cube while the ball is there. Worn from the
//! player's items the game takes the ball away in its own code; an item put on by the app is Io's
//! stock head, so the block says it, the way his other two bodies do.

//!
//! Without the item table there is more to do: Io's stock head has no model, the app sews a pick with
//! no place of its own into the hero's body, and the game never draws Io's body. There the file of the
//! ball itself brings the item: a particle under it draws the item's model where Io stands.

use serde_json::{json, Value as Json};

use crate::kv::latin1;
use crate::loadout_pedestal::{boolean, double, get_mut, int32, items_mut, object, resource_name, set, text};
use crate::{kv3, resource};

const ORB: &str = "particles/units/heroes/hero_wisp/wisp_ambient.vpcf";
/// Its compiled file.
pub const ORB_FILE: &str = "particles/units/heroes/hero_wisp/wisp_ambient.vpcf_c";
const CUBE: &str = "particles/econ/items/wisp/wisp_ambient_ti7.vpcf";
const NOTHING: &str = "particles/error/null.vpcf";

/// The arcana's block with the ball replaced by nothing, or None for any other item's.
pub fn without_the_orb(block: &[u8]) -> Option<Vec<u8>> {
    let text = latin1(block);
    if !text.contains(CUBE) || text.contains(ORB) {
        return None;
    }
    let visuals = text.find("\"visuals\"")?;
    let at = visuals + text[visuals..].find('{')? + 1;
    let line = format!("\r\n\"asset_modifier\"\r\n{{\r\n\"type\" \"particle\"\r\n\"asset\" \"{ORB}\"\r\n\"modifier\" \"{NOTHING}\"\r\n}}");
    Some([&block[..at], line.as_bytes(), &block[at..]].concat())
}

pub const HERO: &str = "npc_dota_hero_wisp";
/// The control point the drawn model stands on, one none of Io's effects use.
const FEET: i32 = 40;
/// A particle draws a model turned from where the hero looks.
const TURN: f64 = 90.0;

/// A file made for the pick: its compiled path and its bytes.
pub type Made = (String, Vec<u8>);

fn err(e: impl ToString) -> String {
    e.to_string()
}

fn objects(list: Vec<Json>) -> Json {
    json!({ "kind": "array", "type": 10, "items": list, "element": { "type": 9, "flag": 0 } })
}

/// `list` at `key` of the object, made when it is not there.
fn push(o: &mut Json, key: &str, one: Json) {
    match get_mut(o, key).and_then(items_mut) {
        Some(list) if !list.is_empty() => list.push(one),
        _ => set(o, key, objects(vec![one])),
    }
}

/// The size the item gives its hero (`hero_scale`), 1 without one.
fn size_of(block: &[u8]) -> f64 {
    let text = latin1(block);
    let Some(at) = text.find("\"ModelScale\"").filter(|_| text.contains("\"hero_scale\"")) else { return 1.0 };
    let value = text[at + 12..].split('"').nth(1).and_then(|v| v.trim().parse::<f64>().ok());
    value.filter(|v| *v > 0.1 && *v < 5.0).unwrap_or(1.0)
}

/// Whether an effect's file starts other effects.
fn children_of(file: &[u8]) -> bool {
    let kv = resource::data(file, "DATA", 0).ok().and_then(|d| kv3::read(d).ok());
    kv.and_then(|kv| kv.root.get("m_Children").map(|c| !c.items().is_empty())).unwrap_or(false)
}

/// Where the cube's cards are around its middle, by the control point their glow hangs on.
const CARDS: [[f64; 3]; 6] =
    [[0.0, 0.0, 30.0], [0.0, 0.0, -30.0], [30.0, 0.0, 0.0], [0.0, -30.0, 0.0], [-30.0, 0.0, 0.0], [0.0, 30.0, 0.0]];

/// How far the middle of the cube is over the point Io is hit at.
const OVER_HITLOC: f64 = 15.0;

/// The glow of the cube's cards, hung around the middle of Io. The cards' own points came into his body
/// with the cube and stand still there, a body lower than where his motions hold him. The sparks born on
/// the cube's own surface (`trace`) are left out for the same reason.
pub fn with_glow_on_cards(file: &[u8]) -> Result<Vec<u8>, String> {
    let mut kv = kv3::read(resource::data(file, "DATA", 0).map_err(err)?).map_err(err)?;
    let mut o = kv.tree();
    if let Some(children) = get_mut(&mut o, "m_Children").and_then(items_mut) {
        children.retain(|c| !c.to_string().contains("ti7_trace"));
    }
    let drivers = (0..=CARDS.len()).map(|cp| {
        let mut d = vec![
            ("m_iControlPoint", int32(cp as i32)),
            ("m_iAttachType", text("PATTACH_POINT_FOLLOW")),
            ("m_attachmentName", text("attach_hitloc")),
            ("m_entityName", text("self")),
        ];
        if let Some(at) = cp.checked_sub(1).map(|i| CARDS[i]) {
            let offset = [at[0], at[1], at[2] + OVER_HITLOC].map(double);
            d.push(("m_vecOffset", json!({ "kind": "array", "type": 10, "items": offset, "element": { "type": 5, "flag": 0 } })));
        }
        object(d)
    });
    let config = object(vec![("m_name", text("preview")), ("m_drivers", objects(drivers.collect()))]);
    set(&mut o, "m_controlPointConfigurations", objects(vec![config]));
    kv.set_tree(&o).map_err(err)?;
    resource::replace(file, "DATA", 0, &kv3::write(&kv).map_err(err)?).map_err(err)
}

/// The files that draw a pick of Io's without the item table: a copy of its model as it is worn, the
/// particle that draws it, and the ball's file with that particle under it. `made`: the ball's file as
/// the pick has already changed it. None where the game has no such files.
pub fn drawn(
    model: &[u8],
    block: &[u8],
    token: &str,
    made: Option<Vec<u8>>,
    read: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> Result<Option<Vec<Made>>, String> {
    let orb_at = ORB_FILE.to_string();
    // an item that wants no ball at all (Madame Scrio) puts an empty file there: the game's is the base
    let made = made.filter(|f| children_of(f));
    let own = made.is_some();
    let (Some(orb), Some(base)) = (made.or_else(|| read(&orb_at)), read(crate::loadout_pedestal::PARTICLE_BASE)) else {
        return Ok(None);
    };
    let (body, draws) = (format!("models/mm_io/{token}.vmdl"), format!("particles/mm_io/{token}.vpcf"));

    let made = crate::loadout_pedestal::pedestal_particle(&base, &body, 0, 0.0, 0.0)?;
    let mut kv = kv3::read(resource::data(&made, "DATA", 0).map_err(err)?).map_err(err)?;
    let mut p = kv.tree();
    if let Some(r) = get_mut(&mut p, "m_Renderers").and_then(items_mut).and_then(|r| r.first_mut()) {
        set(r, "m_bAnimated", boolean(true));
        set(r, "m_bForceLoopingAnimation", boolean(true));
        set(r, "m_ActivityName", text("ACT_DOTA_IDLE"));
    }
    set(&mut p, "m_flConstantRadius", double(size_of(block)));
    set(
        &mut p,
        "m_Operators",
        objects(vec![
            object(vec![("_class", text("C_OP_PositionLock")), ("m_nControlPointNumber", int32(FEET))]),
            object(vec![
                ("_class", text("C_OP_RemapCPOrientationToYaw")),
                ("m_nCP", int32(FEET)),
                ("m_nFieldOutput", int32(12)),
                ("m_flRotOffset", double(TURN)),
            ]),
        ]),
    );
    set(
        &mut p,
        "m_Initializers",
        objects(vec![object(vec![
            ("_class", text("C_INIT_CreateWithinSphere")),
            ("m_nControlPointNumber", int32(FEET)),
        ])]),
    );
    kv.set_tree(&p).map_err(err)?;
    let particle = resource::replace(&made, "DATA", 0, &kv3::write(&kv).map_err(err)?).map_err(err)?;

    let mut kv = kv3::read(resource::data(&orb, "DATA", 0).map_err(err)?).map_err(err)?;
    let mut o = kv.tree();
    if !own {
        set(&mut o, "m_Children", objects(Vec::new()));
    }
    push(&mut o, "m_Children", object(vec![("m_ChildRef", resource_name(&draws))]));
    let feet = object(vec![
        ("m_iControlPoint", int32(FEET)),
        ("m_iAttachType", text("PATTACH_ABSORIGIN_FOLLOW")),
        ("m_entityName", text("parent")),
    ]);
    match get_mut(&mut o, "m_controlPointConfigurations").and_then(items_mut).and_then(|c| c.first_mut()) {
        Some(config) => push(config, "m_drivers", feet),
        None => {
            let config = object(vec![("m_name", text("preview")), ("m_drivers", objects(vec![feet]))]);
            set(&mut o, "m_controlPointConfigurations", objects(vec![config]));
        }
    }
    kv.set_tree(&o).map_err(err)?;
    let orb = resource::replace(&orb, "DATA", 0, &kv3::write(&kv).map_err(err)?).map_err(err)?;
    let orb = resource::with_references(&orb, &[&format!("{draws}_c")]).map_err(err)?;
    Ok(Some(vec![(format!("{body}_c"), model.to_vec()), (format!("{draws}_c"), particle), (orb_at, orb)]))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reported 2026-12-26: Io's arcana was on, and he stayed a ball of light.
    #[test]
    fn the_cube_takes_the_ball_away() {
        let block = |fx: &str| format!("\"639\" {{ \"visuals\" {{ \"asset_modifier\" {{ \"type\" \"particle_create\" \"modifier\" \"{fx}\" }} }} }}");
        let made = without_the_orb(block(CUBE).as_bytes()).unwrap();
        let text = latin1(&made);
        assert!(text.contains(ORB) && text.contains(NOTHING) && text.contains(CUBE), "{text}");
        assert!(crate::kv::block_bounds(&made, 0).is_ok());
        assert!(without_the_orb(&made).is_none(), "once is enough");
        assert!(without_the_orb(block("particles/a.vpcf").as_bytes()).is_none());
    }

    /// On the game's own files (MM_TEST_PAK01). Without the item table the ball's file draws the item:
    /// under what the pick put there, and alone when that is nothing (Madame Scrio's stopped the build).
    #[test]
    fn the_balls_file_draws_the_item_without_the_table() {
        let Ok(pak) = std::env::var("MM_TEST_PAK01") else { return };
        let ix = crate::vpk::Index::open(std::path::Path::new(&pak)).unwrap();
        let read = |p: &str| ix.read(p).ok().flatten();
        let model = read("models/items/io/io_calavera/io_calavera.vmdl_c").unwrap();
        let block = br#""1" { "visuals" { "asset_modifier" { "type" "hero_scale" "ModelScale" "0.75" } } }"#;
        for (put, children) in
            [("particles/econ/items/wisp/calavera/io_calavera_ambient.vpcf_c", 8), ("particles/error/null.vpcf_c", 1)]
        {
            let files = drawn(&model, block, "t", read(put), &read).unwrap().unwrap();
            let at: Vec<&str> = files.iter().map(|f| f.0.as_str()).collect();
            assert_eq!(at, ["models/mm_io/t.vmdl_c", "particles/mm_io/t.vpcf_c", ORB_FILE]);
            let kv = kv3::read(resource::data(&files[2].1, "DATA", 0).unwrap()).unwrap();
            assert_eq!(kv.root.get("m_Children").unwrap().items().len(), children, "{put}");
            assert!(resource::references(&files[2].1).unwrap().iter().any(|r| r.contains("mm_io/t.vpcf")));
            assert!(resource::references(&files[1].1).unwrap().iter().any(|r| r.contains("mm_io/t.vmdl")));
        }
        assert_eq!((size_of(block), size_of(b"")), (0.75, 1.0));
        let glow = with_glow_on_cards(&read("particles/econ/items/wisp/wisp_ambient_ti7.vpcf_c").unwrap()).unwrap();
        assert!(kv3::read(resource::data(&glow, "DATA", 0).unwrap()).is_ok());
    }
}
