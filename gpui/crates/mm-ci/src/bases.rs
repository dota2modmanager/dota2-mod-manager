//! The arcana bases from the command line: whether one carries a stock model where a part of its own
//! belongs (base-parts), the signed list of their repository (arcana-bases-manifest), and each packed
//! with VPKTool for people to try by hand (pack-arcana-vpks).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use ed25519_dalek::{Signer, SigningKey};
use mm_core::item_visuals::{item_visuals, ItemVisuals};
use mm_core::{catalog_signature, data, game_base, js, resource, schema, vpk};
use serde_json::{json, Map, Value};
use sha1::{Digest, Sha1};

use modkit::game::{items_game, pak01, read_file, read_game, write_file};
use crate::RUN;
use modkit::parts::parse_args;
use crate::Out;

fn compiled(model: &str) -> String {
    format!("{}_c", model.to_lowercase().replace('\\', "/"))
}

/// The materials a compiled model names; a file that cannot be read names none.
fn materials(file: Option<&[u8]>) -> Vec<String> {
    let named = file.and_then(|f| resource::references(f).ok()).unwrap_or_default();
    named.into_iter().filter(|r| r.ends_with(".vmat")).collect()
}

fn short(materials: &[String]) -> String {
    let bare: Vec<&str> = materials.iter().map(|m| m.strip_prefix("materials/").unwrap_or(m)).collect();
    if bare.is_empty() { "-".into() } else { bare.join(", ") }
}

/// What a base's model at a stock path is: it names no material (a persona's hidden slot), every
/// material it names is one the game's stock model names, or it names some other one.
pub fn kind_of(have: &[String], stock: &[String]) -> &'static str {
    if have.is_empty() {
        "empty"
    } else if have.iter().all(|m| stock.contains(m)) {
        "stock"
    } else {
        "own"
    }
}

/// base-parts [--bases <hero-base-fixes/src>] [--game <dir>]: which arcana bases carry a stock model
/// at the path of one of their own parts. A pick of a base's part leaves the base's file at that
/// slot's stock path: the base is meant to have the part, fixed, there. Planetfall's had
/// Earthshaker's stock totem and bracers instead, compiled before Valve split the set into pieces,
/// so Planetfall Weapon and Bracers showed up in game as the stock red ones (2026-12-14).
///
/// The bases are the ones the app makes from the game's own files; `--bases` reads a checkout of
/// their old repository instead. A stock model at the slot of one of the base's parts is a problem,
/// and the run exits 1. Nothing is written.
pub fn base_parts(args: &[String], out: Out) -> Result<u8, String> {
    let opts = parse_args(args, &[]);
    let (_, index) = pak01(opts.text("game"))?;
    let text = items_game(&index)?;
    let say = |e: mm_core::kv::KvError| e.to_string();
    // a weapon's slot is the table's default, so most stock weapons and many parts write none
    let slot_of = |slot: &str| if slot.is_empty() { "weapon".to_string() } else { slot.to_string() };

    // every hero's stock items: their slot and model, as the table has them
    let mut stock: HashMap<String, Vec<(String, String)>> = HashMap::new();
    for i in schema::list_items(&text).map_err(say)?.iter().filter(|i| i.prefab == "default_item" && !i.model.is_empty()) {
        for hero in item_visuals(&text, &i.id).map_err(say)?.map(|v| v.heroes).unwrap_or_default() {
            let hero = hero.strip_prefix("npc_dota_hero_").unwrap_or(&hero).to_string();
            stock.entry(hero).or_default().push((slot_of(&i.slot), compiled(&i.model)));
        }
    }

    let mut problems = 0;
    for base in data::arcana_bases() {
        let files: HashMap<String, Vec<u8>> = match opts.text("bases") {
            Some(dir) => {
                let dir = Path::new(dir).join(&base.id);
                if !dir.exists() {
                    tell!(out, "{}: no folder in {}", base.id, opts.text("bases").unwrap_or(""));
                    continue;
                }
                let models = stock.get(&base.hero).into_iter().flatten().map(|(_, model)| model);
                let there = models.filter(|m| dir.join(m).exists()).map(|m| Ok((m.clone(), read_file(&dir.join(m))?)));
                there.collect::<Result<_, String>>()?
            }
            None => match game_base::game_base_from(&index, &base.id, None) {
                Ok(entries) => entries.iter().map(|e| (e.path().to_lowercase(), e.data.to_vec())).collect(),
                Err(e) => {
                    tell!(out, "{}: {e}", base.id);
                    continue;
                }
            },
        };
        let parts: Vec<ItemVisuals> =
            base.parts.iter().filter_map(|id| item_visuals(&text, id).transpose()).collect::<Result<_, _>>().map_err(say)?;
        let mut lines = Vec::new();
        for (slot, model) in stock.get(&base.hero).into_iter().flatten() {
            let Some(file) = files.get(model) else { continue };
            let game = read_game(&index, model)?;
            let have = materials(Some(file));
            let kind = kind_of(&have, &materials(game.as_deref()));
            let mine: Vec<&ItemVisuals> = parts.iter().filter(|p| slot_of(&p.slot) == *slot).collect();
            let bad = kind == "stock" && !mine.is_empty();
            problems += usize::from(bad);
            let who = if mine.is_empty() {
                "no part: a pick goes over it".to_string()
            } else {
                format!("part {}", mine.iter().map(|p| format!("{} {}", p.id, p.name)).collect::<Vec<_>>().join(", "))
            };
            let mark = if bad { "STOCK!" } else { kind };
            lines.push(format!("  {mark:<6} {slot:<9} {model}  ({who})"));
            let same = if game.as_ref() == Some(file) { "  (the game's own file)" } else { "" };
            lines.push(format!("         names {}{same}", short(&have)));
            if bad {
                for p in &mine {
                    let own = read_game(&index, &compiled(&p.model))?;
                    lines.push(format!("         {}'s own model names {}", p.id, short(&materials(own.as_deref()))));
                }
            }
        }
        tell!(out, "{} ({}, parts {})", base.id, base.hero, base.parts.join(" "));
        tell!(out, "{}", if lines.is_empty() { "  nothing at a stock item path".to_string() } else { lines.join("\n") });
    }
    if problems > 0 {
        tell!(out, "\n{problems} part path(s) carry the stock model: a pick of that part shows the stock item in game");
    } else {
        tell!(out, "\nno base has a stock model at a part's path");
    }
    Ok(u8::from(problems > 0))
}

