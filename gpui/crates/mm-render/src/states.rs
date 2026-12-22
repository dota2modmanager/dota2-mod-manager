//! How the pixels of each variant of a shader go over what is behind them: blending, depth, and
//! which side of a triangle shows. The game packs the whole of it for most variants. Where a
//! material has a say, the variant lists variables instead, and some of those are programs.

use crate::tables::{self, Combo, Fields, Place, Register, Rule, Variable};
use crate::Result;

/// The fields of a state as the files number them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Packed {
    pub blend: bool,
    /// By the game's numbers, see `factor` in `material.rs`.
    pub source: u32,
    pub target: u32,
    pub depth_test: bool,
    pub depth_write: bool,
    /// 0 shows both sides of a triangle.
    pub cull: u32,
}

impl Default for Packed {
    /// What the files leave out.
    fn default() -> Packed {
        Packed { blend: false, source: 4, target: 5, depth_test: true, depth_write: true, cull: 1 }
    }
}

#[derive(Debug, Clone, PartialEq)]
struct Kind {
    packed: Packed,
    /// The variables that go over it.
    own: Vec<usize>,
}

struct Variants {
    dynamic_ids: Vec<i64>,
    /// By the place of the dynamic switches, a number in `kinds`.
    kinds: Vec<usize>,
}

pub struct States {
    fixed: Vec<Combo>,
    dynamic: Vec<Combo>,
    rules: Vec<Rule>,
    pub(crate) variables: Vec<Variable>,
    static_ids: Vec<i64>,
    variants: Vec<Variants>,
    kinds: Vec<Kind>,
}

impl States {
    pub(crate) fn read(root: Fields) -> Result<States> {
        let (fixed, dynamic) = (tables::combos(root, "m_staticComboArray")?, tables::combos(root, "m_dynamicComboArray")?);
        let mut rules = tables::rules(root, "m_staticComboRuleArray", &fixed, &dynamic)?;
        rules.extend(tables::rules(root, "m_dynamicComboRuleArray", &fixed, &dynamic)?);
        let variables = tables::variables(root)?;
        let mut kinds: Vec<Kind> = Vec::new();
        let mut variants = Vec::new();
        for v in root.list("m_staticComboData")? {
            let listed = v.numbers("m_dynamicComboVars");
            let mut own = v.list("m_dynamicComboVarsRef").ok().into_iter().flatten().map(|r| own(r, &listed, &variables));
            let mut of = Vec::new();
            for state in v.list("m_dynamicComboRenderState").ok().into_iter().flatten() {
                let kind = Kind { packed: packed(state), own: own.next().unwrap_or_default() };
                of.push(kinds.iter().position(|k| *k == kind).unwrap_or_else(|| {
                    kinds.push(kind);
                    kinds.len() - 1
                }));
            }
            variants.push(Variants { dynamic_ids: v.numbers("m_dynamicComboIDs"), kinds: of });
        }
        Ok(States { fixed, dynamic, rules, variables, static_ids: root.numbers("m_staticComboIDs"), variants, kinds })
    }

    /// The state of the variant with these switches, and the variables that go over it. None where
    /// the file has no such variant.
    pub fn of(&self, wanted: impl Fn(&Combo) -> i64) -> Option<(Packed, impl Iterator<Item = &Variable>)> {
        let on = tables::switches(&self.fixed, &self.dynamic, &self.rules, wanted);
        let fixed = tables::number(&self.fixed, &on);
        let variants = self.variants.get(self.static_ids.iter().position(|&x| x == fixed)?)?;
        let dynamic = tables::number(&self.dynamic, &on);
        let kind = self.kinds.get(*variants.kinds.get(tables::slot(&variants.dynamic_ids, dynamic)?)?)?;
        Some((kind.packed, kind.own.iter().filter_map(|&i| self.variables.get(i))))
    }
}

