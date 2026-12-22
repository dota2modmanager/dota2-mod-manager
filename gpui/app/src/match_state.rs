//! Match mode's state for the window (renderer/shell/match-state.ts): whether it is on, and the
//! heroes the game is built for now, whose looks alone are in it.

use serde_json::Value;

#[derive(Default, Debug, Clone)]
pub struct MatchState {
    pub on: bool,
    /// the heroes the game is built for: up to five for a plan, one for Restart & play
    pub applied: Vec<String>,
    /// all the core said, for the pill and its dialog (match_pill.rs)
    pub said: Value,
}

pub fn short(hero: &str) -> String {
    hero.strip_prefix("npc_dota_hero_").unwrap_or(hero).to_string()
}

impl MatchState {
    /// What `match:state` answers and `match:changed` tells.
    pub fn from(v: &Value) -> MatchState {
        let many: Vec<String> =
            v["appliedHeroes"].as_array().into_iter().flatten().filter_map(|h| h.as_str().map(short)).collect();
        let one = || v["applied"].as_str().filter(|h| !h.is_empty()).map(short).into_iter().collect();
        MatchState { on: v["on"] == true, applied: if many.is_empty() { one() } else { many }, said: v.clone() }
    }

    pub fn applies(&self, hero: &str) -> bool {
        self.applied.contains(&short(hero))
    }

    /// The names under `many`, or the one under `one` from before there could be several.
    pub fn names(&self, many: &str, one: &str) -> Vec<String> {
        let names: Vec<String> =
            self.said[many].as_array().into_iter().flatten().filter_map(|n| n.as_str().map(str::to_string)).collect();
        if !names.is_empty() {
            return names;
        }
        self.said[one].as_str().filter(|n| !n.is_empty()).map(str::to_string).into_iter().collect()
    }

    /// A hero can be planned only while match mode is on and Dota is closed, with nothing under way.
    pub fn can_plan(&self) -> bool {
        self.on && self.said["dotaRunning"] != true && self.said["step"].is_null()
    }

    /// Whether the game keeps this slot's pick out: it is built for some heroes and the slot dresses
    /// none of them (mm-core schema/match_hold.rs). The pick stays on in the app all the same, also
    /// with match mode switched off under a running Dota, which has its build until it closes.
    pub fn held(&self, slot: &str) -> bool {
        let Some((heroes, _)) = slot.strip_prefix("item:").and_then(|s| s.split_once(':')) else { return false };
        let mut heroes = heroes.split('+').map(short).filter(|h| !h.is_empty()).peekable();
        !self.applied.is_empty() && heroes.peek().is_some() && !heroes.any(|h| self.applied.contains(&h))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_match_holds_the_other_heroes_looks() {
        let s = MatchState::from(&json!({ "on": true, "applied": "npc_dota_hero_luna" }));
        assert!(s.on && s.held("item:axe:head") && !s.held("item:luna:head"));
        assert!(!s.held("item:axe+luna:weapon"), "one of the two is played");
        assert!(!s.held("item::courier") && !s.held("hud"), "nobody's slots stay");
    }

    #[test]
    fn a_plan_counts_before_the_one_hero_and_no_match_holds_nothing() {
        let s = MatchState::from(&json!({ "on": true, "applied": "axe", "appliedHeroes": ["luna", "lina"] }));
        assert!(s.held("item:axe:head") && !s.held("item:lina:head"));
        assert!(!MatchState::from(&json!({ "on": true, "applied": null })).held("item:axe:head"));
    }
}
