//! Game State Integration: Valve's feed of the player's own match, which Dota posts to a program
//! that asks for it. It is the only way match mode learns anything about a match: nothing here
//! reads the game's memory or files (docs/ROADMAP.md, anything that reaches into the running game).
//!
//! Two halves. A file in `game/dota/cfg/gamestate_integration/` names an address on this machine;
//! Dota reads it once, when it starts. A listener at that address takes the JSON Dota posts each
//! time the match changes, and a heartbeat in between.
//!
//! The listener is opened first and the file written after it, with the port the listener really
//! got: another program may hold the first port, and a file naming a port nobody listens on would
//! leave Dota posting to nothing. Dota only reads the file at its start, so a port that changes
//! while it is open is picked up at its next one (`owner_match.rs` says so in the pill).
//!
//! The guides say Dota posts nothing unless Steam starts it with `-gamestateintegration`. On the
//! Windows build this was written on it posted with the file alone, but a system that needs the
//! option would be silent in a way that reads exactly like a Dota that reports nothing during the
//! draft, so whether the flag is there is asked too ([`launch_flag`]), and the dialog offers it.
//!
//! Only `provider`, `map` and `hero` are asked for. `player` would bring the Steam id and the
//! account's name, and match mode needs neither.

use std::io::Write;
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};

use serde_json::Value;

/// Where Dota posts, the first try. 53174 is the Discord sign-in's (app/discord_auth.rs).
pub const PORT: u16 = 53176;
/// How many ports from [`PORT`] up are tried when another program holds the one before.
pub const PORT_SPAN: u16 = 10;
const HOST: &str = "127.0.0.1";
/// A post with `map`, `hero` and Dota's `previously`/`added` diffs runs to a few KB; the sign-in's
/// 4 KB cap would drop some of them.
/// All the time one post has to arrive in. The listener serves one connection at a time, so a slow
/// client holds it for this long at most, and stopping it waits no longer than this.
const READ_MAX: std::time::Duration = std::time::Duration::from_millis(if cfg!(test) { 800 } else { 5000 });
const BODY_MAX: usize = 64 * 1024;
/// Dota loads every file in the folder whose name starts with `gamestate_integration_`.
pub const FILE_NAME: &str = "gamestate_integration_dota2modmanager.cfg";
const PREFIX: &str = "npc_dota_hero_";

/// The file that tells Dota where to post.
pub fn cfg_path(game: &Path) -> PathBuf {
    game.join("dota").join("cfg").join("gamestate_integration").join(FILE_NAME)
}

/// The file's text. The token comes back in every post, so a post without it, from some other
/// program on this machine, is not taken for Dota's.
pub fn cfg_text(port: u16, token: &str) -> String {
    format!(
        "\"Dota 2 Mod Manager\"\n{{\n\t\"uri\"\t\t\"http://{HOST}:{port}/\"\n\t\"timeout\"\t\"5.0\"\n\t\"buffer\"\t\"0.1\"\n\t\"throttle\"\t\"0.1\"\n\t\"heartbeat\"\t\"10.0\"\n\t\"data\"\n\t{{\n\t\t\"provider\"\t\"1\"\n\t\t\"map\"\t\t\"1\"\n\t\t\"hero\"\t\t\"1\"\n\t}}\n\t\"auth\"\n\t{{\n\t\t\"token\"\t\"{token}\"\n\t}}\n}}\n"
    )
}

/// Put the file in, or leave it when it already says this: true when it was written. A file that
/// changes while Dota is open is read only at its next start.
pub fn write_cfg(game: &Path, port: u16, token: &str) -> std::io::Result<bool> {
    let file = cfg_path(game);
    let text = cfg_text(port, token);
    if std::fs::read_to_string(&file).is_ok_and(|t| t == text) {
        return Ok(false);
    }
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    crate::atomic_file::write_file_atomic(&file, text.as_bytes())?;
    Ok(true)
}

