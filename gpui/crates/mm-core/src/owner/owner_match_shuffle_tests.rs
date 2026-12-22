//! What match mode tells the shuffle of Dota closing (owner_shuffle.rs): which closes a look may
//! change at, and that the roll shares the close's one build.

use super::*;

const PLAYING: &str = "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS";
const POST_GAME: &str = "DOTA_GAMERULES_STATE_POST_GAME";
const MID_MATCH: &str = "Dota closed in the middle of a match";
const ROLLED: &str = "Dota closed, 1 look(s) rolled";

/// Axe bare, with two saved looks shuffling: a hero's looks need no item table to roll.
fn shuffling(more: Value) -> (Fixture, Arc<AtomicBool>) {
    let look = |id: &str| {
        json!({ "id": id, "hero": "item:axe:", "name": id, "at": 0,
                "picks": [{ "slot": "item:axe:head", "itemId": id, "name": id }] })
    };
    let mut settings = json!({
        "itemLooks": [look("1"), look("2")],
        "shuffle": { "hero:item:axe:": { "ids": ["1", "2"], "on": true, "last": "" } },
    });
    settings.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    let running = Arc::new(AtomicBool::new(false));
    (fixture_with(running.clone(), settings), running)
}

fn opens(f: &Fixture, running: &AtomicBool) {
    running.store(true, Ordering::SeqCst);
    on_running(&f.o, true);
}

/// The close, and what the shuffle said of it.
fn closes(f: &Fixture, running: &AtomicBool) -> String {
    f.o.take_log();
    running.store(false, Ordering::SeqCst);
    on_running(&f.o, false);
    let said: Vec<String> = f.o.take_log().into_iter().filter(|l| l.contains("shuffle:")).collect();
    said.join("\n")
}

/// Dota says this over the port, and it is taken in.
fn says(f: &Fixture, body: Value, phase: Value) {
    let mut body = body;
    body["auth"] = json!({ "token": token_of(&f.o) });
    post(port(&f.o), &body);
    wait_for("the report", || {
        let s = state(&f.o, false);
        s["heard"] == json!(true) && s["phase"] == phase
    });
}

fn playing(f: &Fixture, phase: &str, id: &str) {
    let map = json!({ "matchid": id, "game_state": phase });
    says(f, json!({ "map": map, "hero": { "id": 48, "name": "npc_dota_hero_luna" } }), json!(phase));
}

#[test]
fn a_close_that_rolled_is_built_once_with_match_mode_off_and_one_that_did_not_is_not_built() {
    let (f, running) = shuffling(json!({}));
    opens(&f, &running);
    assert!(closes(&f, &running).contains(ROLLED));
    assert_eq!(builds_asked(&f.o), 1);
    f.o.settled();
    let (f, running) = shuffling(json!({ "shuffle": {} }));
    opens(&f, &running);
    assert_eq!(closes(&f, &running), "");
    assert_eq!(builds_asked(&f.o), 0);
}

#[test]
fn the_roll_shares_the_build_that_takes_a_matchs_hero_off() {
    let (f, running) = shuffling(json!({ "matchMode": true, "matchHero": "luna" }));
    opens(&f, &running);
    assert!(closes(&f, &running).contains(ROLLED));
    assert_eq!((builds_asked(&f.o), applied(&f.o)), (1, None));
}

#[test]
fn a_close_in_a_match_or_its_draft_rolls_nothing_and_any_other_does() {
    for (phase, id, said) in [
        (PLAYING, "8012345678", MID_MATCH),
        ("DOTA_GAMERULES_STATE_HERO_SELECTION", "8012345678", MID_MATCH),
        (POST_GAME, "8012345678", ROLLED),
        (PLAYING, "", ROLLED),
        (PLAYING, "0", ROLLED),
    ] {
        let (f, running) = shuffling(json!({}));
        set_enabled(&f.o, true);
        opens(&f, &running);
        playing(&f, phase, id);
        let got = closes(&f, &running);
        assert!(got.contains(said), "{phase} {id}: {got}");
    }
}

#[test]
fn back_in_the_menu_after_a_match_a_close_is_one_to_shuffle_at() {
    let (f, running) = shuffling(json!({}));
    set_enabled(&f.o, true);
    opens(&f, &running);
    playing(&f, PLAYING, "8012345678");
    says(&f, json!({ "provider": { "name": "Dota 2", "appid": 570 } }), Value::Null);
    assert!(closes(&f, &running).contains(ROLLED));
}

#[test]
fn a_second_crash_before_dota_has_said_anything_is_still_the_middle_of_the_match() {
    let (f, running) = shuffling(json!({}));
    set_enabled(&f.o, true);
    opens(&f, &running);
    playing(&f, PLAYING, "8012345678");
    for _ in 0..2 {
        assert!(closes(&f, &running).contains(MID_MATCH));
        opens(&f, &running);
    }
    // switched off, match mode holds nothing back over a match it heard of earlier
    set_enabled(&f.o, false);
    assert!(closes(&f, &running).contains(ROLLED));
}

#[test]
fn a_crash_mid_match_still_takes_the_hero_off_and_builds() {
    let (f, running) = shuffling(json!({}));
    set_enabled(&f.o, true);
    opens(&f, &running);
    set_applied(&f.o, Some("luna"));
    playing(&f, PLAYING, "8012345678");
    assert!(closes(&f, &running).contains(MID_MATCH));
    assert_eq!((builds_asked(&f.o), applied(&f.o)), (1, None));
}

#[test]
fn restart_and_plays_own_close_rolls_nothing_and_ends_what_was_seen_open() {
    let (f, running) = shuffling(json!({}));
    opens(&f, &running);
    f.o.core().match_watch.own_close = true;
    assert_eq!(closes(&f, &running), "");
    assert_eq!(closes(&f, &running), "", "a reload afterwards is not the end of a game");
    opens(&f, &running);
    f.o.core().match_watch.step = Some("closing");
    assert_eq!(closes(&f, &running), "");
    // and while it is under way the button is refused as well
    let r = f.o.invoke("shuffle:roll", &[]).unwrap().unwrap();
    assert!(r["error"].is_string() && r["error"] == r["refusal"], "{r}");
    f.o.core().match_watch.step = None;
    assert_eq!(builds_asked(&f.o), 0);
}
