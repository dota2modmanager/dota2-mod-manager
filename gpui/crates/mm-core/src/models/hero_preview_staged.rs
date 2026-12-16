//! The plan of `hero_preview.rs` as the window stands it, for both of its renderers.

use serde_json::Value;

use crate::hero_preview::{plan, Game, Plan};

/// The slot of a creature of the hero's, or of his persona's (`summon_persona_1`).
fn summons(slot: &str) -> bool {
    slot.rsplit(':').next().is_some_and(|s| s.starts_with("summon"))
}

/// The plan as the window stands it: the pedestal he is on, and the model of a summon slot's pick
/// (a Spirit Bear set), which stands beside him in the summon's place and is not worn
/// (hero_companions.rs).
pub fn staged(
    text: &[u8],
    game: &Game,
    library: &[Value],
    hero: &str,
    slots: &[Value],
    log: &dyn Fn(&str),
) -> Result<(Plan, Option<String>), String> {
    let mut p = plan(text, game, library, hero, slots, log)?;
    crate::hero_pedestals::stage_pedestal(&mut p.stage, text, library, slots, hero)?;
    let summoned = crate::hero_companions::summon_pick(text, slots, library).or_else(|| {
        p.parts
            .iter()
            .find(|x| summons(&x.slot) && !x.model.is_empty())
            .map(|x| x.model.clone())
    });
    p.parts.retain(|x| !summons(&x.slot));
    Ok((p, summoned))
}
