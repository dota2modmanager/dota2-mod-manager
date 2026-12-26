//! The gems of the items that take one. The game hands a gem's colour to the particles of the item
//! as control point 15, turns it on with point 16, and to the materials as `$GemColor`. A colour of
//! the player's own comes as a mod that has it written into the game's files, so those files are
//! written over here the same way (`mm_core::recolor`), as they are read.

use mm_core::recolor::{covers, recolor_material, recolor_one, recolor_set};

use crate::assembly::Files;

/// A gem on something the hero wears.
#[derive(Debug, Clone, PartialEq)]
pub struct Gem {
    /// The set it belongs to, as `mm_core::recolor` names it.
    pub set: String,
    pub color: [u8; 3],
    /// The colour the item comes with, so its files are as they should be.
    pub stock: bool,
}

impl Gem {
    fn target(&self) -> [f64; 3] {
        self.color.map(f64::from)
    }

    /// Whether it is the hero's own, for everything on him, and not one item's.
    fn whole(&self) -> bool {
        recolor_set(&self.set).is_some_and(|s| !s.bake)
    }
}

/// The gem a file goes by: that of the item whose own it is before one it shares with others.
fn gem_of<'a>(gems: &'a [Gem], path: &str) -> Option<&'a Gem> {
    let own = |g: &&Gem| recolor_set(&g.set).is_some_and(|s| s.own.iter().any(|p| path.starts_with(p.as_str())));
    let any = |g: &&Gem| recolor_set(&g.set).is_some_and(|s| covers(s, path));
    gems.iter().find(own).or_else(|| gems.iter().find(any))
}

/// A file of the game in the colour of its gem.
fn tinted(gems: &[Gem], path: &str, file: Vec<u8>) -> Vec<u8> {
    let path = path.to_lowercase();
    if path.ends_with(".vmat_c") {
        let gem = gem_of(gems, &path).or_else(|| gems.iter().find(|g| g.whole()));
        let done = gem.and_then(|g| recolor_material(&file, g.target(), true).ok());
        return done.map_or(file, |(made, _)| made);
    }
    if !path.ends_with(".vpcf_c") {
        return file;
    }
    let made = gem_of(gems, &path).filter(|g| !g.stock).and_then(|g| {
        let set = recolor_set(&g.set)?;
        recolor_one(set, &path, &file, g.target(), true)?.ok()
    });
    made.map_or(file, |(made, _)| made)
}

/// The colour the game gives an effect, named by its file, when a gem is on. One of the player's
/// own is in the files already (`tinted`), in the game as here, and would come out twice.
pub fn gem_point(gems: &[Gem], effect: &str) -> Option<[f64; 3]> {
    let path = format!("{}_c", effect.to_lowercase());
    gem_of(gems, &path).filter(|g| g.whole() && g.stock).map(Gem::target)
}

/// Does something with the game's files in the colours of the gems.
pub fn with_gems<T>(files: &Files, gems: &[Gem], then: impl FnOnce(&Files) -> T) -> T {
    if gems.is_empty() {
        return then(files);
    }
    let game = |path: &str| Some(tinted(gems, path, (files.game)(path)?));
    then(&Files { game: &game, shaders: files.shaders, material_system: files.material_system })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gem(set: &str, color: [u8; 3]) -> Gem {
        Gem { set: set.into(), color, stock: false }
    }

    #[test]
    fn an_items_own_gem_goes_before_the_heros() {
        let gems = [gem("terrorblade-arcana", [1, 2, 3]), gem("terrorblade-span", [4, 5, 6])];
        let set = |path: &str| gem_of(&gems, path).map(|g| g.set.as_str());
        assert_eq!(set("particles/econ/items/terrorblade/terrorblade_back_ti8/a.vpcf_c"), Some("terrorblade-span"));
        assert_eq!(set("particles/units/heroes/hero_terrorblade/a.vpcf_c"), Some("terrorblade-arcana"));
        assert_eq!(set("particles/units/heroes/hero_axe/a.vpcf_c"), None);
    }

    #[test]
    fn only_the_heros_gem_is_a_control_point() {
        let gems = [gem("terrorblade-arcana", [1, 2, 3]), gem("terrorblade-span", [4, 5, 6])];
        assert_eq!(gem_point(&gems, "particles/units/heroes/hero_terrorblade/a.vpcf"), None);
        let stock = [Gem { stock: true, ..gem("terrorblade-arcana", [1, 2, 3]) }];
        assert_eq!(gem_point(&stock, "particles/units/heroes/hero_terrorblade/a.vpcf"), Some([1.0, 2.0, 3.0]));
        assert_eq!(gem_point(&gems, "particles/econ/items/terrorblade/terrorblade_back_ti8/a.vpcf"), None);
    }
}
