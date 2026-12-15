//! What the status bar's match mode pill says (renderer/shell/match-pill.ts), from the state the core
//! tells (mm-core owner/owner_match.rs). Dota's own states are shown by name, so one nobody expected
//! is still seen.

use serde_json::Value;

use crate::match_state::MatchState;
use crate::L;

/// Heroes a "Plan to play as" list can hold (mm-core schema/match_hold.rs MAX_PLAN_HEROES).
pub const MAX_PLAN: usize = 5;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Act {
    /// Restart & play
    Restart,
    /// Force close, when Dota did not close when asked
    Force,
}

#[derive(Default, Clone, Debug)]
pub struct Pill {
    pub on: bool,
    /// the words beside the switch; empty while match mode is off, unless the looks it put back wait
    /// for Dota to close
    pub text: String,
    /// the looks are not paused yet, Dota is running and holds its files
    pub pending: bool,
    /// off, and never turned on: the first click opens the dialog, the next turns it on
    pub explain: bool,
    /// the portrait beside the words, once Dota has named the hero
    pub hero: Option<String>,
    /// the game has this hero's looks and no other's
    pub done: bool,
    /// the plan for the hero ended with Dota's close
    pub ended: bool,
    /// Restart & play is under way: the switch waits
    pub busy: bool,
    /// something the player has to look at
    pub warn: Option<String>,
    /// the button after the words, and what it asks before it runs
    pub action: Option<(Act, String, String)>,
}

pub fn phase_words(phase: Option<&str>) -> String {
    const PREFIX: &str = "DOTA_GAMERULES_STATE_";
    let Some(phase) = phase else { return L!("В меню") };
    match phase.strip_prefix(PREFIX) {
        Some("INIT" | "WAIT_FOR_PLAYERS_TO_LOAD" | "WAIT_FOR_MAP_TO_LOAD") => L!("Загрузка"),
        Some("CUSTOM_GAME_SETUP") => L!("Подготовка лобби"),
        Some("HERO_SELECTION") => L!("Выбор героев"),
        Some("STRATEGY_TIME") => L!("Стратегия"),
        Some("TEAM_SHOWCASE") => L!("Показ команд"),
        Some("PRE_GAME") => L!("До горна"),
        Some("GAME_IN_PROGRESS") => L!("Идёт игра"),
        Some("POST_GAME") => L!("Игра окончена"),
        Some("DISCONNECT") => L!("Отключение"),
        Some(other) => other.to_lowercase().replace('_', " "),
        None => phase.to_string(),
    }
}

/// The first hero's name, with " +N" when there are more.
pub fn compact(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [first, rest @ ..] => format!("{first} +{}", rest.len()),
    }
}

