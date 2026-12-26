//! Throwaway Dota 2 game tree, archives, and safe filesystem helpers shared by `sandbox` and `e2e`.

use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use sha1::{Digest as _, Sha1};
use sha2::Sha256;

use crate::game::write_file;

pub const SCHEMA_REL: &str = "scripts/items/items_game.txt";

// Valve's own SearchPaths block. patcher.rs reads this out of gameinfo.gi to build the
// patched branch file, and the language line is what makes dota_<audio lang> mount at all
// (measured 2026-07-30) - so it has to be verbatim, not paraphrased. Its key has been
// Game_AudioLanguage since build 6946 (2026-10-07); the engine no longer reads Game_Language.
pub const GAMEINFO: &str = "\"GameInfo\"
{
\tgame \t\t\"Dota 2\"
\ttitle \t\t\"Dota 2\"

\tFileSystem
\t{
\t\tSteamAppId\t\t\t\t570

\t\tSearchPaths
\t\t{
\t\t\t// These are optional language paths. They must be mounted first, which is why there are first in the list.
\t\t\t// *LANGUAGE* will be replaced with the actual language name. If not running a specific language, these paths will not be mounted
\t\t\tGame_AudioLanguage\tdota_*LANGUAGE*

\t\t\t// These are optional low-violence paths. They will only get mounted if you're in a low-violence mode.
\t\t\tGame_LowViolence\tdota_lv

\t\t\tGame\t\t\t\tdota
\t\t\tGame\t\t\t\tcore

\t\t\tMod\t\t\t\t\tdota

\t\t\tWrite\t\t\t\tdota

\t\t\tAddonRoot_AudioLanguage\tdota_*LANGUAGE*_addons

\t\t\tAddonRoot\t\t\tdota_addons

\t\t\t// Note: addon content is included in publiccontent by default.
\t\t\tPublicContent\t\tdota_core
\t\t\tPublicContent\t\tcore
\t\t}
\t}
}
";

// Vanilla branch file: no SearchPaths of its own, which is exactly the state the patcher
// expects to find before it writes one.
pub const BRANCHSPECIFIC: &str = "\"GameInfo\"
{
\tgame \t\t\"Dota 2\"
\ttitle \t\t\"Dota 2\"

\tFileSystem
\t{
\t\tSteamAppId\t\t\t\t570
\t\tBreakpadAppId\t\t\t373300
\t\tBreakpadAppId_Tools\t\t375360
\t}
}
";

// Valve's shape for a language folder (mirrors gameinfoStub in gamelang.rs).
pub fn lang_gameinfo(suffix: &str) -> String {
    format!(
        "\"GameInfo\"
{{
\tLayeredOnMod\tdota

\tFileSystem
\t{{
\t\tSearchPaths
\t\t{{
\t\t\tGame\t\t\t\tdota_{suffix}
\t\t\tGame\t\t\t\tdota
\t\t\tGame\t\t\t\tcore

\t\t\tMod\t\t\t\t\tdota_{suffix}
\t\t\tMod\t\t\t\t\tdota

\t\t\tAddonRoot\t\t\tdota_addons

\t\t\t// Note: addon content is included in publiccontent by default.
\t\t\tPublicContent\t\tcore
\t\t}}
\t}}
}}
"
    )
}

pub const BOOT_VCFG: &str = "\"boot\"
{
\t\"UILanguage\"\t\t\"english\"
\t\"AudioLanguage\"\t\t\"russian\"
}
";

// Real steam.inf shape. PatchWatcher (phase 4) watches this file and reads ClientVersion out
// of it, so the sandbox needs something parseable to bump when simulating a game update.
pub const STEAM_INF: &str = "ClientVersion=8888
ServerVersion=8888
PatchVersion=7.39c
ProductName=dota
appID=570
";

pub const APPMANIFEST: &str = "\"AppState\"
{
\t\"appid\"\t\t\"570\"
\t\"name\"\t\t\"Dota 2\"
\t\"MountedConfig\"
\t{
\t\t\"language\"\t\t\"russian\"
\t}
}
";