/// Base64 SPKI of the ed25519 key the bases' manifest is signed with, which a 5.x app checks it
/// against. J0nathan550 holds the private half. Not the catalog's key: that one belongs to the
/// catalog's author, and the bases are not his to vouch for.
const BASES_PUBLIC_KEY: &str = "MCowBQYDK2VwAyEAAzqINyzZu0s84UbXXU+9uRuN0Z8IH7TO2oSCMO0tcMU=";

/// git's hash of a file: what the repository's tree names it by.
pub fn blob_sha(data: &[u8]) -> String {
    let mut sha = Sha1::new();
    sha.update(format!("blob {}\0", data.len()));
    sha.update(data);
    crate::hex(&sha.finalize())
}

/// Whether the app takes a file of a base out of the list: a plain path under models/, materials/ or
/// particles/, named by a git hash.
pub fn is_listed(rel: &str, sha: &str) -> bool {
    let low = rel.to_lowercase();
    ["models/", "materials/", "particles/"].iter().any(|r| low.starts_with(r))
        && !rel.contains(['\\', ':'])
        && rel.split('/').all(|s| !matches!(s, "" | "." | ".."))
        && sha.len() == 40
        && sha.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// An ed25519 private key out of its PEM file (PKCS#8, as `mm-ci sign-catalog --keygen` writes).
pub fn private_key(pem: &str) -> Option<SigningKey> {
    let body: String = pem.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with("-----")).collect();
    let der = js::base64_decode(&body);
    // the algorithm's id, then the key in an octet string inside an octet string
    const HEAD: [u8; 9] = [0x06, 0x03, 0x2b, 0x65, 0x70, 0x04, 0x22, 0x04, 0x20];
    let at = der.windows(HEAD.len()).position(|w| w == HEAD)? + HEAD.len();
    let seed: [u8; 32] = der.get(at..at + 32)?.try_into().ok()?;
    Some(SigningKey::from_bytes(&seed))
}

/// The manifest of the bases under `src`: each base with git's hash of each of its files, the VPK
/// of them left out.
pub fn manifest_of(src: &Path, out: Out) -> Result<(String, Vec<String>), String> {
    fn walk(dir: &Path, prefix: &str, files: &mut Vec<(String, PathBuf)>) -> Result<(), String> {
        for e in js::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))? {
            let rel = format!("{prefix}{}", e.file_name().to_string_lossy());
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                walk(&e.path(), &format!("{rel}/"), files)?;
            } else {
                files.push((rel, e.path()));
            }
        }
        Ok(())
    }
    let mut ids = js::dir_names(src);
    ids.retain(|id| src.join(id).is_dir());
    ids.sort_by(|a, b| js::cmp_utf16(a, b));
    let mut bases = Map::new();
    let mut dropped = Vec::new();
    for id in ids {
        let mut found = Vec::new();
        walk(&src.join(&id), "", &mut found)?;
        found.sort_by(|a, b| js::cmp_utf16(&a.0, &b.0));
        let mut files = Map::new();
        for (rel, path) in found {
            if !rel.contains('/') && rel.to_lowercase().ends_with(".vpk") {
                continue;
            }
            files.insert(rel, json!(blob_sha(&read_file(&path)?)));
        }
        tell!(out, "{id}: {} files", files.len());
        let named = !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
        if !named || !files.iter().all(|(rel, sha)| is_listed(rel, sha.as_str().unwrap_or(""))) {
            dropped.push(id.clone());
        }
        bases.insert(id, Value::Object(files));
    }
    Ok((format!("{}\n", js::stringify(&json!({ "bases": bases }), " ")), dropped))
}

