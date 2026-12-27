//! When the window asking people to support the project comes up on its own:
//! not before the third launch, "later" puts it away for a week, three
//! times at most; after that, or after "I did it", it only opens from Settings. A new edition of the
//! window asks everybody once more, whatever they answered to the one before.

use serde::Serialize;
use serde_json::Value;

/// The launch it first opens on.
pub const FIRST_LAUNCH: f64 = 3.0;
/// How long "later" puts it away for: a week.
pub const SNOOZE_MS: f64 = 7.0 * 24.0 * 60.0 * 60.0 * 1000.0;
/// How many times it comes back after the first.
pub const MAX_REMINDERS: f64 = 3.0;

/// Which edition of the window this is. Raise it when the window asks for something new: an answer
/// to an earlier edition then no longer counts. 2: the donations came in.
pub const EDITION: f64 = 2.0;

/// What settings.json keeps about the window, under supportPrompt. `edition` is not among the fields:
/// what is read is always brought to this one.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SupportPrompt {
    pub launches: f64,
    pub state: &'static str,
    pub until: f64,
    pub later: f64,
}

impl SupportPrompt {
    /// As settings.json writes it.
    pub fn to_json(&self) -> Value {
        serde_json::json!({
            "launches": crate::js::json_number(self.launches), "state": self.state,
            "until": crate::js::json_number(self.until), "later": crate::js::json_number(self.later),
            "edition": crate::js::json_number(EDITION),
        })
    }
}

/// Whatever settings.json holds, as a prompt state: a missing or hand-edited value starts fresh, and
/// so does an answer to an earlier edition, with the launches kept.
pub fn read_prompt(raw: &Value) -> SupportPrompt {
    let n = |v: Option<&Value>| match v.and_then(Value::as_f64) {
        Some(x) if x.is_finite() && x >= 0.0 => x,
        _ => 0.0,
    };
    // anything truthy that is not an object (an array is one to JavaScript) reads as an object
    // without the fields
    let o = match raw {
        Value::Object(_) | Value::Array(_) => Some(raw),
        _ => None,
    };
    let Some(o) = o else { return SupportPrompt { launches: 0.0, state: "new", until: 0.0, later: 0.0 } };
    let launches = n(o.get("launches"));
    if n(o.get("edition")) < EDITION {
        return SupportPrompt { launches, state: "new", until: 0.0, later: 0.0 };
    }
    let state = match o.get("state").and_then(Value::as_str) {
        Some("later") => "later",
        Some("done") => "done",
        _ => "new",
    };
    SupportPrompt { launches, state, until: n(o.get("until")), later: n(o.get("later")) }
}

/// One more launch.
pub fn counted(p: &SupportPrompt) -> SupportPrompt {
    SupportPrompt { launches: p.launches + 1.0, ..p.clone() }
}

/// Whether the window opens on its own now.
pub fn due(p: &SupportPrompt, now: f64) -> bool {
    p.state != "done" && p.launches >= FIRST_LAUNCH && now >= p.until
}

/// What the user's answer leaves behind.
pub fn choose(p: &SupportPrompt, choice: &str, now: f64) -> SupportPrompt {
    if choice == "done" {
        return SupportPrompt { state: "done", ..p.clone() };
    }
    let later = p.later + 1.0;
    if later > MAX_REMINDERS {
        return SupportPrompt { later, state: "done", ..p.clone() };
    }
    SupportPrompt { later, state: "later", until: now + SNOOZE_MS, ..p.clone() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const NOW: f64 = 1.8e12;

    /// Written to settings.json and read back, as the next start finds it.
    fn next_start(p: &SupportPrompt) -> SupportPrompt {
        counted(&read_prompt(&p.to_json()))
    }

    #[test]
    fn a_new_edition_asks_once_more_whatever_was_answered_before() {
        for old in [
            json!({ "launches": 40, "state": "done", "until": 0, "later": 0 }),
            json!({ "launches": 40, "state": "done", "until": NOW + SNOOZE_MS, "later": 4 }),
            json!({ "launches": 40, "state": "later", "until": NOW + SNOOZE_MS, "later": 2 }),
        ] {
            let p = counted(&read_prompt(&old));
            assert!(due(&p, NOW), "{old}");
            assert!(due(&next_start(&p), NOW), "shown under another window, it waits for the next start: {old}");
        }
        let young = json!({ "launches": 1, "state": "new", "until": 0, "later": 0 });
        assert!(!due(&counted(&read_prompt(&young)), NOW), "a new copy still waits for its third start");
    }

    #[test]
    fn an_answer_to_this_edition_counts_as_it_always_did() {
        let asked = counted(&read_prompt(&json!({ "launches": 40, "state": "done", "until": 0, "later": 0 })));
        let done = next_start(&choose(&asked, "done", NOW));
        assert!(!due(&done, NOW + 100.0 * SNOOZE_MS), "done is for good");

        let mut p = asked;
        let mut now = NOW;
        for _ in 0..MAX_REMINDERS as usize {
            p = next_start(&choose(&p, "later", now));
            assert!(!due(&p, now), "later puts it away");
            now += SNOOZE_MS;
            assert!(due(&p, now), "and a week brings it back");
        }
        assert!(!due(&next_start(&choose(&p, "later", now)), now + 100.0 * SNOOZE_MS), "three reminders at most");
    }
}