// Minimal but structurally real items_game.txt, used only when the real game is not
// installed. Enough for the app to parse, find an items block and patch a base item.
pub const FALLBACK_SCHEMA: &str = "\"items_game\"
{
\t\"items\"
\t{
\t\t\"1\"
\t\t{
\t\t\t\"name\"\t\t\"Default Item\"
\t\t\t\"prefab\"\t\t\"default_item\"
\t\t\t\"item_name\"\t\t\"#DOTA_Item_Default\"
\t\t\t\"used_by_heroes\"
\t\t\t{
\t\t\t\t\"npc_dota_hero_axe\"\t\t\"1\"
\t\t\t}
\t\t}
\t}
}
";

/* The Steam account the sandbox library belongs to.
 *
 * gamelang.rs takes -language from the launch options of whoever is logged in, looking first
 * at the Steam root the game path implies (sandbox/ here) and, on Windows, going on to
 * Program Files\Steam when that root has no account. With no account of its own, a sandbox run
 * on a machine where Dota starts with -language dutch (Minify sets exactly that) installed into
 * dota_dutch, and the end-to-end run watched an empty dota_russian. An account whose launch options
 * say nothing answers first and ends the search there, on every platform.
 */
pub const SANDBOX_STEAM_ID: u64 = 76_561_197_972_611_406; // 32-bit account 12345678
pub const STEAM_ID_BASE: u64 = 76_561_197_960_265_728;

pub const LOGINUSERS: &str = "\"users\"\n{\n\t\"76561197972611406\"\n\t{\n\t\t\"AccountName\"\t\t\"sandbox\"\n\t\t\"MostRecent\"\t\t\"1\"\n\t\t\"Timestamp\"\t\t\"1757894400\"\n\t}\n}\n";
pub const LOCALCONFIG: &str = "\"UserLocalConfigStore\"\n{\n\t\"Software\"\n\t{\n\t\t\"Valve\"\n\t\t{\n\t\t\t\"Steam\"\n\t\t\t{\n\t\t\t\t\"apps\"\n\t\t\t\t{\n\t\t\t\t\t\"570\"\n\t\t\t\t\t{\n\t\t\t\t\t\t\"LaunchOptions\"\t\t\"\"\n\t\t\t\t\t}\n\t\t\t\t}\n\t\t\t}\n\t\t}\n\t}\n}\n";

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    crate::hex(&h.finalize())
}

pub fn sha1_hex(bytes: &[u8]) -> String {
    let mut h = Sha1::new();
    h.update(bytes);
    crate::hex(&h.finalize())
}

// dota.signatures is a list of "<path>~SHA1:...;CRC:..." lines closed by DIGEST. The patcher
// appends its own line after DIGEST and reverts by dropping it, so the sandbox only needs a
// well-formed file with Valve's own entry for the branch file present.
pub fn signatures_for(branch_text: &str) -> String {
    let bytes = branch_text.as_bytes();
    let sha1 = sha1_hex(bytes).to_ascii_uppercase();
    let crc_le = crc32fast::hash(bytes)
        .to_le_bytes()
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<String>();
    format!(
        "...\\..\\..\\dota\\gameinfo.gi~SHA1:{};CRC:00000000\n...\\..\\..\\dota\\gameinfo_branchspecific.gi~SHA1:{sha1};CRC:{crc_le}\nDIGEST:0000000000000000000000000000000000000000\n",
        "0".repeat(40)
    )
}

/// Split a POSIX path into `(dir, name, ext_without_dot)` like Node's `path.posix.parse`.
fn posix_parse(file: &str) -> (&str, &str, &str) {
    let trimmed = file.trim_end_matches('/');
    let (dir, base) = match trimmed.rfind('/') {
        Some(0) => ("/", &trimmed[1..]),
        Some(i) => (&trimmed[..i], &trimmed[i + 1..]),
        None => ("", trimmed),
    };
    let (name, ext) = match base.rfind('.') {
        Some(dot) if dot > 0 => (&base[..dot], &base[dot + 1..]),
        _ => (base, ""),
    };
    (dir, name, ext)
}