/// arcana-bases-manifest <checkout of hero-base-fixes> <key.pem>: manifest.json and
/// manifest.json.sig written into the checkout. A 5.x app takes no other list of the bases, and
/// takes this one only with a good signature against BASES_PUBLIC_KEY: so it is written from the
/// files and signed in the same step, and the two cannot go up in different commits.
pub fn manifest(args: &[String], out: Out) -> Result<u8, String> {
    let (Some(root), Some(key)) = (args.first().map(Path::new), args.get(1).map(Path::new)) else {
        return Err(format!("usage: {RUN} arcana-bases-manifest <checkout with a src/ folder of bases> <private key .pem>"));
    };
    if !root.join("src").exists() || !key.exists() {
        return Err(format!("usage: {RUN} arcana-bases-manifest <checkout with a src/ folder of bases> <private key .pem>"));
    }
    let signer = private_key(&String::from_utf8_lossy(&read_file(key)?))
        .ok_or_else(|| format!("{} is not an ed25519 private key in PEM", key.display()))?;
    let (text, dropped) = manifest_of(&root.join("src"), out)?;
    let sig = base64_of(&signer.sign(text.as_bytes()).to_bytes());
    // checked as the app will check it: a key that is not the pinned one's pair is caught here, not
    // by every user's app refusing the push
    if !catalog_signature::verify(text.as_bytes(), &sig, BASES_PUBLIC_KEY) {
        return Err(format!("\n{} is not the key the app checks against (BASES_PUBLIC_KEY). Nothing written.", key.display()));
    }
    if !dropped.is_empty() {
        mm_core::say!("\nthe app will leave files of these out (only models/, materials/, particles/): {}", dropped.join(", "));
    }
    write_file(&root.join("manifest.json"), text.as_bytes())?;
    write_file(&root.join("manifest.json.sig"), format!("{sig}\n").as_bytes())?;
    tell!(out, "\nwrote and signed {}", root.join("manifest.json").display());
    Ok(0)
}

pub fn base64_of(data: &[u8]) -> String {
    const SET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for c in data.chunks(3) {
        let n = c.iter().fold(0u32, |n, b| (n << 8) | u32::from(*b)) << (8 * (3 - c.len()));
        for i in 0..4 {
            out.push(if i <= c.len() { SET[(n >> (18 - 6 * i)) as usize & 63] as char } else { '=' });
        }
    }
    out
}

const TIMEOUT: Duration = Duration::from_secs(10 * 60);

/// Is this the archive VPKTool leaves (pakNN_dir.vpk)?
fn is_pak(name: &str) -> bool {
    let low = name.to_lowercase();
    let digits = low.strip_prefix("pak").and_then(|n| n.strip_suffix("_dir.vpk"));
    digits.is_some_and(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()))
}

fn copy_tree(from: &Path, to: &Path) -> Result<usize, String> {
    let say = |e: std::io::Error| format!("{}: {e}", from.display());
    std::fs::create_dir_all(to).map_err(say)?;
    let mut n = 0;
    for e in js::read_dir(from).map_err(say)? {
        let to = to.join(e.file_name());
        if e.file_type().is_ok_and(|t| t.is_dir()) {
            n += copy_tree(&e.path(), &to)?;
        } else {
            std::fs::copy(e.path(), to).map_err(say)?;
            n += 1;
        }
    }
    Ok(n)
}

