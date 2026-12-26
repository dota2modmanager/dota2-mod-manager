//! Unit tests for the tail particle classes, noise modes, and float/vector input types.

use std::collections::HashMap;

use serde_json::{json, Value};

use super::math::{v3, Place, Quat, UP};
use super::state::{field, Body, HitBox, Hold};
use super::Effect;

fn effect(def: Value) -> Effect {
    Effect::read(&def, &|_| vec![1.0], 7)
}

fn one_shot(more: Value) -> Value {
    let mut tree = json!({
        "m_nBehaviorVersion": 12,
        "m_flConstantLifespan": 100.0,
        "m_Emitters": [{ "_class": "C_OP_InstantaneousEmitter", "m_nParticlesToEmit": 1 }],
    });
    tree.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    json!({ "tree": tree })
}

fn body_with_box() -> Body {
    let ident = [1.0f32, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0];
    let bone_b = [1.0f32, 0.0, 0.0, 50.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0];
    Body {
        bones: HashMap::from([("root".into(), 0), ("far".into(), 1)]),
        joints: vec![0, 1],
        stands: vec![ident, bone_b],
        inverse: vec![ident, ident],
        hitboxes: HashMap::from([(
            "default".into(),
            vec![
                HitBox { bone: "root".into(), min: v3(-5.0, -5.0, -5.0), max: v3(5.0, 5.0, 5.0) },
                HitBox { bone: "far".into(), min: v3(-5.0, -5.0, -5.0), max: v3(5.0, 5.0, 5.0) },
            ],
        )]),
        ..Default::default()
    }
}

fn sample_noise_grid(extra: Value) -> (Vec<f64>, super::Unknown) {
    let mut input = json!({
        "m_nType": "PF_TYPE_PARTICLE_NOISE",
        "m_flNoiseOutputMin": 2.0,
        "m_flNoiseOutputMax": 10.0,
        "m_flNoiseScale": 0.35,
        "m_nNoiseOctaves": 3,
        "m_flNoiseTurbulenceScale": 1.25,
        "m_flNoiseTurbulenceMix": 0.75,
    });
    input.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
    let def = one_shot(json!({
        "m_Emitters": [{ "_class": "C_OP_InstantaneousEmitter", "m_nParticlesToEmit": 25 }],
        "m_Initializers": [
            { "_class": "C_INIT_CreateOnGrid", "m_nXCount": 5, "m_nYCount": 5, "m_nXSpacing": 2.3, "m_nYSpacing": 1.9 },
            { "_class": "C_INIT_InitFloat", "m_nOutputField": 3, "m_InputValue": input },
        ],
    }));
    let mut e = effect(def);
    e.update(0.05);
    let vals = e.world.nodes[0].particles.iter().map(|p| p.now.radius).collect();
    (vals, e.unknown)
}

fn assert_noise_variant(key: &str, mode: &str) {
    let (plain, plain_unk) = sample_noise_grid(json!({}));
    assert!(plain_unk.is_empty(), "{plain_unk:?}");
    let (got, unk) = sample_noise_grid(json!({ key: mode }));
    assert!(unk.is_empty(), "{mode} reported unknown: {unk:?}");
    assert!(got.iter().all(|v| v.is_finite() && (1.999..=10.001).contains(v)), "{mode}: {got:?}");
    let diff = plain.iter().zip(&got).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
    assert!(diff > 1e-3, "{mode} produced identical output to plain Perlin");
}

#[test]
fn noise_types_turbulence_and_modifiers_stay_in_range_and_differ() {
    for (key, mode) in [
        ("m_nNoiseType", "PF_NOISE_TYPE_SIMPLEX"),
        ("m_nNoiseType", "PF_NOISE_TYPE_WORLEY"),
        ("m_nNoiseTurbulence", "PF_NOISE_TURB_HIGHLIGHT"),
        ("m_nNoiseTurbulence", "PF_NOISE_TURB_CONTRAST"),
        ("m_nNoiseTurbulence", "PF_NOISE_TURB_FEEDBACK"),
        ("m_nNoiseTurbulence", "PF_NOISE_TURB_LOOPY"),
        ("m_nNoiseModifier", "PF_NOISE_MODIFIER_LINES"),
        ("m_nNoiseModifier", "PF_NOISE_MODIFIER_RINGS"),
        ("m_nNoiseModifier", "PF_NOISE_MODIFIER_CLUMPS"),
    ] {
        assert_noise_variant(key, mode);
    }
}

#[test]
fn value_inputs_snapshot_count_cp_change_age_camera_and_no_type() {
    // PF_TYPE_SNAPSHOT_COUNT + omitted m_nType ("a number of no type") + PVEC_TYPE_CLOSEST_CAMERA_POSITION
    let mut def = one_shot(json!({
        "m_Initializers": [
            { "_class": "C_INIT_InitFloat", "m_nOutputField": 3, "m_InputValue": { "m_nType": "PF_TYPE_SNAPSHOT_COUNT", "m_nControlPoint": 6 } },
            { "_class": "C_INIT_InitFloat", "m_nOutputField": 18, "m_InputValue": { "m_flLiteralValue": 42.5 } },
            { "_class": "C_INIT_InitVec", "m_nOutputField": 17, "m_InputValue": { "m_nType": "PVEC_TYPE_CLOSEST_CAMERA_POSITION" } },
        ],
        "m_Operators": [
            { "_class": "C_OP_SetFloat", "m_nOutputField": 26, "m_InputValue": { "m_nType": "PF_TYPE_CONTROL_POINT_CHANGE_AGE", "m_nControlPoint": 1 } },
        ],
    }));
    def["snapshots"] = json!({ "6": [
        { "position": [0, 0, 0] },
        { "position": [1, 0, 0] },
        { "position": [2, 0, 0] },
    ] });
    let mut e = effect(def);
    assert!(e.unknown.is_empty(), "{:?}", e.unknown);
    e.world.camera = v3(10.0, -200.0, 80.0);
    e.world.points.insert(1, Place { at: v3(0.0, 0.0, 0.0), ..Default::default() });
    e.update(0.1);
    e.update(0.1);
    let p = &e.world.nodes[0].particles[0];
    assert_eq!(p.now.radius, 3.0);
    assert_eq!(p.now.floats[0], 42.5);
    assert_eq!(p.now.scratch[0], v3(10.0, -200.0, 80.0));
    assert!((p.now.floats[1] - 0.2).abs() < 1e-6, "change age before move: {}", p.now.floats[1]);
    // moving CP 1 resets its change age to 0
    e.world.points.insert(1, Place { at: v3(5.0, 0.0, 0.0), ..Default::default() });
    e.update(0.1);
    assert!(e.world.nodes[0].particles[0].now.floats[1].abs() < 1e-6);
    e.update(0.1);
    assert!((e.world.nodes[0].particles[0].now.floats[1] - 0.1).abs() < 1e-6);
}

