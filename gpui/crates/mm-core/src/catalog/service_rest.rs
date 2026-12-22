//! When the catalog's account service is to be left alone. It runs on a free plan that allows
//! 100 000 calls a day for every copy of the app together, and a call that is refused is counted
//! like one that is answered: a copy that keeps asking keeps the service down for everybody.
//!
//! The day's limit spent (Cloudflare's 1027) means no calls until it is counted anew at 00:00 UTC.
//! Any other 429 or 5xx waits as long as the service asks, or 1, 5, then 15 minutes. Every wait is
//! made a little longer at random, or all the copies would come back in the same second. It is kept
//! in userData, so closing and opening the app does not ask again.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde_json::{json, Value};

use crate::i18n::t;
use crate::social::Refused;

const MINUTE_MS: f64 = 60_000.0;
const HOUR_MS: f64 = 60.0 * MINUTE_MS;
pub const DAY_MS: f64 = 24.0 * HOUR_MS;
/// The waits after refusals in a row when the service names none.
const STEPS_MS: [f64; 3] = [MINUTE_MS, 5.0 * MINUTE_MS, 15.0 * MINUTE_MS];
/// The most a wait is made longer at random.
const JITTER_MS: f64 = 10.0 * MINUTE_MS;
/// How far a clock may be set back before what was written by it is no longer believed.
pub const CLOCK_SLACK_MS: f64 = 5.0 * MINUTE_MS;
const FILE: &str = "rest.json";

/// Whether `now` is within `for_ms` after `at`. A time from the future, past a small correction of
/// the clock, was written by a clock that was wrong, and holds nothing.
pub fn within(at: f64, for_ms: f64, now: f64) -> bool {
    (-CLOCK_SLACK_MS..for_ms).contains(&(now - at))
}

/// 0 to 1, a new one each time.
fn chance() -> f64 {
    // the low 32 bits of a v4 uuid are all random
    uuid::Uuid::new_v4().as_u128() as u32 as f64 / u32::MAX as f64
}

#[derive(Clone, Debug, PartialEq)]
struct Held {
    /// the service it is about: another address, set for a test, is not held by it
    api: String,
    at: f64,
    until: f64,
    daily: bool,
    /// how many refusals in a row, for the next wait
    step: usize,
}

impl Held {
    fn read(file: &Path) -> Option<Held> {
        let v: Value = serde_json::from_str(&std::fs::read_to_string(file).ok()?).ok()?;
        let n = |k: &str| v[k].as_f64().filter(|n| n.is_finite());
        let held = Held {
            api: v["api"].as_str()?.to_string(),
            at: n("at")?,
            until: n("until")?,
            daily: v["daily"] == Value::Bool(true),
            step: v["step"].as_u64().unwrap_or(0).min(9) as usize,
        };
        (held.until - held.at <= DAY_MS + JITTER_MS).then_some(held)
    }

    fn holds(&self, now: f64) -> bool {
        within(self.at, self.until - self.at, now)
    }

    fn words(&self) -> String {
        let when = json!(local_time(self.until));
        if self.daily {
            t("Сервис каталога исчерпал запросы на сегодня и заработает после {0}", &[when])
        } else {
            t("Сервис каталога сейчас не отвечает. Попробуй после {0}", &[when])
        }
    }

    fn refused(&self) -> Refused {
        Refused { status: if self.daily { 429 } else { 503 }, code: None, message: self.words(), resting: true }
    }
}

/// Hours and minutes on this computer's clock, the minute rounded up: "after 03:07" is never early.
fn local_time(ms: f64) -> String {
    jiff::Timestamp::from_millisecond(((ms / MINUTE_MS).ceil() * MINUTE_MS) as i64)
        .map(|at| at.to_zoned_datetime(jiff::tz::TimeZone::system()).strftime("%H:%M").to_string())
        .unwrap_or_default()
}