/// Take the file out; true when there was one. The folder stays: other programs keep theirs there.
pub fn remove_cfg(game: &Path) -> std::io::Result<bool> {
    match std::fs::remove_file(cfg_path(game)) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

/// The ports to try, in order: the one used last time first, so the file stays as it was, then
/// [`PORT`] and the [`PORT_SPAN`] - 1 after it.
pub fn ports(last: Option<u16>) -> Vec<u16> {
    let all: Vec<u16> = (PORT..PORT + PORT_SPAN).collect();
    match last.filter(|p| all.contains(p)) {
        Some(p) => std::iter::once(p).chain(all.into_iter().filter(|x| *x != p)).collect(),
        None => all,
    }
}

/// A listener on this machine only, on the first of `ports` that is free, and the port it got (a
/// port 0 asks the system for one, which is what the tests do). The error is the last port's when
/// none was free.
pub fn listen_on(ports: &[u16]) -> std::io::Result<(TcpListener, u16)> {
    let mut last = None;
    for &p in ports {
        match TcpListener::bind((HOST, p)) {
            Ok(l) => {
                let port = l.local_addr()?.port();
                return Ok((l, port));
            }
            // Windows answers a port inside its reserved ranges with "permission denied"
            Err(e) if matches!(e.kind(), std::io::ErrorKind::AddrInUse | std::io::ErrorKind::PermissionDenied) => {
                last = Some(e);
            }
            Err(e) => return Err(e),
        }
    }
    Err(last.unwrap_or_else(|| std::io::Error::new(std::io::ErrorKind::AddrNotAvailable, "no port to try")))
}

/// Whether Steam starts Dota with `-gamestateintegration`: `options` is what Steam has
/// (gamelang::launch_options), `steam_found` whether Steam's own settings were found at all. None
/// when they were not, so a machine whose Steam cannot be read is not told the flag is missing.
pub fn launch_flag(options: Option<&str>, steam_found: bool) -> Option<bool> {
    let has = options.is_some_and(|o| o.split_whitespace().any(|w| w.eq_ignore_ascii_case("-gamestateintegration")));
    if has {
        Some(true)
    } else if steam_found {
        Some(false)
    } else {
        None
    }
}

/// What one post says of the match, as Dota wrote it: nothing is read into it here, so the log
/// shows which states Dota really reports. `looked_up` alone is the app's, and the log leaves it out.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
    /// `map.game_state`, DOTA_GAMERULES_STATE_HERO_SELECTION; None outside a match
    pub phase: Option<String>,
    /// `map.matchid`
    pub match_id: Option<String>,
    /// `hero.name`, npc_dota_hero_luna; None before a pick, and often after it until strategy time
    pub hero: Option<String>,
    /// `hero.id`, the game's number for the hero: often there before the name, 0 or -1 for no hero yet
    pub hero_id: Option<i64>,
    /// the hero `hero_id` is, luna, for a post that left the name out (hero_numbers.rs); whoever takes
    /// the post fills it in, since the game's files say it and the post does not
    pub looked_up: Option<String>,
    /// the sections the post carried, `auth` left out
    pub sections: Vec<String>,
}

impl Report {
    /// The hero as the item builder's slots (`item:luna:head`) and the portraits name him: luna.
    pub fn short_hero(&self) -> Option<&str> {
        self.hero.as_deref().and_then(short_id).or(self.looked_up.as_deref())
    }

    /// The number of a hero who is picked and not named yet.
    pub fn unnamed(&self) -> Option<i64> {
        self.hero_id.filter(|n| *n > 0 && self.hero.is_none())
    }

    /// Whether the player is still in a match: one Dota gave a real id, and not over yet. The menu has
    /// no phase, and a game of the player's own such as Hero Demo has no id, or a zero one.
    pub fn in_match(&self) -> bool {
        self.phase.as_deref().is_some_and(|p| !p.ends_with("POST_GAME"))
            && self.match_id.as_deref().is_some_and(|id| id != "0")
    }

    /// The same match as `other` says it: the heartbeat in between changes nothing. The sections a
    /// post carries come and go with Dota's own diffs (`previously`, `added`) and say nothing about
    /// the match, so they are not compared.
    pub fn same_as(&self, other: &Report) -> bool {
        self.phase == other.phase
            && self.match_id == other.match_id
            && self.hero == other.hero
            && self.hero_id == other.hero_id
            && self.looked_up == other.looked_up
    }

    /// One line for the app's log, every field verbatim but the match id, which says only whether
    /// there was one: the end of the log goes with a crash report, and a match id with the hero
    /// played finds the player's account on OpenDota.
    pub fn log_line(&self) -> String {
        let s = |v: &Option<String>| v.clone().unwrap_or_else(|| "-".into());
        format!(
            "match: state={} hero={} heroId={} matchId={} sections={}",
            s(&self.phase),
            s(&self.hero),
            self.hero_id.map_or_else(|| "-".into(), |n| n.to_string()),
            if self.match_id.is_some() { "yes" } else { "no" },
            self.sections.join(",")
        )
    }
}

