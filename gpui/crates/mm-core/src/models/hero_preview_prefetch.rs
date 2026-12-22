//! The models of a slot's options, exported before the player tries them on.

use indexmap::IndexMap;
use serde_json::{json, Value};

use crate::hero_preview::{plan, Game};
use crate::loadout_resources::{loadout_texture_paths, Exporter};
use crate::model_glb::Clips;

/// A slot's options exported ahead as trying each on will ask for them (its model under the same
/// clips, in one run, and its materials' pictures), so a try-on finds them cached. At most 40.
#[allow(clippy::too_many_arguments)]
pub fn prefetch(
    text: &[u8],
    game: &Game,
    library: &[Value],
    glb: &(dyn Exporter + Sync),
    hero: &str,
    slots: &[Value],
    slot: &str,
    items: &[String],
) -> usize {
    let mut by_clip: IndexMap<String, Vec<String>> = IndexMap::new();
    let mut all: Vec<String> = Vec::new();
    for item in items.iter().take(40) {
        let tried: Vec<Value> = slots
            .iter()
            .map(|s| {
                let mut s = s.clone();
                if s.get("slot").and_then(Value::as_str) == Some(slot) {
                    s["tryOn"] = json!({ "itemId": item, "effectId": "" });
                }
                s
            })
            .collect();
        let Ok(p) = plan(text, game, library, hero, &tried, &|_| {}) else { continue };
        for x in p.parts.iter().filter(|x| x.slot == slot) {
            let models = by_clip.entry(x.clip.clone().unwrap_or_default()).or_default();
            if !models.contains(&x.model) {
                models.push(x.model.clone());
            }
            if !all.contains(&x.model) {
                all.push(x.model.clone());
            }
        }
    }
    if all.is_empty() {
        return 0;
    }
    let pictures = loadout_texture_paths(&all, game.read);
    std::thread::scope(|sc| {
        for (clip, models) in &by_clip {
            let clips = if clip.is_empty() { vec![] } else { vec![clip.clone()] };
            sc.spawn(move || glb.glbs(models, &Clips::Some(clips), false));
        }
        glb.sprites(&pictures);
    });
    all.len()
}
