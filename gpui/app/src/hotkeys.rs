//! What the keyboard does in the window and which keys do it: the keys an action has from the start,
//! those the person gave it in the settings (`hotkeys`, an action's id to its keys, "" for none), and
//! how they are written. `section_keys.rs` hears the presses and carries the actions out.

use std::collections::BTreeMap;

use gpui::{Keystroke, Modifiers};
use serde_json::{json, Value};

use crate::L;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Do {
    PrevHero,
    NextHero,
    PrevPart,
    NextPart,
    Back,
    Forward,
    Search,
    Refresh,
    Catalog,
    Items,
    Workshop,
    MyMods,
    Presets,
    Settings,
    Queue,
    Folder,
    Mods,
    Play,
}

impl Do {
    /// The order the settings list them in.
    pub const ALL: [Do; 18] = [
        Do::PrevHero,
        Do::NextHero,
        Do::PrevPart,
        Do::NextPart,
        Do::Back,
        Do::Forward,
        Do::Search,
        Do::Refresh,
        Do::Catalog,
        Do::Items,
        Do::Workshop,
        Do::MyMods,
        Do::Presets,
        Do::Settings,
        Do::Queue,
        Do::Folder,
        Do::Mods,
        Do::Play,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Do::PrevHero => "prevHero",
            Do::NextHero => "nextHero",
            Do::PrevPart => "prevPart",
            Do::NextPart => "nextPart",
            Do::Back => "back",
            Do::Forward => "forward",
            Do::Search => "search",
            Do::Refresh => "refresh",
            Do::Catalog => "catalog",
            Do::Items => "items",
            Do::Workshop => "workshop",
            Do::MyMods => "myMods",
            Do::Presets => "presets",
            Do::Settings => "settings",
            Do::Queue => "queue",
            Do::Folder => "folder",
            Do::Mods => "mods",
            Do::Play => "play",
        }
    }

    /// The keys from the start. What starts the game or switches the mods has none: a slip of the
    /// hand must not do it until the person asks for a key.
    fn first(self) -> &'static str {
        match self {
            Do::PrevHero => "left",
            Do::NextHero => "right",
            Do::PrevPart => "up",
            Do::NextPart => "down",
            Do::Back => "alt+left",
            Do::Forward => "alt+right",
            Do::Search => "main+f",
            Do::Refresh => "f5",
            Do::Catalog => "main+1",
            Do::Items => "main+2",
            Do::Workshop => "main+3",
            Do::MyMods => "main+4",
            Do::Presets => "main+5",
            Do::Settings => "main+6",
            Do::Queue | Do::Folder | Do::Mods | Do::Play => "",
        }
    }

    pub fn label(self) -> String {
        match self {
            Do::PrevHero => L!("Предыдущий герой"),
            Do::NextHero => L!("Следующий герой"),
            Do::PrevPart => L!("Предыдущая вещь героя"),
            Do::NextPart => L!("Следующая вещь героя"),
            Do::Back => L!("Назад"),
            Do::Forward => L!("Вперёд"),
            Do::Search => L!("Поиск модов"),
            Do::Refresh => L!("Обновить каталог"),
            Do::Catalog => L!("Каталог"),
            Do::Items => L!("Предметы"),
            Do::Workshop => L!("Мастерская"),
            Do::MyMods => L!("Мои моды"),
            Do::Presets => L!("Пресеты"),
            Do::Settings => L!("Настройки"),
            Do::Queue => L!("Список на установку"),
            Do::Folder => L!("Папка модов"),
            Do::Mods => L!("Включить или выключить моды"),
            Do::Play => L!("Играть"),
        }
    }
}

/// A letter of the Russian layout as the key it stands on: the keys are the same under both.
fn latin(key: &str) -> Option<char> {
    const RU: &str = "йцукенгшщзфывапролдячсмить";
    const EN: &str = "qwertyuiopasdfghjklzxcvbnm";
    let c = key.chars().next().filter(|_| key.chars().count() == 1)?;
    let c = c.to_lowercase().next()?;
    RU.chars().position(|r| r == c).and_then(|i| EN.chars().nth(i))
}

/// Keys a person can give to an action, as the settings keep them: `main` is Ctrl, Cmd on a Mac.
/// None for a key that means something everywhere (Esc, Enter), types a letter, copies or zooms.
pub fn pressed(k: &Keystroke, mac: bool) -> Option<String> {
    let Modifiers { control, alt, shift, platform, .. } = k.modifiers;
    let (main, other) = if mac { (platform, control) } else { (control, platform) };
    if other {
        return None;
    }
    let key = latin(&k.key).map_or_else(|| k.key.to_lowercase(), String::from);
    if ["escape", "enter", "tab", "backspace", "delete", "space", "+"].contains(&key.as_str()) || key.is_empty() {
        return None;
    }
    let types = key.chars().count() == 1;
    let of_text = main && !alt && (["a", "c", "v", "x", "z", "-", "=", "0"].contains(&key.as_str()) || ["left", "right"].contains(&key.as_str()));
    // Alt+F4 and Cmd+Q close the window
    let of_system = alt && key == "f4" || mac && main && key == "q";
    if types && !main && !alt || of_text || of_system {
        return None;
    }
    let mut out = String::new();
    for (on, name) in [(main, "main+"), (alt, "alt+"), (shift, "shift+")] {
        if on {
            out.push_str(name);
        }
    }
    Some(out + &key)
}

