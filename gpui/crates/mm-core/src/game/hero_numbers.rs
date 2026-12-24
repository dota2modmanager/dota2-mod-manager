//! The number the game gives each hero, as its own hero scripts in pak01 say it. In the draft Dota's
//! reports carry the number of the hero the player picked, and often leave the name out until strategy
//! time (gsi.rs), and the script of the rank look goes by the number too (arcana/rank_look_service.rs).
//! Read from the game and not kept as a list here, so a hero Valve adds needs no update of the app.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Mutex, OnceLock};

use regex::Regex;

use crate::vpk::Index;

const SCRIPT: &str = "scripts/npc/heroes/npc_dota_hero_";

/// The number of this hero (luna is 48). None for a hero the game lacks, and for a script that has no
/// number, as npc_dota_hero_base.txt.
pub fn number_of(ix: &Index, hero: &str) -> Option<u32> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        Regex::new(&format!(r#""HeroID"{}+"([0-9]+)""#, crate::js::SPACE_CLASS)).expect("a fixed pattern")
    });
    let script = ix.read(&format!("{SCRIPT}{hero}.txt")).ok().flatten()?;
    re.captures(&String::from_utf8_lossy(&script))?[1].parse().ok()
}

/// Every hero of one pak01 by number, and which pak01 it was.
struct Known {
    key: String,
    heroes: BTreeMap<u32, String>,
}

/// The hero with this number: luna for 48. None for 0 and -1, which are Dota's "no pick yet", for a
/// number no script has, and while the game's pak cannot be read. Dota repeats its report every few
/// seconds, so the scripts are read once and again only after an update of the game.
pub fn hero_of(game: &Path, number: i64) -> Option<String> {
    static KNOWN: Mutex<Option<Known>> = Mutex::new(None);
    let number = u32::try_from(number).ok().filter(|n| *n > 0)?;
    let pak = game.join("dota").join("pak01_dir.vpk");
    let key = crate::vpk_shared::key_of(&pak).ok()?;
    let mut known = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    if known.as_ref().is_none_or(|k| k.key != key) {
        let ix = crate::vpk_shared::shared_index(&pak).ok()?;
        let named = ix.paths().filter_map(|p| p.strip_prefix(SCRIPT)?.strip_suffix(".txt"));
        let heroes = named.filter_map(|hero| Some((number_of(&ix, hero)?, hero.to_string()))).collect();
        *known = Some(Known { key, heroes });
    }
    known.as_ref()?.heroes.get(&number).cloned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vpk::{build, entry_at, Entry};

    fn script(hero: &str, text: &str) -> Entry {
        entry_at(&format!("{SCRIPT}{hero}.txt"), text.as_bytes().to_vec().into())
    }

    fn game_with(entries: &[Entry]) -> std::path::PathBuf {
        let game = std::env::temp_dir().join(format!("mm-hero-numbers-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(game.join("dota")).unwrap();
        std::fs::write(game.join("dota").join("pak01_dir.vpk"), build(entries)).unwrap();
        game
    }

    #[test]
    fn a_hero_is_found_by_the_number_in_the_games_own_script() {
        let game = game_with(&[
            script("luna", "\"DOTAHeroes\"\n{\n\t\"npc_dota_hero_luna\"\n\t{\n\t\t\"HeroID\"\t\t\"48\"\n\t}\n}"),
            script("axe", "\"HeroID\" \"2\""),
            // the script the others are based on is no hero
            script("base", "\"BaseClass\" \"npc_dota_hero\""),
        ]);
        assert_eq!(hero_of(&game, 48).as_deref(), Some("luna"));
        assert_eq!(hero_of(&game, 2).as_deref(), Some("axe"));
        assert_eq!(hero_of(&game, 150), None, "a number no script has");
        assert_eq!((hero_of(&game, 0), hero_of(&game, -1)), (None, None), "nobody is picked yet");
        let _ = std::fs::remove_dir_all(&game);
    }

    #[test]
    fn a_hero_an_update_of_the_game_adds_is_found_and_a_pak_that_cannot_be_read_names_nobody() {
        let game = game_with(&[script("luna", "\"HeroID\" \"48\"")]);
        assert_eq!(hero_of(&game, 150), None);
        let pak = game.join("dota").join("pak01_dir.vpk");
        std::fs::write(&pak, build(&[script("luna", "\"HeroID\" \"48\""), script("bex", "\"HeroID\" \"150\"")])).unwrap();
        assert_eq!(hero_of(&game, 150).as_deref(), Some("bex"));
        std::fs::write(&pak, b"").unwrap();
        assert_eq!(hero_of(&game, 48), None);
        std::fs::remove_file(&pak).unwrap();
        assert_eq!(hero_of(&game, 48), None);
        let _ = std::fs::remove_dir_all(&game);
    }
}