#[test]
fn named_model_sequences_and_mesh_groups_initialize_and_remap() {
    let def = one_shot(json!({
        "m_Emitters": [{ "_class": "C_OP_InstantaneousEmitter", "m_nParticlesToEmit": 2 }],
        "m_Initializers": [
            { "_class": "C_INIT_RandomNamedModelSequence", "m_bLinear": true, "m_names": ["spawn_a", "spawn_b"] },
            { "_class": "C_INIT_RandomNamedModelMeshGroup", "m_bLinear": true, "m_names": ["default_@0", "default_@1"] },
            {
                "_class": "C_INIT_RemapNamedModelMeshGroupToScalar",
                "m_names": ["default_@0", "default_@1"],
                "m_values": [3.0, 0.5],
            },
        ],
        "m_Operators": [
            { "_class": "C_OP_RemapNamedModelSequenceOnceTimed", "m_flRemapTime": 0.15, "m_inNames": ["spawn_a"], "m_outNames": ["idle_a"] },
        ],
    }));
    let mut e = effect(def);
    assert!(e.unknown.is_empty(), "{:?}", e.unknown);
    e.update(0.1);
    let ps = &e.world.nodes[0].particles;
    assert_eq!(ps[0].seq_name.as_deref(), Some("spawn_a"));
    assert_eq!(ps[1].seq_name.as_deref(), Some("spawn_b"));
    assert_eq!(ps[0].mesh_group.as_deref(), Some("default_@0"));
    assert_eq!(ps[1].mesh_group.as_deref(), Some("default_@1"));
    assert_eq!([ps[0].now.radius, ps[1].now.radius], [3.0, 3.0], "names no model has are one group");
    e.update(0.1);
    assert_eq!(e.world.nodes[0].particles[0].seq_name.as_deref(), Some("idle_a"));
    assert!((e.world.nodes[0].particles[0].seq_start - 0.2).abs() < 1e-6);
    assert_eq!(e.world.nodes[0].particles[1].seq_name.as_deref(), Some("spawn_b"));

    // C_INIT_RemapParticleCountToNamedModelSequenceScalar
    let def2 = one_shot(json!({
        "m_Emitters": [{ "_class": "C_OP_InstantaneousEmitter", "m_nParticlesToEmit": 3 }],
        "m_Initializers": [{
            "_class": "C_INIT_RemapParticleCountToNamedModelSequenceScalar",
            "m_nFieldOutput": 13, "m_nInputMin": 0, "m_nInputMax": 2,
            "m_flOutputMin": 1.0, "m_flOutputMax": 3.0,
            "m_outputMinName": "seq_low", "m_outputMaxName": "seq_high",
        }],
    }));
    let mut e2 = effect(def2);
    assert!(e2.unknown.is_empty(), "{:?}", e2.unknown);
    e2.update(0.05);
    let ps2 = &e2.world.nodes[0].particles;
    assert_eq!((ps2[0].now.sequence2, ps2[2].now.sequence2), (1.0, 3.0));
    assert_eq!(ps2[0].seq_name.as_deref(), Some("seq_low"));
    assert_eq!(ps2[2].seq_name.as_deref(), Some("seq_high"));
}

#[test]
fn distance_between_cps_ramp_spline_simple_and_set_float_collection() {
    let def = one_shot(json!({
        "m_flConstantLifespan": 1.0,
        "m_flConstantRadius": 1.0,
        "m_Operators": [
            { "_class": "C_OP_DistanceBetweenCPs", "m_nStartCP": 0, "m_nEndCP": 1, "m_flInputMin": 0.0, "m_flInputMax": 100.0, "m_flOutputMin": 0.0, "m_flOutputMax": 10.0, "m_nFieldOutput": 18 },
            { "_class": "C_OP_RampScalarSplineSimple", "m_nField": 26, "m_Rate": 10.0, "m_flStartTime": 0.0, "m_flEndTime": 1.0 },
            { "_class": "C_OP_SetFloatCollection", "m_nOutputField": 27, "m_InputValue": { "m_nType": "PF_TYPE_LITERAL", "m_flLiteralValue": 7.0 } },
        ],
    }));
    let mut e = effect(def);
    assert!(e.unknown.is_empty(), "{:?}", e.unknown);
    e.world.points.insert(0, Place::default());
    e.world.points.insert(1, Place { at: v3(50.0, 0.0, 0.0), ..Default::default() });
    e.update(0.1);
    e.update(0.1);
    let p = &e.world.nodes[0].particles[0];
    assert!((p.now.floats[0] - 5.0).abs() < 1e-6);
    assert!(p.now.floats[1] > 0.1, "spline simple should ramp: {}", p.now.floats[1]);
    assert_eq!(p.now.floats[2], 7.0);
}

#[test]
fn controlpoint_light_and_color_lit_per_particle_and_clamp_vector() {
    // C_INIT_ColorLitPerParticle alone picks between min and max
    let def_lit = one_shot(json!({
        "m_Initializers": [
            { "_class": "C_INIT_ColorLitPerParticle", "m_ColorMin": [0, 255, 0, 255], "m_ColorMax": [0, 255, 0, 255] },
        ],
    }));
    let mut el = effect(def_lit);
    assert!(el.unknown.is_empty(), "{:?}", el.unknown);
    el.update(0.05);
    assert!(el.world.nodes[0].particles[0].now.color.far(v3(0.0, 1.0, 0.0)) < 1e-6);

    // C_OP_ControlpointLight + C_OP_ClampVector
    let def = one_shot(json!({
        "m_Initializers": [
            { "_class": "C_INIT_ColorLitPerParticle", "m_ColorMin": [255, 255, 255, 255], "m_ColorMax": [255, 255, 255, 255] },
        ],
        "m_Operators": [
            {
                "_class": "C_OP_ControlpointLight",
                "m_nControlPoint1": 1,
                "m_LightColor1": [0, 255, 128, 255],
                "m_LightFiftyDist1": 100.0,
                "m_LightZeroDist1": 200.0,
            },
            { "_class": "C_OP_ClampVector", "m_nFieldOutput": 6, "m_vecOutputMin": [0.1, 0.0, 0.0], "m_vecOutputMax": [1.0, 0.5, 1.0] },
        ],
    }));
    let mut e = effect(def);
    assert!(e.unknown.is_empty(), "{:?}", e.unknown);
    e.world.points.insert(1, Place { at: v3(0.0, 0.0, 0.0), ..Default::default() });
    e.update(0.05);
    let c = e.world.nodes[0].particles[0].now.color;
    assert!((c.x - 0.1).abs() < 1e-6 && (c.y - 0.5).abs() < 1e-6 && c.z > 0.4, "{c:?}");
}

#[test]
fn calculate_vector_cross_product_point_at_next_and_percentage_vector() {
    let def = one_shot(json!({
        "m_Emitters": [{ "_class": "C_OP_InstantaneousEmitter", "m_nParticlesToEmit": 2 }],
        "m_Initializers": [
            { "_class": "C_INIT_CreateOnGrid", "m_nXCount": 2, "m_nXSpacing": 10.0, "m_bCenter": false },
        ],
        "m_Operators": [
            { "_class": "C_OP_PointVectorAtNextParticle", "m_nFieldOutput": 17 },
            { "_class": "C_OP_CalculateVectorAttribute", "m_nControlPointInput1": { "m_controlPointNameString": 2 } },
            {
                "_class": "C_OP_RemapCrossProductOfTwoVectorsToVector",
                "m_InputVec1": { "m_nType": "PVEC_TYPE_PARTICLE_VECTOR", "m_nVectorAttribute": 17 },
                "m_InputVec2": { "m_nType": "PVEC_TYPE_LITERAL", "m_vLiteralValue": [0, 1, 0] },
                "m_nFieldOutput": 30,
            },
            {
                "_class": "C_OP_PercentageBetweenCPsVector",
                "m_nStartCP": 0, "m_nEndCP": 1, "m_nFieldOutput": 6,
                "m_vecOutputMin": [0, 0, 0], "m_vecOutputMax": [1, 0, 0],
            },
        ],
    }));
    let mut e = effect(def);
    assert!(e.unknown.is_empty(), "{:?}", e.unknown);
    e.world.points.insert(0, Place::default());
    e.world.points.insert(1, Place { at: v3(20.0, 0.0, 0.0), ..Default::default() });
    e.world.points.insert(2, Place { at: v3(0.0, -5.0, 0.0), ..Default::default() });
    e.update(0.05);
    let ps = &e.world.nodes[0].particles;
    // particle 0 at (0,0,0), particle 1 at (10,0,0) -> PointVectorAtNextParticle gives +X
    assert!(ps[0].now.scratch[0].far(v3(1.0, 0.0, 0.0)) < 1e-6);
    assert!(ps[1].now.scratch[0].far(v3(1.0, 0.0, 0.0)) < 1e-6);
    // CalculateVectorAttribute: normalize(pos - CP2) for particle 0 is (0, +1, 0)
    assert!(ps[0].now.normal.far(v3(0.0, 1.0, 0.0)) < 1e-6);
    // Cross(+X, +Y) = +Z
    assert!(ps[0].now.scratch[1].far(UP) < 1e-6);
    // PercentageBetweenCPsVector: particle 1 is halfway from CP0(0) to CP1(20) -> red = 0.5
    assert!((ps[1].now.color.x - 0.5).abs() < 1e-6);
}

