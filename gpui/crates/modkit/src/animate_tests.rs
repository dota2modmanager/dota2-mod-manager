//! New motion: what is written reads back, and what nobody asked about stays as it was.

use serde_json::json;

use super::*;
use crate::mesh_tests::put as slot_with;

const HELD: &str = "Weapon_0";

fn made(file: &[u8], recipe: &Json) -> Vec<u8> {
    animated("models/a.vmdl", file, file, recipe, Path::new("."), &mut |_| {}).unwrap()
}

/// How far two turns are apart, in degrees.
fn apart(a: [f32; 4], b: [f32; 4]) -> f32 {
    let d: f32 = a.iter().zip(b).map(|(a, b)| a * b).sum();
    d.abs().min(1.0).acos() * 360.0 / std::f32::consts::PI
}

/// A model with one clip of its own: `ground` turns by a right angle in a second, the slot's bone rises.
fn waving() -> Vec<u8> {
    let (mut bare, _) = slot_with([HELD, "ground"], false).unwrap();
    // a model that never moved has no such block at all
    let at = bare.windows(4).position(|w| w == b"ANIM").unwrap();
    bare[at..at + 4].copy_from_slice(b"NONE");
    let wave = json!({ "seconds": 1.0, "loop": false, "play": ["ACT_DOTA_IDLE"], "bones": {
        "ground": { "even": true, "turn": [[0, 0, 0, 0], [1, 0, 0, 90]] },
        HELD: { "even": true, "move": [[0, 0, 0, 0], [1, 0, 0, 30]] },
    } });
    made(&bare, &json!({ "clips": { "wave": wave } }))
}

#[test]
fn a_model_without_clips_gets_one() {
    let back = Animations::read(&waving()).unwrap();
    let clip = back.clip("wave").unwrap();
    assert_eq!(clip.frames, 31);
    let bone = |n: &str| back.bones.iter().position(|b| b.name == n).unwrap();
    let (start, half, end) = (back.frame(clip, 0), back.frame(clip, 15), back.frame(clip, 30));
    let (ground, held) = (bone("ground"), bone(HELD));
    assert!((apart(start[ground].rotation, end[ground].rotation) - 90.0).abs() < 0.1);
    assert!((apart(start[ground].rotation, half[ground].rotation) - 45.0).abs() < 0.1);
    assert!((end[held].position[2] - start[held].position[2] - 30.0).abs() < 0.01);
}

#[test]
fn a_change_of_one_bone_leaves_the_others_and_the_list() {
    let first = waving();
    let second = made(&first, &json!({ "clips": { "w*": { "bones": { "ground": { "hold": true } } } } }));
    let (a, b) = (Animations::read(&first).unwrap(), Animations::read(&second).unwrap());
    assert_eq!(
        a.clips.iter().map(|c| &c.name).collect::<Vec<_>>(),
        b.clips.iter().map(|c| &c.name).collect::<Vec<_>>()
    );
    let bone = |n: &str| b.bones.iter().position(|b| b.name == n).unwrap();
    for f in [0, 11, 30] {
        let (was, is) = (a.frame(&a.clips[0], f), b.frame(&b.clips[0], f));
        assert_eq!(was[bone(HELD)].position, is[bone(HELD)].position, "frame {f}");
        assert!(
            apart(is[bone("ground")].rotation, b.frame(&b.clips[0], 0)[bone("ground")].rotation) < 0.1,
            "frame {f}"
        );
    }
}

#[test]
fn a_clip_the_model_has_not_is_refused_by_name() {
    let file = waving();
    let ask = json!({ "clips": { "dance": { "seconds": 1 } } });
    let said = animated("models/a.vmdl", &file, &file, &ask, Path::new("."), &mut |_| {}).unwrap_err();
    assert!(said.contains("dance") && said.contains("wave"), "{said}");
}

#[test]
fn a_turn_in_six_bytes_is_the_same_turn() {
    for q in [
        [0.0, 0.0, 0.0, 1.0],
        [0.5, -0.5, 0.5, -0.5],
        [-0.1, 0.7, 0.1, 0.7],
        [0.9, 0.1, -0.3, 0.2],
        [0.0, 0.0, -1.0, 0.0],
    ] {
        let long = q.iter().map(|v: &f32| v * v).sum::<f32>().sqrt();
        let q = q.map(|v| v / long);
        let back = mm_core::source2::animation::packed_turn(&pack_turn(q));
        assert!(q.iter().zip(back).all(|(a, b)| (a - b).abs() < 1e-3), "{q:?} came back {back:?}");
    }
}

#[test]
fn a_star_stands_for_many_clips_and_a_name_goes_over_it() {
    let all = ["run", "run_fast", "idle"].map(String::from);
    let ask = json!({
        "*": { "bones": { "a": { "hold": true } } },
        "run*": { "bones": { "b": { "hold": true } } },
        "run": { "bones": { "a": { "spin": [0, 0, 1] } } },
    });
    let got = wanted(ask.as_object().unwrap(), &all);
    let of = |n: &str| got.iter().find(|g| g.0 == n).unwrap();
    assert_eq!(of("idle").1["bones"], json!({ "a": { "hold": true } }));
    assert_eq!(of("run_fast").1["bones"], json!({ "a": { "hold": true }, "b": { "hold": true } }));
    assert_eq!(of("run").1["bones"], json!({ "a": { "spin": [0, 0, 1] }, "b": { "hold": true } }));
    assert!(of("idle").2 && !of("run").2);
}

#[test]
fn a_segment_loses_one_bone_and_nothing_else() {
    // two frames of three bones, four bytes each
    let mut data: Vec<u8> = [0u16, 1, 3, 0, 7, 8, 9].iter().flat_map(|n| n.to_le_bytes()).collect();
    data.extend([1.0f32, 2.0, 3.0, 4.0, 5.0, 6.0].iter().flat_map(|n| n.to_le_bytes()));
    let out = without(&data, &|n| n == 8, "CCompressedFullFloat").unwrap();
    let mut want: Vec<u8> = [0u16, 1, 2, 28, 7, 9].iter().flat_map(|n| n.to_le_bytes()).collect();
    want.extend([1.0f32, 3.0, 4.0, 6.0].iter().flat_map(|n| n.to_le_bytes()));
    assert_eq!(out, want);
    assert!(without(&data, &|_| true, "CCompressedFullFloat").is_none());
}