/// The keys as they are written on a keyboard.
pub fn written(keys: &str, mac: bool) -> String {
    let part = |p: &str| match p {
        "main" if mac => "⌘".to_string(),
        "main" => "Ctrl".to_string(),
        "alt" if mac => "⌥".to_string(),
        "alt" => "Alt".to_string(),
        "shift" => "Shift".to_string(),
        "left" => "←".to_string(),
        "right" => "→".to_string(),
        "up" => "↑".to_string(),
        "down" => "↓".to_string(),
        "pageup" => "Page Up".to_string(),
        "pagedown" => "Page Down".to_string(),
        p => {
            let mut c = p.chars();
            c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
        }
    };
    keys.split('+').map(part).collect::<Vec<_>>().join(" + ")
}

/// What the person changed: an action's id to its keys.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Hotkeys(BTreeMap<String, String>);

impl Hotkeys {
    pub fn from_settings(v: &Value) -> Hotkeys {
        Hotkeys(v["hotkeys"].as_object().into_iter().flatten().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string()))).collect())
    }

    pub fn to_json(&self) -> Value {
        json!(self.0)
    }

    pub fn of(&self, what: Do) -> &str {
        self.0.get(what.id()).map_or(what.first(), String::as_str)
    }

    pub fn find(&self, keys: &str) -> Option<Do> {
        Do::ALL.into_iter().find(|d| !keys.is_empty() && self.of(*d) == keys)
    }

    /// Give `what` these keys, "" for none. Another action that had them is left without, and is
    /// returned to be named.
    pub fn give(&mut self, what: Do, keys: &str) -> Option<Do> {
        let lost = self.find(keys).filter(|d| *d != what);
        let mut pairs = vec![(what, keys)];
        pairs.extend(lost.map(|d| (d, "")));
        for (d, keys) in pairs {
            if d.first() == keys {
                self.0.remove(d.id());
            } else {
                self.0.insert(d.id().to_string(), keys.to_string());
            }
        }
        lost
    }

    pub fn changed(&self) -> bool {
        !self.0.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(s: &'static str) -> Keystroke {
        Keystroke::parse(s).expect("a keystroke")
    }

    #[test]
    fn a_press_finds_its_action_under_either_layout() {
        let keys = Hotkeys::default();
        let does = |s: &'static str| pressed(&key(s), false).and_then(|k| keys.find(&k));
        for (press, what) in [
            ("ctrl-f", Some(Do::Search)),
            ("ctrl-а", Some(Do::Search)),
            ("f5", Some(Do::Refresh)),
            ("ctrl-6", Some(Do::Settings)),
            ("ctrl-7", None),
            ("alt-left", Some(Do::Back)),
            ("left", Some(Do::PrevHero)),
            ("ctrl-left", None),
            ("shift-right", None),
            ("f", None),
            ("escape", None),
        ] {
            assert_eq!(does(press), what, "{press}");
        }
        assert_eq!(pressed(&key("cmd-f"), true).as_deref(), Some("main+f"));
        assert_eq!(pressed(&key("ctrl-f"), true), None, "Control is not Cmd");
    }

    #[test]
    fn keys_that_type_copy_or_close_cannot_be_given_away() {
        for press in ["a", "ф", "space", "enter", "tab", "delete", "ctrl-c", "ctrl-м", "ctrl-0", "alt-f4", "cmd-f"] {
            assert_eq!(pressed(&key(press), false), None, "{press}");
        }
        assert_eq!(pressed(&key("ctrl-shift-з"), false).as_deref(), Some("main+shift+p"));
        assert_eq!(pressed(&key("alt-h"), false).as_deref(), Some("alt+h"));
    }

    #[test]
    fn taken_keys_move_to_the_new_action_and_the_first_ones_are_not_kept() {
        let mut keys = Hotkeys::default();
        assert_eq!(keys.give(Do::Play, "main+f"), Some(Do::Search));
        assert_eq!((keys.of(Do::Play), keys.of(Do::Search)), ("main+f", ""));
        assert_eq!(keys.find("main+f"), Some(Do::Play));
        let back = Hotkeys::from_settings(&json!({ "hotkeys": keys.to_json() }));
        assert_eq!(back, keys);
        let kept = mm_core::channel_args::check_args("settings:set", &[json!("hotkeys"), keys.to_json()]);
        assert_eq!(kept, None, "the core keeps what the window writes");
        keys.give(Do::Play, "");
        keys.give(Do::Search, "main+f");
        assert!(!keys.changed(), "back to the first keys, nothing is written down: {keys:?}");
        assert_eq!(keys.give(Do::Refresh, "f5"), None);
    }

    #[test]
    fn no_two_actions_start_with_the_same_keys() {
        for d in Do::ALL.into_iter().filter(|d| !d.first().is_empty()) {
            assert_eq!(Hotkeys::default().find(d.first()), Some(d));
        }
    }

    #[test]
    fn keys_are_written_as_on_the_keyboard() {
        assert_eq!(written("main+shift+f", false), "Ctrl + Shift + F");
        assert_eq!(written("alt+left", true), "⌥ + ←");
        assert_eq!(written("f5", false), "F5");
    }
}