#[test]
fn cp_orientation_velocity_remap_random_active_per_child_and_offset() {
    let mut parent = one_shot(json!({
        "m_PreEmissionOperators": [
            { "_class": "C_OP_RemapCPtoCP", "m_nInputControlPoint": 1, "m_nOutputControlPoint": 2, "m_flInputMax": 10.0, "m_flOutputMax": 2.0 },
            { "_class": "C_OP_SetControlPointPositionToRandomActiveCP", "m_nCP1": 3, "m_nHeadLocationMin": 5, "m_nHeadLocationMax": 6 },
            { "_class": "C_OP_CPOffsetToPercentageBetweenCPs", "m_nStartCP": 0, "m_nEndCP": 1, "m_nInputCP": 4, "m_nOffsetCP": 0, "m_nOuputCP": 7, "m_vecOffset": [0, 0, 100] },
        ],
        "m_Initializers": [
            { "_class": "C_INIT_InitFloat", "m_nOutputField": 18, "m_InputValue": 9.0 },
        ],
        "m_Operators": [
            { "_class": "C_OP_SetCPOrientationToDirection", "m_nInputControlPoint": 1, "m_nOutputControlPoint": 8 },
            { "_class": "C_OP_RemapCPOrientationToYaw", "m_nCP": 8, "m_flRotOffset": 0.0 },
            { "_class": "C_OP_RemapCPVelocityToVector", "m_nControlPoint": 1, "m_nFieldOutput": 21, "m_bNormalize": true },
            { "_class": "C_OP_SetPerChildControlPointFromAttribute", "m_nFirstControlPoint": 10, "m_nAttributeToRead": 18 },
        ],
    }));
    parent["children"] = json!([one_shot(json!({}))]);
    let mut e = effect(parent);
    assert!(e.unknown.is_empty(), "{:?}", e.unknown);
    e.world.points.insert(0, Place::default());
    e.world.points.insert(1, Place { at: v3(5.0, 0.0, 0.0), ..Default::default() });
    e.world.points.insert(4, Place { at: v3(2.5, 0.0, 0.0), ..Default::default() });
    e.world.points.insert(5, Place { at: v3(77.0, 0.0, 0.0), ..Default::default() });
    e.update(0.1);
    assert!((e.world.nodes[0].own[&7].at.z - 50.0).abs() < 1e-3, "CPOffsetToPercentageBetweenCPs");
    // move CP 1 along +Y to give it velocity
    e.world.points.insert(1, Place { at: v3(5.0, 10.0, 0.0), ..Default::default() });
    e.update(0.1);
    assert!((e.world.nodes[0].own[&2].at.x - 1.0).abs() < 1e-6, "RemapCPtoCP");
    assert_eq!(e.world.nodes[0].own[&3].at.x, 77.0, "RandomActiveCP picked only active CP 5");
    assert!(e.world.nodes[0].own[&8].forward().far(v3(0.0, 1.0, 0.0)) < 1e-5, "SetCPOrientationToDirection");
    assert!(e.world.nodes[0].particles[0].now.normal.far(v3(0.0, 1.0, 0.0)) < 1e-5, "RemapCPVelocityToVector");
    assert!(e.world.nodes[0].particles[0].now.yaw.abs() > 1.0, "RemapCPOrientationToYaw");
    assert_eq!(e.world.nodes[1].own[&10].at.x, 9.0, "SetPerChildControlPointFromAttribute");
}

/// Enchantress's butterfly: the first child holds to it, the second is a layer of it with no point set.
#[test]
fn only_as_many_children_as_asked_get_a_point_at_a_particle() {
    let mut parent = one_shot(json!({
        "m_Operators": [{ "_class": "C_OP_SetPerChildControlPoint", "m_nFirstControlPoint": 9 }],
    }));
    parent["children"] = json!([one_shot(json!({})), one_shot(json!({}))]);
    let mut e = effect(parent);
    e.update(0.1);
    e.update(0.1);
    assert!(e.world.nodes[1].own.contains_key(&9));
    assert!(!e.world.nodes[2].own.contains_key(&9));
}

#[test]
fn hitbox_initializers_move_dampen_and_cull() {
    let def = one_shot(json!({
        "m_Emitters": [{ "_class": "C_OP_InstantaneousEmitter", "m_nParticlesToEmit": 2 }],
        "m_Initializers": [
            { "_class": "C_INIT_CreateOnGrid", "m_nXCount": 2, "m_nXSpacing": 48.0, "m_bCenter": false },
            { "_class": "C_INIT_SetHitboxToClosest", "m_bUseClosestPointOnHitbox": true },
            { "_class": "C_INIT_InitialVelocityFromHitbox", "m_flVelocityMin": 20.0, "m_flVelocityMax": 20.0 },
        ],
        "m_Operators": [
            { "_class": "C_OP_MoveToHitbox", "m_flLifeTimeLerpStart": 0.0, "m_flLifeTimeLerpEnd": 0.001 },
        ],
    }));
    let mut e = effect(def);
    assert!(e.unknown.is_empty(), "{:?}", e.unknown);
    e.world.body = body_with_box();
    e.update(0.1);
    let ps = &e.world.nodes[0].particles;
    assert!(matches!(ps[0].hold, Hold::Bone(0, _)));
    assert!(matches!(ps[1].hold, Hold::Bone(1, _)), "particle at x=48 picks bone 1 at x=50");
    assert!(ps[1].now.pos.x > 44.0 && ps[1].now.pos.x < 56.0, "MoveToHitbox pulled into box");
    assert!(ps[1].velocity.length() > 1.0, "InitialVelocityFromHitbox imparted speed");

    // C_INIT_SetHitboxToModel + C_OP_ModelDampenMovement + C_OP_ModelCull
    let def2 = one_shot(json!({
        "m_Emitters": [{ "_class": "C_OP_InstantaneousEmitter", "m_nParticlesToEmit": 2 }],
        "m_Initializers": [
            { "_class": "C_INIT_CreateOnGrid", "m_nXCount": 2, "m_nXSpacing": 200.0, "m_bCenter": false },
            { "_class": "C_INIT_SetHitboxToModel" },
            { "_class": "C_INIT_VelocityRandom", "m_LocalCoordinateSystemSpeedMin": [100, 0, 0], "m_LocalCoordinateSystemSpeedMax": [100, 0, 0] },
        ],
        "m_Operators": [
            { "_class": "C_OP_ModelDampenMovement", "m_fDrag": 0.9 },
            { "_class": "C_OP_ModelCull", "m_bCullOutside": true },
        ],
    }));
    let mut e2 = effect(def2);
    assert!(e2.unknown.is_empty(), "{:?}", e2.unknown);
    e2.world.body = body_with_box();
    e2.update(0.05);
    assert_eq!(e2.world.nodes[0].particles.len(), 1, "particle at x=200 culled outside hitboxes");
    let p = &e2.world.nodes[0].particles[0];
    assert!(matches!(p.hold, Hold::Bone(..)));
    // particle 0 inside box at origin was dampened below its original 100 * 0.05 = 5.0 step
    assert!((p.now.pos - p.now.prev).length() < 4.5, "ModelDampenMovement slowed particle");
}

