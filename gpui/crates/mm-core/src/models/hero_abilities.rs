//! A hero's castable abilities for the 3D hero preview: localized name, cast clip, cast point,
//! and the particle effects started with it (with their moments, placements and control points).
//!
//! Pure over the game's hero script, localization file, model motions and VPK path index — no
//! particle files (`.vpcf_c`) are read here, so listing abilities does not slow hero opening.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, OnceLock};

use serde::{Deserialize, Serialize};

use crate::kv::{self, Bounds};
use crate::model_loadout::Motion;

/// Where an ability's particle effect stands on the stage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Placement {
    /// On the hero (origin or named attachment).
    Hero,
    /// On the invisible target to the hero's right as seen in the window.
    Target,
    /// Travelling from the hero to the invisible target.
    Travelling,
}

/// What drives one control point of an ability's particle system.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ControlPoint {
    /// Hero attachment (e.g. `attach_attack1`, `attach_hitloc`), or hero chest when `None`.
    Hero(Option<String>),
    /// Hero's feet on the stage (`z = 0`).
    HeroGround,
    /// Invisible target to the hero's right, at height `z`.
    Target { z: f32 },
    /// Point travelling from hero to target over `AbilityEffect::travel` seconds, at height `z`.
    Travelling { z: f32 },
    /// Point ahead of the hero along the cast direction at `distance` and height `z`.
    Forward { distance: f32, z: f32 },
    /// Point in the sky above the target (for vertical strikes like Lightning Bolt).
    SkyAboveTarget { height: f32 },
    /// World velocity vector along the cast direction (`cast_dir * speed`), used by linear waves.
    Velocity { speed: f32 },
    /// Constant vector (e.g. `[radius, radius, radius]`, `[radius, 0, 0]`, `[duration, 0, 0]`).
    Vector([f32; 3]),
}

/// One particle system started with an ability.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AbilityEffect {
    /// Stock `.vpcf` path, lower case.
    pub path: String,
    /// Seconds from clip start when this effect spawns (cast point by default).
    pub moment: f32,
    /// Optional seconds from clip start when the effect stops.
    pub until: Option<f32>,
    /// Where the effect stands.
    pub placement: Placement,
    /// Seconds for a travelling projectile to cross from hero to target.
    pub travel: f32,
    /// Control point overrides `(cp_index, ControlPoint)`.
    pub points: Vec<(i32, ControlPoint)>,
}

/// One castable ability of a hero, ready for the 3D preview's motion list.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HeroAbility {
    /// Ability id in the hero script, e.g. `lina_dragon_slave`.
    pub id: String,
    /// Localized display name (or formatted fallback from `id`).
    pub name: String,
    /// Cast clip activity from the script (e.g. `ACT_DOTA_CAST_ABILITY_1`).
    pub activity: Option<String>,
    /// Matched sequence name on the hero's model, if any.
    pub clip: Option<String>,
    /// Cast point in seconds.
    pub cast_point: f32,
    /// Total preview cycle length in seconds before looping.
    pub duration: f32,
    /// Whether this ability is channelled.
    pub channelled: bool,
    /// Whether the hero casts toward the invisible target to his right (false for self-centered AoE/buff).
    pub directional: bool,
    /// Frame-fitting preview radius in Dota units.
    pub radius: f32,
    /// Camera pullback factor while the ability plays (`1.0` = unchanged, `>1.0` = farther back).
    pub zoom_out: f32,
    /// Particle effects started with this ability; empty when none was found.
    pub effects: Vec<AbilityEffect>,
}

/// Ability metadata parsed out of one `"AbilityDefinitions"` entry.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AbilityDef {
    pub id: String,
    pub behavior: String,
    pub ability_type: String,
    pub cast_animation: Option<String>,
    pub channel_animation: Option<String>,
    pub cast_point: Option<f32>,
    pub channel_time: Option<f32>,
    pub duration: Option<f32>,
    pub radius: Option<f32>,
    pub innate: bool,
}

/// Hero script fields needed to list abilities.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ParsedHeroScript {
    pub particle_folder: Option<String>,
    /// Ordered `Ability1..Ability9` ids from the hero block.
    pub slots: Vec<String>,
    /// Parsed `AbilityDefinitions` entries by ability id.
    pub defs: HashMap<String, AbilityDef>,
}

/// A hand-made specification for one effect of a known ability.
struct TableFx {
    path: &'static str,
    /// Offset in seconds relative to `cast_point` (or absolute if `abs_moment` is true).
    delay: f32,
    abs_moment: bool,
    until: Option<f32>,
    placement: Placement,
    travel: f32,
    points: &'static [(i32, TableCp)],
}

