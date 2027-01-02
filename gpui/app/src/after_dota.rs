//! What was asked for while Dota is open. The game holds its files, so the core refuses to switch,
//! remove, dress or build anything then. A refused press is kept here as the call it was and made
//! again once the game closes, in the order of the presses; the same press again takes it back.
//! Installs from the catalog wait in the install list (pages/queue.rs) and go in after these.

use std::collections::VecDeque;
use std::time::Duration;

use gpui::Context;
use serde_json::Value;

use crate::chrome::ToastKind;
use crate::{Shell, L};

/// The calls that mean the same later: what they change is named in them, not picked on the way.
const WAITS: &[&str] = &[
    "abilitytexts:set",
    "arcana:install",
    "background:install",
    "cosmetics:dressAll",
    "cosmetics:pick",
    "cosmetics:pickMany",
    "cosmetics:pickSet",
    "cosmetics:undressAll",
    "cosmetics:wearLook",
    "cursor:install",
    "decor:install",
    "event:rewardInstall",
    "font:set",
    "fx:install",
    "hud:install",
    "icons:clear",
    "icons:set",
    "itemicons:clear",
    "itemicons:set",
    "map:install",
    "menupanels:apply",
    "mods:dropHero",
    "mods:dropItemIcons",
    "mods:remove",
    "mods:removeMany",
    "mods:setEnabled",
    "mods:setEnabledMany",
    "mods:setMaster",
    "mods:setParts",
    "mods:update",
    "music:install",
    "paint:install",
    "patch:setEnabled",
    "portraits:set",
    "rank:install",
];

/// A rebuild after a Dota update holds the same files: the next try, after this long.
const TRY_AGAIN: Duration = Duration::from_secs(5);