#[test]
fn forces_constraints_and_motion_operators() {
    // TimeVaryingForce, ForceBasedOnDistanceToPlane, WorldCollideConstraint, CollideWithSelf
    let def = one_shot(json!({
        "m_Emitters": [{ "_class": "C_OP_InstantaneousEmitter", "m_nParticlesToEmit": 2 }],
        "m_flConstantRadius": 5.0,
        "m_Initializers": [
            { "_class": "C_INIT_CreateOnGrid", "m_nXCount": 2, "m_nXSpacing": 2.0 },
        ],
        "m_ForceGenerators": [
            { "_class": "C_OP_TimeVaryingForce", "m_StartingForce": [100, 0, 0], "m_EndingForce": [100, 0, 0] },
            { "_class": "C_OP_ForceBasedOnDistanceToPlane", "m_flMinDist": 0.0, "m_flMaxDist": 20.0, "m_vecForceAtMinDist": [0, 0, 500] },
        ],
        "m_Operators": [
            { "_class": "C_OP_BasicMovement" },
        ],
        "m_Constraints": [
            { "_class": "C_OP_CollideWithSelf", "m_flRadiusScale": 1.0 },
            { "_class": "C_OP_WorldCollideConstraint" },
        ],
    }));
    let mut e = effect(def);
    assert!(e.unknown.is_empty(), "{:?}", e.unknown);
    e.update(0.1);
    let ps = &e.world.nodes[0].particles;
    assert!(ps[0].now.pos.far(ps[1].now.pos) >= 9.9, "CollideWithSelf separated overlapping pair");
    assert!(ps[0].now.pos.z > 0.0 && ps[1].now.pos.x > 0.0, "plane + time varying force moved particles");

    // WorldCollideConstraint clamps particles below z=0
    let def_ground = one_shot(json!({
        "m_Initializers": [{ "_class": "C_INIT_PositionOffset", "m_OffsetMin": [0, 0, -20], "m_OffsetMax": [0, 0, -20] }],
        "m_Constraints": [{ "_class": "C_OP_WorldCollideConstraint" }],
    }));
    let mut eg = effect(def_ground);
    eg.update(0.05);
    assert_eq!(eg.world.nodes[0].particles[0].now.pos.z, 0.0);

    // ParentVortices alone swirls child tangentially around parent
    let mut parent = one_shot(json!({ "m_flConstantRadius": 50.0 }));
    parent["children"] = json!([one_shot(json!({
        "m_Initializers": [{ "_class": "C_INIT_PositionOffset", "m_OffsetMin": [10, 0, 0], "m_OffsetMax": [10, 0, 0] }],
        "m_ForceGenerators": [{ "_class": "C_OP_ParentVortices", "m_flForceScale": 1000.0 }],
        "m_Operators": [{ "_class": "C_OP_BasicMovement" }],
    }))]);
    let mut ev = effect(parent);
    assert!(ev.unknown.is_empty(), "{:?}", ev.unknown);
    ev.update(0.05);
    ev.update(0.05);
    assert!(ev.world.nodes[1].particles[0].now.pos.y.abs() > 0.5, "ParentVortices swirled child");

    // VelocityMatchingForce alone aligns diverging particle velocities toward average
    let def_vm = one_shot(json!({
        "m_Emitters": [{ "_class": "C_OP_InstantaneousEmitter", "m_nParticlesToEmit": 2 }],
        "m_Operators": [{ "_class": "C_OP_VelocityMatchingForce", "m_flDirScale": 0.5, "m_flSpdScale": 0.5 }],
    }));
    let mut evm = effect(def_vm);
    assert!(evm.unknown.is_empty(), "{:?}", evm.unknown);
    evm.update(0.05);
    evm.world.nodes[0].particles[0].now.prev = evm.world.nodes[0].particles[0].now.pos - v3(10.0, 0.0, 0.0);
    evm.world.nodes[0].particles[1].now.prev = evm.world.nodes[0].particles[1].now.pos - v3(0.0, 2.0, 0.0);
    evm.update(0.05);
    let step0 = evm.world.nodes[0].particles[0].now.pos - evm.world.nodes[0].particles[0].now.prev;
    let step1 = evm.world.nodes[0].particles[1].now.pos - evm.world.nodes[0].particles[1].now.prev;
    assert!(step0.y > 0.1 && step1.x > 0.1, "VelocityMatchingForce aligned directions: {step0:?} {step1:?}");
    assert!(step0.length() < 10.0 && step1.length() > 2.0, "VelocityMatchingForce blended speeds");

    // C_INIT_CreateOnGrid exact centered coordinates
    let def_grid = one_shot(json!({
        "m_Emitters": [{ "_class": "C_OP_InstantaneousEmitter", "m_nParticlesToEmit": 4 }],
        "m_Initializers": [{ "_class": "C_INIT_CreateOnGrid", "m_nXCount": 2, "m_nYCount": 2, "m_nXSpacing": 10.0, "m_nYSpacing": 4.0, "m_bCenter": true }],
    }));
    let mut egrid = effect(def_grid);
    assert!(egrid.unknown.is_empty(), "{:?}", egrid.unknown);
    egrid.update(0.05);
    let pts: Vec<(f64, f64)> = egrid.world.nodes[0].particles.iter().map(|p| (p.now.pos.x, p.now.pos.y)).collect();
    assert_eq!(pts, [(-5.0, -2.0), (5.0, -2.0), (-5.0, 2.0), (5.0, 2.0)]);
}