/// VPKTool run in its folder; its exit code.
fn run_tool(exe: &Path, dir: &Path) -> Result<Option<i32>, String> {
    // Start-Process gives it a console of its own with real handles; started from here it gets ours,
    // or NUL, which rich takes for a redirect and crashes on. The path goes in through the
    // environment and the script is a constant: `cmd /c start` parsed the path as a command line, so
    // a folder with an & in its name would have run what came after it.
    const SCRIPT: &str = "$p = Start-Process -FilePath $env:VPKTOOL_EXE -WorkingDirectory $env:VPKTOOL_DIR -PassThru -Wait; exit $p.ExitCode";
    let mut child = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", SCRIPT])
        .current_dir(dir)
        .env("VPKTOOL_EXE", exe)
        .env("VPKTOOL_DIR", dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("powershell.exe: {e}"))?;
    let started = Instant::now();
    loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            return Ok(status.code());
        }
        if started.elapsed() > TIMEOUT {
            let _ = (child.kill(), child.wait());
            return Err(format!("VPKTool still running after {} min", TIMEOUT.as_secs() / 60));
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

fn pack_one(src: &Path, tool: &Path, exe: &Path) -> Result<(String, usize), String> {
    let folders: Vec<String> = js::dir_names(src).into_iter().filter(|n| src.join(n).is_dir()).collect();
    if folders.is_empty() {
        return Err("no folders to pack".into());
    }
    let mut files = 0;
    for f in &folders {
        files += copy_tree(&src.join(f), &tool.join(f))?;
    }
    let remove = |p: PathBuf| {
        let gone = if p.is_dir() { std::fs::remove_dir_all(&p) } else { std::fs::remove_file(&p) };
        gone.map_err(|e| format!("{}: {e}", p.display()))
    };
    let code = run_tool(exe, tool)?;
    let left: Vec<String> = js::dir_names(tool).into_iter().filter(|n| Some(n.as_str()) != exe.file_name().and_then(|f| f.to_str())).collect();
    let paks: Vec<&String> = left.iter().filter(|n| is_pak(n)).collect();
    if code != Some(0) || paks.len() != 1 || left.len() != 1 {
        // the tool's folder goes back to just the exe, so the next base starts clean
        for n in &left {
            remove(tool.join(n))?;
        }
        let what = if left.is_empty() { "nothing".to_string() } else { left.join(", ") };
        return Err(format!("VPKTool exited {}, left {what}", code.map_or("early".into(), |c| c.to_string())));
    }
    let pak = paks[0].clone();
    let made = tool.join(&pak);
    let held = vpk::read_index_file(&made).and_then(|b| vpk::list_entries(&b)).map_err(|e| e.to_string())?.len();
    if held != files {
        remove(made)?;
        return Err(format!("the VPK has {held} files, the folder {files}"));
    }
    for old in js::dir_names(src).into_iter().filter(|n| is_pak(n)) {
        remove(src.join(old))?;
    }
    let to = src.join(&pak);
    // the tool and the bases can be on two drives, where a rename is refused
    if std::fs::rename(&made, &to).is_err() {
        std::fs::copy(&made, &to).map_err(|e| format!("{}: {e}", to.display()))?;
        remove(made)?;
    }
    Ok((pak, files))
}

/// pack-arcana-vpks [--src <dir>] [--tool <dir>] [name...]: every arcana base under the "to compile"
/// folder packed with VPKTool, one at a time: its folders copied next to VPKTool.exe, the tool run,
/// and the pakNN_dir.vpk it leaves moved into the base's own folder.
///
/// VPKTool packs whatever folders sit beside it and deletes them, so its folder has to hold nothing
/// but the exe when a base goes in, or one base's VPK would carry another's files. Each VPK is
/// checked against the folder it was made from: the same number of files, or nothing is replaced.
pub fn pack_vpks(args: &[String], out: Out) -> Result<u8, String> {
    let opts = parse_args(args, &[]);
    let src = Path::new(opts.text("src").unwrap_or("C:/Apps/to compile"));
    let tool = Path::new(opts.text("tool").unwrap_or("C:/Apps/VPKTool-Win"));
    let exe = tool.join("VPKTool.exe");
    if !exe.exists() {
        return Err(format!("no VPKTool.exe in {}", tool.display()));
    }
    let stray: Vec<String> = js::dir_names(tool).into_iter().filter(|n| n != "VPKTool.exe").collect();
    if !stray.is_empty() {
        return Err(format!("{} must hold only VPKTool.exe; move these out first: {}", tool.display(), stray.join(", ")));
    }
    let bases = if opts.words.is_empty() {
        js::dir_names(src).into_iter().filter(|n| src.join(n).is_dir()).collect()
    } else {
        opts.words.clone()
    };
    let mut failed = 0;
    for name in &bases {
        match pack_one(&src.join(name), tool, &exe) {
            Ok((pak, files)) => tell!(out, "{name}: {pak}, {files} files"),
            Err(e) => {
                failed += 1;
                tell!(out, "{name}: FAILED, {e}");
            }
        }
    }
    if failed > 0 {
        tell!(out, "\n{failed} of {} failed", bases.len());
    } else {
        tell!(out, "\nall {} packed", bases.len());
    }
    Ok(u8::from(failed > 0))
}

/// The paths a base has files at, lower case.
pub fn base_paths(index: &vpk::Index, id: &str) -> Option<HashSet<String>> {
    game_base::game_base_from(index, id, None).ok().map(|e| e.iter().map(|e| e.path().to_lowercase()).collect())
}
