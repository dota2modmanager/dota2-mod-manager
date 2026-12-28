//! Shuffle: a category of looks from the game, or a hero with looks saved in the Hero builder, gets
//! another look from the player's list each time Dota closes. Dota reads the item table once, at its
//! start, so the look changes between launches and never in the middle of one.
//!
//! Two things roll. A close of Dota (unless `shuffle:setOnClose` turned that off), told by match mode
//! (owner_match.rs on_running), which owns that moment: the roll only changes the library and match
//! mode's own build writes it, so one close is one build. And the ReShuffle button, which asks for a
//! build of its own. Either is all or nothing: a build that is cancelled or fails takes the roll back
//! with it (looks/shuffle_undo.rs).
//!
//! `shuffle:setSwitch` with a list of looks as its third argument is Shuffle all: the looks into the
//! list, the switch on, and a look on what has nothing equipped, as one action. What the app changes
//! by itself, and a build starting or ending, are told to the window as `shuffle:changed`: with
//! nothing, other looks are on; "lists", read the lists again; "refusal", ask again whether
//! ReShuffle can run.

use serde_json::{json, Value};

use super::owner_builds::Asked;
use super::{arg, Core, Owner, R};
use crate::i18n::t;
use crate::shuffle_roll::{random, Roll};
use crate::shuffle_state::{
    current_groups, equipped_in, hero_of_group, is_group, rolls_on_close, set_member, set_switch, shown, worn_by,
    Group, Groups, ON_CLOSE,
};
use crate::shuffle_undo;

pub const CHANNELS: &[&str] =
    &["shuffle:state", "shuffle:member", "shuffle:setSwitch", "shuffle:roll", "shuffle:setOnClose"];

pub fn handle(o: &Owner, channel: &str, args: &[Value]) -> Option<R> {
    CHANNELS.contains(&channel).then(|| {
        let group = arg(args, 0).as_str().unwrap_or("").to_string();
        Ok(match channel {
            "shuffle:state" => state(o),
            "shuffle:member" => {
                let member = arg(args, 2) == Value::Bool(true);
                changed(o, &group, |c| match arg(args, 1) {
                    Value::Array(all) => set_member(&mut c.settings, c.library.list(), &group, &strings(&all), member),
                    one => flag(c, &group, &crate::js::string(&one), member),
                })
            }
            "shuffle:setSwitch" => match (arg(args, 1) == Value::Bool(true), arg(args, 2)) {
                (true, Value::Array(all)) => fill(o, &group, &strings(&all)),
                (on, _) => changed(o, &group, |c| set_switch(&mut c.settings, c.library.list(), &group, on)),
            },
            "shuffle:setOnClose" => {
                let on = Value::Bool(arg(args, 0) == Value::Bool(true));
                let kept = o.core().settings.set(ON_CLOSE, on);
                with_state(o, kept.map_or_else(|e| json!({ "error": e.to_string() }), |()| json!({ "ok": true })))
            }
            _ => reshuffle(o, arg(args, 0).as_str()),
        })
    })
}

fn strings(list: &[Value]) -> Vec<String> {
    list.iter().map(crate::js::string).collect()
}

fn no_group() -> Value {
    json!({ "error": t("Образ не найден", &[]) })
}

/// The window reads the lists again.
fn tell_lists(o: &Owner) {
    o.shell.event("shuffle:changed", vec![json!("lists")]);
}

/// Other looks are on.
fn tell_looks(o: &Owner) {
    o.shell.event("shuffle:changed", vec![]);
}

pub(super) fn tell_all(o: &Owner) {
    tell_looks(o);
    tell_lists(o);
}

/// A build started or ended: ReShuffle waits for one, whoever asked for it, and a build says nothing
/// to the window by itself.
pub(super) fn tell_refusal(o: &Owner) {
    o.shell.event("shuffle:changed", vec![json!("refusal")]);
}

fn wait_for_the_build() -> String {
    t("Подожди, пока соберутся предметы", &[])
}

/// Why ReShuffle cannot be pressed now, in the user's language. Asked with the core free.
fn refusal(o: &Owner) -> Option<String> {
    if o.core().game().is_none() {
        return Some(t("Путь к Dota 2 не задан", &[]));
    }
    if let Some(stop) = o.blocked("cosmetics") {
        return Some(stop.get("error").map(crate::js::string).unwrap_or_default());
    }
    if o.core().installer.master_is_off().unwrap_or(false) {
        return Some(t("Моды выключены", &[]));
    }
    o.building().then(wait_for_the_build)
}

/// `{ groups, refusal, onClose }`.
fn state(o: &Owner) -> Value {
    let refusal = refusal(o);
    let mut core = o.core();
    let c = &mut *core;
    let groups = shown(&current_groups(&mut c.settings, c.library.list()));
    json!({ "groups": groups, "refusal": refusal, "onClose": rolls_on_close(&c.settings) })
}