pub fn pill(s: &MatchState) -> Pill {
    let v = &s.said;
    let flag = |k: &str| v[k] == true;
    let word = |k: &str| v[k].as_str().filter(|w| !w.is_empty());
    let pending = flag("pending");
    let held = || L!("Снятие паузы после закрытия Dota");
    if !s.on {
        let explain = !flag("seen");
        return Pill { explain, pending, text: if pending { held() } else { String::new() }, ..Default::default() };
    }
    let base = Pill { on: true, pending, text: if pending { held() } else { L!("Жду твоего героя") }, ..Default::default() };

    let (ids, names) = (&s.applied, s.names("appliedNames", "appliedName"));
    let short = compact(&names);
    let hero = if short.is_empty() { word("heroName").unwrap_or("").to_string() } else { short.clone() };
    // Restart & play's steps, while one runs
    match word("step") {
        Some("closing") => return Pill { busy: true, text: L!("Закрываю Dota…"), ..base },
        Some("force") => {
            let act = (Act::Force, L!("Закрыть принудительно"), L!("Завершить Dota, как это делает диспетчер задач"));
            return Pill { warn: Some(L!("Dota не закрылась за 5 секунд.")), text: L!("Dota не закрылась"), action: Some(act), ..base };
        }
        Some("building") => return Pill { busy: true, text: L!("Применяю образ {0}…", hero), ..base },
        Some("starting") => return Pill { busy: true, text: L!("Запускаю Dota…"), ..base },
        Some("planning") => {
            let text = if ids.is_empty() { L!("Возвращаю всё на место…") } else { L!("Применяю предметы {0}…", hero) };
            return Pill { busy: true, hero: ids.first().cloned(), text, ..base };
        }
        _ => {}
    }

    // the plan that ended when Dota closed is told until the player chooses again or presses Play
    let ended = v["planEndedHeroes"][0].as_str().or(word("planEnded")).filter(|h| !h.is_empty());
    let mut m = match ended {
        Some(h) if !s.names("planEndedNames", "planEndedName").is_empty() && !pending && ids.is_empty() => {
            Pill { hero: Some(h.to_string()), ended: true, text: L!("План завершён"), ..base }
        }
        _ => base,
    };
    let restart = |why: String| Some((Act::Restart, L!("Перезапустить и играть"), why)).filter(|_| flag("dotaRunning"));
    let heard = flag("heard");
    if let Some(e) = word("error") {
        m.warn = Some(e.to_string());
    } else if flag("restart") && !heard {
        // the file went in under a running Dota, which reads it only when it starts
        m.action = restart(L!(
            "Закрыть Dota и запустить её снова, чтобы она начала сообщать о матче. Затем нажми «Переподключиться»."
        ));
    } else if flag("silent") && !heard {
        m.warn = Some(L!("Dota запущена, но не сообщает о матче. Нужен параметр «-gamestateintegration»: нажми, чтобы узнать, как его добавить."));
    }

    let phase = phase_words(word("phase"));
    let (Some(hero_id), Some(named), true) = (word("heroId"), word("heroName"), heard) else {
        // Dota has not named a hero yet, but the game has the planned heroes' looks
        if !ids.is_empty() && !names.is_empty() && !pending {
            let text = if heard { format!("{short} · {phase}") } else { short };
            return Pill { hero: ids.first().cloned(), done: true, text, ..m };
        }
        return m;
    };
    let live = Pill { hero: Some(hero_id.to_string()), ended: false, text: format!("{named} · {phase}"), ..m };
    if s.applies(hero_id) && !pending {
        return Pill { done: true, action: None, ..live };
    }
    // no other hero's looks to pause, and none of a hero's still in the game: it is right as it is
    if v["others"].as_u64().unwrap_or(0) == 0 && ids.is_empty() && !pending {
        return Pill { action: None, ..live };
    }
    let why = L!("Закрыть Dota, применить образ {0} и запустить её снова. Затем нажми «Переподключиться».", named);
    Pill { action: restart(why), ..live }
}

/// What a click on the switch does: what to turn match mode to, if anything, and whether the dialog
/// is open afterwards. Off and never turned on, the first click explains and the second turns it on;
/// the dialog stays open then, with the launch option Dota needs.
pub fn switch_click(m: &Pill, open: bool) -> (Option<bool>, bool) {
    match (m.on || !m.explain, open) {
        (true, _) => (Some(!m.on), open),
        (false, true) => (Some(true), true),
        (false, false) => (None, true),
    }
}

/// What the dialog says of the launch option: there but out of reach with match mode off, then
/// whether Steam has it; nothing when Steam could not be read.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Flag {
    Off,
    Missing,
    Found,
}

pub fn launch_flag(s: &MatchState) -> Option<Flag> {
    if !s.on {
        return Some(Flag::Off);
    }
    s.said["flag"].as_bool().map(|has| if has { Flag::Found } else { Flag::Missing })
}

