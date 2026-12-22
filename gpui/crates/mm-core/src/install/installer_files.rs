//! The language folder's own vocabulary, shared by the installer and the modules behind it.

use regex::Regex;
use std::sync::OnceLock;

use crate::slot_zones::is_app_pak;

/// The most a merge of a multi-volume import may hold in memory.
pub const MERGE_SIZE_CAP: u64 = 1200 * 1024 * 1024;

/// What the master "mods off" switch adds to every active mod pak.
pub const MASTER_OFF: &str = ".moff";

/// The master switch off, said on its own.
pub const MASTER_MARK: &str = "dota2modmanager.moff";

/// Which files in the language folder are ours, written where another program can read it.
pub const OWNERSHIP_FILE: &str = "dota2modmanager.json";

/// A plain-text note beside the app's paks that says what they are, for whoever opens the folder.
pub const README_FILE: &str = "dota2modmanager-readme.txt";

/// What the note says: the paks named in the ownership file are the app's, not leftovers.
pub const README_BODY: &str = "DOTA 2 MOD MANAGER - PLEASE DO NOT DELETE THESE FILES BY HAND\r\n\
\r\n\
The pakNN_dir.vpk files listed in dota2modmanager.json are made and used by Dota 2 Mod Manager\r\n\
(https://dota2modmanager.com). They are not unknown files or leftovers: that includes pak64_dir.vpk\r\n\
(the clearer anti-cheat notice) and the paks the app builds itself (maps, music, menu looks, item\r\n\
table edits). Deleting one breaks the mod it belongs to.\r\n\
\r\n\
To get rid of a mod, remove it in the app (My mods). A file of the app that went missing is built\r\n\
again the next time the app starts.\r\n";

/// Whether a lowercased file name in the language folder is a note of the app's own, not a mod.
pub fn is_own_note(base_lower: &str) -> bool {
    base_lower == OWNERSHIP_FILE || base_lower == README_FILE
}

/// The game's own files in the language folder, and our notice pak: never a mod to touch.
pub fn is_official_lang_file(base_lower: &str) -> bool {
    base_lower.starts_with("pak01_")
        || base_lower == "gameinfo.gi"
        // the Workshop Tools' index of the folder
        || base_lower == "readonly_tools_asset_info.bin"
        || is_app_pak(base_lower)
}

/// What a FileTx parks next to a file it is about to replace or delete.
pub fn staged_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?i)\.[a-z0-9]+(?:-[a-z0-9]+)?\.mmtx$").unwrap())
}