/// npc_dota_hero_luna is luna; a name without the prefix, or with nothing after it, is no hero.
pub fn short_id(hero: &str) -> Option<&str> {
    hero.strip_prefix(PREFIX).filter(|s| !s.is_empty())
}

/// A post's report, or None when it is not JSON or does not carry the token the file gave Dota.
pub fn parse(body: &[u8], token: &str) -> Option<Report> {
    let v: Value = serde_json::from_slice(body).ok()?;
    if v.pointer("/auth/token").and_then(Value::as_str) != Some(token) {
        return None;
    }
    // matchid is a string in the posts seen so far; a number is taken as well, as its digits
    let text = |p: &str| match v.pointer(p) {
        Some(Value::String(s)) if !s.is_empty() => Some(s.clone()),
        Some(Value::Number(n)) => Some(n.to_string()),
        _ => None,
    };
    let sections = v.as_object().map(|o| o.keys().filter(|k| *k != "auth").cloned().collect()).unwrap_or_default();
    Some(Report {
        phase: text("/map/game_state"),
        match_id: text("/map/matchid"),
        hero: text("/hero/name").filter(|h| short_id(h).is_some()),
        hero_id: v.pointer("/hero/id").and_then(Value::as_i64),
        looked_up: None,
        sections,
    })
}