/// A single-file VPK v2 with these files in it: `&[("folder/name.ext", bytes)]`.
/// Kept byte-identical to the former `vpk()` in `e2e-sandbox.mjs` so fixture hashes do not drift.
pub fn vpk_bytes(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut tree = Vec::new();
    let mut data = Vec::new();
    let mut offset: u32 = 0;
    // one file to a branch: longer than a grouped tree, and read the same
    for &(file, bytes) in files {
        let (dir, name, ext) = posix_parse(file);
        tree.extend_from_slice(ext.as_bytes());
        tree.push(0);
        tree.extend_from_slice(if dir.is_empty() { b" " } else { dir.as_bytes() });
        tree.push(0);
        tree.extend_from_slice(name.as_bytes());
        tree.push(0);
        tree.extend_from_slice(&crc32fast::hash(bytes).to_le_bytes());
        tree.extend_from_slice(&0u16.to_le_bytes());
        tree.extend_from_slice(&0x7fffu16.to_le_bytes()); // the data is in this file
        tree.extend_from_slice(&offset.to_le_bytes());
        tree.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
        tree.extend_from_slice(&0xffffu16.to_le_bytes());
        tree.push(0);
        tree.push(0);
        data.extend_from_slice(bytes);
        offset += bytes.len() as u32;
    }
    tree.push(0);

    let mut out = Vec::with_capacity(28 + tree.len() + data.len());
    out.extend_from_slice(&0x55aa_1234u32.to_le_bytes());
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(tree.len() as u32).to_le_bytes());
    out.extend_from_slice(&offset.to_le_bytes());
    out.extend_from_slice(&[0u8; 12]);
    out.extend_from_slice(&tree);
    out.extend_from_slice(&data);
    out
}

/// A zip of one file, stored, dated 1 January 2026: the same bytes on every run and every machine.
pub fn zip_of(name: &str, bytes: &[u8]) -> Vec<u8> {
    let title = name.as_bytes();
    let mut common = [0u8; 26];
    common[0..2].copy_from_slice(&20u16.to_le_bytes()); // needs version 2.0
    let date: u16 = ((2026 - 1980) << 9) | (1 << 5) | 1;
    common[8..10].copy_from_slice(&date.to_le_bytes());
    common[10..14].copy_from_slice(&crc32fast::hash(bytes).to_le_bytes());
    common[14..18].copy_from_slice(&(bytes.len() as u32).to_le_bytes());
    common[18..22].copy_from_slice(&(bytes.len() as u32).to_le_bytes());
    common[22..24].copy_from_slice(&(title.len() as u16).to_le_bytes());

    let mut local = Vec::with_capacity(4 + common.len() + title.len() + bytes.len());
    local.extend_from_slice(b"PK\x03\x04");
    local.extend_from_slice(&common);
    local.extend_from_slice(title);
    local.extend_from_slice(bytes);

    let mut central = Vec::with_capacity(6 + common.len() + 14 + title.len());
    central.extend_from_slice(b"PK\x01\x02\x14\x00");
    central.extend_from_slice(&common);
    central.extend_from_slice(&[0u8; 14]);
    central.extend_from_slice(title);

    let mut end = [0u8; 22];
    end[0..4].copy_from_slice(b"PK\x05\x06");
    end[8..10].copy_from_slice(&1u16.to_le_bytes());
    end[10..12].copy_from_slice(&1u16.to_le_bytes());
    end[12..16].copy_from_slice(&(central.len() as u32).to_le_bytes());
    end[16..20].copy_from_slice(&(local.len() as u32).to_le_bytes());

    let mut out = Vec::with_capacity(local.len() + central.len() + end.len());
    out.extend_from_slice(&local);
    out.extend_from_slice(&central);
    out.extend_from_slice(&end);
    out
}

/// JavaScript's `encodeURIComponent`: leaves RFC 2396 unreserved + `! ~ * ' ( )` unescaped.
pub fn encode_uri_component(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        let keep = b.is_ascii_alphanumeric()
            || matches!(
                b,
                b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')'
            );
        if keep {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Write `sandbox/userdata/<account>/config/localconfig.vdf` and `sandbox/config/loginusers.vdf`.
pub fn seed_steam_account(sandbox: &Path, user_data: &Path) -> Result<(), String> {
    let account = (SANDBOX_STEAM_ID - STEAM_ID_BASE).to_string();
    write_file(
        &user_data
            .join(&account)
            .join("config")
            .join("localconfig.vdf"),
        LOCALCONFIG.as_bytes(),
    )?;
    write_file(
        &sandbox.join("config").join("loginusers.vdf"),
        LOGINUSERS.as_bytes(),
    )?;
    Ok(())
}

/// True for symlinks and (on Windows) directory junctions / reparse points, so tree walks never
/// cross into a linked real-game directory.
fn is_link_meta(meta: &fs::Metadata) -> bool {
    if meta.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
        if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return true;
        }
    }
    false
}