/// An answer to a change, with the lists as they are after it.
fn with_state(o: &Owner, mut answer: Value) -> Value {
    if let (Some(a), Value::Object(s)) = (answer.as_object_mut(), state(o)) {
        a.extend(s);
    }
    answer
}

/// A change of one group's list or switch by the player.
fn changed(o: &Owner, group: &str, change: impl FnOnce(&mut Core) -> Result<(), String>) -> Value {
    if !is_group(group) {
        return no_group();
    }
    let r = {
        let mut c = o.core();
        let r = change(&mut c);
        o.list_edited(group);
        r
    };
    with_state(o, r.map_or_else(|e| json!({ "error": e }), |()| json!({ "ok": true })))
}

/// A look flagged from its card, or unflagged. A list of them is given whole and stays as given;
/// into an empty list one card's look brings the equipped one with it, so that the list can shuffle
/// at once. Only then: a list with a look in it needs one more and no more, and one the player took
/// out stays out. Once the list has two looks it can shuffle, so the shuffle starts if it was off,
/// whatever the reason.
fn flag(c: &mut Core, group: &str, id: &str, member: bool) -> Result<(), String> {
    let (settings, records) = (&mut c.settings, c.library.list());
    let empty = current_groups(settings, records).get(group).is_none_or(|g| g.ids.is_empty());
    set_member(settings, records, group, &[id.to_string()], member)?;
    let table_on = settings.get("schemaPatch") == Some(&Value::Bool(true));
    let as_files = group.strip_prefix("slot:").is_some_and(crate::schema::goes_as_files);
    if !member || !(table_on || as_files || hero_of_group(group).is_some()) {
        return Ok(());
    }
    let equipped = if empty { equipped_in(settings, records, group) } else { String::new() };
    if !equipped.is_empty() && equipped != id {
        set_member(settings, records, group, &[equipped], true)?;
    }
    if current_groups(settings, records).get(group).is_some_and(|g| !g.on && g.ids.len() >= 2) {
        set_switch(settings, records, group, true)?;
    }
    Ok(())
}

/// Other looks on in the library, waiting for the build that writes them. How many groups changed.
fn roll(o: &Owner, c: &mut Core, only: Option<&str>, all: Option<(&str, Option<Group>)>) -> Result<usize, String> {
    let game = c.game();
    let schema = &mut c.schema;
    let mut d = Roll {
        settings: &mut c.settings,
        library: &mut c.library,
        table: &mut || match &game {
            None => Err(t("Путь к Dota 2 не задан", &[])),
            Some(g) => schema.vanilla(g),
        },
        log: &mut |m| o.diag(&m),
        random: &mut random,
    };
    let (rolled, changes) = shuffle_undo::roll(&mut d, only, all, o.next_build())?;
    c.shuffle.rolls.extend(changes);
    Ok(rolled)
}

/// What a press of ReShuffle or Shuffle all did to the library: nothing, or a roll whose build has
/// been counted under the same hold of the core, so no other build can come between them.
type Rolled = Result<Option<(usize, Asked)>, String>;

fn roll_and_ask(
    o: &Owner,
    c: &mut Core,
    before: Groups,
    only: Option<&str>,
    all: Option<(&str, Option<Group>)>,
) -> Rolled {
    let rolled = roll(o, c, only, all)?;
    Ok((rolled > 0).then(|| (rolled, o.ask_build(before))))
}

/// The build of a roll waited for, and the answer.
fn finish(o: &Owner, rolled: Rolled, lists: bool) -> Value {
    let (rolled, asked) = match rolled {
        Err(e) => return with_state(o, json!({ "error": e })),
        Ok(None) => return with_state(o, json!({ "ok": true, "rolled": 0 })),
        Ok(Some(r)) => r,
    };
    tell_looks(o);
    // Shuffle all's list and switch show while the build runs, not only once it has answered
    if lists {
        tell_lists(o);
    }
    let out = o.run_and_wait(asked);
    if let Some(e) = out.get("error").filter(|e| crate::js::truthy(e)) {
        return with_state(o, json!({ "error": e }));
    }
    if out.get("cancelled") == Some(&Value::Bool(true)) {
        // the build answers as soon as it is stopped; the lists are Cancel's to put back first
        drop(o.cancelling.lock().unwrap_or_else(|e| e.into_inner()));
        return with_state(o, json!({ "ok": true, "rolled": 0, "cancelled": true }));
    }
    with_state(o, json!({ "ok": true, "rolled": rolled }))
}