#[test]
fn skinned_snapshot_movement_lerp_initial_and_remaining_ops() {
    // C_OP_MovementSkinnedPositionFromCPSnapshot + C_OP_MovementMoveAlongSkinnedCPSnapshot
    let mut def = one_shot(json!({
        "m_Operators": [{ "_class": "C_OP_MovementSkinnedPositionFromCPSnapshot", "m_nSnapshotControlPointNumber": 1 }],
    }));
    def["snapshots"] = json!({ "1": [{ "position": [12.0, 3.0, 4.0] }] });
    let mut e = effect(def);
    assert!(e.unknown.is_empty(), "{:?}", e.unknown);
    e.update(0.05);
    assert!(e.world.nodes[0].particles[0].now.pos.far(v3(12.0, 3.0, 4.0)) < 1e-6);

    let mut def_along = one_shot(json!({
        "m_Operators": [{
            "_class": "C_OP_MovementMoveAlongSkinnedCPSnapshot",
            "m_nSnapshotControlPointNumber": 6,
            "m_flTValue": 0.5,
        }],
    }));
    def_along["snapshots"] = json!({ "6": [{ "position": [0.0, 0.0, 0.0] }, { "position": [20.0, 0.0, 0.0] }] });
    let mut ea = effect(def_along);
    assert!(ea.unknown.is_empty(), "{:?}", ea.unknown);
    ea.update(0.05);
    assert!((ea.world.nodes[0].particles[0].now.pos.x - 10.0).abs() < 1e-6);

    // C_OP_LerpToInitialPosition + C_OP_DecayMaintainCount + C_OP_RemapScalarOnceTimed
    let def_misc = one_shot(json!({
        "m_Emitters": [{ "_class": "C_OP_InstantaneousEmitter", "m_nParticlesToEmit": 5 }],
        "m_Initializers": [
            { "_class": "C_INIT_PositionOffset", "m_OffsetMin": [10, 0, 0], "m_OffsetMax": [10, 0, 0] },
            { "_class": "C_INIT_InitFloat", "m_nOutputField": 18, "m_InputValue": 1.0 },
        ],
        "m_Operators": [
            { "_class": "C_OP_LerpToInitialPosition", "m_flScale": 2.0, "m_flInterpolation": 1.0 },
            { "_class": "C_OP_DecayMaintainCount", "m_nParticlesToMaintain": 2 },
            { "_class": "C_OP_RemapScalarOnceTimed", "m_flRemapTime": 0.08, "m_nFieldInput": 18, "m_nFieldOutput": 18, "m_flInputMin": 0.0, "m_flInputMax": 2.0, "m_flOutputMin": 0.0, "m_flOutputMax": 10.0 },
        ],
    }));
    let mut em = effect(def_misc);
    assert!(em.unknown.is_empty(), "{:?}", em.unknown);
    em.update(0.05);
    assert_eq!(em.world.nodes[0].particles.len(), 2, "DecayMaintainCount kept 2");
    assert!((em.world.nodes[0].particles[0].now.pos.x - 20.0).abs() < 1e-6, "LerpToInitialPosition scaled x");
    assert_eq!(em.world.nodes[0].particles[0].now.floats[0], 1.0);
    em.update(0.05);
    assert_eq!(em.world.nodes[0].particles[0].now.floats[0], 5.0, "RemapScalarOnceTimed fired once");
    em.update(0.05);
    assert_eq!(em.world.nodes[0].particles[0].now.floats[0], 5.0, "RemapScalarOnceTimed does not re-fire");
}

#[test]
fn remaining_initializers_lifespan_move_between_offset_to_cp_and_dir_to_transform() {
    // C_INIT_LifespanFromVelocity + C_INIT_PositionOffsetToCP + C_INIT_RemapInitialDirectionToTransformToVector
    let def = one_shot(json!({
        "m_Initializers": [
            { "_class": "C_INIT_PositionOffset", "m_OffsetMin": [0, 0, 10], "m_OffsetMax": [0, 0, 10] },
            { "_class": "C_INIT_PositionOffsetToCP", "m_nControlPointNumberStart": 0, "m_nControlPointNumberEnd": 1 },
            { "_class": "C_INIT_RemapInitialDirectionToTransformToVector", "m_TransformInput": { "m_nControlPoint": 0 }, "m_nFieldOutput": 21, "m_bNormalize": true },
            { "_class": "C_INIT_VelocityRandom", "m_LocalCoordinateSystemSpeedMin": [0, 0, -20], "m_LocalCoordinateSystemSpeedMax": [0, 0, -20] },
            { "_class": "C_INIT_LifespanFromVelocity", "m_flMaxTraceLength": 500.0 },
        ],
    }));
    let mut e = effect(def);
    assert!(e.unknown.is_empty(), "{:?}", e.unknown);
    e.world.points.insert(0, Place::default());
    e.world.points.insert(1, Place { at: v3(0.0, 0.0, 10.0), ..Default::default() });
    e.update(0.05);
    let p = &e.world.nodes[0].particles[0];
    assert!((p.now.pos.z - 20.0).abs() < 1e-6, "PositionOffsetToCP shifted z to 20");
    assert!(p.now.normal.far(-UP) < 1e-6, "from the particle down to the point, not {:?}", p.now.normal);
    assert!((p.now.life - 1.0).abs() < 1e-6, "LifespanFromVelocity: z=20 at -20/s -> life=1.0, got {}", p.now.life);

    // C_INIT_MoveBetweenPoints
    let def_move = one_shot(json!({
        "m_Initializers": [
            { "_class": "C_INIT_MoveBetweenPoints", "m_nEndControlPointNumber": 1, "m_flSpeedMin": 50.0, "m_flSpeedMax": 50.0 },
        ],
    }));
    let mut em = effect(def_move);
    assert!(em.unknown.is_empty(), "{:?}", em.unknown);
    em.world.points.insert(0, Place::default());
    em.world.points.insert(1, Place { at: v3(100.0, 0.0, 0.0), ..Default::default() });
    em.update(0.05);
    let pm = &em.world.nodes[0].particles[0];
    assert!(pm.velocity.far(v3(50.0, 0.0, 0.0)) < 1e-6);
    assert!((pm.now.life - 2.0).abs() < 1e-6);
    assert_eq!(Quat::default(), Place::default().turn);
}

#[test]
fn preview_irrelevant_classes_register_as_known_noops() {
    let def = one_shot(json!({
        "m_PreEmissionOperators": [
            { "_class": "C_OP_ForceControlPointStub", "m_ControlPoint": 2 },
            { "_class": "C_OP_SetControlPointToImpactPoint", "m_nCPIn": 0, "m_nCPOut": 1 },
            { "_class": "C_OP_SetControlPointToPlayer", "m_nCP1": 10 },
        ],
        "m_ForceGenerators": [
            { "_class": "C_OP_ExternalGameImpulseForce", "m_flForceScale": 10.0 },
        ],
        "m_Operators": [
            { "_class": "C_OP_DecayOffscreen" },
            { "_class": "C_OP_RemapVisibilityScalar", "m_nFieldOutput": 7 },
            { "_class": "C_OP_RemapCPVisibilityToScalar", "m_nFieldOutput": 16, "m_nControlPoint": 1 },
        ],
    }));
    let mut e = effect(def);
    assert!(e.unknown.is_empty(), "no-op classes must not appear in unknown: {:?}", e.unknown);
    e.update(0.05);
    assert_eq!(e.world.nodes[0].particles.len(), 1);
    assert_eq!(e.world.nodes[0].particles[0].now.alpha, 1.0);
    let _ = field::POSITION;
}

#[test]
fn absurd_numbers_in_a_file_neither_crash_nor_hang() {
    let mut e = effect(one_shot(json!({
        "m_Initializers": [{ "_class": "C_INIT_CreateOnGrid",
            "m_nXCount": 4294967296.0, "m_nYCount": 4294967296.0, "m_nZCount": 4294967296.0, "m_nXSpacing": 1.0 }],
        "m_PreEmissionOperators": [{ "_class": "C_OP_SetControlPointPositionToRandomActiveCP",
            "m_nHeadLocationMin": -2147483648i64, "m_nHeadLocationMax": 2147483647 }],
    })));
    e.update(0.05);
    assert_eq!(e.world.nodes[0].particles.len(), 1);
}

#[test]
fn remap_particle_count_invert_counts_from_end() {
    let mut e = effect(one_shot(json!({
        "m_Emitters": [{ "_class": "C_OP_InstantaneousEmitter", "m_nParticlesToEmit": 6 }],
        "m_Initializers": [{
            "_class": "C_INIT_RemapParticleCountToScalar",
            "m_nFieldOutput": 7,
            "m_nInputMin": 0,
            "m_nInputMax": 2,
            "m_flOutputMin": 1.0,
            "m_flOutputMax": 0.0,
            "m_bActiveRange": true,
            "m_bInvert": true,
        }],
    })));
    e.update(0.05);
    let alphas: Vec<f64> = e.world.nodes[0].particles.iter().map(|p| p.now.alpha).collect();
    assert_eq!(alphas, [1.0, 1.0, 1.0, 1.0, 0.5, 0.0]);
}

