//! Placing a mod VPK and an item table (--schema) into the game folder for the bench, and taking
//! them out again cleanly.
//!
//! The game reads scripts/items/items_game.txt only through the folder the app's search-path patch
//! registers (patcher.rs), never from the language folder where the bench puts a mod. So a build
//! that changes the table (an unusual effect, another item's effect worn on the pick) is tried by
//! putting the table where the app deploys it, game/dota_mods/pak01_dir.vpk, for the run, and
//! putting back what was there. It needs the patch in and signed, which is the app with safe mode
//! off; the bench does not patch the game itself.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use mm_core::vpk::{self, entry_at};
use mm_core::{file_tx, installer, patcher};

use crate::game::read_file;

const TABLE: &str = "scripts/items/items_game.txt";
const VPK_MAGIC: u32 = 0x55aa_1234;
/// How long a file the closing game still holds is waited for.
const RELEASE: Duration = Duration::from_secs(4);
static INSTALL_SEQ: AtomicU64 = AtomicU64::new(0);

/// Deletes a file the bench put into the game. One that is already gone is fine; one that stays is
/// an error with its path, so the bench never says a mod is out while the game still has it.
fn take_out(file: &Path, wait: Duration) -> Result<(), String> {
    let end = Instant::now() + wait;
    loop {
        match fs::remove_file(file) {
            Ok(()) => return Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) if Instant::now() >= end => {
                return Err(format!("{} is still in the game: {e}", file.display()))
            }
            Err(_) => thread::sleep(Duration::from_millis(100)),
        }
    }
}

/// A mod VPK placed in the language folder by the app's installer.
#[derive(Debug)]
pub struct ModPlacement {
    pub file: PathBuf,
    created_gameinfo: bool,
    created_dir: bool,
}

impl ModPlacement {
    pub fn unplace(self) -> Result<(), String> {
        take_out(&self.file, RELEASE)?;
        if let Some(dir) = self.file.parent() {
            if self.created_gameinfo {
                let _ = fs::remove_file(dir.join("gameinfo.gi"));
            }
            if self.created_dir {
                let _ = fs::remove_dir(dir);
            }
        }
        Ok(())
    }
}

/// An item table placed in `game/dota_mods/pak01_dir.vpk`, with the app's own table kept aside.
#[derive(Debug)]
pub struct SchemaPlacement {
    pub dest: PathBuf,
    keep: PathBuf,
    had: bool,
    remove_dir_if_empty: bool,
}

impl SchemaPlacement {
    pub fn unplace(self) -> Result<(), String> {
        take_out(&self.dest, RELEASE)?;
        if self.had {
            fs::rename(&self.keep, &self.dest).map_err(|e| {
                format!("the app's item table is still in {}: {e}", self.keep.display())
            })?;
        } else if self.remove_dir_if_empty {
            if let Some(dir) = self.dest.parent() {
                let _ = fs::remove_dir(dir);
            }
        }
        Ok(())
    }
}

/// Put the mod VPK into a free slot of the language folder through the app's installer.
pub fn install_mod(mod_vpk: &Path, game: &Path, lang: &str) -> Result<ModPlacement, String> {
    let seq = INSTALL_SEQ.fetch_add(1, Ordering::Relaxed);
    // the installer keeps downloads and backups somewhere: for one file, a folder that goes again
    let scratch = std::env::temp_dir().join(format!("d2mm-bench-{}-{seq}", std::process::id()));
    let inst = installer::Installer::new(Some(game.to_path_buf()), lang).with_user_data(&scratch);
    let placed = (|| {
        let lang_dir = inst.lang_folder()?;
        let dir_existed = lang_dir.exists();
        let gameinfo = lang_dir.join("gameinfo.gi");
        let gameinfo_existed = gameinfo.exists();
        inst.ensure_lang_folder()?;
        let created_gameinfo = !gameinfo_existed && gameinfo.exists();
        let created_dir = !dir_existed;
        let undo_lang = || {
            if created_gameinfo {
                let _ = fs::remove_file(&gameinfo);
            }
            if created_dir {
                let _ = fs::remove_dir(&lang_dir);
            }
        };
        let pak = match inst.allocate_pak(&mut inst.used_pak_names()?, true) {
            Ok(p) => p,
            Err(e) => {
                undo_lang();
                return Err(e);
            }
        };
        let to = lang_dir.join(pak);
        let bytes = match read_file(mod_vpk) {
            Ok(b) => b,
            Err(e) => {
                undo_lang();
                return Err(e);
            }
        };
        if let Err(e) = file_tx::write_into(&bytes, &to, None) {
            undo_lang();
            return Err(format!("{}: {e}", to.display()));
        }
        Ok::<_, String>(ModPlacement {
            file: to,
            created_gameinfo,
            created_dir,
        })
    })();
    let _ = fs::remove_dir_all(&scratch);
    placed
}