type Call = (&'static str, Vec<Value>);

#[derive(Default)]
pub struct AfterDota {
    calls: VecDeque<Call>,
    /// they are being made now
    running: bool,
    done: usize,
    failed: Vec<String>,
    /// what the last refused press was told: no error to report, though it comes as one
    said: String,
}

#[derive(Debug, PartialEq)]
enum Next {
    /// the game was opened again, or something else holds its files: this call waits on
    Wait,
    Later,
    Go,
}

impl AfterDota {
    pub fn waits(channel: &str) -> bool {
        WAITS.contains(&channel)
    }

    pub fn len(&self) -> usize {
        self.calls.len()
    }

    /// A refused press: kept, or taken back when the same one waits already. True when it is kept.
    fn note(&mut self, call: Call) -> bool {
        let before = self.calls.len();
        self.calls.retain(|c| *c != call);
        let kept = self.calls.len() == before;
        if kept {
            self.calls.push_back(call);
        }
        kept
    }

    /// The answer to a call made again.
    fn answered(&mut self, call: Call, answer: &Result<Value, String>) -> Next {
        let held = |k: &str| answer.as_ref().is_ok_and(|v| v[k] == true);
        if held("gameOpen") || held("rebuilding") {
            self.calls.push_front(call);
            return if held("gameOpen") { Next::Wait } else { Next::Later };
        }
        match answer {
            Ok(v) => match v["error"].as_str() {
                Some(e) => self.failed.push(e.to_string()),
                None => self.done += 1,
            },
            Err(e) => self.failed.push(e.clone()),
        }
        Next::Go
    }

    /// Whether an error's words are only the news that the press waits.
    pub fn is_news(&self, text: &str) -> bool {
        !self.said.is_empty() && text.contains(&self.said)
    }

    pub fn news(&self) -> &str {
        &self.said
    }
}

impl Shell {
    /// A press the open game refused. The words that stand for the error.
    pub fn wait_for_dota(&mut self, channel: &'static str, args: Vec<Value>, cx: &mut Context<Self>) -> String {
        let kept = self.after_dota.note((channel, args));
        log::info!("{channel}: {} until Dota closes, {} waiting", if kept { "kept" } else { "taken back" }, self.after_dota.len());
        self.after_dota.said = match kept {
            true => L!("Dota открыта. Сделаю сам, когда игра закроется. Ждёт изменений: {0}", self.after_dota.len()),
            false => L!("Отменил: после закрытия Dota этого не сделаю"),
        };
        if kept {
            self.ask_left_over(false, cx);
        }
        self.after_dota.said.clone()
    }

    /// `game:running` said Dota has closed: what waited is done, then the install list.
    pub fn dota_closed(&mut self, cx: &mut Context<Self>) {
        if self.after_dota.calls.is_empty() {
            return self.queue_dota_closed(cx);
        }
        if !self.after_dota.running {
            self.after_dota.running = true;
            self.after_dota_step(cx);
        }
    }

    fn after_dota_step(&mut self, cx: &mut Context<Self>) {
        let Some((channel, args)) = self.after_dota.calls.pop_front() else { return self.after_dota_done(cx) };
        self.call_raw(channel, args.clone(), cx, move |this, r, cx| match this.after_dota.answered((channel, args), &r) {
            Next::Go => this.after_dota_step(cx),
            // it closes again some time
            Next::Wait => this.after_dota.running = false,
            Next::Later => cx
                .spawn(async move |this, cx| {
                    cx.background_executor().timer(TRY_AGAIN).await;
                    let _ = this.update(cx, |this, cx| this.after_dota_step(cx));
                })
                .detach(),
        });
    }

    fn after_dota_done(&mut self, cx: &mut Context<Self>) {
        let waited = std::mem::take(&mut self.after_dota);
        self.load_library(cx);
        self.load_settings(cx);
        self.call("mods:masterState", vec![], cx, |this, r, _| {
            if let Some(off) = r.ok().and_then(|v| v["off"].as_bool()) {
                this.master_off = off;
            }
        });
        if self.items.is_some() {
            self.load_items(cx);
        }
        match waited.failed.first() {
            None => self.toast_for(L!("Dota закрылась, отложенное сделано: {0}", waited.done), ToastKind::Ok, 6000, cx),
            Some(e) => self.toast(L!("Dota закрылась. Сделано: {0}, не вышло: {1}. {2}", waited.done, waited.failed.len(), e), ToastKind::Error, cx),
        }
        self.queue_dota_closed(cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn on(id: &str) -> Call {
        ("mods:setEnabled", vec![json!(id), json!(true)])
    }

    #[test]
    fn the_same_press_again_takes_it_back() {
        let mut a = AfterDota::default();
        assert!(a.note(on("a")) && a.note(on("b")) && a.note(("mods:remove", vec![json!("a")])));
        assert!(!a.note(on("a")));
        assert_eq!(a.calls, [on("b"), ("mods:remove", vec![json!("a")])], "the order of the presses");
    }

    #[test]
    fn a_game_opened_again_keeps_the_call_in_its_place() {
        let mut a = AfterDota::default();
        a.note(on("a"));
        a.note(on("b"));
        let first = a.calls.pop_front().unwrap();
        assert_eq!(a.answered(first, &Ok(json!({ "error": "open", "gameOpen": true }))), Next::Wait);
        let first = a.calls.pop_front().unwrap();
        assert_eq!(a.answered(first, &Ok(json!({ "error": "rebuilding", "rebuilding": true }))), Next::Later);
        assert_eq!(a.calls, [on("a"), on("b")]);
        assert_eq!((a.done, a.failed.len()), (0, 0));
        let first = a.calls.pop_front().unwrap();
        assert_eq!(a.answered(first, &Ok(json!({ "ok": true }))), Next::Go);
        let second = a.calls.pop_front().unwrap();
        assert_eq!(a.answered(second, &Ok(json!({ "error": "gone" }))), Next::Go);
        assert_eq!((a.done, a.failed), (1, vec!["gone".to_string()]));
    }

    #[test]
    fn every_call_that_waits_is_one_the_core_answers() {
        let known = mm_core::channel_args::channel_args();
        for c in WAITS {
            assert!(known.contains_key(c), "{c}");
        }
    }
}