/// Remove a file or directory tree without ever following a symlink or junction.
pub fn remove_tree_no_follow(path: &Path) -> Result<(), String> {
    let meta = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    if is_link_meta(&meta) {
        if meta.is_dir() {
            fs::remove_dir(path).map_err(|e| format!("{}: {e}", path.display()))?;
        } else {
            fs::remove_file(path).map_err(|e| format!("{}: {e}", path.display()))?;
        }
        return Ok(());
    }
    if meta.is_dir() {
        let entries = fs::read_dir(path).map_err(|e| format!("{}: {e}", path.display()))?;
        for entry in entries {
            let entry = entry.map_err(|e| format!("{}: {e}", path.display()))?;
            remove_tree_no_follow(&entry.path())?;
        }
        fs::remove_dir(path).map_err(|e| format!("{}: {e}", path.display()))?;
    } else {
        fs::remove_file(path).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(())
}

/// Like Node's `rmSync(dir, { recursive: true, force: true, maxRetries: 5, retryDelay: 500 })`,
/// without following links.
pub fn remove_tree_retry(path: &Path, attempts: usize, delay: Duration) -> Result<(), String> {
    let mut last = Ok(());
    for i in 0..attempts.max(1) {
        match remove_tree_no_follow(path) {
            Ok(()) => return Ok(()),
            Err(e) => {
                last = Err(e);
                if i + 1 < attempts {
                    thread::sleep(delay);
                }
            }
        }
    }
    last
}

/// Recursively copy a directory without following symlinks or junctions.
pub fn copy_tree_no_follow(src: &Path, dst: &Path) -> Result<(), String> {
    let meta = fs::symlink_metadata(src).map_err(|e| format!("{}: {e}", src.display()))?;
    if is_link_meta(&meta) {
        return Ok(());
    }
    if meta.is_dir() {
        fs::create_dir_all(dst).map_err(|e| format!("{}: {e}", dst.display()))?;
        let entries = fs::read_dir(src).map_err(|e| format!("{}: {e}", src.display()))?;
        for entry in entries {
            let entry = entry.map_err(|e| format!("{}: {e}", src.display()))?;
            copy_tree_no_follow(&entry.path(), &dst.join(entry.file_name()))?;
        }
    } else {
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        fs::copy(src, dst).map_err(|e| format!("{}: {e}", src.display()))?;
    }
    Ok(())
}

/// Find the repository root (holding `package.json` and `gpui/Cargo.toml`) starting from cwd,
/// then from the running executable.
pub fn repo_root() -> Result<PathBuf, String> {
    let is_root =
        |p: &Path| p.join("package.json").is_file() && p.join("gpui").join("Cargo.toml").is_file();
    if let Ok(cwd) = std::env::current_dir() {
        for dir in cwd.ancestors() {
            if is_root(dir) {
                return Ok(dir.to_path_buf());
            }
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        for dir in exe.ancestors() {
            if is_root(dir) {
                return Ok(dir.to_path_buf());
            }
        }
    }
    Err("repository root not found (run from the repository root)".into())
}

pub fn package_version(root: &Path) -> Result<String, String> {
    let path = root.join("package.json");
    let raw = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let val: serde_json::Value =
        serde_json::from_str(&raw).map_err(|e| format!("{}: {e}", path.display()))?;
    val["version"]
        .as_str()
        .map(String::from)
        .ok_or_else(|| format!("{}: missing version", path.display()))
}

/// Format bytes as megabytes to 1 decimal place matching JS `(bytes / 1024 / 1024).toFixed(1)`
/// (half away from zero).
pub fn format_mb(bytes: u64) -> String {
    let tenths = ((bytes as f64 / 1024.0 / 1024.0) * 10.0).round() as u64;
    format!("{}.{}", tenths / 10, tenths % 10)
}