/// The pak the table goes in: a VPK as given, or a text table packed as the one file the app's
/// deploy writes.
pub fn schema_pak(file: &Path) -> Result<Vec<u8>, String> {
    let data = read_file(file)?;
    if data.len() >= 4 && u32::from_le_bytes([data[0], data[1], data[2], data[3]]) == VPK_MAGIC {
        return Ok(data);
    }
    let head = &data[..data.len().min(4096)];
    if !head.windows(12).any(|w| w == b"\"items_game\"") {
        return Err(format!(
            "bench: {} is neither a VPK nor an items_game.txt",
            file.display()
        ));
    }
    Ok(vpk::build(&[entry_at(TABLE, data.into())]))
}

/// A rename that answers whether there was anything to rename.
fn move_if_there(from: &Path, to: &Path) -> Result<bool, String> {
    match fs::rename(from, to) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(format!("{} -> {}: {e}", from.display(), to.display())),
    }
}

/// Check the search-path patch state, healing an unsigned/outdated patch when `heal` is given
/// (safe mode off in the app, with the app's patch backup directory).
pub fn patch_state(game: &Path, heal: Option<&Path>) -> Result<patcher::PatchState, String> {
    let mut st = patcher::state(game, Some(patcher::FOLDER))?;
    if let Some(backups) =
        heal.filter(|_| st.patched && (st.outdated || (st.signable && !st.signed)))
    {
        patcher::apply(game, patcher::FOLDER, backups)?;
        st = patcher::state(game, Some(patcher::FOLDER))?;
    }
    Ok(st)
}

/// Put the item table into `game/dota_mods/pak01_dir.vpk` for the run, returning a handle that
/// restores what was there.
pub fn place_schema(
    file: &Path,
    game: &Path,
    heal: Option<&Path>,
) -> Result<SchemaPlacement, String> {
    let st = patch_state(game, heal)?;
    if !st.patched || (st.signable && !st.signed) {
        return Err(
            "bench: --schema needs the search-path patch in the game: turn safe mode off in the app once, then run the bench again"
                .into(),
        );
    }
    let pak = schema_pak(file)?;
    let dir = game.join(patcher::FOLDER);
    let dest = dir.join("pak01_dir.vpk");
    let keep = PathBuf::from(format!("{}.bench-kept", dest.display()));
    let dir_existed = dir.exists();
    fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    // Moved, not asked about first: the rename says whether the file was there, so nothing can come
    // or go between a check and the move. A kept one from a run that died is the app's: it goes
    // back before this run takes its place.
    move_if_there(&keep, &dest)?;
    let had = move_if_there(&dest, &keep)?;
    let write_res = (|| {
        let mut f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&dest)?;
        f.write_all(&pak)
    })();
    if let Err(e) = write_res {
        let _ = fs::remove_file(&dest);
        if had {
            let _ = fs::rename(&keep, &dest);
        } else if !dir_existed {
            let _ = fs::remove_dir(&dir);
        }
        return Err(format!("{}: {e}", dest.display()));
    }
    Ok(SchemaPlacement {
        dest,
        keep,
        had,
        remove_dir_if_empty: !dir_existed,
    })
}
