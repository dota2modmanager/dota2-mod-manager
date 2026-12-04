//! Arcana bases: an arcana rebuilt by hand so it works as the hero's own
//! look. Which base a set of picks puts on, and how its files share the hero with the user's
//! other picks: a pick of another item wins over the base, a pick of one of the set's own parts
//! leaves the base's paths to the base.

use crate::arcana_notes::ArcanaBase;
use crate::item_builder_personas::ReadyBase;
use crate::vpk::Entry;

/// The Terrorblade base, which the arcana window builds in the user's colour.
pub const TERRORBLADE_BASE: &str = "fractal_horns_of_inner_abysm";

/// A pick as the builder keeps it: the item and its style.
#[derive(Debug, Clone)]
pub struct BasePick {
    pub item_id: String,
    pub style: u64,
}

/// The bases a set of picks puts on, at most one per hero, in the order of the picks.
pub fn choose_bases<'a>(picks: &[BasePick], bases: &'a [ArcanaBase]) -> Vec<&'a ArcanaBase> {
    let picked: std::collections::HashSet<&str> = picks.iter().map(|p| p.item_id.as_str()).collect();
    let mut out: Vec<&ArcanaBase> = Vec::new();
    for pick in picks {
        let mut fit: Vec<&ArcanaBase> = bases
            .iter()
            .filter(|b| {
                b.item == pick.item_id
                    && b.styles.as_ref().is_none_or(|s| s.contains(&pick.style))
                    && b.requires.iter().flatten().all(|r| picked.contains(r.as_str()))
            })
            .collect();
        // most requirements first; a stable sort keeps the table's order between equals
        fit.sort_by_key(|b| std::cmp::Reverse(b.requires.as_ref().map_or(0, Vec::len)));
        if let Some(best) = fit.first() {
            if !out.iter().any(|b| b.hero == best.hero) {
                out.push(best);
            }
        }
    }
    out
}

/// Where a build reads bases from (arcana/arcana_base_store.rs): the files of one that is here, and
/// a wish for one (fetched or refreshed in the background).
pub trait BaseSource {
    fn entries(&self, id: &str) -> Option<Vec<Entry>>;
    fn want(&self, id: &str);
}

/// The bases a set of picks puts on that are here. One that is not is asked for, and the build
/// goes on from the game's files.
pub fn bases_here(picks: &[BasePick], store: &dyn BaseSource, log: &mut dyn FnMut(String)) -> Vec<ReadyBase> {
    let mut out = Vec::new();
    for base in choose_bases(picks, crate::data::arcana_bases()) {
        // one made from the game's files is no file of the store's (game_bases)
        if base.game == Some(true) {
            continue;
        }
        let entries = store.entries(&base.id);
        store.want(&base.id);
        match entries {
            Some(e) => out.push(ReadyBase::new(base.clone(), e)),
            None => log(format!(
                "schema: the arcana base {} is not here yet; built from the game's files until it is",
                base.id
            )),
        }
    }
    out
}

/// The bases a set of picks puts on that are made from the game's files (arcana/game_base.rs),
/// Terrorblade's in the arcana window's colour when it has one (`window`). One that cannot be made
/// is logged, and the build goes on without it.
pub fn game_bases(
    picks: &[BasePick],
    text: &[u8],
    read: &dyn Fn(&str) -> Option<Vec<u8>>,
    paths: &dyn Fn() -> Vec<String>,
    window: Option<crate::recolor::Rgb>,
    log: &mut dyn FnMut(String),
) -> Vec<ReadyBase> {
    let mut out = Vec::new();
    for base in choose_bases(picks, crate::data::arcana_bases()) {
        if base.game != Some(true) {
            continue;
        }
        let made = crate::game_base::game_base_entries(base, text, read).and_then(|e| {
            let color = window.filter(|_| base.id == TERRORBLADE_BASE);
            crate::game_base::in_gem_color(base, e, color, paths, read)
        });
        match made {
            Ok(e) => out.push(ReadyBase::new(base.clone(), e)),
            Err(e) => log(format!("schema: the base {} was not made from the game's files: {e}", base.id)),
        }
    }
    out
}

/// Whether a set of picks puts on a base made from the game's files.
pub fn wants_game_base(picks: &[BasePick]) -> bool {
    choose_bases(picks, crate::data::arcana_bases()).iter().any(|b| b.game == Some(true))
}

/// A pick's own files without the ones a base of its set provides.
pub fn without_base_files(item_id: &str, assets: Vec<Entry>, ready: &[ReadyBase]) -> Vec<Entry> {
    let own: Vec<&ReadyBase> = ready.iter().filter(|r| r.base.parts.iter().any(|p| p == item_id)).collect();
    if own.is_empty() {
        return assets;
    }
    assets.into_iter().filter(|e| !own.iter().any(|r| r.paths.contains(&e.path().to_lowercase()))).collect()
}

/// A base's files with each model numbered as the game's model at its path
/// (models/model_attachments.rs): online the server tells attachments by number.
pub fn entries_attached_as(entries: Vec<Entry>, read: &dyn Fn(&str) -> Option<Vec<u8>>) -> Vec<Entry> {
    entries
        .into_iter()
        .map(|e| {
            let p = e.path();
            let Some(plain) = p.ends_with(".vmdl_c").then(|| read(&p)).flatten() else { return e };
            let fixed = crate::model_attachments::attached_as(&e.data, &plain);
            if *fixed == *e.data {
                e
            } else {
                crate::vpk::entry_at(&p, fixed.into())
            }
        })
        .collect()
}

/// The arcana bases of a build with their models numbered as the game's (basesAttachedSteps).
pub fn bases_attached(ready: Vec<ReadyBase>, read: &dyn Fn(&str) -> Option<Vec<u8>>) -> Vec<ReadyBase> {
    ready
        .into_iter()
        .map(|r| {
            let entries = entries_attached_as(r.entries, read);
            ReadyBase { base: r.base, paths: r.paths, entries }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    struct Store(RefCell<Vec<String>>);
    impl BaseSource for Store {
        fn entries(&self, _: &str) -> Option<Vec<Entry>> {
            Some(vec![])
        }
        fn want(&self, id: &str) {
            self.0.borrow_mut().push(id.into());
        }
    }

    fn pick(item: &str) -> BasePick {
        BasePick { item_id: item.into(), style: 0 }
    }

    #[test]
    fn a_base_made_from_the_game_is_never_asked_of_the_store() {
        let store = Store(RefCell::new(vec![]));
        // Pugna Automaton and Terrorblade's arcana are both made from the game
        let picks = [pick("33977"), pick("5957")];
        let here = bases_here(&picks, &store, &mut |_| {});
        assert!(store.0.borrow().is_empty());
        assert!(here.is_empty());
        assert!(wants_game_base(&picks));
        assert!(wants_game_base(&[pick("5957")]));
        assert!(!wants_game_base(&[pick("1")]));
    }

    #[test]
    fn a_game_base_that_cannot_be_made_is_logged_and_left_out() {
        let mut logged = Vec::new();
        let out =
            game_bases(&[pick("33977")], b"\"items_game\" { \"items\" { } }", &|_| None, &Vec::new, None, &mut |l| {
                logged.push(l)
            });
        assert!(out.is_empty());
        assert_eq!(logged.len(), 1);
        assert!(logged[0].contains("pugna_automaton_persona"), "{}", logged[0]);
    }
}