/// Retry-After as a wait: seconds, or a date.
fn retry_after(raw: &str, now: f64) -> Option<f64> {
    let raw = raw.trim();
    let wait = match raw.parse::<u64>() {
        Ok(s) => s as f64 * 1000.0,
        Err(_) => jiff::fmt::rfc2822::parse(raw).ok()?.timestamp().as_millisecond() as f64 - now,
    };
    Some(wait.clamp(1000.0, DAY_MS))
}

/// The day's limit, as Cloudflare answers it in place of the worker: `error code: 1027`.
fn day_spent(status: u16, body: &[u8]) -> bool {
    let start = String::from_utf8_lossy(&body[..body.len().min(4096)]).to_ascii_lowercase();
    status == 429 && ["error code: 1027", "error 1027"].iter().any(|s| start.contains(s))
}

/// The worker's own no to one person or one proof (`too_many_votes`, `proof_unavailable`): the
/// service is well, and nobody else's call has to wait for it.
fn about_one_ask(body: &[u8]) -> bool {
    serde_json::from_slice::<Value>(body)
        .ok()
        .and_then(|v| v["error"].as_str().map(|c| c.starts_with("too_many_") || c.starts_with("proof_")))
        .unwrap_or(false)
}

pub struct Rest {
    file: PathBuf,
    held: Mutex<Option<Held>>,
}

impl Rest {
    pub fn new(dir: &Path) -> Rest {
        let file = dir.join(FILE);
        Rest { held: Mutex::new(Held::read(&file)), file }
    }

    fn held(&self) -> std::sync::MutexGuard<'_, Option<Held>> {
        self.held.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Why the service is not to be asked now, in words with the time it will be.
    pub fn refusal(&self, api: &str, now: f64) -> Option<Refused> {
        self.held().as_ref().filter(|h| h.api == api && h.holds(now)).map(Held::refused)
    }

