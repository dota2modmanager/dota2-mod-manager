//! A VPK index opened once for everything that reads the same file in a row.
//! Every pick of the item builder reads its models out of the game's pak01, and so do its sounds,
//! portraits and pictures. The index is ~55 MB in memory and takes seconds to read, so it is read
//! in the background when the game folder becomes known ([`warm`]) and held while the process
//! lives. It is let go when another file is asked for (another game folder) and read anew when
//! the file changed (size or time): Dota updates pak01_dir.vpk in place.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use crate::vpk::Index;

struct Held {
    key: String,
    index: Arc<Index>,
}

fn slot() -> &'static Mutex<Option<Held>> {
    static S: OnceLock<Mutex<Option<Held>>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(None))
}

/// Taken while an index is read, so a warm-up and a first ask do not read the file twice.
fn reading() -> &'static Mutex<()> {
    static S: OnceLock<Mutex<()>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(()))
}

/// Which file this is, as it is now: another one after Dota updates it in place.
pub(crate) fn key_of(p: &Path) -> std::io::Result<String> {
    let m = std::fs::metadata(p)?;
    let t = crate::terrain_age::mtime_ms(p).unwrap_or(0.0);
    Ok(format!("{}|{}|{}", p.to_string_lossy(), m.len(), crate::js::number(t)))
}

fn held(key: &str) -> Option<Arc<Index>> {
    slot().lock().unwrap_or_else(|e| e.into_inner()).as_ref().filter(|h| h.key == key).map(|h| h.index.clone())
}

/// The index at `dir_path`, the one opened before when the file has not changed.
pub fn shared_index(dir_path: &Path) -> crate::vpk::Result<Arc<Index>> {
    let key = key_of(dir_path)?;
    if let Some(index) = held(&key) {
        return Ok(index);
    }
    // one read at a time: whoever came second finds the first one's index held
    let _one = reading().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(index) = held(&key) {
        return Ok(index);
    }
    // let the old one go before the new one is read: two of them do not fit well
    *slot().lock().unwrap_or_else(|e| e.into_inner()) = None;
    let index = Arc::new(Index::open(dir_path)?);
    *slot().lock().unwrap_or_else(|e| e.into_inner()) = Some(Held { key, index: index.clone() });
    Ok(index)
}

/// The index held, let go: whoever still reads it keeps their own hold, and the next ask reads the
/// file again (a fraction of a second). For an app that went to the tray (owner_rest.rs).
pub fn let_go() {
    *slot().lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// The game's pak01 index read on a thread of its own, so the first picture asked for does not
/// wait for it. Called when the game folder is known and when it changes.
pub fn warm(game: &Path) {
    let pak: PathBuf = game.join("dota").join("pak01_dir.vpk");
    if !pak.exists() {
        return;
    }
    std::thread::spawn(move || {
        let _ = shared_index(&pak);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pak(dir: &Path, name: &str) -> PathBuf {
        let file = dir.join(name);
        std::fs::write(&file, crate::vpk::build(&[crate::vpk::entry_at("a/b.txt", b"x".to_vec().into())])).unwrap();
        file
    }

    #[test]
    fn an_index_is_held_until_its_file_changes_or_another_is_asked_for() {
        let dir = std::env::temp_dir().join(format!("mm-vpk-shared-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        let one = pak(&dir, "one_dir.vpk");
        let a = shared_index(&one).unwrap();
        // the one place is the whole program's: a test beside this one may take it between two asks
        let kept = (0..50).any(|_| Arc::ptr_eq(&shared_index(&one).unwrap(), &shared_index(&one).unwrap()));
        assert!(kept, "held for the next ask");
        let two = pak(&dir, "two_dir.vpk");
        let b = shared_index(&two).unwrap();
        assert!(!Arc::ptr_eq(&a, &b), "another file, another index");
        std::fs::write(&two, crate::vpk::build(&[crate::vpk::entry_at("c/d.txt", b"yy".to_vec().into())])).unwrap();
        let c = shared_index(&two).unwrap();
        assert!(!Arc::ptr_eq(&b, &c), "a changed file is read anew");
        assert!(c.has("c/d.txt"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