/// ReShuffle, or with a group a category's own button in the rail.
fn reshuffle(o: &Owner, only: Option<&str>) -> Value {
    if only.is_some_and(|g| !is_group(g)) {
        return no_group();
    }
    if let Some(why) = refusal(o) {
        return with_state(o, json!({ "error": why }));
    }
    let rolled = {
        let mut core = o.core();
        let c = &mut *core;
        // asked again with the core held: two presses at once are one roll
        if o.building() {
            Err(wait_for_the_build())
        } else {
            let before = current_groups(&mut c.settings, c.library.list());
            roll_and_ask(o, c, before, only, None)
        }
    };
    finish(o, rolled, false)
}

/// Shuffle all: these looks into the list, the shuffle on, and on a group with nothing equipped one
/// of them now. Where ReShuffle could not run now that last part is left to the roll at Dota's close.
fn fill(o: &Owner, group: &str, ids: &[String]) -> Value {
    if !is_group(group) {
        return no_group();
    }
    let later = refusal(o).is_some();
    let rolled = {
        let mut core = o.core();
        let c = &mut *core;
        let before = current_groups(&mut c.settings, c.library.list());
        let had = before.get(group).cloned();
        let records = c.library.list();
        let listed = set_member(&mut c.settings, records, group, ids, true)
            .and_then(|()| set_switch(&mut c.settings, records, group, true));
        match listed {
            Err(e) => Err(e),
            Ok(()) if later || o.building() || !worn_by(records, group).is_empty() => {
                o.list_edited(group);
                Ok(None)
            }
            Ok(()) => roll_and_ask(o, c, before, Some(group), Some((group, had))),
        }
    };
    finish(o, rolled, true)
}

/// Dota was seen open.
pub(super) fn opened(o: &Owner) {
    o.core().shuffle.saw_open = true;
}

/// Dota was seen closed. `normal` false: Restart & play closed it to start it again, which is the
/// same game going on. `mid_match`: match mode last heard of a match still being played, so this is a
/// crash or a quit the player reconnects after, and they keep the looks they had. True when a look
/// changed, and the close's build has to write it.
pub(super) fn closed(o: &Owner, normal: bool, mid_match: bool) -> bool {
    {
        let mut core = o.core();
        let c = &mut *core;
        let played = std::mem::take(&mut c.shuffle.saw_open);
        if !played || !normal || !rolls_on_close(&c.settings) {
            return false;
        }
        if !current_groups(&mut c.settings, c.library.list()).values().any(|g| g.on) {
            return false;
        }
    }
    if mid_match {
        o.diag("shuffle: not rolled: Dota closed in the middle of a match");
        return false;
    }
    let why = {
        let c = o.core();
        if c.game().is_none() {
            Some("no game path".to_string())
        } else {
            c.installer.master_is_off().unwrap_or(false).then(|| "the mods are off".to_string())
        }
    };
    let why = why.or_else(|| o.blocked("cosmetics").map(|b| b.get("error").map(crate::js::string).unwrap_or_default()));
    let rolled = match why {
        Some(why) => Err(why),
        None => roll(o, &mut o.core(), None, None),
    };
    match rolled {
        Ok(0) => false,
        Ok(n) => {
            o.diag(&format!("shuffle: Dota closed, {n} look(s) rolled"));
            tell_looks(o);
            true
        }
        // the close is match mode's to finish whatever happens here
        Err(e) => {
            o.diag(&format!("shuffle: not rolled: {e}"));
            false
        }
    }
}

/// A build answered for good: the rolls it was writing are in the game, or were cancelled with it
/// (Cancel puts the looks back itself), or it failed and they are taken back. Whether any was.
pub(super) fn built(o: &Owner, build: u64, out: &Value) -> bool {
    let mut core = o.core();
    let c = &mut *core;
    let rolls = std::mem::take(&mut c.shuffle.rolls);
    let (waited, later): (Vec<_>, Vec<_>) = rolls.into_iter().partition(|r| r.build <= build);
    c.shuffle.rolls = later;
    if waited.is_empty() || !out.get("error").is_some_and(crate::js::truthy) {
        return false;
    }
    shuffle_undo::put_back(&mut c.settings, &mut c.library, waited, &mut |m| o.diag(&m));
    true
}

/// Cancel on the build bar put the looks back (schema/build_undo.rs), with `c` still held: the lists
/// and switches go back with them. Whether any did.
pub(super) fn cancelled(o: &Owner, c: &mut Core) -> bool {
    let Some((before, theirs)) = o.take_stopped() else { return false };
    c.shuffle.rolls.clear();
    shuffle_undo::put_lists_back(&mut c.settings, c.library.list(), before, &theirs).unwrap_or_else(|e| {
        o.diag(&format!("shuffle: the lists could not be written: {e}"));
        true
    })
}

#[cfg(test)]
#[path = "owner_shuffle_tests.rs"]
mod tests;