#[derive(Clone, Copy)]
enum TableCp {
    Hero(Option<&'static str>),
    HeroGround,
    Target(f32),
    Travelling(f32),
    Forward(f32, f32),
    SkyAboveTarget(f32),
    Velocity(f32),
    RadiusVec,
    RadiusX,
    Vec3([f32; 3]),
}

/// A hand-made override row for an ability whose particle name differs, needs several files, or
/// needs non-default control points / clip activity.
struct TableRow {
    id: &'static str,
    /// Allow listing even when `AbilityBehavior` says `PASSIVE` (e.g. Axe Counter Helix).
    allow_passive: bool,
    /// Override clip activity when the hero model plays a different one than `AbilityCastAnimation`.
    activity: Option<&'static str>,
    /// Override cast point when the script omits or zeroes it.
    cast_point: Option<f32>,
    /// Override directional flag (`Some(false)` for self-centered AoE/buff).
    directional: Option<bool>,
    /// Override preview radius in Dota units.
    radius: Option<f32>,
    /// Override preview cycle duration in seconds.
    duration: Option<f32>,
    /// Override camera zoom-out multiplier.
    zoom_out: Option<f32>,
    effects: &'static [TableFx],
}

/// Hand-made table for abilities whose particle names differ from `<h>_<ability>`, need multiple
/// files, or use non-obvious control points.
const TABLE: &[TableRow] = &[
    // the path lies between its two points; the first ones are his cast
    TableRow {
        id: "jakiro_ice_path",
        allow_passive: false,
        activity: None,
        cast_point: None,
        directional: Some(true),
        radius: None,
        duration: Some(2.8),
        zoom_out: Some(2.1),
        effects: &[TableFx {
            path: "particles/units/heroes/hero_jakiro/jakiro_ice_path.vpcf",
            delay: 0.0,
            abs_moment: false,
            until: Some(2.6),
            placement: Placement::Target,
            travel: 0.0,
            points: &[
                (0, TableCp::Forward(40.0, 0.0)),
                (1, TableCp::Forward(420.0, 0.0)),
                (2, TableCp::Vec3([1.6, 0.0, 0.0])),
            ],
        }],
    },
    // the whole effect draws the three brewlings in the match's size, far over the hero's head
    TableRow {
        id: "brewmaster_primal_split",
        allow_passive: false,
        activity: None,
        cast_point: None,
        directional: Some(false),
        radius: None,
        duration: Some(2.4),
        zoom_out: Some(1.6),
        effects: &[TableFx {
            path: "particles/units/heroes/hero_brewmaster/brewmaster_primal_split_explosion.vpcf",
            delay: 0.0,
            abs_moment: false,
            until: None,
            placement: Placement::Hero,
            travel: 0.0,
            points: &[(0, TableCp::HeroGround)],
        }],
    },
    // --- Lina ---
    TableRow {
        id: "lina_dragon_slave",
        allow_passive: false,
        activity: None,
        cast_point: None,
        directional: Some(true),
        radius: Some(115.0),
        duration: Some(1.9),
        zoom_out: Some(1.65),
        effects: &[TableFx {
            path: "particles/units/heroes/hero_lina/lina_spell_dragon_slave.vpcf",
            delay: 0.0,
            abs_moment: false,
            until: Some(1.15),
            placement: Placement::Travelling,
            travel: 0.5,
            points: &[
                (0, TableCp::Forward(20.0, 50.0)),
                (1, TableCp::Velocity(360.0)),
            ],
        }],
    },
    TableRow {
        id: "lina_light_strike_array",
        allow_passive: false,
        activity: None,
        cast_point: None,
        directional: Some(true),
        radius: Some(110.0),
        duration: Some(2.3),
        zoom_out: Some(1.6),
        effects: &[
            TableFx {
                path: "particles/units/heroes/hero_lina/lina_spell_light_strike_array_ray_team.vpcf",
                delay: 0.0,
                abs_moment: false,
                until: Some(0.95),
                placement: Placement::Target,
                travel: 0.0,
                points: &[(0, TableCp::Target(0.0)), (1, TableCp::RadiusVec)],
            },
            TableFx {
                path: "particles/units/heroes/hero_lina/lina_spell_light_strike_array.vpcf",
                delay: 0.45,
                abs_moment: false,
                until: None,
                placement: Placement::Target,
                travel: 0.0,
                points: &[
                    (0, TableCp::Target(0.0)),
                    (1, TableCp::RadiusVec),
                    (3, TableCp::Target(0.0)),
                ],
            },
        ],
    },
    TableRow {
        id: "lina_flame_cloak",
        allow_passive: false,
        activity: None,
        cast_point: Some(0.15),
        directional: Some(false),
        radius: Some(100.0),
        duration: Some(2.4),
        zoom_out: Some(1.35),
        effects: &[TableFx {
            path: "particles/units/heroes/hero_lina/lina_flame_cloak.vpcf",
            delay: 0.0,
            abs_moment: false,
            until: None,
            placement: Placement::Hero,
            travel: 0.0,
            points: &[(0, TableCp::HeroGround), (1, TableCp::Hero(Some("attach_hitloc")))],
        }],
    },
    TableRow {
        id: "lina_laguna_blade",
        allow_passive: false,
        activity: None,
        cast_point: None,
        directional: Some(true),
        radius: Some(110.0),
        duration: Some(1.9),
        zoom_out: Some(1.55),
        effects: &[TableFx {
            path: "particles/units/heroes/hero_lina/lina_spell_laguna_blade.vpcf",
            delay: 0.0,
            abs_moment: false,
            until: None,
            placement: Placement::Travelling,
            travel: 0.15,
            points: &[(0, TableCp::Hero(Some("attach_attack1"))), (1, TableCp::Target(65.0))],
        }],
    },
    // --- Juggernaut ---
    TableRow {
        id: "juggernaut_blade_fury",
        allow_passive: false,
        activity: Some("ACT_DOTA_OVERRIDE_ABILITY_1"),
        cast_point: Some(0.0),
        directional: Some(false),
        radius: Some(155.0),
        duration: Some(2.6),
        zoom_out: Some(1.6),
        effects: &[TableFx {
            path: "particles/units/heroes/hero_juggernaut/juggernaut_blade_fury.vpcf",
            delay: 0.0,
            abs_moment: true,
            until: Some(2.3),
            placement: Placement::Hero,
            travel: 0.0,
            points: &[(0, TableCp::HeroGround), (5, TableCp::RadiusVec)],
        }],
    },
    TableRow {
        id: "juggernaut_healing_ward",
        allow_passive: false,
        activity: None,
        cast_point: None,
        directional: Some(true),
        radius: Some(110.0),
        duration: Some(2.2),
        zoom_out: Some(1.55),
        effects: &[
            TableFx {
                path: "particles/units/heroes/hero_juggernaut/juggernaut_healing_ward_eruption.vpcf",
                delay: 0.0,
                abs_moment: false,
                until: None,
                placement: Placement::Target,
                travel: 0.0,
                points: &[(0, TableCp::Target(0.0))],
            },
            TableFx {
                path: "particles/units/heroes/hero_juggernaut/juggernaut_healing_ward.vpcf",
                delay: 0.05,
                abs_moment: false,
                until: Some(2.0),
                placement: Placement::Target,
                travel: 0.0,
                points: &[
                    (0, TableCp::Target(0.0)),
                    (1, TableCp::RadiusVec),
                    (2, TableCp::Target(0.0)),
                ],
            },
        ],
    },
    TableRow {
        id: "juggernaut_omni_slash",
        allow_passive: false,
        activity: Some("ACT_DOTA_OVERRIDE_ABILITY_4"),
        cast_point: Some(0.15),
        directional: Some(true),
        radius: Some(110.0),
        duration: Some(2.2),
        zoom_out: Some(1.55),
        effects: &[
            TableFx {
                path: "particles/units/heroes/hero_juggernaut/juggernaut_omni_slash_trail.vpcf",
                delay: 0.0,
                abs_moment: false,
                until: None,
                placement: Placement::Travelling,
                travel: 0.25,
                points: &[(0, TableCp::Hero(Some("attach_hitloc"))), (1, TableCp::Target(65.0))],
            },
            TableFx {
                path: "particles/units/heroes/hero_juggernaut/juggernaut_omni_slash_tgt.vpcf",
                delay: 0.15,
                abs_moment: false,
                until: None,
                placement: Placement::Target,
                travel: 0.0,
                points: &[(0, TableCp::Target(65.0)), (1, TableCp::Target(65.0))],
            },
            TableFx {
                path: "particles/units/heroes/hero_juggernaut/juggernaut_omni_slash_tgt.vpcf",
                delay: 0.55,
                abs_moment: false,
                until: None,
                placement: Placement::Target,
                travel: 0.0,
                points: &[(0, TableCp::Target(65.0)), (1, TableCp::Target(65.0))],
            },
        ],
    },
    // --- Axe ---
    TableRow {
        id: "axe_berserkers_call",
        allow_passive: false,
        activity: None,
        cast_point: None,
        directional: Some(false),
        radius: Some(175.0),
        duration: Some(2.0),
        zoom_out: Some(1.6),
        effects: &[TableFx {
            path: "particles/units/heroes/hero_axe/axe_beserkers_call_owner.vpcf",
            delay: 0.0,
            abs_moment: false,
            until: None,
            placement: Placement::Hero,
            travel: 0.0,
            points: &[
                (0, TableCp::HeroGround),
                (1, TableCp::Hero(Some("attach_mouth"))),
                (2, TableCp::RadiusX),
            ],
        }],
    },
    TableRow {
        id: "axe_battle_hunger",
        allow_passive: false,
        activity: None,
        cast_point: None,
        directional: Some(true),
        radius: Some(100.0),
        duration: Some(2.0),
        zoom_out: Some(1.5),
        effects: &[
            TableFx {
                path: "particles/units/heroes/hero_axe/axe_battle_hunger_cast.vpcf",
                delay: 0.0,
                abs_moment: false,
                until: None,
                placement: Placement::Hero,
                travel: 0.0,
                points: &[(0, TableCp::HeroGround), (1, TableCp::Target(70.0))],
            },
            TableFx {
                path: "particles/units/heroes/hero_axe/axe_battle_hunger.vpcf",
                delay: 0.05,
                abs_moment: false,
                until: Some(1.8),
                placement: Placement::Target,
                travel: 0.0,
                points: &[(0, TableCp::Target(110.0)), (1, TableCp::Target(110.0))],
            },
        ],
    },
    TableRow {
        id: "axe_counter_helix",
        allow_passive: true,
        activity: Some("ACT_DOTA_CAST_ABILITY_3"),
        cast_point: Some(0.08),
        directional: Some(false),
        radius: Some(130.0),
        duration: Some(1.5),
        zoom_out: Some(1.5),
        effects: &[
            TableFx {
                path: "particles/units/heroes/hero_axe/axe_counterhelix.vpcf",
                delay: 0.0,
                abs_moment: false,
                until: None,
                placement: Placement::Hero,
                travel: 0.0,
                points: &[(0, TableCp::HeroGround), (1, TableCp::RadiusVec)],
            },
            TableFx {
                path: "particles/units/heroes/hero_axe/axe_attack_blur_counterhelix.vpcf",
                delay: 0.0,
                abs_moment: false,
                until: None,
                placement: Placement::Hero,
                travel: 0.0,
                points: &[(0, TableCp::HeroGround)],
            },
        ],
    },
    TableRow {
        id: "axe_culling_blade",
        allow_passive: false,
        activity: None,
        cast_point: None,
        directional: Some(true),
        radius: Some(110.0),
        duration: Some(2.0),
        zoom_out: Some(1.5),
        effects: &[
            TableFx {
                path: "particles/units/heroes/hero_axe/axe_culling_blade_kill.vpcf",
                delay: 0.0,
                abs_moment: false,
                until: None,
                placement: Placement::Target,
                travel: 0.0,
                points: &[
                    (0, TableCp::Target(65.0)),
                    (1, TableCp::Target(65.0)),
                    (2, TableCp::Target(65.0)),
                    (3, TableCp::Target(65.0)),
                    (4, TableCp::Target(65.0)),
                    (8, TableCp::Hero(Some("attach_hitloc"))),
                ],
            },
            TableFx {
                path: "particles/units/heroes/hero_axe/axe_culling_blade_boost.vpcf",
                delay: 0.05,
                abs_moment: false,
                until: None,
                placement: Placement::Hero,
                travel: 0.0,
                points: &[(0, TableCp::HeroGround), (1, TableCp::HeroGround)],
            },
        ],
    },
    // --- Tidehunter ---
    TableRow {
        id: "tidehunter_gush",
        allow_passive: false,
        activity: None,
        cast_point: None,
        directional: Some(true),
        radius: Some(110.0),
        duration: Some(1.9),
        zoom_out: Some(1.55),
        effects: &[
            TableFx {
                path: "particles/units/heroes/hero_tidehunter/tidehunter_gush.vpcf",
                delay: 0.0,
                abs_moment: false,
                until: Some(0.95),
                placement: Placement::Travelling,
                travel: 0.45,
                points: &[
                    (0, TableCp::Hero(Some("attach_attack1"))),
                    (1, TableCp::Target(55.0)),
                    (2, TableCp::Vec3([450.0, 0.0, 0.0])),
                    (3, TableCp::Travelling(55.0)),
                ],
            },
            TableFx {
                path: "particles/units/heroes/hero_tidehunter/tidehunter_gush_splash.vpcf",
                delay: 0.4,
                abs_moment: false,
                until: None,
                placement: Placement::Target,
                travel: 0.0,
                points: &[(0, TableCp::Target(55.0)), (3, TableCp::Target(55.0))],
            },
        ],
    },
    TableRow {
        id: "tidehunter_anchor_smash",
        allow_passive: false,
        activity: None,
        cast_point: None,
        directional: Some(false),
        radius: Some(140.0),
        duration: Some(1.8),
        zoom_out: Some(1.55),
        effects: &[TableFx {
            path: "particles/units/heroes/hero_tidehunter/tidehunter_anchor_hero.vpcf",
            delay: 0.0,
            abs_moment: false,
            until: None,
            placement: Placement::Hero,
            travel: 0.0,
            points: &[(0, TableCp::HeroGround), (1, TableCp::RadiusVec)],
        }],
    },
    TableRow {
        id: "tidehunter_ravage",
        allow_passive: false,
        activity: None,
        cast_point: None,
        directional: Some(false),
        radius: Some(165.0),
        duration: Some(2.6),
        zoom_out: Some(1.8),
        effects: &[
            TableFx {
                path: "particles/units/heroes/hero_tidehunter/tidehunter_spell_ravage.vpcf",
                delay: 0.0,
                abs_moment: false,
                until: None,
                placement: Placement::Hero,
                travel: 0.0,
                points: &[
                    (0, TableCp::HeroGround),
                    (1, TableCp::Vec3([55.0, 1.0, 1.0])),
                    (2, TableCp::Vec3([95.0, 1.0, 1.0])),
                    (3, TableCp::Vec3([135.0, 1.0, 1.0])),
                    (4, TableCp::Vec3([165.0, 1.0, 1.0])),
                    (5, TableCp::Vec3([195.0, 1.0, 1.0])),
                ],
            },
            TableFx {
                path: "particles/units/heroes/hero_tidehunter/tidehunter_spell_ravage_hit.vpcf",
                delay: 0.25,
                abs_moment: false,
                until: None,
                placement: Placement::Target,
                travel: 0.0,
                points: &[(0, TableCp::Target(0.0))],
            },
        ],
    },
    // --- Enigma ---
    TableRow {
        id: "enigma_malefice",
        allow_passive: false,
        activity: None,
        cast_point: None,
        directional: Some(true),
        radius: Some(100.0),
        duration: Some(2.0),
        zoom_out: Some(1.5),
        effects: &[TableFx {
            path: "particles/units/heroes/hero_enigma/enigma_malefice.vpcf",
            delay: 0.0,
            abs_moment: false,
            until: Some(1.7),
            placement: Placement::Target,
            travel: 0.0,
            points: &[(0, TableCp::Target(65.0))],
        }],
    },
    TableRow {
        id: "enigma_midnight_pulse",
        allow_passive: false,
        activity: Some("ACT_DOTA_MIDNIGHT_PULSE"),
        cast_point: None,
        directional: Some(true),
        radius: Some(185.0),
        duration: Some(2.4),
        zoom_out: Some(1.7),
        effects: &[TableFx {
            path: "particles/units/heroes/hero_enigma/enigma_midnight_pulse.vpcf",
            delay: 0.0,
            abs_moment: false,
            until: Some(2.1),
            placement: Placement::Target,
            travel: 0.0,
            points: &[(0, TableCp::Target(8.0)), (1, TableCp::RadiusVec)],
        }],
    },
    TableRow {
        id: "enigma_black_hole",
        allow_passive: false,
        activity: None,
        cast_point: None,
        directional: Some(true),
        radius: Some(135.0),
        duration: Some(3.0),
        zoom_out: Some(1.75),
        effects: &[TableFx {
            path: "particles/units/heroes/hero_enigma/enigma_blackhole.vpcf",
            delay: 0.0,
            abs_moment: false,
            until: Some(2.6),
            placement: Placement::Target,
            travel: 0.0,
            points: &[(0, TableCp::Target(0.0)), (1, TableCp::Target(0.0)), (2, TableCp::Target(0.0))],
        }],
    },
    // --- Earthshaker ---
    TableRow {
        id: "earthshaker_fissure",
        allow_passive: false,
        activity: None,
        cast_point: None,
        directional: Some(true),
        radius: Some(110.0),
        duration: Some(2.4),
        zoom_out: Some(1.7),
        effects: &[TableFx {
            path: "particles/units/heroes/hero_earthshaker/earthshaker_fissure.vpcf",
            delay: 0.0,
            abs_moment: false,
            until: Some(2.1),
            placement: Placement::Travelling,
            travel: 0.0,
            points: &[
                (0, TableCp::Forward(45.0, 0.0)),
                (1, TableCp::Forward(240.0, 0.0)),
                (2, TableCp::Vec3([2.0, 0.0, 0.0])),
            ],
        }],
    },
    TableRow {
        id: "earthshaker_enchant_totem",
        allow_passive: false,
        activity: None,
        cast_point: None,
        directional: Some(false),
        radius: Some(110.0),
        duration: Some(2.2),
        zoom_out: Some(1.45),
        effects: &[
            TableFx {
                path: "particles/units/heroes/hero_earthshaker/earthshaker_totem_cast.vpcf",
                delay: 0.0,
                abs_moment: false,
                until: None,
                placement: Placement::Hero,
                travel: 0.0,
                points: &[(0, TableCp::HeroGround)],
            },
            TableFx {
                path: "particles/units/heroes/hero_earthshaker/earthshaker_totem_buff.vpcf",
                delay: 0.0,
                abs_moment: false,
                until: Some(2.0),
                placement: Placement::Hero,
                travel: 0.0,
                points: &[(0, TableCp::Hero(Some("attach_totem")))],
            },
        ],
    },
    TableRow {
        id: "earthshaker_echo_slam",
        allow_passive: false,
        activity: None,
        cast_point: Some(0.15),
        directional: Some(false),
        radius: Some(150.0),
        duration: Some(2.2),
        zoom_out: Some(1.7),
        effects: &[
            TableFx {
                path: "particles/units/heroes/hero_earthshaker/earthshaker_echoslam_start.vpcf",
                delay: 0.0,
                abs_moment: false,
                until: None,
                placement: Placement::Hero,
                travel: 0.0,
                points: &[(0, TableCp::HeroGround), (1, TableCp::Vec3([5.0, 1.0, 0.0]))],
            },
            TableFx {
                path: "particles/units/heroes/hero_earthshaker/earthshaker_aftershock.vpcf",
                delay: 0.02,
                abs_moment: false,
                until: None,
                placement: Placement::Hero,
                travel: 0.0,
                points: &[(0, TableCp::HeroGround), (1, TableCp::RadiusVec)],
            },
        ],
    },
    // --- Zeus ---
    TableRow {
        id: "zuus_arc_lightning",
        allow_passive: false,
        activity: None,
        cast_point: None,
        directional: Some(true),
        radius: Some(100.0),
        duration: Some(1.6),
        zoom_out: Some(1.55),
        effects: &[TableFx {
            path: "particles/units/heroes/hero_zuus/zuus_arc_lightning.vpcf",
            delay: 0.0,
            abs_moment: false,
            until: None,
            placement: Placement::Travelling,
            travel: 0.1,
            points: &[(0, TableCp::Hero(Some("attach_attack1"))), (1, TableCp::Target(65.0))],
        }],
    },
    TableRow {
        id: "zuus_lightning_bolt",
        allow_passive: false,
        activity: None,
        cast_point: None,
        directional: Some(true),
        radius: Some(115.0),
        duration: Some(1.8),
        zoom_out: Some(1.6),
        effects: &[TableFx {
            path: "particles/units/heroes/hero_zuus/zuus_lightning_bolt.vpcf",
            delay: 0.0,
            abs_moment: false,
            until: None,
            placement: Placement::Target,
            travel: 0.0,
            points: &[(0, TableCp::SkyAboveTarget(420.0)), (1, TableCp::Target(0.0))],
        }],
    },
    TableRow {
        id: "zuus_thundergods_wrath",
        allow_passive: false,
        activity: Some("ACT_DOTA_CAST_ABILITY_4"),
        cast_point: None,
        directional: Some(true),
        radius: Some(130.0),
        duration: Some(2.1),
        zoom_out: Some(1.7),
        effects: &[
            TableFx {
                path: "particles/units/heroes/hero_zuus/zuus_thundergods_wrath_start.vpcf",
                delay: 0.0,
                abs_moment: false,
                until: None,
                placement: Placement::Hero,
                travel: 0.0,
                points: &[
                    (0, TableCp::Hero(Some("attach_attack1"))),
                    (1, TableCp::Hero(Some("attach_attack1"))),
                    (2, TableCp::Hero(Some("attach_attack2"))),
                ],
            },
            TableFx {
                path: "particles/units/heroes/hero_zuus/zuus_thundergods_wrath.vpcf",
                delay: 0.08,
                abs_moment: false,
                until: None,
                placement: Placement::Target,
                travel: 0.0,
                points: &[
                    (0, TableCp::SkyAboveTarget(480.0)),
                    (1, TableCp::Target(0.0)),
                    (2, TableCp::Target(0.0)),
                ],
            },
        ],
    },
    // --- Lion ---
    TableRow {
        id: "lion_impale",
        allow_passive: false,
        activity: None,
        cast_point: None,
        directional: Some(true),
        radius: Some(100.0),
        duration: Some(2.0),
        zoom_out: Some(1.6),
        effects: &[TableFx {
            path: "particles/units/heroes/hero_lion/lion_spell_impale.vpcf",
            delay: 0.0,
            abs_moment: false,
            until: Some(1.3),
            placement: Placement::Travelling,
            travel: 0.45,
            points: &[
                (0, TableCp::HeroGround),
                (1, TableCp::Velocity(460.0)),
                (3, TableCp::Travelling(0.0)),
            ],
        }],
    },
    TableRow {
        id: "lion_voodoo",
        allow_passive: false,
        activity: None,
        cast_point: Some(0.15),
        directional: Some(true),
        radius: Some(100.0),
        duration: Some(1.8),
        zoom_out: Some(1.5),
        effects: &[TableFx {
            path: "particles/units/heroes/hero_lion/lion_spell_voodoo.vpcf",
            delay: 0.0,
            abs_moment: false,
            until: None,
            placement: Placement::Target,
            travel: 0.0,
            points: &[(0, TableCp::Target(45.0))],
        }],
    },
    TableRow {
        id: "lion_mana_drain",
        allow_passive: false,
        activity: None,
        cast_point: None,
        directional: Some(true),
        radius: Some(100.0),
        duration: Some(2.6),
        zoom_out: Some(1.55),
        effects: &[TableFx {
            path: "particles/units/heroes/hero_lion/lion_spell_mana_drain.vpcf",
            delay: 0.0,
            abs_moment: false,
            until: Some(2.3),
            placement: Placement::Travelling,
            travel: 0.0,
            points: &[(0, TableCp::Target(65.0)), (1, TableCp::Hero(Some("attach_mouth")))],
        }],
    },
    TableRow {
        id: "lion_finger_of_death",
        allow_passive: false,
        activity: None,
        cast_point: None,
        directional: Some(true),
        radius: Some(110.0),
        duration: Some(1.9),
        zoom_out: Some(1.55),
        effects: &[TableFx {
            path: "particles/units/heroes/hero_lion/lion_spell_finger_of_death.vpcf",
            delay: 0.0,
            abs_moment: false,
            until: None,
            placement: Placement::Travelling,
            travel: 0.1,
            points: &[
                (0, TableCp::Hero(Some("attach_attack2"))),
                (1, TableCp::Target(65.0)),
                (2, TableCp::Target(65.0)),
                (3, TableCp::Hero(Some("attach_attack2"))),
                (4, TableCp::Target(65.0)),
            ],
        }],
    },
    // --- Crystal Maiden ---
    TableRow {
        id: "crystal_maiden_crystal_nova",
        allow_passive: false,
        activity: None,
        cast_point: None,
        directional: Some(true),
        radius: Some(125.0),
        duration: Some(2.1),
        zoom_out: Some(1.65),
        effects: &[TableFx {
            path: "particles/units/heroes/hero_crystalmaiden/maiden_crystal_nova.vpcf",
            delay: 0.0,
            abs_moment: false,
            until: None,
            placement: Placement::Target,
            travel: 0.0,
            points: &[
                (0, TableCp::Target(0.0)),
                (1, TableCp::RadiusVec),
                (2, TableCp::Target(0.0)),
            ],
        }],
    },
    TableRow {
        id: "crystal_maiden_frostbite",
        allow_passive: false,
        activity: None,
        cast_point: None,
        directional: Some(true),
        radius: Some(100.0),
        duration: Some(2.2),
        zoom_out: Some(1.55),
        effects: &[
            TableFx {
                path: "particles/units/heroes/hero_crystalmaiden/maiden_frostbite.vpcf",
                delay: 0.0,
                abs_moment: false,
                until: None,
                placement: Placement::Travelling,
                travel: 0.15,
                points: &[(0, TableCp::Hero(Some("attach_attack1"))), (1, TableCp::Target(50.0))],
            },
            TableFx {
                path: "particles/units/heroes/hero_crystalmaiden/maiden_frostbite_buff.vpcf",
                delay: 0.1,
                abs_moment: false,
                until: Some(1.9),
                placement: Placement::Target,
                travel: 0.0,
                points: &[(0, TableCp::Target(0.0))],
            },
        ],
    },
    TableRow {
        id: "crystal_maiden_freezing_field",
        allow_passive: false,
        activity: None,
        cast_point: Some(0.0),
        directional: Some(false),
        radius: Some(160.0),
        duration: Some(3.0),
        zoom_out: Some(1.75),
        effects: &[
            TableFx {
                path: "particles/units/heroes/hero_crystalmaiden/maiden_freezing_field_snow.vpcf",
                delay: 0.0,
                abs_moment: true,
                until: Some(2.7),
                placement: Placement::Hero,
                travel: 0.0,
                points: &[(0, TableCp::HeroGround), (1, TableCp::RadiusVec)],
            },
            TableFx {
                path: "particles/units/heroes/hero_crystalmaiden/maiden_freezing_field_caster.vpcf",
                delay: 0.0,
                abs_moment: true,
                until: Some(2.7),
                placement: Placement::Hero,
                travel: 0.0,
                points: &[(0, TableCp::HeroGround)],
            },
            TableFx {
                path: "particles/units/heroes/hero_crystalmaiden/maiden_freezing_field_explosion.vpcf",
                delay: 0.35,
                abs_moment: true,
                until: None,
                placement: Placement::Target,
                travel: 0.0,
                points: &[(0, TableCp::Forward(95.0, 0.0))],
            },
            TableFx {
                path: "particles/units/heroes/hero_crystalmaiden/maiden_freezing_field_explosion.vpcf",
                delay: 0.9,
                abs_moment: true,
                until: None,
                placement: Placement::Target,
                travel: 0.0,
                points: &[(0, TableCp::Forward(-85.0, 0.0))],
            },
        ],
    },
    // --- Sven ---
    TableRow {
        id: "sven_storm_bolt",
        allow_passive: false,
        activity: None,
        cast_point: None,
        directional: Some(true),
        radius: Some(115.0),
        duration: Some(2.0),
        zoom_out: Some(1.6),
        effects: &[
            TableFx {
                path: "particles/units/heroes/hero_sven/sven_spell_storm_bolt.vpcf",
                delay: 0.0,
                abs_moment: false,
                until: Some(0.75),
                placement: Placement::Travelling,
                travel: 0.45,
                points: &[
                    (0, TableCp::Hero(Some("attach_attack2"))),
                    (1, TableCp::Target(80.0)),
                    (2, TableCp::Vec3([390.0, 0.0, 0.0])),
                    (5, TableCp::Target(80.0)),
                ],
            },
            TableFx {
                path: "particles/units/heroes/hero_sven/sven_storm_bolt_projectile_explosion.vpcf",
                delay: 0.45,
                abs_moment: false,
                until: None,
                placement: Placement::Target,
                travel: 0.0,
                points: &[(0, TableCp::Target(80.0)), (1, TableCp::Target(80.0)), (3, TableCp::Target(80.0))],
            },
        ],
    },
    TableRow {
        id: "sven_warcry",
        allow_passive: false,
        activity: None,
        cast_point: Some(0.05),
        directional: Some(false),
        radius: Some(135.0),
        duration: Some(2.0),
        zoom_out: Some(1.5),
        effects: &[
            TableFx {
                path: "particles/units/heroes/hero_sven/sven_spell_warcry.vpcf",
                delay: 0.0,
                abs_moment: false,
                until: None,
                placement: Placement::Hero,
                travel: 0.0,
                points: &[
                    (0, TableCp::HeroGround),
                    (1, TableCp::HeroGround),
                    (2, TableCp::Hero(Some("attach_mouth"))),
                    (4, TableCp::RadiusX),
                ],
            },
            TableFx {
                path: "particles/units/heroes/hero_sven/sven_warcry_buff.vpcf",
                delay: 0.1,
                abs_moment: false,
                until: Some(1.8),
                placement: Placement::Hero,
                travel: 0.0,
                points: &[(0, TableCp::HeroGround)],
            },
        ],
    },
    TableRow {
        id: "sven_gods_strength",
        allow_passive: false,
        activity: None,
        cast_point: None,
        directional: Some(false),
        radius: Some(135.0),
        duration: Some(2.2),
        zoom_out: Some(1.5),
        effects: &[TableFx {
            path: "particles/units/heroes/hero_sven/sven_spell_gods_strength.vpcf",
            delay: 0.0,
            abs_moment: false,
            until: None,
            placement: Placement::Hero,
            travel: 0.0,
            points: &[(0, TableCp::HeroGround), (1, TableCp::HeroGround)],
        }],
    },
    // --- Phantom Assassin ---
    TableRow {
        id: "phantom_assassin_stifling_dagger",
        allow_passive: false,
        activity: None,
        cast_point: None,
        directional: Some(true),
        radius: Some(95.0),
        duration: Some(1.8),
        zoom_out: Some(1.55),
        effects: &[
            TableFx {
                path: "particles/units/heroes/hero_phantom_assassin/phantom_assassin_stifling_dagger.vpcf",
                delay: 0.0,
                abs_moment: false,
                until: Some(0.85),
                placement: Placement::Travelling,
                travel: 0.4,
                points: &[
                    (0, TableCp::Hero(Some("attach_attack1"))),
                    (1, TableCp::Target(65.0)),
                    (2, TableCp::Vec3([420.0, 0.0, 0.0])),
                    (4, TableCp::Target(65.0)),
                ],
            },
            TableFx {
                path: "particles/units/heroes/hero_phantom_assassin/phantom_assassin_stifling_dagger_explosion.vpcf",
                delay: 0.4,
                abs_moment: false,
                until: None,
                placement: Placement::Target,
                travel: 0.0,
                points: &[(0, TableCp::Target(65.0)), (3, TableCp::Target(65.0))],
            },
        ],
    },
    TableRow {
        id: "phantom_assassin_phantom_strike",
        allow_passive: false,
        activity: None,
        cast_point: None,
        directional: Some(true),
        radius: Some(100.0),
        duration: Some(1.8),
        zoom_out: Some(1.55),
        effects: &[
            TableFx {
                path: "particles/units/heroes/hero_phantom_assassin/phantom_assassin_phantom_strike_start.vpcf",
                delay: 0.0,
                abs_moment: false,
                until: None,
                placement: Placement::Hero,
                travel: 0.0,
                points: &[(0, TableCp::HeroGround), (1, TableCp::Target(0.0))],
            },
            TableFx {
                path: "particles/units/heroes/hero_phantom_assassin/phantom_assassin_phantom_strike_end.vpcf",
                delay: 0.12,
                abs_moment: false,
                until: None,
                placement: Placement::Target,
                travel: 0.0,
                points: &[(0, TableCp::Target(0.0)), (1, TableCp::HeroGround)],
            },
        ],
    },
    TableRow {
        id: "phantom_assassin_blur",
        allow_passive: false,
        activity: None,
        cast_point: None,
        directional: Some(false),
        radius: Some(100.0),
        duration: Some(2.2),
        zoom_out: Some(1.4),
        effects: &[
            TableFx {
                path: "particles/units/heroes/hero_phantom_assassin/phantom_assassin_active_blur_start.vpcf",
                delay: 0.0,
                abs_moment: false,
                until: None,
                placement: Placement::Hero,
                travel: 0.0,
                points: &[(0, TableCp::HeroGround)],
            },
            TableFx {
                path: "particles/units/heroes/hero_phantom_assassin/phantom_assassin_active_blur.vpcf",
                delay: 0.05,
                abs_moment: false,
                until: Some(2.0),
                placement: Placement::Hero,
                travel: 0.0,
                points: &[(0, TableCp::HeroGround)],
            },
        ],
    },
    // --- Omniknight ---
    TableRow {
        id: "omniknight_purification",
        allow_passive: false,
        activity: None,
        cast_point: None,
        directional: Some(true),
        radius: Some(125.0),
        duration: Some(2.0),
        zoom_out: Some(1.6),
        effects: &[
            TableFx {
                path: "particles/units/heroes/hero_omniknight/omniknight_purification_cast.vpcf",
                delay: 0.0,
                abs_moment: false,
                until: None,
                placement: Placement::Hero,
                travel: 0.0,
                points: &[(0, TableCp::Hero(Some("attach_attack2"))), (1, TableCp::Target(65.0))],
            },
            TableFx {
                path: "particles/units/heroes/hero_omniknight/omniknight_purification.vpcf",
                delay: 0.08,
                abs_moment: false,
                until: None,
                placement: Placement::Target,
                travel: 0.0,
                points: &[
                    (0, TableCp::Target(0.0)),
                    (1, TableCp::RadiusVec),
                    (2, TableCp::Target(0.0)),
                ],
            },
        ],
    },
    TableRow {
        id: "omniknight_martyr",
        allow_passive: false,
        activity: None,
        cast_point: None,
        directional: Some(true),
        radius: Some(110.0),
        duration: Some(2.1),
        zoom_out: Some(1.55),
        effects: &[
            TableFx {
                path: "particles/units/heroes/hero_omniknight/omniknight_repel_cast.vpcf",
                delay: 0.0,
                abs_moment: false,
                until: None,
                placement: Placement::Hero,
                travel: 0.0,
                points: &[(0, TableCp::Hero(Some("attach_attack2"))), (1, TableCp::Target(55.0))],
            },
            TableFx {
                path: "particles/units/heroes/hero_omniknight/omniknight_repel_buff.vpcf",
                delay: 0.1,
                abs_moment: false,
                until: Some(1.9),
                placement: Placement::Target,
                travel: 0.0,
                points: &[(0, TableCp::Target(0.0))],
            },
        ],
    },
    TableRow {
        id: "omniknight_guardian_angel",
        allow_passive: false,
        activity: None,
        cast_point: None,
        directional: Some(false),
        radius: Some(135.0),
        duration: Some(2.5),
        zoom_out: Some(1.55),
        effects: &[
            TableFx {
                path: "particles/units/heroes/hero_omniknight/omniknight_guardian_angel_omni.vpcf",
                delay: 0.0,
                abs_moment: false,
                until: Some(2.3),
                placement: Placement::Hero,
                travel: 0.0,
                points: &[
                    (0, TableCp::HeroGround),
                    (1, TableCp::HeroGround),
                    (5, TableCp::HeroGround),
                ],
            },
            TableFx {
                path: "particles/units/heroes/hero_omniknight/omniknight_guardian_angel_aura.vpcf",
                delay: 0.05,
                abs_moment: false,
                until: Some(2.3),
                placement: Placement::Hero,
                travel: 0.0,
                points: &[(0, TableCp::HeroGround), (1, TableCp::RadiusX)],
            },
        ],
    },
];

fn text_of(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

fn first_number(s: &str) -> Option<f32> {
    s.split_whitespace().find_map(|tok| tok.parse::<f32>().ok().filter(|v| v.is_finite()))
}

fn strip_bom(bytes: &[u8]) -> &[u8] {
    bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes)
}

/// Parses a single `AbilityValues` / `AbilitySpecial` block to find a representative AoE radius.
fn parse_radius(script: &[u8], body: Bounds) -> Option<f32> {
    let mut best: Option<(u8, f32)> = None;
    let _ = kv::each_child(script, body, |child| {
        let key = text_of(child.key).to_lowercase();
        let rank = if key == "radius" || key == "aoe" || key == "area_of_effect" {
            Some(0)
        } else if key.contains("radius") || key.ends_with("_aoe") || key.contains("_aoe_") {
            Some(1)
        } else if key.contains("width") {
            Some(2)
        } else {
            None
        };
        let Some(rank) = rank else { return true };
        let val = if let Some(v) = child.value {
            first_number(&text_of(v))
        } else if let Some(sub) = child.body {
            let mut found = None;
            let _ = kv::each_child(script, sub, |f| {
                if f.key.eq_ignore_ascii_case(b"value") {
                    if let Some(v) = f.value {
                        found = first_number(&text_of(v));
                    }
                    return false;
                }
                true
            });
            found
        } else {
            None
        };
        if let Some(r) = val.filter(|&r| r > 0.0) {
            if best.is_none_or(|(b, _)| rank < b) {
                best = Some((rank, r));
            }
        }
        true
    });
    best.map(|(_, r)| r)
}

fn parse_ability_def(script: &[u8], id: String, body: Bounds) -> AbilityDef {
    let mut def = AbilityDef { id, ..AbilityDef::default() };
    let _ = kv::each_child(script, body, |field| {
        let key = text_of(field.key);
        if let Some(v) = field.value {
            let val = text_of(v);
            match key.as_str() {
                k if k.eq_ignore_ascii_case("AbilityBehavior") => def.behavior = val,
                k if k.eq_ignore_ascii_case("AbilityType") => def.ability_type = val,
                k if k.eq_ignore_ascii_case("AbilityCastAnimation") => {
                    if !val.is_empty() && !val.eq_ignore_ascii_case("ACT_INVALID") {
                        def.cast_animation = Some(val);
                    }
                }
                k if k.eq_ignore_ascii_case("AbilityChannelAnimation") => {
                    if !val.is_empty() && !val.eq_ignore_ascii_case("ACT_INVALID") {
                        def.channel_animation = Some(val);
                    }
                }
                k if k.eq_ignore_ascii_case("AbilityCastPoint") => def.cast_point = first_number(&val),
                k if k.eq_ignore_ascii_case("AbilityChannelTime") => {
                    def.channel_time = first_number(&val).filter(|&v| v > 0.0);
                }
                k if k.eq_ignore_ascii_case("AbilityDuration") => {
                    def.duration = first_number(&val).filter(|&v| v > 0.0);
                }
                k if k.eq_ignore_ascii_case("Innate") => def.innate = val.trim() == "1",
                _ => {}
            }
        } else if let Some(sub) = field.body {
            if (key.eq_ignore_ascii_case("AbilityValues") || key.eq_ignore_ascii_case("AbilitySpecial"))
                && def.radius.is_none()
            {
                def.radius = parse_radius(script, sub);
            }
        }
        true
    });
    def
}

/// Parses a hero script (`scripts/npc/heroes/npc_dota_hero_<hero>.txt`) for its ability slots,
/// particle folder, and `AbilityDefinitions`.
pub fn parse_hero_script(raw: &[u8]) -> ParsedHeroScript {
    let script = strip_bom(raw);
    let mut out = ParsedHeroScript::default();
    let Ok(Some((_, _, after_root))) = kv::read_token(script, 0) else { return out };
    let Ok(root_bounds) = kv::block_bounds(script, after_root) else { return out };
    let mut hero_body: Option<Bounds> = None;
    let _ = kv::each_child(script, root_bounds, |child| {
        if let Some(body) = child.body {
            let key = text_of(child.key);
            if key.starts_with("npc_dota_hero_") {
                hero_body = Some(body);
                return false;
            }
        }
        true
    });
    let Some(hero_body) = hero_body else { return out };

    let mut numbered: Vec<(u32, String)> = Vec::new();
    let _ = kv::each_child(script, hero_body, |child| {
        let key = text_of(child.key);
        if let Some(v) = child.value {
            if key.eq_ignore_ascii_case("particle_folder") {
                let p = text_of(v).trim().replace('\\', "/").trim_end_matches('/').to_lowercase();
                if !p.is_empty() {
                    out.particle_folder = Some(p);
                }
            } else if let Some(rest) = key.strip_prefix("Ability") {
                if let Ok(n) = rest.parse::<u32>() {
                    if (1..=9).contains(&n) {
                        let aid = text_of(v).trim().to_lowercase();
                        if !aid.is_empty() {
                            numbered.push((n, aid));
                        }
                    }
                }
            }
        } else if let Some(body) = child.body {
            if key.eq_ignore_ascii_case("AbilityDefinitions") {
                let _ = kv::each_child(script, body, |ab| {
                    if let Some(ab_body) = ab.body {
                        let aid = text_of(ab.key).trim().to_lowercase();
                        if !aid.is_empty() {
                            let def = parse_ability_def(script, aid.clone(), ab_body);
                            out.defs.insert(aid, def);
                        }
                    }
                    true
                });
            }
        }
        true
    });

    numbered.sort_by_key(|(n, _)| *n);
    let mut seen = HashSet::new();
    for (_, aid) in numbered {
        if seen.insert(aid.clone()) {
            out.slots.push(aid);
        }
    }
    out
}

/// Extracts `DOTA_Tooltip_ability_<id>` display names from `resource/localization/abilities_*.txt`.
/// Keeps only short ability titles (skipping descriptions, notes, lore and facet blurbs).
pub fn ability_titles_from_localization(data: &[u8]) -> HashMap<String, String> {
    let text = crate::cosmetic_names::localization_text(data);
    let mut out = HashMap::new();
    const PREFIX: &str = "dota_tooltip_ability_";
    for line in text.lines() {
        let trimmed = line.trim_start();
        if !trimmed.starts_with('"') {
            continue;
        }
        let Some(k_end) = trimmed[1..].find('"') else { continue };
        let key = &trimmed[1..1 + k_end];
        if key.len() <= PREFIX.len() || !key[..PREFIX.len()].eq_ignore_ascii_case(PREFIX) {
            continue;
        }
        let ability = key[PREFIX.len()..].to_lowercase();
        // Skip description/lore/note/tooltip subkeys while keeping actual ability titles.
        if ability.contains("_description")
            || ability.contains("_lore")
            || ability.contains("_note")
            || ability.contains("_aghanim")
            || ability.contains("_shard")
            || ability.contains("_facet")
            || ability.contains("___")
            || ability.starts_with("special_bonus_")
        {
            continue;
        }
        let rest = &trimmed[2 + k_end..];
        let Some(v_start) = rest.find('"') else { continue };
        let after = &rest[v_start + 1..];
        let mut val = String::new();
        let mut chars = after.chars();
        while let Some(c) = chars.next() {
            if c == '"' {
                break;
            }
            if c == '\\' {
                if let Some(n) = chars.next() {
                    match n {
                        'n' => val.push('\n'),
                        't' => val.push('\t'),
                        '"' | '\\' => val.push(n),
                        other => val.push(other),
                    }
                }
            } else {
                val.push(c);
            }
        }
        let clean = val.trim();
        if !clean.is_empty() && clean.len() <= 80 && !clean.contains('\n') && !clean.starts_with('[') {
            out.entry(ability).or_insert_with(|| clean.to_string());
        }
    }
    out
}

/// Cached ability titles for a Valve language (with English fallback), keyed by `(lang, len)`.
pub fn cached_ability_titles(
    read: &dyn Fn(&str) -> Option<Vec<u8>>,
    ui_lang: &str,
) -> Arc<HashMap<String, String>> {
    type Cache = HashMap<(String, usize), Arc<HashMap<String, String>>>;
    static CACHE: OnceLock<Mutex<Cache>> = OnceLock::new();
    let valve = crate::i18n::valve_language(ui_lang);
    let primary = read(&format!("resource/localization/abilities_{valve}.txt"));
    let fallback = if valve != "english" {
        read("resource/localization/abilities_english.txt")
    } else {
        None
    };
    let key = (
        valve.to_string(),
        primary.as_ref().map_or(0, Vec::len) ^ fallback.as_ref().map_or(0, Vec::len).rotate_left(13),
    );
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(hit) = cache.lock().unwrap_or_else(|e| e.into_inner()).get(&key).cloned() {
        return hit;
    }
    let mut map = primary.as_deref().map(ability_titles_from_localization).unwrap_or_default();
    if let Some(en) = fallback.as_deref() {
        for (k, v) in ability_titles_from_localization(en) {
            map.entry(k).or_insert(v);
        }
    }
    let map = Arc::new(map);
    cache.lock().unwrap_or_else(|e| e.into_inner()).insert(key, map.clone());
    map
}

/// Formats an ability id (`lina_dragon_slave` -> `Dragon Slave`) when localization is unavailable.
pub fn fallback_ability_name(hero: &str, id: &str) -> String {
    let hero_short = hero.strip_prefix("npc_dota_hero_").unwrap_or(hero);
    let rest = id
        .strip_prefix(&format!("{hero_short}_"))
        .or_else(|| {
            let flat_h = hero_short.replace('_', "");
            id.strip_prefix(&format!("{flat_h}_"))
        })
        .unwrap_or(id);
    let small = ["of", "the", "and", "in", "on", "to", "a"];
    rest.split('_')
        .filter(|w| !w.is_empty())
        .enumerate()
        .map(|(i, w)| {
            if i > 0 && small.contains(&w) {
                w.to_string()
            } else {
                let mut c = w.chars();
                c.next().map_or_else(String::new, |f| f.to_uppercase().collect::<String>() + c.as_str())
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn is_skipped_id(id: &str) -> bool {
    id.is_empty()
        || id.starts_with("special_bonus_")
        || id == "generic_hidden"
        || id == "attribute_bonus"
        || id == "dota_empty_ability"
        || id.ends_with("_empty")
        || id.ends_with("_empty1")
        || id.ends_with("_empty2")
        || id.ends_with("_stop")
        || id.ends_with("_cancel")
        || id.ends_with("_release")
        || id.ends_with("_end")
        || id.ends_with("_ad")
}

fn has_flag(behavior: &str, flag: &str) -> bool {
    behavior.split('|').any(|part| part.trim().eq_ignore_ascii_case(flag))
}

fn is_directional(behavior: &str) -> bool {
    has_flag(behavior, "DOTA_ABILITY_BEHAVIOR_UNIT_TARGET")
        || has_flag(behavior, "DOTA_ABILITY_BEHAVIOR_POINT")
        || has_flag(behavior, "DOTA_ABILITY_BEHAVIOR_DIRECTIONAL")
        || has_flag(behavior, "DOTA_ABILITY_BEHAVIOR_VECTOR_TARGETING")
}

fn is_aoe(behavior: &str) -> bool {
    has_flag(behavior, "DOTA_ABILITY_BEHAVIOR_AOE")
}

fn is_channelled(def: &AbilityDef) -> bool {
    has_flag(&def.behavior, "DOTA_ABILITY_BEHAVIOR_CHANNELLED") || def.channel_time.is_some()
}

/// Scales a real Dota ability radius (often 200..1200 units) to fit the hero preview frame.
pub fn preview_radius(real: Option<f32>) -> f32 {
    match real {
        Some(r) if r > 0.0 => (60.0 + r * 0.22).clamp(90.0, 165.0),
        _ => 115.0,
    }
}

/// Matches an ability's cast/channel activity against the hero's resolved `Motion` list.
fn match_clip(motions: &[Motion], def: &AbilityDef, override_act: Option<&str>) -> (Option<String>, Option<String>) {
    let find_act = |act: &str| {
        motions
            .iter()
            .find(|m| m.act.eq_ignore_ascii_case(act))
            .map(|m| (m.act.clone(), m.name.clone()))
    };
    if let Some(act) = override_act {
        if let Some((a, name)) = find_act(act) {
            return (Some(a), Some(name));
        }
    }
    if is_channelled(def) {
        if let Some(ch) = def.channel_animation.as_deref() {
            if let Some((a, name)) = find_act(ch) {
                return (Some(a), Some(name));
            }
        }
    }
    if let Some(act) = def.cast_animation.as_deref() {
        if let Some((a, name)) = find_act(act) {
            return (Some(a), Some(name));
        }
        // Some hero models tag a sequence as OVERRIDE_ABILITY_N when the script says CAST_ABILITY_N or vice versa.
        if let Some(n) = act.strip_prefix("ACT_DOTA_CAST_ABILITY_") {
            if let Some((a, name)) = find_act(&format!("ACT_DOTA_OVERRIDE_ABILITY_{n}")) {
                return (Some(a), Some(name));
            }
            if is_channelled(def) {
                if let Some((a, name)) = find_act(&format!("ACT_DOTA_CHANNEL_ABILITY_{n}")) {
                    return (Some(a), Some(name));
                }
            }
        } else if let Some(n) = act.strip_prefix("ACT_DOTA_OVERRIDE_ABILITY_") {
            if let Some((a, name)) = find_act(&format!("ACT_DOTA_CAST_ABILITY_{n}")) {
                return (Some(a), Some(name));
            }
        }
    }
    (override_act.map(String::from).or_else(|| def.cast_animation.clone()), None)
}

/// Hero-specific particle filename prefixes besides `<hero>`.
fn hero_prefixes(hero_short: &str, folder: &str) -> Vec<String> {
    let mut out = vec![hero_short.to_string()];
    let flat = hero_short.replace('_', "");
    if flat != hero_short {
        out.push(flat);
    }
    if let Some(dir_name) = folder.rsplit('/').next().and_then(|s| s.strip_prefix("hero_")) {
        if !out.iter().any(|p| p == dir_name) {
            out.push(dir_name.to_string());
        }
    }
    let extra = match hero_short {
        "crystal_maiden" => Some("maiden"),
        "drow_ranger" => Some("drow"),
        "naga_siren" => Some("siren"),
        "vengefulspirit" => Some("vengeful"),
        "shadow_shaman" => Some("shadowshaman"),
        "witch_doctor" => Some("witchdoctor"),
        "phantom_lancer" => Some("phantomlancer"),
        "obsidian_destroyer" => Some("obsidian_destroyer"),
        "rattletrap" => Some("rattletrap"),
        "nevermore" => Some("nevermore"),
        "skeleton_king" => Some("skeletonking"),
        "queenofpain" => Some("queen"),
        "storm_spirit" => Some("stormspirit"),
        "ember_spirit" => Some("ember_spirit"),
        "earth_spirit" => Some("earth_spirit"),
        "void_spirit" => Some("void_spirit"),
        "spirit_breaker" => Some("spirit_breaker"),
        "templar_assassin" => Some("templar_assassin"),
        "bounty_hunter" => Some("bounty_hunter"),
        "dragon_knight" => Some("dragon_knight"),
        "centaur" => Some("centaur"),
        "ancient_apparition" => Some("ancient_apparition"),
        "faceless_void" => Some("faceless_void"),
        _ => None,
    };
    if let Some(e) = extra {
        if !out.iter().any(|p| p == e) {
            out.push(e.to_string());
        }
    }
    out
}

/// Filters out child/sub-layer/fallback `.vpcf` names when scanning a folder by wildcard.
fn is_noise_suffix(stem: &str) -> bool {
    const BAD: &[&str] = &[
        "_b", "_c", "_d", "_e", "_f", "_g", "_h", "_i", "_j", "_k", "_l", "_m", "_n", "_o",
        "_low", "_mid", "_fallback", "_unused", "_old", "_null", "_endcap", "_test",
        "_debris", "_dust", "_smoke", "_light", "_glow", "_sparks", "_flash", "_warp",
        "_shadow", "_screen", "_rubick", "_scepter", "_shard", "_model", "_ground",
        "_cracks", "_embers", "_ripple", "_ring", "_rings", "_core", "_trail", "_trails",
    ];
    BAD.iter().any(|s| stem.ends_with(s))
}

/// Finds a stock particle effect path for an ability using the general naming rule:
/// `particles/units/heroes/hero_<h>/<h>_<ability>*.vpcf`.
fn find_effect_by_name(
    hero_short: &str,
    folder: &str,
    ability_id: &str,
    has_file: &dyn Fn(&str) -> bool,
    folder_paths: &[&str],
) -> Option<String> {
    let short = ability_id
        .strip_prefix(&format!("{hero_short}_"))
        .or_else(|| {
            let flat = hero_short.replace('_', "");
            ability_id.strip_prefix(&format!("{flat}_"))
        })
        .unwrap_or(ability_id);
    let flat_short = short.replace('_', "");
    let prefixes = hero_prefixes(hero_short, folder);

    // 1. Direct O(1) lookups for standard Valve naming patterns.
    for pfx in &prefixes {
        for cand in [
            format!("{folder}/{pfx}_{short}.vpcf"),
            format!("{folder}/{pfx}_spell_{short}.vpcf"),
            format!("{folder}/{pfx}_{flat_short}.vpcf"),
            format!("{folder}/{pfx}_spell_{flat_short}.vpcf"),
            format!("{folder}/{pfx}_{short}_cast.vpcf"),
            format!("{folder}/{pfx}_{short}_start.vpcf"),
            format!("{folder}/{pfx}_{short}_proj.vpcf"),
            format!("{folder}/{pfx}_{short}_projectile.vpcf"),
            format!("{folder}/{pfx}_{short}_buff.vpcf"),
            format!("{folder}/{pfx}_{short}_aura.vpcf"),
        ] {
            if has_file(&format!("{cand}_c")) {
                return Some(cand);
            }
        }
    }
    let exact_id = format!("{folder}/{ability_id}.vpcf");
    if has_file(&format!("{exact_id}_c")) {
        return Some(exact_id);
    }

    // 2. Wildcard fallback over the hero's particle folder (`<h>_<short>*.vpcf`).
    if folder_paths.is_empty() {
        return None;
    }
    let mut matches: Vec<(u8, usize, String)> = Vec::new();
    for &p in folder_paths {
        let Some(vpcf) = p.strip_suffix("_c") else { continue };
        let Some(file) = vpcf.rsplit('/').next() else { continue };
        let Some(stem) = file.strip_suffix(".vpcf") else { continue };
        let flat_stem = stem.replace('_', "");
        let matched = prefixes.iter().any(|pfx| {
            let fp = pfx.replace('_', "");
            flat_stem.starts_with(&format!("{fp}{flat_short}"))
                || flat_stem.starts_with(&format!("{fp}spell{flat_short}"))
        }) || (flat_short.len() >= 6 && flat_stem.contains(&flat_short));
        if !matched || is_noise_suffix(stem) {
            continue;
        }
        let rank = if stem.ends_with(&format!("_{short}")) || stem.ends_with(&format!("_{flat_short}")) {
            0
        } else if stem.ends_with("_cast") || stem.ends_with("_start") || stem.ends_with("_proj") || stem.ends_with("_projectile") {
            1
        } else if stem.ends_with("_buff") || stem.ends_with("_aura") || stem.ends_with("_impact") || stem.ends_with("_hit") {
            2
        } else {
            3
        };
        matches.push((rank, stem.len(), vpcf.to_string()));
    }
    matches.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
    matches.into_iter().next().map(|(_, _, p)| p)
}

fn resolve_table_cp(cp: TableCp, radius: f32) -> ControlPoint {
    match cp {
        TableCp::Hero(att) => ControlPoint::Hero(att.map(String::from)),
        TableCp::HeroGround => ControlPoint::HeroGround,
        TableCp::Target(z) => ControlPoint::Target { z },
        TableCp::Travelling(z) => ControlPoint::Travelling { z },
        TableCp::Forward(d, z) => ControlPoint::Forward { distance: d, z },
        TableCp::SkyAboveTarget(h) => ControlPoint::SkyAboveTarget { height: h },
        TableCp::Velocity(s) => ControlPoint::Velocity { speed: s },
        TableCp::RadiusVec => ControlPoint::Vector([radius, radius, radius]),
        TableCp::RadiusX => ControlPoint::Vector([radius, 0.0, 0.0]),
        TableCp::Vec3(v) => ControlPoint::Vector(v),
    }
}

/// Builds a reasonable default effect specification for an ability found by the general naming rule.
fn default_effect(path: String, def: &AbilityDef, cast_point: f32, directional: bool, radius: f32) -> AbilityEffect {
    let lower = path.to_lowercase();
    let is_proj = lower.contains("_proj") || lower.contains("_bolt") || lower.contains("_arrow") || lower.contains("_wave");
    let placement = if !directional {
        Placement::Hero
    } else if is_proj {
        Placement::Travelling
    } else {
        Placement::Target
    };
    let points = match placement {
        Placement::Hero => {
            let mut pts = vec![(0, ControlPoint::HeroGround)];
            if is_aoe(&def.behavior) || def.radius.is_some() {
                pts.push((1, ControlPoint::Vector([radius, radius, radius])));
            }
            pts
        }
        Placement::Target => {
            let z = if is_aoe(&def.behavior) { 0.0 } else { 55.0 };
            let mut pts = vec![(0, ControlPoint::Target { z })];
            if is_aoe(&def.behavior) || def.radius.is_some() {
                pts.push((1, ControlPoint::Vector([radius, radius, radius])));
            } else {
                pts.push((1, ControlPoint::Target { z }));
            }
            pts
        }
        Placement::Travelling => vec![
            (0, ControlPoint::Hero(Some("attach_attack1".into()))),
            (1, ControlPoint::Target { z: 60.0 }),
            (2, ControlPoint::Vector([460.0, 0.0, 0.0])),
            (3, ControlPoint::Travelling { z: 60.0 }),
        ],
    };
    let travel = if placement == Placement::Travelling { 0.45 } else { 0.0 };
    AbilityEffect { path, moment: cast_point, until: None, placement, travel, points }
}

/// Lists a hero's castable abilities from its script, model motions, VPK existence check and
/// localized title lookup.
///
/// - Passive abilities, talents, hidden and sub-abilities are excluded (except proc abilities
///   explicitly listed in the hand-made table, such as Axe's Counter Helix).
/// - An ability with a clip but no found effect is kept with an empty `effects` list.
/// - An ability with neither a clip nor an effect is omitted.
pub fn list_hero_abilities(
    hero: &str,
    script: &[u8],
    motions: &[Motion],
    has_file: &dyn Fn(&str) -> bool,
    folder_paths: &[&str],
    localize: &dyn Fn(&str) -> Option<String>,
) -> Vec<HeroAbility> {
    let hero_short = hero.strip_prefix("npc_dota_hero_").unwrap_or(hero).to_lowercase();
    let parsed = parse_hero_script(script);
    let folder = parsed.particle_folder.unwrap_or_else(|| {
        let f = crate::recolor_layers::hero_particle_folder(folder_paths.iter().copied(), &hero_short);
        f.trim_end_matches('/').to_string()
    });

    let mut out = Vec::new();
    for id in &parsed.slots {
        if is_skipped_id(id) {
            continue;
        }
        let table = TABLE.iter().find(|r| r.id == id);
        let def = parsed.defs.get(id).cloned().unwrap_or_else(|| AbilityDef { id: id.clone(), ..AbilityDef::default() });
        if def.ability_type.eq_ignore_ascii_case("ABILITY_TYPE_ATTRIBUTES") {
            continue;
        }
        if has_flag(&def.behavior, "DOTA_ABILITY_BEHAVIOR_HIDDEN") {
            continue;
        }
        let passive = has_flag(&def.behavior, "DOTA_ABILITY_BEHAVIOR_PASSIVE");
        if passive && !table.is_some_and(|r| r.allow_passive) {
            continue;
        }
        if def.innate && passive && !table.is_some_and(|r| r.allow_passive) {
            continue;
        }

        let cast_point = table.and_then(|r| r.cast_point).or(def.cast_point).unwrap_or(0.3).clamp(0.0, 1.5);
        let channelled = is_channelled(&def);
        let directional = table.and_then(|r| r.directional).unwrap_or_else(|| is_directional(&def.behavior));
        let radius = table.and_then(|r| r.radius).unwrap_or_else(|| preview_radius(def.radius));
        let (activity, clip) = match_clip(motions, &def, table.and_then(|r| r.activity));

        let effects: Vec<AbilityEffect> = if let Some(row) = table {
            row.effects
                .iter()
                .filter(|fx| has_file(&format!("{}_c", fx.path)))
                .map(|fx| AbilityEffect {
                    path: fx.path.to_string(),
                    moment: if fx.abs_moment { fx.delay } else { (cast_point + fx.delay).max(0.0) },
                    until: fx.until,
                    placement: fx.placement,
                    travel: fx.travel,
                    points: fx.points.iter().map(|&(i, cp)| (i, resolve_table_cp(cp, radius))).collect(),
                })
                .collect()
        } else if let Some(path) = find_effect_by_name(&hero_short, &folder, id, has_file, folder_paths) {
            vec![default_effect(path, &def, cast_point, directional, radius)]
        } else {
            Vec::new()
        };

        // No ability without a clip AND an effect is listed.
        if clip.is_none() && effects.is_empty() {
            continue;
        }

        let duration = table
            .and_then(|r| r.duration)
            .unwrap_or_else(|| if channelled { 2.8 } else { (cast_point + 1.6).clamp(1.6, 2.8) });
        let zoom_out = table.and_then(|r| r.zoom_out).unwrap_or_else(|| {
            if effects.is_empty() {
                1.0
            } else if directional || is_aoe(&def.behavior) {
                1.55
            } else {
                1.4
            }
        });
        let name = localize(id).filter(|s| !s.is_empty()).unwrap_or_else(|| fallback_ability_name(&hero_short, id));
        out.push(HeroAbility {
            id: id.clone(),
            name,
            activity,
            clip,
            cast_point,
            duration,
            channelled,
            directional,
            radius,
            zoom_out,
            effects,
        });
    }
    out
}

/// Cached per-folder `.vpcf_c` lists under `particles/units/heroes/` for a VPK index so listing
/// abilities does not rescan the entire VPK on every hero open.
pub fn cached_hero_particle_paths(pak: &crate::vpk::Index) -> Arc<HashMap<String, Vec<String>>> {
    type Cache = HashMap<String, Arc<HashMap<String, Vec<String>>>>;
    static CACHE: OnceLock<Mutex<Cache>> = OnceLock::new();
    let key = crate::vpk_shared::key_of(pak.dir_path())
        .unwrap_or_else(|_| pak.dir_path().to_string_lossy().into_owned());
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(hit) = cache.lock().unwrap_or_else(|e| e.into_inner()).get(&key).cloned() {
        return hit;
    }
    let mut by_folder: HashMap<String, Vec<String>> = HashMap::new();
    for p in pak.paths() {
        if p.starts_with("particles/units/heroes/") && p.ends_with(".vpcf_c") {
            if let Some((dir, _)) = p.rsplit_once('/') {
                by_folder.entry(dir.to_string()).or_default().push(p.to_string());
            }
        }
    }
    let map = Arc::new(by_folder);
    cache.lock().unwrap_or_else(|e| e.into_inner()).insert(key, map.clone());
    map
}

/// The castable abilities of a hero as the game's own pak has them. The window names a hero without the
/// `npc_dota_hero_` its files have, so both names will do.
pub fn hero_abilities(pak: &crate::vpk::Index, hero: &str, motions: &[Motion], ui_lang: &str) -> Vec<HeroAbility> {
    let read = |p: &str| pak.read(p).ok().flatten();
    let short = hero.strip_prefix("npc_dota_hero_").unwrap_or(hero);
    let Some(script) = read(&format!("scripts/npc/heroes/npc_dota_hero_{short}.txt")) else { return vec![] };
    let folder =
        parse_hero_script(&script).particle_folder.unwrap_or_else(|| format!("particles/units/heroes/hero_{short}"));
    let by_folder = cached_hero_particle_paths(pak);
    let paths: Vec<&str> = by_folder.get(&folder).into_iter().flatten().map(String::as_str).collect();
    let titles = cached_ability_titles(&read, ui_lang);
    list_hero_abilities(short, &script, motions, &|p| pak.has(p), &paths, &|id| titles.get(id).cloned())
}

/// Applies item particle swaps (`Dress.swaps`) to an ability's stock effect paths.
pub fn swapped_effect_path<'a>(path: &'a str, swaps: &'a HashMap<String, String>) -> &'a str {
    swaps.get(path).map(String::as_str).unwrap_or(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn motion(name: &str, act: &str) -> Motion {
        Motion { name: name.into(), group: "ability", act: act.into(), mods: vec![], once: true }
    }

    const SAMPLE_SCRIPT: &[u8] = br#"
"DOTAHeroes"
{
    "npc_dota_hero_testmage"
    {
        "Ability1" "testmage_fireball"
        "Ability2" "testmage_frost_ring"
        "Ability3" "testmage_passive_aura"
        "Ability4" "testmage_hidden_sub"
        "Ability5" "generic_hidden"
        "Ability6" "testmage_meteor"
        "Ability10" "special_bonus_unique_testmage_1"
        "particle_folder" "particles/units/heroes/hero_testmage"
        "AbilityDraftAbilities"
        {
            "Ability1" "testmage_fireball"
        }
        "AbilityDefinitions"
        {
            "testmage_fireball"
            {
                "AbilityBehavior" "DOTA_ABILITY_BEHAVIOR_UNIT_TARGET | DOTA_ABILITY_BEHAVIOR_POINT"
                "AbilityCastPoint" "0.35 0.35 0.35 0.35"
                "AbilityCastAnimation" "ACT_DOTA_CAST_ABILITY_1"
                "AbilityValues"
                {
                    "radius" "220"
                }
            }
            "testmage_frost_ring"
            {
                "AbilityBehavior" "DOTA_ABILITY_BEHAVIOR_NO_TARGET | DOTA_ABILITY_BEHAVIOR_AOE"
                "AbilityCastPoint" "0.2"
                "AbilityCastAnimation" "ACT_DOTA_CAST_ABILITY_2"
                "AbilityValues"
                {
                    "aoe_radius"
                    {
                        "value" "400"
                    }
                }
            }
            "testmage_passive_aura"
            {
                "AbilityBehavior" "DOTA_ABILITY_BEHAVIOR_PASSIVE"
                "AbilityCastAnimation" "ACT_DOTA_CAST_ABILITY_3"
            }
            "testmage_hidden_sub"
            {
                "AbilityBehavior" "DOTA_ABILITY_BEHAVIOR_NO_TARGET | DOTA_ABILITY_BEHAVIOR_HIDDEN"
                "AbilityCastAnimation" "ACT_DOTA_CAST_ABILITY_5"
            }
            "testmage_meteor"
            {
                "AbilityBehavior" "DOTA_ABILITY_BEHAVIOR_POINT | DOTA_ABILITY_BEHAVIOR_AOE"
                "AbilityCastPoint" "0.5"
                "AbilityCastAnimation" "ACT_DOTA_CAST_ABILITY_4"
            }
        }
    }
}
"#;

    #[test]
    fn lists_active_abilities_filters_passive_hidden_talents_and_keeps_clip_only_ones() {
        let motions = vec![
            motion("cast_fireball", "ACT_DOTA_CAST_ABILITY_1"),
            motion("cast_frost_ring", "ACT_DOTA_CAST_ABILITY_2"),
            // No clip for testmage_meteor, and no effect for testmage_meteor -> omitted.
        ];
        let files = HashSet::from(["particles/units/heroes/hero_testmage/testmage_fireball.vpcf_c"]);
        let loc = HashMap::from([
            ("testmage_fireball", "Fireball"),
            ("testmage_frost_ring", "Frost Ring"),
        ]);
        let list = list_hero_abilities(
            "npc_dota_hero_testmage",
            SAMPLE_SCRIPT,
            &motions,
            &|p| files.contains(p),
            &[],
            &|id| loc.get(id).map(|s| (*s).to_string()),
        );
        let ids: Vec<&str> = list.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(ids, vec!["testmage_fireball", "testmage_frost_ring"]);
        // Fireball has both clip and effect, directional toward target.
        assert_eq!(list[0].name, "Fireball");
        assert_eq!(list[0].clip.as_deref(), Some("cast_fireball"));
        assert!((list[0].cast_point - 0.35).abs() < 1e-4);
        assert!(list[0].directional);
        assert_eq!(list[0].effects.len(), 1);
        assert_eq!(list[0].effects[0].path, "particles/units/heroes/hero_testmage/testmage_fireball.vpcf");
        // Frost Ring has no effect found, keeps only its clip and name.
        assert_eq!(list[1].name, "Frost Ring");
        assert_eq!(list[1].clip.as_deref(), Some("cast_frost_ring"));
        assert!(!list[1].directional);
        assert!(list[1].effects.is_empty());
        assert_eq!(list[1].zoom_out, 1.0);
    }

    #[test]
    fn parses_localization_titles_and_skips_descriptions() {
        let loc = br#""lang"
{
    "Language" "English"
    "Tokens"
    {
        "DOTA_Tooltip_ability_lina_dragon_slave"                "Dragon Slave"
        "DOTA_Tooltip_ability_lina_dragon_slave_Description"    "Lina channels the breath of a dragon..."
        "DOTA_Tooltip_ability_lina_dragon_slave_Lore"           "In the Scorched Lands..."
        "DOTA_Tooltip_ability_lina_laguna_blade"                "Laguna Blade"
        "DOTA_Tooltip_ability_special_bonus_unique_lina_1"      "-3s Dragon Slave Cooldown"
    }
}"#;
        let map = ability_titles_from_localization(loc);
        assert_eq!(map.get("lina_dragon_slave").map(String::as_str), Some("Dragon Slave"));
        assert_eq!(map.get("lina_laguna_blade").map(String::as_str), Some("Laguna Blade"));
        assert!(!map.contains_key("lina_dragon_slave_description"));
        assert!(!map.contains_key("special_bonus_unique_lina_1"));
    }

    #[test]
    fn swaps_replace_stock_ability_effect_path() {
        let swaps = HashMap::from([(
            "particles/units/heroes/hero_lina/lina_spell_dragon_slave.vpcf".to_string(),
            "particles/econ/items/lina/lina_head_headflame/lina_spell_dragon_slave_headflame.vpcf".to_string(),
        )]);
        assert_eq!(
            swapped_effect_path("particles/units/heroes/hero_lina/lina_spell_dragon_slave.vpcf", &swaps),
            "particles/econ/items/lina/lina_head_headflame/lina_spell_dragon_slave_headflame.vpcf"
        );
        assert_eq!(
            swapped_effect_path("particles/units/heroes/hero_lina/other.vpcf", &swaps),
            "particles/units/heroes/hero_lina/other.vpcf"
        );
    }

    /// On the game's own files (MM_TEST_PAK01): every hero script parses without panicking, and at
    /// least 100 heroes yield a non-empty list of castable abilities.
    #[test]
    fn all_heroes_in_pak01_yield_abilities_without_panicking() {
        let Ok(pak) = std::env::var("MM_TEST_PAK01") else { return };
        let ix = crate::vpk::Index::open(std::path::Path::new(&pak)).expect("open pak01");
        let loc_bytes = ix.read("resource/localization/abilities_english.txt").ok().flatten().unwrap_or_default();
        let titles = ability_titles_from_localization(&loc_bytes);
        let hero_scripts: Vec<String> = ix
            .paths()
            .filter(|p| p.starts_with("scripts/npc/heroes/npc_dota_hero_") && p.ends_with(".txt"))
            .map(String::from)
            .collect();
        let all_particles: Vec<String> = ix
            .paths()
            .filter(|p| p.starts_with("particles/units/heroes/") && p.ends_with(".vpcf_c"))
            .map(String::from)
            .collect();
        let mut by_folder: HashMap<String, Vec<&str>> = HashMap::new();
        for p in &all_particles {
            if let Some(dir) = p.rsplit_once('/').map(|(d, _)| d) {
                by_folder.entry(dir.to_string()).or_default().push(p.as_str());
            }
        }
        let mut with_abilities = 0usize;
        let mut with_effects = 0usize;
        for path in &hero_scripts {
            let hero = path
                .rsplit('/')
                .next()
                .unwrap_or("")
                .trim_end_matches(".txt");
            let Some(script) = ix.read(path).ok().flatten() else { continue };
            let parsed = parse_hero_script(&script);
            let folder = parsed.particle_folder.unwrap_or_else(|| {
                let short = hero.strip_prefix("npc_dota_hero_").unwrap_or(hero);
                format!("particles/units/heroes/hero_{short}")
            });
            let fpaths = by_folder.get(&folder).map(Vec::as_slice).unwrap_or(&[]);
            // Read model sequences so clip matching runs on real hero models too.
            let model = crate::item_builder_assets::hero_model_path(&|p| ix.read(p).ok().flatten(), hero).ok();
            let seqs = model
                .as_deref()
                .map(|m| {
                    let bytes = ix.read(&format!("{m}_c")).ok().flatten();
                    crate::model_loadout::all_sequences(&|p| ix.read(p).ok().flatten(), bytes.as_deref())
                })
                .unwrap_or_default();
            let motions = crate::model_loadout::motion_list(&seqs, &[], &HashSet::new());
            let list = list_hero_abilities(hero, &script, &motions, &|p| ix.has(p), fpaths, &|id| titles.get(id).cloned());
            let short = hero.trim_start_matches("npc_dota_hero_");
            let ids = |l: &[HeroAbility]| l.iter().map(|a| a.id.clone()).collect::<Vec<_>>();
            assert_eq!(ids(&hero_abilities(&ix, short, &motions, "en")), ids(&list), "{short}");
            if !list.is_empty() {
                with_abilities += 1;
            }
            if list.iter().any(|a| !a.effects.is_empty()) {
                with_effects += 1;
            }
        }
        assert!(
            with_abilities >= 100,
            "expected at least 100 heroes with abilities, got {with_abilities} / {} ({with_effects} with effects)",
            hero_scripts.len()
        );
    }
}