#[test]
fn random_sequence_shuffle_deals_each_sequence_before_repeating() {
    let mut e = effect(one_shot(json!({
        "m_Emitters": [{ "_class": "C_OP_InstantaneousEmitter", "m_nParticlesToEmit": 12 }],
        "m_Initializers": [{
            "_class": "C_INIT_RandomSequence",
            "m_nSequenceMin": 0,
            "m_nSequenceMax": 3,
            "m_bShuffle": true,
        }],
    })));
    e.update(0.05);
    let seqs: Vec<i64> = e.world.nodes[0].particles.iter().map(|p| p.now.sequence as i64).collect();
    for chunk in seqs.as_chunks::<4>().0 {
        let mut sorted = *chunk;
        sorted.sort();
        assert_eq!(sorted, [0, 1, 2, 3], "chunk must be a permutation: {seqs:?}");
    }

    // untrusted huge range must not OOM or panic
    let mut huge = effect(one_shot(json!({
        "m_Emitters": [{ "_class": "C_OP_InstantaneousEmitter", "m_nParticlesToEmit": 2 }],
        "m_Initializers": [{
            "_class": "C_INIT_RandomSequence",
            "m_nSequenceMin": 0,
            "m_nSequenceMax": 1_000_000_000,
            "m_bShuffle": true,
        }],
    })));
    huge.update(0.05);
    assert_eq!(huge.world.nodes[0].particles.len(), 2);
}

#[test]
fn position_lock_jump_threshold_skips_large_jumps() {
    let run = |extra: Value, jump: f64| {
        let mut op = json!({ "_class": "C_OP_PositionLock", "m_nControlPointNumber": 0 });
        op.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        let mut e = effect(one_shot(json!({ "m_Operators": [op] })));
        e.world.points.insert(0, Place { at: v3(0.0, 0.0, 0.0), ..Default::default() });
        e.update(0.05);
        e.world.points.insert(0, Place { at: v3(jump, 0.0, 0.0), ..Default::default() });
        e.update(0.05);
        e.world.nodes[0].particles[0].now.pos.x
    };
    // default threshold is 512: 100 locks, 600 skips
    assert!((run(json!({}), 100.0) - 100.0).abs() < 1e-6);
    assert!(run(json!({}), 600.0).abs() < 1e-6);
    // explicit threshold 50: 30 locks, 80 skips
    assert!((run(json!({ "m_flJumpThreshold": 50.0 }), 30.0) - 30.0).abs() < 1e-6);
    assert!(run(json!({ "m_flJumpThreshold": 50.0 }), 80.0).abs() < 1e-6);
}

#[test]
fn max_velocity_override_cp_replaces_literal_cap() {
    let def = one_shot(json!({
        "m_Initializers": [{
            "_class": "C_INIT_VelocityRandom",
            "m_LocalCoordinateSystemSpeedMin": [1000, 0, 0],
            "m_LocalCoordinateSystemSpeedMax": [1000, 0, 0],
        }],
        "m_Operators": [
            { "_class": "C_OP_MaxVelocity", "m_flMaxVelocity": 600.0, "m_nOverrideCP": 2 },
            { "_class": "C_OP_BasicMovement" },
        ],
    }));
    // without CP 2, literal 600 applies
    let mut plain = effect(def.clone());
    plain.update(0.1);
    assert!((plain.world.nodes[0].particles[0].now.pos.x - 60.0).abs() < 1e-5);

    // with CP 2 = [200, 0, 0], override 200 applies
    let mut overridden = effect(def);
    overridden.world.points.insert(2, Place { at: v3(200.0, 0.0, 0.0), ..Default::default() });
    overridden.update(0.1);
    assert!((overridden.world.nodes[0].particles[0].now.pos.x - 20.0).abs() < 1e-5);
}

#[test]
fn set_control_point_orientation_uses_rotation_b_when_randomized() {
    let mut e = effect(one_shot(json!({
        "m_PreEmissionOperators": [{
            "_class": "C_OP_SetControlPointOrientation",
            "m_nCP": 3,
            "m_bUseWorldLocation": true,
            "m_bRandomize": true,
            "m_vecRotation": [0.0, 0.0, 0.0],
            "m_vecRotationB": [0.0, 180.0, 0.0],
        }],
    })));
    e.update(0.05);
    let yaw1 = e.world.nodes[0].own[&3].turn.euler().y;
    e.update(0.05);
    let yaw2 = e.world.nodes[0].own[&3].turn.euler().y;
    assert!(yaw1.abs() > 1e-3 && yaw2.abs() > 1e-3 && (yaw1 - yaw2).abs() > 1e-3, "yaws: {yaw1}, {yaw2}");

    // m_bSetOnce keeps the first randomized rotation
    let mut once = effect(one_shot(json!({
        "m_PreEmissionOperators": [{
            "_class": "C_OP_SetControlPointOrientation",
            "m_nCP": 3,
            "m_bUseWorldLocation": true,
            "m_bRandomize": true,
            "m_bSetOnce": true,
            "m_vecRotation": [0.0, 0.0, 0.0],
            "m_vecRotationB": [0.0, 180.0, 0.0],
        }],
    })));
    once.update(0.05);
    let first = once.world.nodes[0].own[&3].turn;
    once.update(0.05);
    assert_eq!(once.world.nodes[0].own[&3].turn, first);
}

#[test]
fn lock_to_bone_rotation_set_type_and_rigid_rotation_lock() {
    let yaw_mat = |deg: f64| -> [f32; 12] {
        let (s, c) = deg.to_radians().sin_cos();
        [c as f32, -s as f32, 0.0, 0.0, s as f32, c as f32, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0]
    };
    let make_body = |deg: f64| Body {
        bones: HashMap::from([("head".into(), 0)]),
        joints: vec![0],
        stands: vec![yaw_mat(deg)],
        inverse: vec![yaw_mat(0.0)],
        // no hitboxes: particles are born within the model's bounds, on the bone in its middle
        whole: Some((0, v3(-1.0, -1.0, -1.0), v3(1.0, 1.0, 1.0))),
        ..Default::default()
    };

    // rigid lock overwrites particle yaw with the bone's 90 deg yaw
    let mut rigid = effect(one_shot(json!({
        "m_Initializers": [{ "_class": "C_INIT_CreateOnModel" }],
        "m_Operators": [{
            "_class": "C_OP_LockToBone",
            "m_nRotationSetType": "PARTICLE_ROTATION_LOCK_ROTATIONS",
            "m_bRigidRotationLock": true,
        }],
    })));
    rigid.world.body = make_body(90.0);
    rigid.update(0.05);
    let p = &rigid.world.nodes[0].particles[0];
    assert!((p.now.yaw - std::f64::consts::FRAC_PI_2).abs() < 1e-4, "yaw={}", p.now.yaw);

    // non-rigid lock preserves initial yaw and applies frame-to-frame bone delta
    let mut delta = effect(one_shot(json!({
        "m_Initializers": [
            { "_class": "C_INIT_CreateOnModel" },
            { "_class": "C_INIT_InitFloat", "m_nOutputField": 12, "m_InputValue": 45.0 },
        ],
        "m_Operators": [{
            "_class": "C_OP_LockToBone",
            "m_nRotationSetType": "PARTICLE_ROTATION_LOCK_ROTATIONS",
            "m_bRigidRotationLock": false,
        }],
    })));
    delta.world.body = make_body(0.0);
    delta.update(0.05);
    assert!((delta.world.nodes[0].particles[0].now.yaw - 45.0_f64.to_radians()).abs() < 1e-4);
    delta.world.body = make_body(90.0);
    delta.update(0.05);
    assert!((delta.world.nodes[0].particles[0].now.yaw - 135.0_f64.to_radians()).abs() < 1e-4);

    // PARTICLE_ROTATION_LOCK_NORMAL writes bone forward into particle normal
    let mut normal = effect(one_shot(json!({
        "m_Initializers": [{ "_class": "C_INIT_CreateOnModel" }],
        "m_Operators": [{
            "_class": "C_OP_LockToBone",
            "m_nRotationSetType": "PARTICLE_ROTATION_LOCK_NORMAL",
            "m_bRigidRotationLock": true,
        }],
    })));
    normal.world.body = make_body(90.0);
    normal.update(0.05);
    assert!(normal.world.nodes[0].particles[0].now.normal.far(v3(0.0, 1.0, 0.0)) < 1e-4);
}