/// Minutes and seconds left of a wait, 0:27: a started second counts.
fn clock(ms: f64) -> String {
    let s = (ms / 1000.).ceil().max(0.) as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

/// The waits the dialog counts down, `now` in ms since 1970.
pub fn waits(s: &MatchState, now: f64) -> Vec<String> {
    if !s.on {
        return vec![];
    }
    let left = |k: &str| s.said[k].as_f64().map(|at| clock(at - now));
    let revert = left("revertAt").map(|t| L!("Вернётся на паузу через {0}", t));
    let close = left("closeAt").filter(|_| s.said["step"] == "closing");
    let close = close.map(|t| L!("Жду, пока Dota закроется, принудительное закрытие через {0}", t));
    revert.into_iter().chain(close).collect()
}

/// The toast after a build for a match; one that failed says nothing, Dota starts all the same.
pub fn built_words(b: &Value) -> Option<String> {
    let one = b["heroName"].as_str().filter(|_| b["error"].is_null())?;
    let seconds = format!("{:.1}", b["ms"].as_f64().unwrap_or(0.) / 1000.);
    let names: Vec<String> = b["heroNames"].as_array().into_iter().flatten().filter_map(|n| n.as_str().map(str::to_string)).collect();
    Some(match names.len() {
        0 => L!("Образ {0} применён за {1} с", one, seconds),
        1 => L!("Образ {0} применён за {1} с", names[0], seconds),
        _ => L!("Образы {0} применены за {1} с", compact(&names), seconds),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn of(v: Value) -> Pill {
        pill(&MatchState::from(&v))
    }

    #[test]
    fn off_it_explains_itself_once() {
        let first = of(json!({ "on": false, "seen": false }));
        assert!(first.text.is_empty() && first.explain);
        assert_eq!(switch_click(&first, false), (None, true));
        assert_eq!(switch_click(&first, true), (Some(true), true));
        assert_eq!(switch_click(&of(json!({ "on": false, "seen": true })), false), (Some(true), false));
        assert_eq!(switch_click(&of(json!({ "on": true })), true), (Some(false), true));
    }

    #[test]
    fn a_plan_shows_its_first_hero_and_how_many_more() {
        let p = of(json!({ "on": true, "appliedHeroes": ["luna", "axe", "lina"], "appliedNames": ["Luna", "Axe", "Lina"] }));
        assert!(p.done && p.hero.as_deref() == Some("luna"));
        assert_eq!(p.text, "Luna +2");
    }

    #[test]
    fn a_restart_is_offered_only_when_it_would_change_something() {
        let state = |others: u64, applied: &str| {
            json!({ "on": true, "heard": true, "heroId": "axe", "heroName": "Axe", "others": others,
                "dotaRunning": true, "applied": applied, "appliedName": applied,
                "phase": "DOTA_GAMERULES_STATE_HERO_SELECTION" })
        };
        assert!(matches!(of(state(3, "")).action, Some((Act::Restart, ..))));
        assert!(of(state(0, "")).action.is_none(), "nobody else wears anything");
        let on = of(state(3, "axe"));
        assert!(on.done && on.action.is_none());
        let mut shut = state(3, "");
        shut["dotaRunning"] = json!(false);
        assert!(of(shut).action.is_none());
    }

    #[test]
    fn a_dota_that_would_not_close_can_be_forced() {
        let p = of(json!({ "on": true, "step": "force" }));
        assert!(p.warn.is_some() && !p.busy && matches!(p.action, Some((Act::Force, ..))));
        assert!(of(json!({ "on": true, "step": "building" })).busy);
    }

    #[test]
    fn waits_are_counted_in_started_seconds_and_the_flag_is_not_guessed() {
        assert_eq!(clock(26_100.), "0:27");
        assert_eq!(clock(-5.), "0:00");
        let s = MatchState::from(&json!({ "on": true, "flag": null, "revertAt": 61_000 }));
        assert_eq!((launch_flag(&s), waits(&s, 0.).len()), (None, 1));
        assert_eq!(phase_words(Some("DOTA_GAMERULES_STATE_SOMETHING_NEW")), "something new");
    }
}
