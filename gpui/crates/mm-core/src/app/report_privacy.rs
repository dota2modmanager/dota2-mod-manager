//! What PRIVACY.md ("Reporting a problem") says never leaves in a report, taken out of every file
//! of the archive in one place: a file added to the report later goes through here as well,
//! because `Private::entries` is the only way to the zip (owner/owner_support.rs, owner_report.rs).
//!
//! Out go the home folder, Steam IDs (the game's console prints them) and who is signed in with
//! Discord: the name travels only in the request's header, and only with the box ticked.

use std::sync::OnceLock;

use regex::Regex;
use serde_json::{Map, Value};

use crate::crash_log::scrub;

const STEAM: &str = "<steam id>";
const DISCORD: &str = "<discord>";
/// A shorter name is in every other word: taking it out would say nothing and ruin the report.
const NAME_MIN: usize = 3;

pub struct Private {
    names: Vec<Regex>,
}

impl Private {
    /// `account` is the settings' own: whatever in it names the person.
    pub fn new(account: Option<&Value>) -> Self {
        let text = |k: &str| account.and_then(|a| a.get(k)).and_then(Value::as_str).map(str::to_string);
        let authors = account.and_then(|a| a.get("authors")).and_then(Value::as_array).into_iter().flatten();
        let mut words: Vec<String> = ["username", "id", "handle"].into_iter().filter_map(text).collect();
        words.extend(authors.filter_map(Value::as_str).map(str::to_string));
        // a quote in a name is written \" in the JSON blocks of REPORT.md
        let escaped: Vec<String> =
            words.iter().map(|w| Value::from(w.trim()).to_string()).map(|w| w[1..w.len() - 1].to_string()).collect();
        words.extend(escaped);
        let mut words: Vec<&str> = words.iter().map(|w| w.trim()).filter(|w| w.chars().count() >= NAME_MIN).collect();
        // one inside another goes whole
        words.sort_by_key(|w| (std::cmp::Reverse(w.len()), *w));
        words.dedup();
        let names = words.iter().filter_map(|w| Regex::new(&format!("(?i){}", regex::escape(w))).ok()).collect();
        Self { names }
    }

    /// A text with all of it taken out.
    pub fn text(&self, text: &str) -> String {
        self.names.iter().fold(steam_ids(&scrub(text, None)), |t, name| whole_words(&t, name))
    }

    /// The archive's files, ready to be packed. A JSON file is cleaned value by value, so it stays
    /// JSON whatever was in it.
    pub fn entries(&self, entries: Vec<(String, Vec<u8>)>) -> Vec<(String, Vec<u8>)> {
        let clean = |name: &str, bytes: &[u8]| {
            let text = String::from_utf8_lossy(bytes);
            if name.ends_with(".json") {
                if let Ok(v) = serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')) {
                    return crate::js::stringify(&self.json(&v), "  ").into_bytes();
                }
            }
            self.text(&text).into_bytes()
        };
        entries.iter().map(|(name, bytes)| (name.clone(), clean(name, bytes))).collect()
    }

    fn json(&self, v: &Value) -> Value {
        match v {
            Value::String(s) => Value::String(self.text(s)),
            Value::Array(a) => a.iter().map(|x| self.json(x)).collect(),
            // a key keeps a name in it: "dota" can be somebody's, and the report's own shape too
            Value::Object(o) => {
                Value::Object(o.iter().map(|(k, x)| (steam_ids(&scrub(k, None)), self.json(x))).collect::<Map<_, _>>())
            }
            Value::Number(n) => {
                let (was, now) = (n.to_string(), self.text(&n.to_string()));
                if was == now {
                    v.clone()
                } else {
                    Value::String(now)
                }
            }
            _ => v.clone(),
        }
    }
}

/// Every way Steam writes an account: 7656119..., [U:1:...], STEAM_0:..., and the folder of its
/// userdata, which is the same number.
fn steam_ids(text: &str) -> String {
    static R: OnceLock<Regex> = OnceLock::new();
    let r = R.get_or_init(|| {
        Regex::new(
            r"(?i)(?P<digits>[0-9]+)|\[?\bU:[0-9]:[0-9]+(?::[0-9]+)?\]?|\bSTEAM_[0-9]:[0-9]:[0-9]+|(?P<dir>\buserdata[\\/]+)[0-9]+",
        )
        .unwrap()
    });
    r.replace_all(text, |c: &regex::Captures| {
        if let Some(d) = c.name("digits").map(|d| d.as_str()) {
            // the whole run of digits is matched, so a longer number is never cut into
            return if d.len() == 17 && d.starts_with("7656119") { STEAM.into() } else { d.to_string() };
        }
        format!("{}{STEAM}", c.name("dir").map_or("", |d| d.as_str()))
    })
    .into_owned()
}

/// A name taken out where it stands on its own: "Ann" is not in "channel".
fn whole_words(text: &str, name: &Regex) -> String {
    let mut out = String::with_capacity(text.len());
    let mut from = 0;
    for m in name.find_iter(text) {
        let inside = text[..m.start()].chars().next_back().is_some_and(char::is_alphanumeric)
            || text[m.end()..].chars().next().is_some_and(char::is_alphanumeric);
        out.push_str(&text[from..m.start()]);
        out.push_str(if inside { m.as_str() } else { DISCORD });
        from = m.end();
    }
    out.push_str(&text[from..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn steam_ids_go_in_every_spelling_and_other_numbers_stay() {
        let p = Private::new(None);
        for (from, to) in [
            ("76561198012345678 joined", "<steam id> joined"),
            ("k76561198012345678k", "k<steam id>k"),
            ("[U:1:52079950] left", "<steam id> left"),
            ("STEAM_0:1:26039975,", "<steam id>,"),
            (r"D:\Steam\userdata\52079950\570", r"D:\Steam\userdata\<steam id>\570"),
            ("build 7656119, 176561198012345678 bytes", "build 7656119, 176561198012345678 bytes"),
        ] {
            assert_eq!(p.text(from), to);
        }
    }

    #[test]
    fn the_discord_name_goes_only_as_a_word_of_its_own() {
        let p = Private::new(Some(&json!({ "username": "Ann \"A\"", "id": "123456789012345678", "authors": ["Ann"] })));
        assert_eq!(p.text("ANN on a channel, ann_mod.vpk"), "<discord> on a channel, <discord>_mod.vpk");
        assert_eq!(p.text(r#"{"by":"Ann \"A\""}"#), r#"{"by":"<discord>"}"#);
        assert_eq!(p.text("avatars/123456789012345678/x"), "avatars/<discord>/x");
        assert_eq!(Private::new(Some(&json!({ "username": "ru" }))).text("ru"), "ru");
    }

    #[test]
    fn json_stays_json_with_its_own_keys() {
        let home = crate::diagnostics::home_dir().unwrap();
        let p = Private::new(Some(&json!({ "username": "dota" })));
        let v = json!({ "dota": "by dota", "path": format!("{home}/x"), "id": 76561198012345678u64, "n": 1.5 });
        // a mark at the front of the file is no reason to treat it as plain text
        let file = format!("\u{feff}{v}").into_bytes();
        let out = p.entries(vec![("a.json".into(), file), ("b.json".into(), b"{broken dota".to_vec())]);
        let got: Value = serde_json::from_slice(&out[0].1).unwrap();
        assert_eq!(got["dota"], "by <discord>");
        assert_eq!(got["id"], "<steam id>");
        assert_eq!(got["n"], 1.5);
        assert!(!got["path"].as_str().unwrap().contains(&home), "{got}");
        assert_eq!(out[1].1, b"{broken <discord>");
    }
}
