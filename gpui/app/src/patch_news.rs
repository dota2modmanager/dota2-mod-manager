//! What a Dota update did to the mods, said wherever the player stands (renderer/shell/updates.ts
//! onRepair, core/terrain-age.ts switchOffStaleTerrains). The repair itself is the core's
//! (owner_game.rs repair_after_patch); on My mods its banner speaks, so no toast says it twice.

use gpui::Context;
use serde_json::Value;

use crate::chrome::ToastKind;
use crate::{Page, Shell, L};

fn names(v: &Value) -> Vec<&str> {
    v.as_array().into_iter().flatten().filter_map(Value::as_str).collect()
}

/// The toasts for a state of the repair, each with how long it stays; none on My mods.
fn words(st: &Value, on_library: bool) -> Vec<(String, ToastKind, u64)> {
    let mut out = vec![];
    if on_library {
        return out;
    }
    let (off, carried) = (names(&st["touched"]["off"]), names(&st["touched"]["carried"]));
    if !carried.is_empty() {
        out.push((L!("Dota обновилась. HUD перенесён на новый интерфейс игры: {0}", carried.join(", ")), ToastKind::Ok, 10_000));
    }
    if !off.is_empty() {
        let text = L!("Dota обновилась. Выключено: {0}. Этот мод возвращает прежний интерфейс игры, и с ним Dota не запускается", off.join(", "));
        out.push((text, ToastKind::Info, 12_000));
    }
    // a button started it (Settings' "Repair the app"), and that button shows what came of it
    if st["reason"] == "manual" {
        return out;
    }
    let by_steam = st["steam"].as_bool().unwrap_or_else(|| st["steam"].as_str().is_some_and(|s| !s.is_empty()));
    out.extend(match st["state"].as_str() {
        Some("waiting") if by_steam => Some((L!("Steam проверяет файлы Dota: моды вернутся, когда он закончит"), ToastKind::Ok, 8000)),
        Some("waiting") => Some((L!("Dota обновилась — вернём моды, как только закроешь игру"), ToastKind::Info, 8000)),
        Some("failed") => Some((L!("Dota обновилась, вернуть моды не вышло — загляни в «Мои моды»"), ToastKind::Error, 8000)),
        Some("done") => Some((L!("Dota обновилась — моды на месте"), ToastKind::Ok, 6000)),
        _ => None,
    });
    out
}

impl Shell {
    /// `patch-repair`
    pub fn repair_said(&mut self, st: Value, cx: &mut Context<Self>) {
        for (text, kind, ms) in words(&st, self.page == Page::MyMods) {
            self.toast_for(text, kind, ms, cx);
        }
        if st["state"] == "done" {
            // an update can change the map under a whole-map terrain
            self.switch_off_stale_terrains(cx);
            // the catalog's comparison has likely caught up with the build by now
            self.patch_marks = Default::default();
        }
        // mods switched off or marked "before the patch" show in the list and on the cards
        if self.page == Page::MyMods || !names(&st["touched"]["off"]).is_empty() {
            self.load_library(cx);
        }
        self.lib.banners.repair = st;
        self.lib.banners.rev = self.lib.banners.rev.wrapping_add(1);
    }

    /// At start and after an update: once per map the game has, the core switches off the whole-map
    /// terrains older than it, and this says which.
    pub fn switch_off_stale_terrains(&mut self, cx: &mut Context<Self>) {
        // the catalog's marks may have changed with the map
        self.lib.ages = None;
        self.lib.ages_asked = false;
        self.call("mods:switchOffStaleTerrains", vec![], cx, |this, r, cx| {
            let Ok(v) = r else { return };
            let off = names(&v["names"]);
            if off.is_empty() {
                return;
            }
            let text = L!(
                "Выключено: {0}. Игра обновила карту, а этот ландшафт собран под прежнюю: с ним пропадают деревья и может не работать поиск матча.",
                off.join(", ")
            );
            this.toast_for(text, ToastKind::Info, 10_000, cx);
            this.load_library(cx);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn each_end_of_the_repair_is_said_once_and_not_over_its_banner() {
        for (state, kind) in [("waiting", ToastKind::Info), ("failed", ToastKind::Error), ("done", ToastKind::Ok)] {
            let st = json!({ "state": state });
            assert!(words(&st, true).is_empty());
            let said = words(&st, false);
            assert!(said.len() == 1 && said[0].1 == kind, "{state}");
        }
        assert!(words(&json!({ "state": "running" }), false).is_empty());
        assert!(words(&json!({ "state": "waiting", "steam": "verify" }), false)[0].0.contains("Steam"));
    }

    #[test]
    fn huds_are_named_even_when_a_button_started_it() {
        let st = json!({ "state": "done", "reason": "manual", "touched": { "off": ["Old HUD"], "carried": ["New HUD"] } });
        let said = words(&st, false);
        assert_eq!(said.len(), 2);
        assert!(said[0].0.contains("New HUD") && said[1].0.contains("Old HUD"));
    }
}
