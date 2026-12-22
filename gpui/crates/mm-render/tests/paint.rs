//! The game's own textures, painted as the recolour window asks. Needs `MM_TEST_GAME`, the game's
//! folder.

use std::path::Path;

use mm_core::hero_paint_service::{FilePaint, Painted};
use mm_core::paint_recipe::Recipe;
use mm_core::vpk::Index;
use mm_render::assembly::Files;
use mm_render::paint::with_paint;
use mm_render::texture;
use serde_json::json;

#[test]
fn a_heros_textures_come_back_in_the_colour_asked_for() {
    let Ok(root) = std::env::var("MM_TEST_GAME") else { return };
    let pak = Index::open(&Path::new(&root).join("dota/pak01_dir.vpk")).unwrap();
    let files = Files { game: &|p| pak.read(p).unwrap(), shaders: &|_| None, material_system: &[] };
    let values = json!({ "body": "#0000ff:full" });
    let recipe = || Recipe::of(values.as_object().unwrap(), "body", "");
    let of = |p: &&str| p.starts_with("materials/models/heroes/juggernaut/") && p.contains("_color_") && p.ends_with(".vtex_c");
    let painted = Painted {
        files: pak.paths().filter(of).map(|p| (p.to_string(), FilePaint { recipe: recipe(), art: None })).collect(),
        masks: Default::default(),
    };
    assert!(!painted.files.is_empty());
    with_paint(&files, Some(&painted), |files| {
        for path in painted.files.keys() {
            let picture = texture::read(&(files.game)(path).unwrap(), true).unwrap();
            assert_eq!(picture.mips.last().unwrap().len(), 4, "{path}");
            let mut sum = [0u64; 3];
            for px in picture.mips[0].as_chunks::<4>().0 {
                (0..3).for_each(|c| sum[c] += u64::from(px[c]));
            }
            assert!(sum[2] > sum[0] * 2 && sum[2] > sum[1] * 2, "{path}: {sum:?}");
        }
    });
}