    /// What an answer means for the calls after it: the refusal when it starts a wait, else None.
    pub fn note(&self, api: &str, now: f64, status: u16, retry: Option<&str>, body: &[u8]) -> Option<Refused> {
        let mut held = self.held();
        let last = held.clone().filter(|h| h.api == api);
        let holding = last.as_ref().filter(|h| h.holds(now));
        if (status != 429 && status < 500) || (retry.is_none() && about_one_ask(body)) {
            // an answer asked for before the wait began says nothing about the wait
            if last.is_some() && holding.is_none() {
                *held = None;
                let _ = std::fs::remove_file(&self.file);
            }
            return None;
        }
        let daily = day_spent(status, body);
        // calls that went out together are refused together, and are one refusal
        if let Some(h) = holding.filter(|h| h.daily || !daily) {
            return Some(h.refused());
        }
        let step = last.filter(|h| within(h.until, HOUR_MS, now)).map_or(0, |h| h.step);
        let wait = if daily {
            (now / DAY_MS).floor() * DAY_MS + DAY_MS - now + chance() * JITTER_MS
        } else {
            let named = retry.and_then(|r| retry_after(r, now));
            let wait = named.unwrap_or(STEPS_MS[step.min(STEPS_MS.len() - 1)]);
            wait + chance() * (wait * 0.2).min(JITTER_MS)
        };
        let new = Held { api: api.to_string(), at: now, until: now + wait, daily, step: step + 1 };
        let text = json!({ "api": new.api, "at": new.at, "until": new.until, "daily": new.daily, "step": new.step });
        // a wait that cannot be kept still holds for this run
        let _ = crate::atomic_file::write_file_atomic(&self.file, text.to_string().as_bytes());
        let refused = new.refused();
        *held = Some(new);
        Some(refused)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const API: &str = "https://api.example.dev";
    /// 2026-12-22 21:00 UTC: three hours before the limit is counted anew.
    const NOW: f64 = 1_797_973_200_000.0;

    fn temp() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("mm-rest-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn until(r: &Rest) -> f64 {
        r.held().as_ref().unwrap().until
    }

    #[test]
    fn a_spent_day_waits_for_midnight_utc_and_is_kept_between_starts() {
        assert_eq!(NOW % DAY_MS, 21.0 * HOUR_MS);
        let dir = temp();
        let r = Rest::new(&dir);
        let e = r.note(API, NOW, 429, None, b"error code: 1027").unwrap();
        assert!(e.resting && e.message.contains(&local_time(until(&r))), "{}", e.message);
        let wait = until(&r) - NOW;
        assert!((3.0 * HOUR_MS..=3.0 * HOUR_MS + JITTER_MS).contains(&wait), "{wait}");
        let again = Rest::new(&dir);
        assert_eq!(again.refusal(API, NOW + HOUR_MS).unwrap().message, e.message);
        assert!(again.refusal("https://other.example.dev", NOW + HOUR_MS).is_none(), "each service its own");
        assert!(again.refusal(API, NOW + 3.0 * HOUR_MS + JITTER_MS + 1.0).is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn refusals_in_a_row_wait_longer_and_an_answer_ends_the_row() {
        let dir = temp();
        let r = Rest::new(&dir);
        let mut now = NOW;
        for step in [1.0, 5.0, 15.0, 15.0] {
            r.note(API, now, 503, None, b"oops").unwrap();
            let wait = until(&r) - now;
            assert!((step * MINUTE_MS..=step * MINUTE_MS * 1.2).contains(&wait), "{step}: {wait}");
            // a second refusal of the same moment does not lengthen it
            let was = until(&r);
            r.note(API, now + 1.0, 500, None, b"").unwrap();
            assert_eq!(until(&r), was);
            // nor does an answer already on its way end it
            assert!(r.note(API, now + 2.0, 200, None, b"{}").is_none());
            assert!(r.refusal(API, now + 3.0).is_some());
            now = was + 1.0;
        }
        assert!(r.note(API, now, 200, None, b"{}").is_none());
        assert!(!dir.join(FILE).exists());
        r.note(API, now, 500, None, b"").unwrap();
        assert!(until(&r) - now <= 1.2 * MINUTE_MS);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_service_may_name_the_wait_and_a_no_to_one_person_is_no_wait() {
        let dir = temp();
        let r = Rest::new(&dir);
        r.note(API, NOW, 429, Some("120"), b"").unwrap();
        assert!((120_000.0..=144_000.0).contains(&(until(&r) - NOW)));
        assert_eq!(retry_after("Tue, 22 Dec 2026 21:10:00 GMT", NOW), Some(10.0 * MINUTE_MS));
        assert_eq!(retry_after("soon", NOW), None);
        assert_eq!(retry_after("99999999", NOW), Some(DAY_MS));
        let r = Rest::new(&temp());
        assert!(r.note(API, NOW, 429, None, br#"{"error":"too_many_votes"}"#).is_none());
        assert!(r.note(API, NOW, 502, None, br#"{"error":"proof_unavailable"}"#).is_none());
        assert!(r.note(API, NOW, 404, None, br#"{"error":"not_found"}"#).is_none());
        assert!(r.refusal(API, NOW).is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_clock_put_right_and_a_broken_file_hold_nothing() {
        let dir = temp();
        // the clock was a month ahead when the wait was written
        Rest::new(&dir).note(API, NOW + 30.0 * DAY_MS, 429, None, b"error code: 1027").unwrap();
        let r = Rest::new(&dir);
        assert!(r.refusal(API, NOW).is_none());
        // a second or two of correction is no reason to ask
        assert!(r.refusal(API, NOW + 30.0 * DAY_MS - 2000.0).is_some());
        assert!(r.refusal(API, NOW + 60.0 * DAY_MS).is_none());
        for broken in ["{\"api\":", "[]", r#"{"api":"https://api.example.dev","at":0,"until":1e300}"#] {
            std::fs::write(dir.join(FILE), broken).unwrap();
            assert!(Rest::new(&dir).refusal(API, NOW).is_none(), "{broken}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
