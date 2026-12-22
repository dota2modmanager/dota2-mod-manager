//! A tree is clicked (Tango, Quelling Blade, a teleport aimed past it) by one box the game gives
//! every tree, about 160 across and 266 tall, whatever the tree looks like: the client's
//! `cl_dota_unified_tree_hitboxes 1`. A tree mod drawn smaller than that (Grid Blocks Trees, a
//! 127-unit tile 24 high) is then clicked well off what is drawn. At 0 the game picks each tree by
//! its own model's `select_low` hitbox instead, as Valve's tree models all carry one; a model
//! without one is not clickable at all. So the line goes in autoexec only while the switched-on
//! mods replace tree models and every one of those models has its box. The game does not keep the
//! value from one start to the next (checked 2026-12-11), so taking the line out is enough.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

/// The comment the line sits under, which is how the app knows the line is its own.
pub const MARK: &str = "// Dota 2 Mod Manager: trees are clicked by their own model's box";
/// The command that makes the game pick a tree by its model's box.
pub const LINE: &str = "cl_dota_unified_tree_hitboxes 0";
const CONVAR: &str = "cl_dota_unified_tree_hitboxes";
const TREE_MODELS: &str = "models/props_tree/";
/// The hitbox set Dota picks units and trees by.
const SELECT_SET: &[u8] = b"select_low";

/// What a pak says about trees: none of its own, all with their box, or some without.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trees {
    None,
    AllBoxed,
    SomeBare,
}

fn has_box(model: &[u8]) -> bool {
    model.windows(SELECT_SET.len()).any(|w| w == SELECT_SET)
}

/// The tree models in a pak, and whether each carries its click box.
pub fn pak_trees(pak: &Path) -> Trees {
    let Ok(index) = crate::vpk::Index::open(pak) else { return Trees::None };
    let models: Vec<String> =
        index.paths().filter(|p| p.starts_with(TREE_MODELS) && p.ends_with(".vmdl_c")).map(String::from).collect();
    if models.is_empty() {
        return Trees::None;
    }
    // a model that cannot be read counts as one without its box: the safe side keeps the game's box
    let all = models.iter().all(|m| index.read(m).ok().flatten().is_some_and(|b| has_box(&b)));
    if all {
        Trees::AllBoxed
    } else {
        Trees::SomeBare
    }
}

type Seen = HashMap<PathBuf, (u64, Option<SystemTime>, Trees)>;
static SEEN: Mutex<Option<Seen>> = Mutex::new(None);

/// [`pak_trees`], read again only when the file's size or time changed: the listing asks each time.
fn pak_trees_cached(pak: &Path) -> Trees {
    let Ok(meta) = std::fs::metadata(pak) else { return Trees::None };
    let stamp = (meta.len(), meta.modified().ok());
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    let seen = seen.get_or_insert_with(HashMap::new);
    if let Some((len, time, t)) = seen.get(pak) {
        if (*len, *time) == stamp {
            return *t;
        }
    }
    let t = pak_trees(pak);
    seen.insert(pak.to_path_buf(), (stamp.0, stamp.1, t));
    t
}

/// The line belongs in autoexec: some pak replaces tree models, and none leaves one without its box.
pub fn wanted<'a>(paks: impl IntoIterator<Item = &'a Path>) -> bool {
    let mut boxed = false;
    for p in paks {
        match pak_trees_cached(p) {
            Trees::SomeBare => return false,
            Trees::AllBoxed => boxed = true,
            Trees::None => {}
        }
    }
    boxed
}

fn theirs(l: &str) -> bool {
    crate::autoexec_line::sets(l, CONVAR, "0")
}

/// Put the line in or take it out of <game>/dota/cfg/autoexec.cfg; writes only on a change.
pub fn keep(game: &Path, on: bool) -> Result<Option<&'static str>, String> {
    crate::autoexec_line::keep_line(game, MARK, LINE, theirs, on)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vpk::entry_at;

    fn pak(name: &str, files: &[(&str, &[u8])]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("mm-tree-hb-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let entries: Vec<_> = files.iter().map(|(p, b)| entry_at(p, b.to_vec().into())).collect();
        let file = dir.join("pak92_dir.vpk");
        std::fs::write(&file, crate::vpk::build(&entries)).unwrap();
        file
    }

    #[test]
    fn the_line_is_wanted_only_when_every_replaced_tree_has_its_box() {
        let boxed = pak("boxed", &[("models/props_tree/tree_pine_01.vmdl_c", b"..select_low..")]);
        let bare = pak("bare", &[("models/props_tree/dire_tree004.vmdl_c", b"..no box..")]);
        let other = pak("other", &[("materials/x.vmat_c", b"select_low")]);
        assert_eq!(pak_trees(&boxed), Trees::AllBoxed);
        assert_eq!(pak_trees(&bare), Trees::SomeBare);
        assert_eq!(pak_trees(&other), Trees::None);
        assert!(wanted([boxed.as_path(), other.as_path()]));
        assert!(!wanted([boxed.as_path(), bare.as_path()]), "a bare tree would not be clickable at 0");
        assert!(!wanted([other.as_path()]), "no tree mod: the game's box stays");
        assert!(!wanted([Path::new("missing/pak.vpk")]));
    }

    #[test]
    fn the_line_comes_and_goes_beside_the_users_own() {
        let text = "bind F1 say hi\n";
        let on = crate::autoexec_line::with_line(text, MARK, LINE, theirs, true);
        assert_eq!(on, format!("bind F1 say hi\n{MARK}\n{LINE}\n"));
        assert_eq!(crate::autoexec_line::with_line(&on, MARK, LINE, theirs, true), on, "added once");
        assert_eq!(crate::autoexec_line::with_line(&on, MARK, LINE, theirs, false), text);
        let own = "cl_dota_unified_tree_hitboxes \"0\" // mine\n";
        assert_eq!(crate::autoexec_line::with_line(own, MARK, LINE, theirs, true), own, "the user's line does it");
    }
}
