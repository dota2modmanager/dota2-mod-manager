//! Shuffle over a whole owner: what a roll puts on, when it may roll at all, what turns it off, and
//! what goes back when a build is cancelled or fails. The game is a table of a few lines, and its
//! builds are the app's own, held open through `build_turn` where a test has something to do while
//! the bar is up.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use super::*;
use crate::owner::channel_args::check_args;
use crate::owner::{Options, Shell};

const WEATHER: &str = "slot:weather";
const COURIER: &str = "slot:courier";
const AXE: &str = "item:axe:";
const HERO: &str = "hero:item:axe:";

/// What the window was told, and how many times it was told of a build's start or end.
#[derive(Default)]
struct Told(Mutex<Vec<String>>, AtomicUsize);
impl Shell for Told {
    fn event(&self, channel: &str, args: Vec<Value>) {
        if channel == "shuffle:changed" {
            let what = args.first().and_then(Value::as_str).unwrap_or("looks");
            self.0.lock().unwrap().push(what.to_string());
            if what == "refusal" {
                self.1.fetch_add(1, Ordering::SeqCst);
            }
        }
    }
    fn request(&self, _: &str, _: Vec<Value>) -> Result<Value, String> {
        Ok(Value::Null)
    }
}

struct Stand {
    o: Arc<Owner>,
    told: Arc<Told>,
    running: Arc<AtomicBool>,
    game: PathBuf,
    root: PathBuf,
}