#[test]
fn decay_rope_decay_keeps_expired_endpoint_until_neighbor_expires() {
    let mut e = effect(one_shot(json!({
        "m_Emitters": [{ "_class": "C_OP_InstantaneousEmitter", "m_nParticlesToEmit": 3 }],
        "m_Operators": [{ "_class": "C_OP_Decay", "m_bRopeDecay": true }],
    })));
    e.update(0.05);
    assert_eq!(e.world.nodes[0].particles.len(), 3);
    // expire particle 0 only: kept alive because neighbor 1 is still alive
    e.world.nodes[0].particles[0].now.life = 0.01;
    e.update(0.05);
    assert_eq!(e.world.nodes[0].particles.len(), 3);
    // expire particle 1 too: particle 0 dies, particle 1 stays alive for neighbor 2
    e.world.nodes[0].particles[1].now.life = 0.01;
    e.update(0.05);
    assert_eq!(e.world.nodes[0].particles.len(), 2);
    assert_eq!(e.world.nodes[0].particles[0].born, 1);
    // expire particle 2: both remaining particles die
    e.world.nodes[0].particles[1].now.life = 0.01;
    e.update(0.05);
    assert_eq!(e.world.nodes[0].particles.len(), 0);
}

#[test]
fn create_from_parent_sub_frame_interpolates_when_true_and_snaps_when_false() {
    let run = |child_init: Value| -> Vec<f64> {
        let mut parent = one_shot(json!({
            "m_Initializers": [{
                "_class": "C_INIT_VelocityRandom",
                "m_LocalCoordinateSystemSpeedMin": [1000, 0, 0],
                "m_LocalCoordinateSystemSpeedMax": [1000, 0, 0],
            }],
            "m_Operators": [{ "_class": "C_OP_BasicMovement" }],
        }));
        parent["children"] = json!([one_shot(json!({
            "m_Emitters": [{ "_class": "C_OP_ContinuousEmitter", "m_flEmitRate": 40.0 }],
            "m_Initializers": [child_init],
        }))]);
        let mut e = effect(parent);
        e.update(0.1);
        e.world.nodes[1].particles.iter().map(|p| p.now.pos.x).collect()
    };
    // default m_bSubFrame = true spreads child spawns along the parent's frame segment (0..100)
    let interp = run(json!({ "_class": "C_INIT_CreateFromParentParticles" }));
    assert!(interp.len() >= 3 && interp.iter().any(|&x| x < 90.0), "expected sub-frame spread: {interp:?}");
    // m_bSubFrame = false spawns every child right at parent's current pos (100)
    let snapped = run(json!({ "_class": "C_INIT_CreateFromParentParticles", "m_bSubFrame": false }));
    assert!(snapped.len() >= 3 && snapped.iter().all(|&x| (x - 100.0).abs() < 1e-4), "expected 100: {snapped:?}");
}

#[test]
fn remap_transform_to_vector_respects_local_space_transform() {
    let run = |local: Value| {
        let mut init = json!({
            "_class": "C_INIT_RemapTransformToVector",
            "m_TransformInput": { "m_nControlPoint": 1 },
            "m_nFieldOutput": 17,
            "m_vInputMin": [0, 0, 0],
            "m_vInputMax": [1, 1, 1],
            "m_vOutputMin": [0, 0, 0],
            "m_vOutputMax": [10, 0, 0],
        });
        if !local.is_null() {
            init["m_LocalSpaceTransform"] = local;
        }
        let mut e = effect(one_shot(json!({ "m_Initializers": [init] })));
        e.world.points.insert(1, Place { at: v3(1.0, 1.0, 0.0), ..Default::default() });
        e.world.points.insert(2, Place { at: v3(0.0, 0.0, 0.0), turn: Quat::about(UP, std::f64::consts::FRAC_PI_2) });
        e.update(0.05);
        e.world.nodes[0].particles[0].now.vector(field::SCRATCH)
    };
    // valid local space CP 2 rotates output max (10,0,0) -> (0,10,0)
    let rotated = run(json!({ "m_nType": "PT_TYPE_CONTROL_POINT", "m_nControlPoint": 2 }));
    assert!(rotated.far(v3(0.0, 10.0, 0.0)) < 1e-5, "{rotated:?}");
    // PT_TYPE_INVALID and omitted both leave output unrotated
    assert!(run(json!({ "m_nType": "PT_TYPE_INVALID" })).far(v3(10.0, 0.0, 0.0)) < 1e-5);
    assert!(run(Value::Null).far(v3(10.0, 0.0, 0.0)) < 1e-5);
}

/// The second half of a Zinogre bow's string starts at its top, which its file names without saying the
/// kind, and it went from the hand to the ground under the hero.
#[test]
fn a_point_is_set_from_the_one_named_unless_none_is_said() {
    let run = |from: Value| {
        let mut e = effect(one_shot(json!({ "m_PreEmissionOperators": [{
            "_class": "C_OP_SetSingleControlPointPosition", "m_nCP1": 0, "m_vecCP1Pos": [0.0, 0.0, 5.0], "m_transformInput": from,
        }] })));
        e.world.points.insert(2, Place { at: v3(1.0, 2.0, 0.0), ..Default::default() });
        e.update(0.05);
        e.world.nodes[0].particles[0].now.pos
    };
    assert!(run(json!({ "m_nControlPoint": 2 })).far(v3(1.0, 2.0, 5.0)) < 1e-5);
    assert!(run(json!({ "m_nType": "PT_TYPE_INVALID" })).far(v3(0.0, 0.0, 5.0)) < 1e-5);
}

/// The glow along the bolt of Drow Ranger's crossbow lay across it: 70 units back from the tip is a way
/// the tip has, not the stage.
#[test]
fn a_point_set_from_another_turns_with_it() {
    let mut e = effect(one_shot(json!({ "m_PreEmissionOperators": [{
        "_class": "C_OP_SetSingleControlPointPosition", "m_nCP1": 0, "m_vecCP1Pos": [-70.0, 0.0, 0.0], "m_nHeadLocation": 1,
    }] })));
    let turn = Quat::about(v3(0.0, 0.0, 1.0), std::f64::consts::FRAC_PI_2);
    e.world.points.insert(1, Place { at: v3(1.0, 2.0, 0.0), turn });
    e.update(0.05);
    assert!(e.world.nodes[0].particles[0].now.pos.far(v3(1.0, -68.0, 0.0)) < 1e-5);
}