/// The state variables of one variant, out of those all variants of its static switches list.
fn own(of: Fields, listed: &[i64], variables: &[Variable]) -> Vec<usize> {
    let at = |name| of.number(name).ok().and_then(|n| usize::try_from(n).ok());
    let Some((from, count)) = at("m_indexAndRegisterOffsetStart").zip(at("m_indexAndRegisterOffsetCount")) else {
        return Vec::new();
    };
    let some = listed.get(from..from.saturating_add(count)).unwrap_or_default();
    let state = |i: &usize| variables.get(*i).is_some_and(|v| v.register == Register::State);
    some.iter().map(|&p| Place::unpack(p).variable).filter(state).collect()
}

/// A state packed into numbers: four bits a render target for a factor, of which there is one
/// target here, and a bit for each yes or no.
fn packed(state: Fields) -> Packed {
    let usual = Packed::default();
    let blend = state.numbers("blendStateDesc");
    let word = |i: usize| blend.get(i).map(|&w| w as u32);
    let depth = state.low_bits("depthStencilStateDesc");
    let raster = state.numbers("rasterizerStateDesc");
    Packed {
        blend: word(7).map_or(usual.blend, |w| w & 1 != 0),
        source: word(0).map_or(usual.source, |w| w & 0xf),
        target: word(1).map_or(usual.target, |w| w & 0xf),
        depth_test: depth.map_or(usual.depth_test, |d| d & 1 != 0),
        depth_write: depth.map_or(usual.depth_write, |d| d & 2 != 0),
        cull: raster.first().map_or(usual.cull, |&r| (r >> 8 & 0xff) as u32),
    }
}

#[cfg(test)]
mod tests {
    use crate::assembly::Files;
    use crate::library::Library;
    use crate::material::{Frame, Material};
    use crate::scene::State;
    use ash::vk::BlendFactor as F;

    /// On the player's own files (MM_TEST_GAME, the folder `game`).
    #[test]
    fn the_game_says_how_its_materials_blend() {
        let Ok(game) = std::env::var("MM_TEST_GAME") else { return };
        let game = std::path::Path::new(&game);
        let pak = mm_core::vpk::Index::open(&game.join("dota/pak01_dir.vpk")).unwrap();
        let shaders = mm_core::vpk::Index::open(&game.join("dota/shaders_vulkan_dir.vpk")).unwrap();
        let read = |path: &str| pak.read(path).ok().flatten();
        let shader = |path: &str| shaders.read(path).ok().flatten();
        let dll = std::fs::read(game.join("bin/win64/materialsystem2.dll")).unwrap();
        let files = Files { game: &read, shaders: &shader, material_system: &dll };
        let mut library = Library::default();
        let mut state = |path: &str| -> State {
            let material = Material::read(&read(&format!("materials/models/{path}.vmat_c")).unwrap()).unwrap();
            let shaders = library.shaders(material.shader(), &files).unwrap();
            let frame = Frame { switches: vec![("S_MODE_FORWARD".into(), 1)], ..Frame::default() };
            material.state(&shaders.states, &shaders.features, &frame, [0.0; 4]).unwrap()
        };
        let solid = state("heroes/abaddon/abaddon_shoulders");
        assert_eq!((solid.blend, solid.depth_write, solid.cull_back), (None, true, true));
        let mut over = |path: &str| {
            let s = state(path);
            (s.blend.map(|b| b.color), s.depth_write)
        };
        let alpha = Some([F::SRC_ALPHA, F::ONE_MINUS_SRC_ALPHA]);
        assert_eq!(over("heroes/tidehunter/tidehunter_kraken_shell"), (alpha, false));
        // a hero's shader adds its light as it is, a cable's by its alpha
        assert_eq!(over("heroes/ancient_apparition/ancientapparition_ghost"), (Some([F::ONE, F::ONE]), false));
        assert_eq!(over("heroes/bex/bex_shriek_wind"), (Some([F::SRC_ALPHA, F::ONE]), false));
        // and these never ask the material
        assert_eq!(over("heroes/templar_assassin/templar_assassin_refract_normal"), (alpha, false));
    }
}
