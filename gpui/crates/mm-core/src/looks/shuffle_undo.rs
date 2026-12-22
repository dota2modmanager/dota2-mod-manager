//! What goes back when the build of a look does not happen.
//!
//! A look goes on in two steps: the library is changed, and a build writes the game. A build that is
//! cancelled, or that fails under a shuffle, means the change did not happen, so what it did to the
//! lists and switches goes back too (shuffle_state.rs). Left alone, a cancelled ReShuffle put the old
//! look back under a shuffle that remembered the new one, which reads as a look picked by hand and
//! switches it off.
//!
//! The two ways back are not the same. Cancel puts the looks back itself, everything since the game
//! was last written (schema/build_undo.rs), so only the lists and switches are put back here. Nothing
//! puts anything back for a build that fails: a look picked by hand is kept for the next build, and a
//! shuffle's own looks are put back here.
//!
//! When a build starts and ends, and so when either happens, is owner/owner_builds.rs.

use std::collections::HashSet;

use serde_json::Value;

use crate::library::Library;
use crate::settings::Settings;
use crate::shuffle_roll::{roll_all, Roll};
use crate::shuffle_state::{group_of_slot, read_groups, worn_by, write_groups, Group, Groups};

/// One group a roll changed, and how it was before.
#[derive(Debug, Clone)]
pub struct Change {
    group: String,
    /// the group's rows in My mods
    rows: Vec<Value>,
    /// what the roll put on
    put: String,
    /// Shuffle all's: the list and switch from before it, None inside for no list at all. A roll by
    /// itself changes neither.
    list: Option<Option<Group>>,
    /// the first build that has the roll in it
    pub build: u64,
}

/// What the owner keeps for the shuffle between calls (under the core's lock).
#[derive(Debug, Default)]
pub struct Waiting {
    /// Dota was seen open since it was last seen closed. The game watch says "closed" at every start
    /// of the app and every reload of the window too.
    pub saw_open: bool,
    /// what the rolls waiting on a build changed, in case it fails
    pub rolls: Vec<Change>,
}

fn is_of(r: &Value, group: &str) -> bool {
    r.get("categoryId").and_then(Value::as_str) == Some("cosmetic")
        && r.get("slot").and_then(Value::as_str).is_some_and(|s| !s.is_empty() && group_of_slot(s) == group)
}

fn rows_of(library: &Library, group: &str) -> Vec<Value> {
    library.list().iter().filter(|r| is_of(r, group)).cloned().collect()
}

fn put_rows(library: &mut Library, group: &str, rows: &[Value]) -> Result<(), String> {
    library
        .batch(|lib| -> std::io::Result<()> {
            for r in rows_of(lib, group) {
                if !rows.iter().any(|old| old["id"] == r["id"]) {
                    lib.remove_record(&r["id"], None)?;
                }
            }
            for old in rows {
                let gone: Option<Vec<String>> = lib
                    .find(&old["id"])
                    .and_then(Value::as_object)
                    .map(|rec| rec.keys().filter(|k| old.get(k.as_str()).is_none()).cloned().collect());
                let Some(gone) = gone else {
                    lib.push_record(old.clone(), None)?;
                    continue;
                };
                lib.drop_fields(&old["id"], &gone.iter().map(String::as_str).collect::<Vec<_>>(), None)?;
                lib.update(&old["id"], old, None)?;
            }
            Ok(())
        })
        .and_then(|r| r)
        .map_err(|e| e.to_string())
}

/// Run a roll, keeping what it changes until its build has answered. `all` is Shuffle all's group,
/// with its list and switch from before it; `build` is the first build that will have the roll. A
/// roll that could not be kept leaves everything as it was.
pub fn roll(
    d: &mut Roll,
    only: Option<&str>,
    all: Option<(&str, Option<Group>)>,
    build: u64,
) -> Result<(usize, Vec<Change>), String> {
    let was: Vec<(String, String, Vec<Value>)> = read_groups(d.settings)
        .into_iter()
        .filter(|(_, g)| g.on)
        .map(|(id, _)| {
            let (worn, rows) = (worn_by(d.library.list(), &id), rows_of(d.library, &id));
            (id, worn, rows)
        })
        .collect();
    let lists = read_groups(d.settings);
    let rolled = roll_all(d, only);
    let mut changes = Vec::new();
    for (group, worn, rows) in was {
        let put = worn_by(d.library.list(), &group);
        if put != worn {
            let list = all.as_ref().filter(|(g, _)| *g == group).map(|(_, before)| before.clone());
            changes.push(Change { group, rows, put, list, build });
        }
    }
    match rolled {
        Ok(n) => Ok((n, changes)),
        Err(e) => {
            put_back(d.settings, d.library, changes, d.log);
            if let Some((group, before)) = all {
                let mut lists = lists;
                match before {
                    Some(g) => lists.insert(group.to_string(), g),
                    None => lists.shift_remove(group),
                };
                let _ = write_groups(d.settings, &lists);
            }
            Err(e)
        }
    }
}

/// The rolls whose build failed, taken back, the last one first.
pub fn put_back(settings: &mut Settings, library: &mut Library, rolls: Vec<Change>, log: &mut dyn FnMut(String)) {
    for change in rolls.into_iter().rev() {
        let group = change.group;
        // something else was equipped there since, which is not the shuffle's to take off
        if worn_by(library.list(), &group) != change.put {
            continue;
        }
        if let Err(e) = put_rows(library, &group, &change.rows) {
            log(format!("shuffle: {group} could not be put back whole: {e}"));
        }
        let mut groups = read_groups(settings);
        match change.list {
            Some(None) => {
                groups.shift_remove(&group);
            }
            Some(Some(before)) => {
                groups.insert(group.clone(), before);
            }
            None => {}
        }
        if let Some(g) = groups.get_mut(&group).filter(|g| g.on) {
            g.last = Some(worn_by(library.list(), &group));
        }
        if let Err(e) = write_groups(settings, &groups) {
            log(format!("shuffle: the lists could not be written: {e}"));
        }
        log(format!("shuffle: the build failed, {group} is as it was"));
    }
}

/// The lists and switches from before a build that was cancelled, put back once its looks are.
/// `theirs`: the groups the player has changed since that build started, which stay as they are.
/// Whether anything changed: most cancels have nothing to do with a shuffle, and write nothing and
/// tell nobody.
pub fn put_lists_back(
    settings: &mut Settings,
    records: &[Value],
    before: Groups,
    theirs: &HashSet<String>,
) -> Result<bool, String> {
    let now = read_groups(settings);
    let mut back = before;
    for id in theirs {
        match now.get(id) {
            Some(g) => {
                back.insert(id.clone(), g.clone());
            }
            None => {
                back.shift_remove(id);
            }
        }
    }
    // whichever look came back is the one a shuffle that is on now remembers
    for (id, g) in back.iter_mut().filter(|(_, g)| g.on) {
        g.last = Some(worn_by(records, id));
    }
    if back == now {
        return Ok(false);
    }
    write_groups(settings, &back)?;
    Ok(true)
}