impl Drop for Stand {
    fn drop(&mut self) {
        self.o.settled();
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn item(id: &str, name: &str, slot: &str, base: bool) -> String {
    let base = if base { "\t\t\t\"baseitem\"\t\t\"1\"\n" } else { "" };
    format!(
        "\t\t\"{id}\"\n\t\t{{\n\t\t\t\"name\"\t\t\"{name}\"\n\t\t\t\"prefab\"\t\t\"{slot}\"\n\t\t\t\"item_slot\"\t\t\"{slot}\"\n{base}\t\t\t\"visuals\"\n\t\t\t{{\n\t\t\t\t\"asset_modifier\"\t\t\"1\"\n\t\t\t}}\n\t\t}}\n"
    )
}

/// A hero's own item of the slot, or one to wear instead.
fn wearable(id: &str, hero: &str, slot: &str, stock: bool) -> String {
    let prefab = if stock { "default_item" } else { "wearable" };
    format!(
        "\t\t\"{id}\"\n\t\t{{\n\t\t\t\"name\"\t\t\"{hero} {slot} {id}\"\n\t\t\t\"prefab\"\t\t\"{prefab}\"\n\t\t\t\"item_slot\"\t\t\"{slot}\"\n\t\t\t\"model_player\"\t\t\"models/{hero}/{id}.vmdl\"\n\t\t\t\"used_by_heroes\"\n\t\t\t{{\n\t\t\t\t\"npc_dota_hero_{hero}\"\t\t\"1\"\n\t\t\t}}\n\t\t}}\n"
    )
}

fn table() -> Vec<u8> {
    let items: String = [
        item("1", "Default Courier", "courier", true),
        item("2", "Default Weather", "weather", true),
        item("10", "Donkey", "courier", false),
        item("11", "Baby Roshan", "courier", false),
        item("12", "Golem", "courier", false),
        item("20", "Snow", "weather", false),
        item("21", "Rain", "weather", false),
        item("22", "Ash", "weather", false),
        wearable("3", "axe", "head", true),
        wearable("4", "axe", "weapon", true),
        wearable("5", "luna", "head", true),
        wearable("101", "axe", "head", false),
        wearable("102", "axe", "weapon", false),
        wearable("201", "axe", "head", false),
        wearable("202", "axe", "weapon", false),
        wearable("301", "axe", "head", false),
        wearable("401", "luna", "head", false),
        wearable("501", "luna", "head", false),
    ]
    .concat();
    // a table of fewer than a thousand items is not taken for the game's
    let rest: String = (5000..6000)
        .map(|id| {
            format!("\t\t\"{id}\"\n\t\t{{\n\t\t\t\"name\"\t\t\"Filler {id}\"\n\t\t\t\"prefab\"\t\t\"misc\"\n\t\t}}\n")
        })
        .collect();
    format!("\"items_game\"\n{{\n\t\"items\"\n\t{{\n{items}{rest}\t}}\n}}\n").into_bytes()
}

fn look(id: &str, hero: &str, pieces: &[(&str, &str)]) -> Value {
    let picks: Vec<Value> = pieces
        .iter()
        .map(|(slot, item)| json!({ "slot": format!("{hero}{slot}"), "itemId": item, "name": item }))
        .collect();
    json!({ "id": id, "hero": hero, "name": id, "at": 0, "picks": picks })
}

fn looks() -> Value {
    json!([
        look("red", AXE, &[("head", "101"), ("weapon", "102")]),
        look("blue", AXE, &[("head", "201"), ("weapon", "202")]),
        look("gold", AXE, &[("head", "301")]),
        look("night", "item:luna:", &[("head", "401")]),
        look("day", "item:luna:", &[("head", "501")]),
    ])
}

fn stand_with(more: Value) -> Stand {
    let root = std::env::temp_dir().join(format!("mm-owner-shuffle-{}", uuid::Uuid::new_v4().simple()));
    let (ud, game) = (root.join("ud"), root.join("game"));
    let dota = game.join("dota");
    std::fs::create_dir_all(&dota).unwrap();
    // the mods' folder, which the master switch marks
    std::fs::create_dir_all(game.join("dota_russian")).unwrap();
    std::fs::create_dir_all(&ud).unwrap();
    std::fs::write(
        dota.join("gameinfo.gi"),
        "\"GameInfo\"\n{\n\tFileSystem\n\t{\n\t\tSearchPaths\n\t\t{\n\t\t\tGame\t\tdota\n\t\t\tMod\t\tdota\n\t\t}\n\t}\n}\n",
    )
    .unwrap();
    std::fs::write(
        dota.join("gameinfo_branchspecific.gi"),
        "\"GameInfo\"\r\n{\r\n\tFileSystem\r\n\t{\r\n\t\tSteamAppId\t\t570\r\n\t}\r\n}\r\n",
    )
    .unwrap();
    let text: crate::vpk::Bytes = table().into();
    let pak = crate::vpk::build(&[crate::vpk::entry_at(crate::schema::SCHEMA_REL, text)]);
    std::fs::write(dota.join("pak01_dir.vpk"), pak).unwrap();
    let mut settings = json!({
        "dotaGamePath": game.to_string_lossy(), "schemaPatch": true, "itemLooks": looks(), "uiLang": "en",
        "gameStamp": crate::patch_watch::game_stamp(Some(&game)),
    });
    settings.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    std::fs::write(ud.join("settings.json"), settings.to_string()).unwrap();
    let (told, running) = (Arc::new(Told::default()), Arc::new(AtomicBool::new(false)));
    let runs = running.clone();
    let o = Owner::start(
        Options {
            user_data: ud.clone(),
            app_version: "9.9.9".into(),
            app_root: ud.clone(),
            downloads: ud,
            uninstall: false,
            system_languages: None,
            find_game: Box::new(|| None),
            dota_running: Box::new(move || runs.load(Ordering::SeqCst)),
            now: crate::net_fetch::now_ms,
        },
        told.clone(),
    );
    let s = Stand { o, told, running, game, root };
    s.quiet();
    s
}

fn stand() -> Stand {
    stand_with(json!({}))
}

fn call(o: &Owner, channel: &str, args: &[Value]) -> Value {
    assert_eq!(check_args(channel, args), None, "{channel} {args:?}");
    o.invoke(channel, args).unwrap().unwrap()
}

/// How a build ends that a test held open.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Ends {
    Written,
    Cancelled,
    Failed,
}

impl Stand {
    fn call(&self, channel: &str, args: &[Value]) -> Value {
        call(&self.o, channel, args)
    }
    fn told(&self) -> Vec<String> {
        std::mem::take(&mut *self.told.0.lock().unwrap())
    }
    /// a look picked by hand, with no build asked for yet
    fn pick(&self, slot: &str, item: &str) {
        let mut c = self.o.core();
        crate::schema_cosmetics::pick_cosmetic(&mut c.library, slot, item, Some(item), None, "").unwrap();
    }
    /// a saved look put on by hand
    fn wear(&self, id: &str) {
        let look = looks().as_array().unwrap().iter().find(|l| l["id"] == id).unwrap().clone();
        let mut c = self.o.core();
        crate::schema_cosmetics::wear_look(&mut c.library, look["hero"].as_str().unwrap(), &look["picks"], || {
            Ok(vec![])
        })
        .unwrap();
    }
    fn on(&self, slot: &str) -> String {
        worn_by(self.o.core().library.list(), &format!("slot:{slot}"))
    }
    fn worn(&self, hero: &str) -> String {
        let c = self.o.core();
        let mut on: Vec<String> = c
            .library
            .list()
            .iter()
            .filter(|r| r["enabled"] != json!(false))
            .filter_map(|r| Some(format!("{}:{}", r["slot"].as_str()?.strip_prefix(hero)?, r["itemId"].as_str()?)))
            .collect();
        on.sort();
        on.join(" ")
    }
    fn rows(&self, slot: &str) -> Vec<Value> {
        self.o.core().library.list().iter().filter(|r| r["slot"] == slot).cloned().collect()
    }
    fn library(&self) -> Vec<Value> {
        self.o.core().library.list().to_vec()
    }
    fn member(&self, group: &str, ids: Value, member: bool) -> Value {
        self.call("shuffle:member", &[json!(group), ids, json!(member)])
    }
    fn switch(&self, group: &str, on: bool) {
        self.call("shuffle:setSwitch", &[json!(group), json!(on)]);
    }
    /// a list with its shuffle on, over what is equipped
    fn list(&self, group: &str, ids: &[&str]) {
        self.member(group, json!(ids), true);
        self.switch(group, true);
    }
    fn groups(&self) -> Value {
        self.call("shuffle:state", &[])["groups"].clone()
    }
    fn group(&self, group: &str) -> Value {
        self.groups().get(group).cloned().unwrap_or(Value::Null)
    }
    /// Dota runs, and then closes by itself
    fn session(&self) -> bool {
        opened(&self.o);
        closed(&self.o, true, false)
    }
    fn logged(&self, what: &str) -> bool {
        self.o.take_log().iter().any(|l| l.contains(what))
    }
    fn builds(&self) -> u64 {
        self.o.next_build() - 1
    }
    /// What is equipped now is what the game has.
    fn written(&self) {
        let out = self.call("schema:refresh", &[]);
        assert!(out["ok"] == json!(true) && out.get("error").is_none(), "{out}");
        self.quiet();
    }
    /// No build runs, and the window has heard of the last one's end, which is told just after
    /// whoever waited for it goes on. Each start has its end, so an odd count is one still to come.
    fn quiet(&self) {
        self.o.settled();
        for _ in 0..500 {
            if self.told.1.load(Ordering::SeqCst).is_multiple_of(2) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        self.told();
    }
    /// `action` with its build held open; `during` happens while the bar is up; then its end.
    fn ending(
        &self,
        how: Ends,
        action: impl FnOnce(&Owner) -> Value + Send + 'static,
        during: impl FnOnce(&Stand),
    ) -> Value {
        // a file where the folder of the app's table goes: the build cannot write it
        let folder = self.game.join(crate::patcher::FOLDER);
        let aside = self.game.join("table-aside");
        let held = self.o.build_turn.lock().unwrap();
        let o = self.o.clone();
        let running = std::thread::spawn(move || action(&o));
        // a loaded CI machine took more than ten seconds to get here
        let until = std::time::Instant::now() + std::time::Duration::from_secs(60);
        while !self.o.building() {
            assert!(std::time::Instant::now() < until, "no build was asked for");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        // the window asks for the lists while a build runs
        self.groups();
        during(self);
        self.groups();
        match how {
            Ends::Cancelled => {
                let r = self.call("schema:cancel", &[]);
                assert_eq!(r["ok"], json!(true), "there was a build to cancel: {r}");
            }
            Ends::Failed => {
                if folder.exists() {
                    std::fs::rename(&folder, &aside).unwrap();
                }
                std::fs::write(&folder, b"").unwrap();
            }
            Ends::Written => {}
        }
        drop(held);
        let out = running.join().unwrap();
        self.o.settled();
        if how == Ends::Failed {
            std::fs::remove_file(&folder).unwrap();
            if aside.exists() {
                std::fs::rename(&aside, &folder).unwrap();
            }
        }
        out
    }
}

fn reshuffle_now(o: &Owner) -> Value {
    call(o, "shuffle:roll", &[])
}

fn shuffle_all(group: &'static str, ids: Value) -> impl FnOnce(&Owner) -> Value + Send + 'static {
    move |o| call(o, "shuffle:setSwitch", &[json!(group), json!(true), ids])
}

fn equip(slot: &'static str, item: &'static str) -> impl FnOnce(&Owner) -> Value + Send + 'static {
    move |o| call(o, "cosmetics:pick", &[json!(slot), json!(item), json!(item)])
}

/// Dota runs and closes, and the close's build as match mode asks for it.
fn close(o: &Owner) -> Value {
    crate::owner_match::on_running(o, true);
    crate::owner_match::on_running(o, false);
    o.settled();
    Value::Null
}

/// Snow (20) on, and in a list with Rain (21) that is shuffling.
fn snow_shuffling() -> Stand {
    let s = stand();
    s.pick("weather", "20");
    s.list(WEATHER, &["20", "21"]);
    s.written();
    s
}

fn listed(ids: &[&str], on: bool) -> Value {
    json!({ "ids": ids, "on": on })
}

// ---------- a roll ----------

#[test]
fn a_close_puts_another_look_from_the_list_on_and_keeps_one_row() {
    let s = stand();
    s.pick("courier", "10");
    s.list(COURIER, &["10", "11", "12"]);
    let before = s.builds();
    s.told();
    let mut worn = "10".to_string();
    for _ in 0..20 {
        assert!(s.session());
        let next = s.on("courier");
        assert!(next != worn && ["10", "11", "12"].contains(&next.as_str()), "{worn} -> {next}");
        worn = next;
    }
    assert_eq!(s.rows("courier").len(), 1, "one row in My mods after twenty rolls");
    assert_eq!(s.builds(), before, "the close's build is match mode's");
    assert_eq!(s.told(), vec!["looks"; 20], "and the window is told each time");
}

#[test]
fn a_row_switched_off_for_the_look_a_roll_lands_on_is_not_there_twice() {
    let s = stand();
    s.pick("courier", "11");
    s.pick("courier", "10");
    s.list(COURIER, &["10", "11"]);
    assert!(s.session());
    let rows = s.rows("courier");
    assert_eq!(rows.len(), 1);
    assert_eq!((&rows[0]["itemId"], &rows[0]["name"]), (&json!("11"), &json!("Baby Roshan")));
}

#[test]
fn a_category_with_nothing_on_gets_its_first_look_at_the_next_close() {
    let s = stand();
    s.list(WEATHER, &["20", "21"]);
    assert!(s.session());
    assert!(["20", "21"].contains(&s.on("weather").as_str()));
    assert_eq!(s.group(WEATHER)["on"], json!(true), "and it is not taken for a hand pick");
}

#[test]
fn nothing_rolls_until_dota_has_been_seen_open_and_once_for_each_game() {
    let s = stand();
    s.pick("courier", "10");
    s.list(COURIER, &["10", "11"]);
    assert!(!closed(&s.o, true, false) && !closed(&s.o, true, false), "the app says closed at its start");
    assert_eq!(s.on("courier"), "10");
    assert!(s.session());
    assert!(!closed(&s.o, true, false), "once for that game");
    // Restart & play's own close rolls nothing, and ends what was seen open
    opened(&s.o);
    assert!(!closed(&s.o, false, false));
    assert!(!closed(&s.o, true, false));
    assert_eq!(s.on("courier"), "11");
}

#[test]
fn a_close_in_the_middle_of_a_match_rolls_nothing_and_the_next_one_does() {
    let s = stand();
    s.pick("courier", "10");
    s.list(COURIER, &["10", "11"]);
    opened(&s.o);
    assert!(!closed(&s.o, true, true));
    assert_eq!(s.on("courier"), "10");
    assert!(s.logged("shuffle: not rolled: Dota closed in the middle of a match"));
    assert!(s.session());
    assert_eq!(s.on("courier"), "11");
}

#[test]
fn a_shuffle_that_is_off_or_too_short_keeps_its_look() {
    let s = stand();
    s.pick("courier", "10");
    s.pick("weather", "20");
    s.list(COURIER, &["10", "11"]);
    s.switch(COURIER, false);
    s.list(WEATHER, &["20"]);
    assert!(!s.session());
    assert_eq!((s.on("courier"), s.on("weather")), ("10".into(), "20".into()));
    assert!(s.logged("slot:weather skipped, fewer than two"));
}

#[test]
fn looks_the_game_no_longer_has_are_dropped_and_a_category_it_lists_nothing_for_is_not_emptied() {
    let s = stand();
    s.pick("courier", "10");
    s.list(COURIER, &["10", "11", "999"]);
    s.list("slot:terrain", &["30", "31"]);
    assert!(s.session());
    assert_eq!(s.group(COURIER)["ids"], json!(["10", "11"]));
    assert_eq!(s.group("slot:terrain"), listed(&["30", "31"], true));
}

#[test]
fn a_table_that_cannot_be_read_leaves_the_look_and_the_list_and_says_so() {
    let s = stand();
    s.pick("courier", "10");
    s.list(COURIER, &["10", "11"]);
    // another folder, with no game in it
    s.o.core().settings.set("dotaGamePath", json!(s.root.to_string_lossy())).unwrap();
    assert!(!s.session());
    assert_eq!(s.on("courier"), "10");
    assert_eq!(s.group(COURIER), listed(&["10", "11"], true));
    assert!(s.logged("slot:courier was not rolled:"));
}

#[test]
fn a_look_put_on_or_taken_off_by_hand_turns_the_shuffle_off_and_keeps_the_list() {
    let s = stand();
    s.pick("courier", "10");
    s.list(COURIER, &["10", "11"]);
    // even if Dota closes before the window has looked
    s.pick("courier", "12");
    assert!(!s.session());
    assert_eq!(s.on("courier"), "12");
    assert_eq!(s.group(COURIER), listed(&["10", "11"], false));
    s.pick("courier", "10");
    assert_eq!(s.group(COURIER)["on"], json!(false), "the old look back does not switch it on again");
    // switched on again, it starts from whatever is on now
    s.pick("courier", "11");
    s.switch(COURIER, true);
    assert!(s.session());
    assert_eq!(s.on("courier"), "10");
    let live = s.rows("courier").into_iter().find(|r| r["enabled"] != json!(false)).unwrap();
    s.o.core().library.remove_record(&live["id"], None).unwrap();
    assert!(!s.session());
    assert_eq!((s.on("courier"), s.group(COURIER)["on"].clone()), (String::new(), json!(false)));
}

#[test]
fn a_close_rolls_nothing_with_the_mods_off_the_looks_blocked_or_no_game_folder() {
    let s = stand();
    s.pick("courier", "10");
    s.list(COURIER, &["10", "11"]);
    s.running.store(true, Ordering::SeqCst);
    assert!(!s.session());
    s.running.store(false, Ordering::SeqCst);
    assert!(s.logged("shuffle: not rolled:"));
    s.o.core().installer.set_master_enabled(false).unwrap();
    assert!(!s.session());
    assert!(s.logged("shuffle: not rolled: the mods are off"));
    s.o.core().installer.set_master_enabled(true).unwrap();
    s.o.core().settings.set("dotaGamePath", Value::Null).unwrap();
    assert!(!s.session());
    assert!(s.logged("shuffle: not rolled: no game path"));
    assert_eq!(s.on("courier"), "10");
}

#[test]
fn looks_from_the_game_wait_for_the_item_table_and_a_heros_items_do_not() {
    let s = stand_with(json!({ "schemaPatch": false }));
    s.pick("weather", "20");
    s.pick("courier", "10");
    s.wear("red");
    s.list(WEATHER, &["20", "21"]);
    s.list(COURIER, &["10", "11"]);
    s.list(HERO, &["red", "blue"]);
    assert!(s.session());
    assert!(s.logged("slot:weather skipped, the item table is off"));
    assert_eq!((s.on("weather"), s.worn(AXE)), ("20".into(), "head:201 weapon:202".into()));
    assert_eq!(s.on("courier"), "11", "a courier goes in as files");
}

/// Report K38SRV: the line of the picks was off in My mods, and items put on a hero after that never
/// reached the game.
#[test]
fn an_item_put_on_a_hero_switches_the_picks_pak_back_on() {
    let s = stand_with(json!({ "schemaPatch": false }));
    let pak = |s: &Stand| s.library().into_iter().find(|r| r["generated"]["itemFiles"] == true).expect("the pak");
    let state = |s: &Stand| {
        let rec = pak(s);
        let file = s.game.join("dota_russian").join(rec["files"][0]["relPath"].as_str().unwrap());
        (rec["enabled"] != json!(false), file.is_file())
    };
    let head = |item: &str| [json!("item:axe:head"), json!(item), json!(item)];
    assert_eq!(s.call("cosmetics:pick", &head("101"))["ok"], true);
    assert_eq!(state(&s), (true, true));
    let off = |s: &Stand| {
        assert_eq!(s.call("mods:setEnabled", &[pak(s)["id"].clone(), json!(false)])["ok"], true);
        s.quiet();
    };
    off(&s);
    // a build by itself leaves the switch as the player set it
    let _ = s.o.refresh_schema_in_background().recv();
    assert_eq!(state(&s), (false, false));
    assert_eq!(s.call("cosmetics:pick", &head("201"))["ok"], true);
    assert_eq!(state(&s), (true, true));
    // the hero window's way
    off(&s);
    let picks = json!([{ "slot": "item:axe:weapon", "itemId": "102", "name": "102" }]);
    assert_eq!(s.call("cosmetics:pickMany", &[json!(AXE), picks])["applied"], 1);
    assert_eq!(state(&s), (true, true));
    // taking an item off is no reason to switch anything on
    s.pick("item:luna:head", "401");
    off(&s);
    assert_eq!(s.call("cosmetics:pickMany", &[json!(AXE), json!([])])["applied"], 0);
    assert_eq!(state(&s), (false, false));
}

// ---------- ReShuffle ----------

#[test]
fn reshuffle_rolls_everything_that_shuffles_in_one_build_and_answers_with_the_lists() {
    let s = stand();
    s.pick("courier", "10");
    s.pick("weather", "20");
    s.list(COURIER, &["10", "11"]);
    s.list(WEATHER, &["20", "21"]);
    let before = s.builds();
    s.quiet();
    let r = s.call("shuffle:roll", &[]);
    let lists = json!({ COURIER: listed(&["10", "11"], true), WEATHER: listed(&["20", "21"], true) });
    assert_eq!(r, json!({ "ok": true, "rolled": 2, "groups": lists, "refusal": null, "onClose": true }));
    assert_eq!((s.on("courier"), s.on("weather")), ("11".into(), "21".into()));
    assert_eq!(s.builds(), before + 1);
    // the looks, the build starting, and its end
    wait_told(&s, &["looks", "refusal", "refusal"]);
    // one category's own button
    let r = s.call("shuffle:roll", &[json!(WEATHER)]);
    assert_eq!(r["rolled"], json!(1), "{r}");
    assert_eq!((s.on("courier"), s.on("weather")), ("11".into(), "20".into()));
    // nothing to roll is no build
    let before = s.builds();
    assert_eq!(s.call("shuffle:roll", &[json!("slot:terrain")])["rolled"], json!(0));
    assert!(s.call("shuffle:roll", &[json!("nonsense")])["error"].is_string());
    assert_eq!(s.builds(), before);
}

#[test]
fn reshuffle_refuses_while_dota_is_open_the_mods_are_off_no_game_is_set_or_a_build_runs() {
    let s = stand();
    s.pick("courier", "10");
    s.list(COURIER, &["10", "11"]);
    let refused = |s: &Stand| {
        let before = s.builds();
        let why = s.call("shuffle:state", &[])["refusal"].clone();
        assert!(why.as_str().is_some_and(|w| !w.is_empty()), "{why}");
        let r = s.call("shuffle:roll", &[]);
        assert_eq!((&r["error"], &r["refusal"]), (&why, &why));
        assert_eq!(r["groups"][COURIER], listed(&["10", "11"], true));
        assert_eq!((s.on("courier"), s.builds()), ("10".into(), before));
        why
    };
    s.running.store(true, Ordering::SeqCst);
    refused(&s);
    s.running.store(false, Ordering::SeqCst);
    s.o.core().installer.set_master_enabled(false).unwrap();
    refused(&s);
    s.o.core().installer.set_master_enabled(true).unwrap();
    let game = s.o.core().settings.get("dotaGamePath").cloned().unwrap();
    s.o.core().settings.set("dotaGamePath", Value::Null).unwrap();
    refused(&s);
    s.o.core().settings.set("dotaGamePath", game).unwrap();
    s.ending(Ends::Written, equip("weather", "20"), |s| {
        refused(s);
    });
    assert_eq!(s.call("shuffle:state", &[])["refusal"], Value::Null);
}

#[test]
fn what_refuses_reshuffle_is_said_in_every_language() {
    use crate::i18n::{t_in, Lang};
    for ru in ["Подожди, пока соберутся предметы", "Моды выключены", "Путь к Dota 2 не задан", "Образ не найден"]
    {
        let (en, zh) = (t_in(Lang::En, ru, &[]), t_in(Lang::ZhCn, ru, &[]));
        assert!(en != ru && zh != ru && zh != en, "{ru}: {en} / {zh}");
    }
}

#[test]
fn the_window_is_told_when_a_build_starts_and_ends_whoever_asked_for_it() {
    let s = stand();
    s.ending(Ends::Written, equip("weather", "20"), |s| {
        // it started
        wait_told(s, &["refusal"]);
        drop(s.o.refresh_schema_in_background());
        assert_eq!(s.told(), Vec::<String>::new(), "a second build behind the first is the same wait");
    });
    s.o.settled();
    wait_told(&s, &["refusal"]);
    s.ending(Ends::Cancelled, equip("weather", "21"), |_| {});
    wait_told(&s, &["refusal", "refusal"]);
}

/// The events told, once they are all in: a build's last one comes just after it is settled.
fn wait_told(s: &Stand, want: &[&str]) {
    let mut got = Vec::new();
    for _ in 0..500 {
        got.extend(s.told());
        if got.len() >= want.len() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(got, want);
}

// ---------- the lists ----------

#[test]
fn only_a_category_or_a_hero_can_have_a_list() {
    let s = stand();
    for g in
        ["slot:items", "slot:item:axe:head", "courier", "slot:", "other:x", "hero:axe", "hero:item:axe:head", "hero:"]
    {
        assert!(s.member(g, json!("10"), true)["error"].is_string(), "{g}");
        assert!(s.call("shuffle:setSwitch", &[json!(g), json!(true)])["error"].is_string(), "{g}");
        assert!(s.call("shuffle:setSwitch", &[json!(g), json!(true), json!(["10"])])["error"].is_string(), "{g}");
    }
    assert_eq!(s.groups(), json!({}));
}

#[test]
fn what_a_5x_version_kept_is_read_and_a_file_edited_into_nonsense_is_no_lists() {
    let s = stand_with(json!({ "shuffle": {
        "slot:courier": { "ids": ["10", "11"], "on": true, "last": "" },
        "hero:item:axe:": { "ids": ["red", "gone", "blue"], "on": false },
        "slot:weather": { "ids": "all" }, "slot:hud": null, "junk": { "ids": ["1"], "on": true },
    } }));
    assert_eq!(s.groups(), json!({ COURIER: listed(&["10", "11"], true), HERO: listed(&["red", "blue"], false) }));
    assert!(s.session());
    let kept = s.o.core().settings.get("shuffle").cloned().unwrap();
    assert_eq!(
        kept[COURIER],
        json!({ "ids": ["10", "11"], "on": true, "last": s.on("courier") }),
        "and written the same"
    );
}

#[test]
fn the_calls_the_window_makes_fit_and_others_do_not() {
    for (channel, args) in [
        ("shuffle:member", vec![json!(COURIER), json!("10"), json!("yes")]),
        ("shuffle:member", vec![json!(COURIER), json!(["10", 11]), json!(true)]),
        ("shuffle:member", vec![json!(COURIER), json!("10")]),
        ("shuffle:setSwitch", vec![json!(COURIER)]),
        ("shuffle:setSwitch", vec![json!(COURIER), json!(true), json!("10")]),
        ("shuffle:roll", vec![json!("")]),
        ("shuffle:state", vec![json!(true)]),
        ("shuffle:setOnClose", vec![json!("off")]),
    ] {
        assert!(check_args(channel, &args).is_some(), "{channel} {args:?}");
    }
}

#[test]
fn the_first_look_flagged_brings_the_equipped_one_and_starts_and_no_later_one_does() {
    let s = stand();
    s.pick("courier", "10");
    let r = s.member(COURIER, json!("11"), true);
    assert_eq!((&r["ok"], &r["groups"][COURIER]), (&json!(true), &listed(&["11", "10"], true)));
    s.member(COURIER, json!("10"), false);
    assert_eq!(s.group(COURIER), listed(&["11"], false), "one look is nothing to shuffle");
    s.member(COURIER, json!("12"), true);
    assert_eq!(s.group(COURIER), listed(&["11", "12"], true), "one the player took out stays out");
}

#[test]
fn a_list_too_short_takes_looks_one_by_one_and_starts_at_two() {
    // the equipped look by itself
    let s = stand();
    s.pick("courier", "10");
    s.member(COURIER, json!("10"), true);
    assert_eq!(s.group(COURIER), listed(&["10"], false));
    s.member(COURIER, json!("11"), true);
    assert_eq!(s.group(COURIER), listed(&["10", "11"], true));
    // nothing equipped
    s.member(WEATHER, json!("21"), true);
    assert_eq!(s.group(WEATHER), listed(&["21"], false));
    // a look equipped after the first was flagged stays out of the list
    s.pick("weather", "20");
    s.member(WEATHER, json!("22"), true);
    assert_eq!(s.group(WEATHER), listed(&["21", "22"], true));
}

#[test]
fn a_shuffle_switched_off_starts_again_with_the_next_look_flagged() {
    let s = stand();
    s.pick("courier", "10");
    s.list(COURIER, &["10", "11"]);
    s.switch(COURIER, false);
    assert_eq!(s.group(COURIER)["on"], json!(false));
    s.member(COURIER, json!("12"), true);
    assert_eq!(s.group(COURIER), listed(&["10", "11", "12"], true));
    // cut down to one it goes off, and starts again at two
    s.member(COURIER, json!(["11", "12"]), false);
    assert_eq!(s.group(COURIER), listed(&["10"], false));
    s.member(COURIER, json!("11"), true);
    assert_eq!(s.group(COURIER), listed(&["10", "11"], true));
}

#[test]
fn a_list_given_whole_is_kept_as_given_and_starts_nothing() {
    let s = stand();
    s.pick("courier", "10");
    s.member(COURIER, json!(["11"]), true);
    assert_eq!(s.group(COURIER), listed(&["11"], false));
    s.member(COURIER, json!("11"), false);
    assert_eq!(s.group(COURIER), Value::Null, "a look unflagged brings nothing in with it");
    s.member(COURIER, json!(["11"]), true);
    s.member(COURIER, json!(["10", "11", "12"]), true);
    assert_eq!(s.group(COURIER), listed(&["11", "10", "12"], false), "none is there twice");
    s.switch(COURIER, true);
    s.member(COURIER, json!(["10", "11", "12"]), false);
    assert_eq!(s.group(COURIER), Value::Null, "Clear shuffle");
    s.member(COURIER, json!(["10", "11"]), true);
    assert_eq!(s.group(COURIER), listed(&["10", "11"], false), "and it does not switch back on by itself");
    assert!(!s.session());
}

#[test]
fn a_flag_starts_no_shuffle_of_looks_from_the_game_while_the_item_table_is_off() {
    let s = stand_with(json!({ "schemaPatch": false }));
    s.pick("weather", "20");
    s.member(WEATHER, json!("21"), true);
    assert_eq!(s.group(WEATHER), listed(&["21"], false));
}

// ---------- a hero's saved looks ----------

#[test]
fn a_hero_wears_another_saved_look_whole_at_each_close() {
    let s = stand();
    s.wear("red");
    s.list(HERO, &["red", "blue", "gold"]);
    let mut worn = s.worn(AXE);
    for _ in 0..12 {
        assert!(s.session());
        let next = s.worn(AXE);
        assert_ne!(next, worn);
        // a look with fewer pieces takes the rest off
        assert!(["head:101 weapon:102", "head:201 weapon:202", "head:301"].contains(&next.as_str()), "{next}");
        worn = next;
    }
}

#[test]
fn a_bare_hero_gets_a_look_and_one_stripped_or_dressed_by_hand_is_left_alone() {
    let s = stand();
    s.member(HERO, json!("red"), true);
    s.member(HERO, json!("blue"), true);
    assert_eq!(s.group(HERO), listed(&["red", "blue"], true));
    assert!(s.session());
    assert!(["head:101 weapon:102", "head:201 weapon:202"].contains(&s.worn(AXE).as_str()));
    s.wear("gold");
    assert!(!s.session());
    assert_eq!((s.worn(AXE), s.group(HERO)), ("head:301".into(), listed(&["red", "blue"], false)));
    s.switch(HERO, true);
    for r in s.library() {
        s.o.core().library.remove_record(&r["id"], None).unwrap();
    }
    assert!(!s.session());
    assert_eq!((s.worn(AXE), s.group(HERO)["on"].clone()), (String::new(), json!(false)));
}

#[test]
fn a_saved_look_flagged_brings_in_the_one_the_hero_wears_if_it_was_saved() {
    let s = stand();
    s.wear("gold");
    s.member(HERO, json!("blue"), true);
    assert_eq!(s.group(HERO), listed(&["blue", "gold"], true));
    s.member(HERO, json!(["blue", "gold"]), false);
    // an outfit nobody saved is no look to bring
    s.pick("item:axe:belt", "999");
    s.member(HERO, json!("blue"), true);
    assert_eq!(s.group(HERO), listed(&["blue"], false));
    s.member(HERO, json!("gold"), true);
    assert_eq!(s.group(HERO), listed(&["blue", "gold"], true));
}

#[test]
fn a_saved_look_deleted_drops_out_of_the_list_and_one_left_is_nothing_to_shuffle() {
    let s = stand();
    s.wear("red");
    s.list(HERO, &["red", "blue"]);
    let left: Vec<Value> = looks().as_array().unwrap().iter().filter(|l| l["id"] != "blue").cloned().collect();
    s.o.core().settings.set("itemLooks", json!(left)).unwrap();
    assert_eq!(s.group(HERO)["ids"], json!(["red"]));
    assert!(!s.session());
    assert_eq!(s.worn(AXE), "head:101 weapon:102");
}

#[test]
fn each_hero_rolls_from_their_own_list() {
    let s = stand();
    s.wear("red");
    s.wear("night");
    s.list(HERO, &["red", "blue"]);
    assert_eq!(s.call("shuffle:roll", &[])["rolled"], json!(1));
    assert_eq!((s.worn(AXE), s.worn("item:luna:")), ("head:201 weapon:202".into(), "head:401".into()));
    s.list("hero:item:luna:", &["night", "day"]);
    assert_eq!(s.call("shuffle:roll", &[])["rolled"], json!(2));
    assert_eq!(s.worn("item:luna:"), "head:501");
}

#[test]
fn a_hero_match_mode_has_paused_is_shuffled_and_stays_out_of_the_build_until_it_lets_go() {
    let s = stand_with(json!({ "matchMode": true, "matchHero": "luna" }));
    s.wear("red");
    s.list(HERO, &["red", "blue"]);
    assert_eq!(s.call("shuffle:roll", &[])["rolled"], json!(1));
    assert_eq!(s.worn(AXE), "head:201 weapon:202", "the new look is the one equipped");
    let in_build = || {
        let c = s.o.core();
        let built = crate::match_hold::as_built(c.library.list(), &c.settings);
        built
            .iter()
            .filter(|r| r["enabled"] != json!(false) && r["slot"].as_str().is_some_and(|x| x.starts_with(AXE)))
            .count()
    };
    assert_eq!(in_build(), 0, "none of it is built while Luna is the match hero");
    s.o.core().settings.set("matchHero", Value::Null).unwrap();
    assert_eq!(in_build(), 2);
}

// ---------- Shuffle all ----------

#[test]
fn shuffle_all_puts_a_look_on_what_has_none_and_touches_nothing_else() {
    let s = stand();
    let before = s.builds();
    let r = s.call("shuffle:setSwitch", &[json!(WEATHER), json!(true), json!(["20", "21"])]);
    assert_eq!((&r["rolled"], &r["groups"][WEATHER]), (&json!(1), &listed(&["20", "21"], true)), "{r}");
    assert!(["20", "21"].contains(&s.on("weather").as_str()));
    assert_eq!(s.builds(), before + 1);
    s.pick("courier", "10");
    s.pick("item:axe:belt", "999");
    for (group, ids) in [(COURIER, json!(["10", "11", "12"])), (HERO, json!(["red", "blue"]))] {
        let r = s.call("shuffle:setSwitch", &[json!(group), json!(true), ids]);
        assert_eq!((&r["rolled"], &r["groups"][group]["on"]), (&json!(0), &json!(true)), "{r}");
    }
    assert_eq!((s.on("courier"), s.worn(AXE), s.builds()), ("10".into(), "belt:999".into(), before + 1));
}

#[test]
fn shuffle_all_where_reshuffle_could_not_run_keeps_the_list_and_the_close_equips_one() {
    let s = stand();
    s.running.store(true, Ordering::SeqCst);
    let before = s.builds();
    let r = s.call("shuffle:setSwitch", &[json!(WEATHER), json!(true), json!(["20", "21"])]);
    assert_eq!((&r["ok"], r.get("error"), &r["rolled"]), (&json!(true), None, &json!(0)));
    assert_eq!((s.on("weather"), s.builds()), (String::new(), before));
    s.running.store(false, Ordering::SeqCst);
    assert!(s.session());
    assert_ne!(s.on("weather"), "");
}

// ---------- a build that is cancelled or fails ----------

const NOT_WRITTEN: [Ends; 2] = [Ends::Cancelled, Ends::Failed];

#[test]
fn a_reshuffle_not_written_puts_the_old_look_back_and_the_shuffle_stays_on() {
    for how in NOT_WRITTEN {
        let s = snow_shuffling();
        let rows = s.library();
        let r = s.ending(how, reshuffle_now, |s| assert_eq!(s.on("weather"), "21"));
        if how == Ends::Cancelled {
            assert_eq!((&r["ok"], &r["rolled"], &r["cancelled"]), (&json!(true), &json!(0), &json!(true)), "{r}");
        } else {
            assert!(r["error"].as_str().is_some_and(|e| !e.is_empty()), "{r}");
        }
        assert_eq!(
            r["groups"][WEATHER],
            listed(&["20", "21"], true),
            "{how:?}: the answer has the lists as they went back"
        );
        assert_eq!(r["refusal"], Value::Null, "{how:?}");
        assert_eq!(s.library(), rows, "{how:?}");
        assert_eq!(s.group(WEATHER), listed(&["20", "21"], true), "{how:?}");
        wait_for_lists(&s);
        // and it still shuffles at the next close
        close(&s.o);
        assert_eq!(s.on("weather"), "21", "{how:?}");
    }
}

#[test]
fn every_group_one_reshuffle_changed_goes_back_together() {
    let s = stand();
    s.pick("weather", "20");
    s.pick("courier", "10");
    s.wear("red");
    s.list(WEATHER, &["20", "21"]);
    s.list(COURIER, &["10", "11"]);
    s.list(HERO, &["red", "blue"]);
    s.written();
    for how in NOT_WRITTEN {
        s.ending(how, reshuffle_now, |s| assert_eq!(s.worn(AXE), "head:201 weapon:202"));
        assert_eq!((s.on("weather"), s.on("courier")), ("20".into(), "10".into()), "{how:?}");
        assert_eq!(s.worn(AXE), "head:101 weapon:102", "{how:?}");
        for g in [WEATHER, COURIER, HERO] {
            assert_eq!(s.group(g)["on"], json!(true), "{how:?} {g}");
        }
    }
}

#[test]
fn a_reshuffle_that_was_written_outlives_a_later_cancel() {
    let s = snow_shuffling();
    assert_eq!(s.call("shuffle:roll", &[])["rolled"], json!(1));
    s.ending(Ends::Cancelled, equip("courier", "10"), |_| {});
    assert_eq!((s.on("weather"), s.on("courier")), ("21".into(), String::new()));
    assert_eq!(s.group(WEATHER), listed(&["20", "21"], true));
}

#[test]
fn a_categorys_own_button_leaves_nothing_behind_when_its_build_fails() {
    let s = snow_shuffling();
    let rows = s.library();
    let r =
        s.ending(Ends::Failed, |o| call(o, "shuffle:roll", &[json!(WEATHER)]), |s| assert_eq!(s.on("weather"), "21"));
    assert!(r["error"].is_string(), "{r}");
    assert_eq!((s.library(), s.group(WEATHER)), (rows, listed(&["20", "21"], true)));
}

#[test]
fn a_shuffle_switched_on_since_the_game_was_last_written_is_still_on_after_a_cancel() {
    let s = stand();
    s.pick("weather", "20");
    s.written();
    s.list(WEATHER, &["20", "21"]);
    s.ending(Ends::Cancelled, reshuffle_now, |_| {});
    assert_eq!((s.on("weather"), s.group(WEATHER)), ("20".into(), listed(&["20", "21"], true)));
    s.ending(Ends::Cancelled, equip("courier", "10"), |_| {});
    assert_eq!((s.on("weather"), s.group(WEATHER)), ("20".into(), listed(&["20", "21"], true)));
}

#[test]
fn shuffle_all_not_written_leaves_the_list_and_the_look_as_they_were() {
    for how in NOT_WRITTEN {
        let s = stand();
        s.written();
        s.ending(how, shuffle_all(WEATHER, json!(["20", "21", "22"])), |s| {
            assert_eq!(s.group(WEATHER), listed(&["20", "21", "22"], true), "it shows while the build runs");
            assert!(s.told().contains(&"lists".to_string()), "and the window is told to read it");
        });
        assert_eq!((s.group(WEATHER), s.library()), (Value::Null, vec![]), "{how:?}: no list at all");
        // over a look already flagged
        s.member(WEATHER, json!("22"), true);
        s.ending(how, shuffle_all(WEATHER, json!(["20", "21", "22"])), |_| {});
        assert_eq!((s.group(WEATHER), s.on("weather")), (listed(&["22"], false), String::new()), "{how:?}");
    }
}

#[test]
fn shuffle_all_on_a_bare_hero_cancelled_leaves_the_hero_bare() {
    let s = stand();
    s.written();
    s.ending(Ends::Cancelled, shuffle_all(HERO, json!(["red", "blue"])), |s| assert_ne!(s.worn(AXE), ""));
    assert_eq!((s.group(HERO), s.worn(AXE)), (Value::Null, String::new()));
}

#[test]
fn the_roll_of_a_close_goes_back_with_its_build() {
    for how in NOT_WRITTEN {
        let s = snow_shuffling();
        s.ending(how, close, |s| assert_eq!(s.on("weather"), "21"));
        assert_eq!(s.on("weather"), "20", "{how:?}");
        assert_eq!(s.group(WEATHER), listed(&["20", "21"], true), "{how:?}");
        wait_for_lists(&s);
    }
}

fn wait_for_lists(s: &Stand) {
    for _ in 0..500 {
        if s.told().contains(&"lists".to_string()) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("the window was not told to read the lists");
}

#[test]
fn a_look_put_on_by_hand_switches_the_shuffle_off_and_a_cancel_switches_it_back_on() {
    let s = snow_shuffling();
    s.ending(Ends::Cancelled, equip("weather", "22"), |s| {
        assert_eq!(s.group(WEATHER)["on"], json!(false), "off while it is on its way");
    });
    assert_eq!((s.on("weather"), s.group(WEATHER)), ("20".into(), listed(&["20", "21"], true)));
    wait_for_lists(&s);
    // a build that fails keeps the look for the next one
    s.ending(Ends::Failed, equip("weather", "22"), |_| {});
    assert_eq!((s.on("weather"), s.group(WEATHER)), ("22".into(), listed(&["20", "21"], false)));
    // and written, it stays through a later cancel
    s.written();
    s.ending(Ends::Cancelled, equip("courier", "10"), |_| {});
    assert_eq!((s.on("weather"), s.group(WEATHER)["on"].clone()), ("22".into(), json!(false)));
}

#[test]
fn a_look_put_on_while_a_reshuffle_builds_survives_that_build_failing() {
    // in the category that rolled, where it is the player's now
    let s = snow_shuffling();
    s.ending(Ends::Failed, reshuffle_now, |s| {
        s.pick("weather", "22");
        drop(s.o.refresh_schema_in_background());
    });
    assert_eq!((s.on("weather"), s.group(WEATHER)["on"].clone()), ("22".into(), json!(false)));
    // and elsewhere, where the roll alone goes back
    let s = snow_shuffling();
    s.ending(Ends::Failed, reshuffle_now, |s| {
        s.pick("courier", "10");
        drop(s.o.refresh_schema_in_background());
    });
    assert_eq!((s.on("weather"), s.on("courier")), ("20".into(), "10".into()));
    assert_eq!(s.group(WEATHER)["on"], json!(true));
}

#[test]
fn what_the_player_changes_while_the_bar_is_up_stays_after_a_cancel() {
    let s = snow_shuffling();
    s.ending(Ends::Cancelled, reshuffle_now, |s| {
        s.member(COURIER, json!(["10", "11"]), true);
    });
    assert_eq!(s.group(COURIER), listed(&["10", "11"], false));
    assert_eq!(s.group(WEATHER), listed(&["20", "21"], true));
    s.ending(Ends::Cancelled, reshuffle_now, |s| s.switch(WEATHER, false));
    assert_eq!((s.on("weather"), s.group(WEATHER)), ("20".into(), listed(&["20", "21"], false)));
    // switched on over the look that is going back off
    s.ending(Ends::Cancelled, equip("weather", "22"), |s| s.switch(WEATHER, true));
    assert_eq!((s.on("weather"), s.group(WEATHER)), ("20".into(), listed(&["20", "21"], true)));
}

#[test]
fn a_cancel_with_no_build_or_no_shuffle_writes_no_lists_and_tells_nobody() {
    let s = snow_shuffling();
    assert_eq!(s.call("schema:cancel", &[])["ok"], json!(false));
    assert_eq!((s.on("weather"), s.group(WEATHER)), ("20".into(), listed(&["20", "21"], true)));
    let s = stand();
    s.pick("weather", "20");
    s.written();
    s.ending(Ends::Cancelled, equip("weather", "22"), |_| {});
    assert_eq!((s.on("weather"), s.groups()), ("20".into(), json!({})));
    assert!(s.told().iter().all(|w| w == "refusal"));
}

#[test]
fn two_presses_at_once_are_one_roll() {
    let s = snow_shuffling();
    let before = s.builds();
    let answers: Vec<Value> = (0..4)
        .map(|_| {
            let o = s.o.clone();
            std::thread::spawn(move || reshuffle_now(&o))
        })
        .collect::<Vec<_>>()
        .into_iter()
        .map(|t| t.join().unwrap())
        .collect();
    let rolled = answers.iter().filter(|a| a["rolled"] == json!(1)).count() as u64;
    assert!(rolled >= 1 && answers.iter().all(|a| a["rolled"] == json!(1) || a["error"].is_string()), "{answers:?}");
    assert_eq!(s.builds(), before + rolled, "a build for each roll and none for a refusal");
}

// ---------- a preset ----------

fn saved_preset(s: &Stand, name: &str) -> Value {
    s.call("presets:save", &[json!(name)]);
    let all = s.o.core().library.list_presets().to_vec();
    all.into_iter().find(|p| p["name"] == name).unwrap()
}

/// Rain on and shuffling with Ash, saved; then back to Snow with Rain, and couriers flagged.
fn rainy() -> (Stand, Value) {
    let s = stand();
    s.pick("weather", "21");
    s.list(WEATHER, &["21", "22"]);
    let preset = saved_preset(&s, "Rainy");
    assert_eq!(preset["shuffle"], json!({ WEATHER: listed(&["21", "22"], true) }));
    s.pick("weather", "20");
    s.member(WEATHER, json!(["21", "22"]), false);
    s.list(WEATHER, &["20", "21"]);
    s.member(COURIER, json!(["10", "11"]), true);
    s.written();
    (s, preset)
}

#[test]
fn a_preset_brings_its_lists_once_its_build_has_ended_and_none_when_it_is_cancelled() {
    for how in [Ends::Written, Ends::Cancelled, Ends::Failed] {
        let (s, preset) = rainy();
        let id = preset["id"].clone();
        s.ending(how, move |o| call(o, "presets:apply", &[id]), |_| {});
        if how == Ends::Cancelled {
            let lists = json!({ WEATHER: listed(&["20", "21"], true), COURIER: listed(&["10", "11"], false) });
            assert_eq!((s.on("weather"), s.groups()), ("20".into(), lists));
        } else {
            let lists = json!({ WEATHER: listed(&["21", "22"], true) });
            assert_eq!((s.on("weather"), s.groups()), ("21".into(), lists), "{how:?}");
            let shown = s.call("presets:list", &[]);
            assert_eq!(shown[0]["on"], json!("active"), "{how:?}: {shown}");
        }
    }
}

#[test]
fn a_preset_updated_keeps_the_lists_as_they_are_now_and_shared_carries_none() {
    let (s, preset) = rainy();
    let r = s.call("presets:update", &[preset["id"].clone()]);
    assert_eq!(r["ok"], json!(true), "{r}");
    let c = s.o.core();
    let now = c.library.get_preset(&preset["id"]).cloned().unwrap();
    assert_eq!(now["shuffle"], json!({ WEATHER: listed(&["20", "21"], true), COURIER: listed(&["10", "11"], false) }));
    let cat = crate::preset_plan::CatalogIndex::new(None);
    let entries = crate::preset_plan::preset_share_entries(&c.library, &c.installer, &now, &cat).unwrap();
    let (mods, _) = crate::preset_plan::preset_link_mods(&c.library, &now, &cat).unwrap();
    let travels = json!([crate::preset_plan::plan_shape(&entries), mods]).to_string();
    assert!(!travels.contains("shuffle") && !travels.contains("ids"), "{travels}");
}

#[test]
fn settings_from_before_the_switch_roll_at_a_close() {
    let s = stand();
    assert_eq!(s.call("shuffle:state", &[])["onClose"], json!(true));
}

#[test]
fn with_the_roll_at_close_off_only_reshuffle_changes_the_look() {
    let s = snow_shuffling();
    let off = s.call("shuffle:setOnClose", &[json!(false)]);
    assert_eq!((&off["ok"], &off["onClose"]), (&json!(true), &json!(false)), "{off}");
    assert!(!s.session(), "a close rolls nothing");
    assert_eq!((s.on("weather"), s.group(WEATHER)), ("20".into(), listed(&["20", "21"], true)));
    let rolled = s.call("shuffle:roll", &[]);
    assert_eq!(rolled["rolled"], json!(1), "{rolled}");
    assert_eq!(s.on("weather"), "21");
}