#[test]
fn instantaneous_emitter_max_emitted_per_frame_spreads_burst() {
    let mut e = effect(one_shot(json!({
        "m_Emitters": [{
            "_class": "C_OP_InstantaneousEmitter",
            "m_nParticlesToEmit": 10,
            "m_nMaxEmittedPerFrame": 4,
        }],
    })));
    e.update(0.05);
    assert_eq!(e.world.nodes[0].particles.len(), 4);
    e.update(0.05);
    assert_eq!(e.world.nodes[0].particles.len(), 8);
    e.update(0.05);
    assert_eq!(e.world.nodes[0].particles.len(), 10);
    e.update(0.05);
    assert_eq!(e.world.nodes[0].particles.len(), 10);
}

#[test]
fn normal_align_to_cp_respects_control_point_axis() {
    let run = |axis: Option<&str>| {
        let mut init = json!({ "_class": "C_INIT_NormalAlignToCP", "m_nControlPointNumber": 1 });
        if let Some(a) = axis {
            init["m_nControlPointAxis"] = json!(a);
        }
        let mut e = effect(one_shot(json!({ "m_Initializers": [init] })));
        e.world.points.insert(1, Place { at: v3(0.0, 0.0, 0.0), turn: Quat::about(UP, std::f64::consts::FRAC_PI_2) });
        e.update(0.05);
        e.world.nodes[0].particles[0].now.normal
    };
    assert!(run(None).far(v3(0.0, 1.0, 0.0)) < 1e-5);
    assert!(run(Some("PARTICLE_CP_AXIS_Y")).far(v3(-1.0, 0.0, 0.0)) < 1e-5);
    assert!(run(Some("PARTICLE_CP_AXIS_Z")).far(v3(0.0, 0.0, 1.0)) < 1e-5);
    assert!(run(Some("PARTICLE_CP_AXIS_NEGATIVE_Y")).far(v3(1.0, 0.0, 0.0)) < 1e-5);
}

/// The hero turned in the window: what hangs on him must stand as it would had he always stood so.
#[test]
fn what_is_locked_to_the_hero_turns_with_him_once() {
    let locks = [
        json!({ "_class": "C_OP_PositionLock", "m_bLockRot": true }),
        json!({ "_class": "C_OP_PositionLock" }),
        json!({ "_class": "C_OP_LockToBone" }),
        json!({ "_class": "C_OP_LockToBone", "m_nRotationSetType": "PARTICLE_ROTATION_LOCK_NORMAL" }),
    ];
    for lock in locks {
        let def = one_shot(json!({
            "m_Emitters": [{ "_class": "C_OP_InstantaneousEmitter", "m_nParticlesToEmit": 5 }],
            "m_Initializers": [{ "_class": "C_INIT_CreateOnModel" }],
            "m_Operators": [&lock],
        }));
        let (mut still, mut turned) = (effect(def.clone()), effect(def));
        for e in [&mut still, &mut turned] {
            e.world.body = body_with_box();
        }
        let mut angle = 0.0f64;
        for step in 0..20 {
            let by = if step < 5 { 0.0 } else { 0.2 };
            angle += by;
            turned.turn_stage(by);
            let q = Quat::about(UP, angle);
            let (sin, cos) = (angle.sin() as f32, angle.cos() as f32);
            for (bone, x) in [0.0, 50.0].into_iter().enumerate() {
                turned.world.body.stands[bone] =
                    [cos, -sin, 0.0, cos * x, sin, cos, 0.0, sin * x, 0.0, 0.0, 1.0, 0.0];
            }
            still.world.points.insert(0, Place { at: v3(20.0, 0.0, 0.0), ..Place::default() });
            turned.world.points.insert(0, Place { at: q.turn(v3(20.0, 0.0, 0.0)), turn: q });
            still.update(0.02);
            turned.update(0.02);
            let (a, b) = (&still.world.nodes[0].particles, &turned.world.nodes[0].particles);
            assert_eq!((a.len(), b.len()), (5, 5));
            for (a, b) in a.iter().zip(b) {
                let far = q.turn(a.now.pos).far(b.now.pos);
                assert!(far < 1e-3, "{lock}: {far} away at step {step}");
                assert!(q.turn(a.now.normal).far(b.now.normal) < 1e-3, "{lock}: the normal at step {step}");
            }
        }
    }
}

#[test]
fn a_rigid_particle_is_put_on_its_point_and_a_skinned_one_only_follows_it() {
    let run = |class: &str| {
        let mut def = one_shot(json!({
            "m_Initializers": [
                { "_class": "C_INIT_InitSkinnedPositionFromCPSnapshot", "m_nSnapshotControlPointNumber": 6 },
                { "_class": "C_INIT_PositionOffset", "m_OffsetMin": [5, 0, 0], "m_OffsetMax": [5, 0, 0] },
            ],
            "m_Operators": [{ "_class": class }],
        }));
        def["snapshots"] = json!({ "6": [{ "position": [10.0, 0.0, 0.0] }] });
        let mut e = effect(def);
        (0..3).for_each(|_| e.update(0.05));
        e.world.nodes[0].particles[0].now.pos.x
    };
    assert_eq!((run("C_OP_SnapshotRigidSkinToBones"), run("C_OP_SnapshotSkinToBones")), (10.0, 15.0));
}

#[test]
fn a_normal_turns_with_its_control_point() {
    let mut e = effect(one_shot(json!({ "m_ConstantNormal": [1, 0, 0], "m_Operators": [{ "_class": "C_OP_NormalLock" }] })));
    e.world.points.insert(0, Place::default());
    (0..2).for_each(|_| e.update(0.05));
    let quarter = Quat::about(v3(0.0, 0.0, 1.0), std::f64::consts::FRAC_PI_2);
    e.world.points.insert(0, Place { turn: quarter, ..Default::default() });
    e.update(0.05);
    assert!(e.world.nodes[0].particles[0].now.normal.far(v3(0.0, 1.0, 0.0)) < 1e-6);
}

#[test]
fn a_constraint_to_a_path_goes_between_the_points_its_file_names() {
    let mut e = effect(one_shot(json!({
        "m_Constraints": [{
            "_class": "C_OP_ConstrainDistanceToPath",
            "m_flMaxDistance0": 0.0,
            "m_flTravelTime": 1.0,
            "m_PathParameters": { "m_nStartControlPointNumber": 1, "m_nEndControlPointNumber": 3 },
        }],
    })));
    e.world.points.insert(1, Place { at: v3(0.0, 7.0, 0.0), ..Default::default() });
    e.world.points.insert(3, Place { at: v3(0.0, 7.0, 40.0), ..Default::default() });
    (0..3).for_each(|_| e.update(0.05));
    let at = e.world.nodes[0].particles[0].now.pos;
    assert!((at.y - 7.0).abs() < 1e-6 && at.z > 0.0, "{at:?}");
}

#[test]
fn a_local_pull_turns_with_the_first_control_point_unless_its_file_names_another() {
    let run = |more: Value| {
        let mut force = json!({ "_class": "C_OP_LocalAccelerationForce", "m_vecAccel": [100, 0, 0] });
        force.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        let mut e = effect(one_shot(json!({ "m_Operators": [{ "_class": "C_OP_BasicMovement" }], "m_ForceGenerators": [force] })));
        let quarter = Quat::about(v3(0.0, 0.0, 1.0), std::f64::consts::FRAC_PI_2);
        e.world.points.insert(0, Place { turn: quarter, ..Default::default() });
        (0..4).for_each(|_| e.update(0.05));
        e.world.nodes[0].particles[0].now.pos
    };
    let (named, plain) = (run(json!({ "m_nCP": -1 })), run(json!({})));
    assert!(named.x > 0.1 && named.y.abs() < 1e-6, "{named:?}");
    assert!(plain.y > 0.1 && plain.x.abs() < 1e-6, "{plain:?}");
}