/// One connection: the post read and answered at once, so Dota never waits on the app. Its body,
/// or None for anything that is not a post or does not fit.
pub fn take_post(sock: &mut TcpStream) -> Option<Vec<u8>> {
    let request = crate::discord_auth::read_request(sock, BODY_MAX, READ_MAX);
    let _ = sock.write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 0\r\nconnection: close\r\n\r\n");
    let (method, _, body) = request?;
    (method == "POST").then_some(body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::io::Read;

    #[test]
    fn the_file_asks_for_the_match_and_the_hero_and_never_for_the_player() {
        let text = cfg_text(PORT, "abc");
        assert!(text.contains("\"uri\"\t\t\"http://127.0.0.1:53176/\""));
        assert!(text.contains("\"token\"\t\"abc\""));
        for section in ["\"provider\"", "\"map\"", "\"hero\""] {
            assert!(text.contains(section), "{section}");
        }
        assert!(!text.contains("\"player\""), "the player's section carries the Steam id");
        assert!(FILE_NAME.starts_with("gamestate_integration_"), "Dota loads only files named so");
    }

    #[test]
    fn a_match_lasts_from_its_draft_to_its_end_and_a_game_with_no_id_is_none() {
        let at = |phase: Option<&str>, id: Option<&str>| {
            Report { phase: phase.map(Into::into), match_id: id.map(Into::into), ..Default::default() }.in_match()
        };
        assert!(at(Some("DOTA_GAMERULES_STATE_HERO_SELECTION"), Some("8012345678")));
        assert!(at(Some("DOTA_GAMERULES_STATE_GAME_IN_PROGRESS"), Some("8012345678")));
        assert!(!at(Some("DOTA_GAMERULES_STATE_POST_GAME"), Some("8012345678")));
        assert!(!at(Some("DOTA_GAMERULES_STATE_GAME_IN_PROGRESS"), Some("0")), "Hero Demo");
        assert!(!at(Some("DOTA_GAMERULES_STATE_GAME_IN_PROGRESS"), None));
        assert!(!at(None, Some("8012345678")), "the menu has no phase");
    }

    #[test]
    fn the_file_names_the_port_it_was_given() {
        assert!(cfg_text(53179, "t").contains("\"uri\"\t\t\"http://127.0.0.1:53179/\""));
    }

    #[test]
    fn the_file_is_written_once_and_taken_out() {
        let game = std::env::temp_dir().join(format!("mm-gsi-{}", uuid::Uuid::new_v4()));
        assert!(write_cfg(&game, PORT, "t1").unwrap(), "the first write writes");
        assert!(!write_cfg(&game, PORT, "t1").unwrap(), "the same text is left as it is");
        assert!(write_cfg(&game, PORT, "t2").unwrap(), "a new token is written");
        assert!(write_cfg(&game, PORT + 1, "t2").unwrap(), "a new port is written");
        assert_eq!(std::fs::read_to_string(cfg_path(&game)).unwrap(), cfg_text(PORT + 1, "t2"));
        assert!(remove_cfg(&game).unwrap());
        assert!(!remove_cfg(&game).unwrap(), "nothing to take out is no error");
        assert!(game.join("dota").join("cfg").join("gamestate_integration").is_dir(), "the folder stays");
        let _ = std::fs::remove_dir_all(&game);
    }

    #[test]
    fn the_port_used_last_is_tried_first_and_the_rest_follow() {
        assert_eq!(ports(None), (PORT..PORT + PORT_SPAN).collect::<Vec<_>>());
        let p = ports(Some(PORT + 3));
        assert_eq!(p[0], PORT + 3);
        assert_eq!(p.len(), PORT_SPAN as usize);
        assert!(p.contains(&PORT));
        assert_eq!(ports(Some(80)), ports(None), "a port outside the range is no preference");
    }

    #[test]
    fn a_busy_port_is_passed_over_and_the_one_the_listener_got_is_named() {
        // two free ports found by asking the system, so the real 53176 is never touched
        let a = TcpListener::bind((HOST, 0)).unwrap();
        let b = TcpListener::bind((HOST, 0)).unwrap();
        let (busy, free) = (a.local_addr().unwrap().port(), b.local_addr().unwrap().port());
        drop(b);
        let (_listener, got) = listen_on(&[busy, free]).unwrap();
        assert_eq!(got, free, "the first port is held by `a`, so the second is taken");
        let err = listen_on(&[busy]).unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::AddrInUse, "every port busy is an error that says so");
        assert_eq!(listen_on(&[]).unwrap_err().kind(), std::io::ErrorKind::AddrNotAvailable);
        drop(a);
    }

    #[test]
    fn the_launch_flag_is_missing_only_where_steam_could_say() {
        assert_eq!(launch_flag(Some("-novid -gamestateintegration"), true), Some(true));
        assert_eq!(launch_flag(Some("-novid -GameStateIntegration -language russian"), false), Some(true));
        assert_eq!(launch_flag(Some("-novid"), true), Some(false));
        assert_eq!(launch_flag(None, true), Some(false));
        assert_eq!(launch_flag(None, false), None);
        assert_eq!(launch_flag(Some("-gamestateintegrations"), true), Some(false), "a word, not a prefix");
    }

    #[test]
    fn a_client_that_trickles_bytes_cannot_hold_the_listener() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        // one byte every 100 ms for three seconds: each read is quick, the request never ends
        let client = std::thread::spawn(move || {
            let mut sock = TcpStream::connect(("127.0.0.1", port)).unwrap();
            for b in b"POST / HTTP/1.1\r\nx-slow: ".iter().chain(std::iter::repeat_n(&b'a', 40)) {
                if sock.write_all(&[*b]).is_err() {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
        });
        let (mut sock, _) = listener.accept().unwrap();
        let started = std::time::Instant::now();
        assert!(take_post(&mut sock).is_none());
        assert!(started.elapsed() < std::time::Duration::from_millis(1800), "gave up after {:?}", started.elapsed());
        drop(sock);
        let _ = client.join();
    }

    #[test]
    fn a_post_is_read_as_dota_wrote_it() {
        let body = json!({
            "provider": { "name": "Dota 2", "appid": 570 },
            "map": { "matchid": "8012345678", "game_state": "DOTA_GAMERULES_STATE_HERO_SELECTION" },
            "hero": { "id": 48, "name": "npc_dota_hero_luna" },
            "auth": { "token": "abc" }
        });
        let r = parse(body.to_string().as_bytes(), "abc").unwrap();
        assert_eq!(r.phase.as_deref(), Some("DOTA_GAMERULES_STATE_HERO_SELECTION"));
        assert_eq!(r.match_id.as_deref(), Some("8012345678"));
        assert_eq!(r.hero.as_deref(), Some("npc_dota_hero_luna"));
        assert_eq!(r.short_hero(), Some("luna"));
        assert_eq!(r.hero_id, Some(48));
        assert_eq!(r.sections, vec!["provider", "map", "hero"]);
        assert_eq!(
            r.log_line(),
            "match: state=DOTA_GAMERULES_STATE_HERO_SELECTION hero=npc_dota_hero_luna heroId=48 matchId=yes sections=provider,map,hero"
        );
    }

    #[test]
    fn a_post_without_the_token_is_not_dotas() {
        let body = json!({ "map": { "game_state": "DOTA_GAMERULES_STATE_PRE_GAME" }, "auth": { "token": "other" } });
        assert_eq!(parse(body.to_string().as_bytes(), "abc"), None);
        assert_eq!(parse(json!({ "map": {} }).to_string().as_bytes(), "abc"), None);
        assert_eq!(parse(b"not json", "abc"), None);
    }

    #[test]
    fn the_menu_and_a_draft_before_the_pick_have_no_hero() {
        let menu = parse(json!({ "provider": {}, "auth": { "token": "t" } }).to_string().as_bytes(), "t").unwrap();
        assert_eq!((menu.phase, menu.hero), (None, None));
        let unpicked = json!({ "map": { "matchid": 7 }, "hero": { "id": -1, "name": "" }, "auth": { "token": "t" } });
        let r = parse(unpicked.to_string().as_bytes(), "t").unwrap();
        assert_eq!((r.hero.as_deref(), r.hero_id, r.match_id.as_deref()), (None, Some(-1), Some("7")));
        let odd = json!({ "hero": { "name": "npc_dota_hero_" }, "auth": { "token": "t" } });
        assert_eq!(parse(odd.to_string().as_bytes(), "t").unwrap().hero, None);
    }

    #[test]
    fn a_pick_dota_gives_only_the_number_of_is_the_hero_looked_up_and_the_log_says_what_dota_said() {
        // hero selection as Dota really reports it: the number at the pick, the name at strategy time
        let post = json!({
            "map": { "matchid": "7", "game_state": "DOTA_GAMERULES_STATE_HERO_SELECTION" },
            "hero": { "id": 48, "name": "" },
            "auth": { "token": "t" }
        });
        let mut r = parse(post.to_string().as_bytes(), "t").unwrap();
        assert_eq!((r.unnamed(), r.short_hero()), (Some(48), None));
        r.looked_up = Some("luna".into());
        assert_eq!(r.short_hero(), Some("luna"));
        assert!(r.log_line().contains("hero=- heroId=48"), "{}", r.log_line());
        // a name Dota gives is the one that counts, and nobody is looked up for it or before a pick
        let named = Report { hero: Some("npc_dota_hero_axe".into()), ..r };
        assert_eq!((named.unnamed(), named.short_hero()), (None, Some("axe")));
        for nobody in [None, Some(0), Some(-1)] {
            assert_eq!(Report { hero_id: nobody, ..Default::default() }.unnamed(), None);
        }
    }

    #[test]
    fn the_heartbeat_is_the_same_match_whatever_sections_it_carries() {
        let a = Report { phase: Some("X".into()), hero: Some("npc_dota_hero_axe".into()), ..Default::default() };
        assert!(a.same_as(&a.clone()));
        assert!(a.same_as(&Report { sections: vec!["previously".into()], ..a.clone() }));
        assert!(!a.same_as(&Report { hero_id: Some(2), ..a.clone() }));
    }

    #[test]
    fn the_games_odd_names_are_the_builders_ids_and_read_as_people_know_them() {
        for (npc, id, name) in [
            ("npc_dota_hero_zuus", "zuus", "Zeus"),
            ("npc_dota_hero_furion", "furion", "Nature's Prophet"),
            ("npc_dota_hero_wisp", "wisp", "Io"),
            ("npc_dota_hero_obsidian_destroyer", "obsidian_destroyer", "Outworld Destroyer"),
            ("npc_dota_hero_skeleton_king", "skeleton_king", "Wraith King"),
            ("npc_dota_hero_luna", "luna", "Luna"),
        ] {
            assert_eq!(short_id(npc), Some(id));
            assert_eq!(crate::hero_names::display_name(id), name);
            // the builder's slot key for the same hero (item_builder_slots.rs item_slot_id)
            assert_eq!(crate::item_builder_slots::item_slot_id(&[id.to_string()], "head"), format!("item:{id}:head"));
        }
    }

    #[test]
    fn a_post_is_answered_and_its_body_kept() {
        let listener = TcpListener::bind((HOST, 0)).unwrap();
        let addr = listener.local_addr().unwrap();
        let client = std::thread::spawn(move || {
            let mut s = TcpStream::connect(addr).unwrap();
            let body = r#"{"auth":{"token":"t"}}"#;
            write!(
                s,
                "POST / HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
            let mut answer = String::new();
            s.read_to_string(&mut answer).unwrap();
            answer
        });
        let (mut sock, _) = listener.accept().unwrap();
        assert_eq!(take_post(&mut sock).as_deref(), Some(&br#"{"auth":{"token":"t"}}"#[..]));
        drop(sock);
        assert!(client.join().unwrap().starts_with("HTTP/1.1 200 OK"));
    }
}
