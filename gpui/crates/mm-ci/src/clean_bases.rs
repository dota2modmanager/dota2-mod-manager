//! Strips a compiled arcana base (`game/dota_addons/<name>`) down to what the base is for: the
//! hero's models with their animations, its materials and textures, and its particles.
//!
//! Everything else is either the editor's own bookkeeping (`tools_thumbnail_cache`,
//! `tools_asset_info`), something the app already writes for every pick at once (soundevents,
//! panorama pictures), or a particle every hero in the match uses (Blink Dagger, stuns, item
//! effects, the engine's error particle).
//!
//! Usage: `mm-ci clean-arcana-bases [--root <game/dota_addons>] [--apply] [name...]`
//! With no names, every addon without an `addoninfo.txt` (Valve's own all have one). Without
//! `--apply` it only lists what it would take out. With `--apply` the files are moved to
//! `<root>/../dota_addons_removed/<name>/`, not deleted, so a mistake costs a move back and not a
//! recompile.

use std::fs;
use std::path::{Path, PathBuf};

use indexmap::IndexMap;

use crate::Out;

pub const DEFAULT_ROOT: &str = "D:/SteamLibrary/steamapps/common/dota 2 beta/game/dota_addons";

const KEPT_ROOTS: [&str; 3] = ["models/", "materials/", "particles/"];

/// Particles every hero uses: `items_fx..items5_fx`, generic stuns and buffs, the error particle,
/// and the placeholders item modifiers draw at.
fn is_shared_particle(rel: &str) -> bool {
    let Some(rest) = rel.strip_prefix("particles/") else {
        return false;
    };
    let Some((seg, _)) = rest.split_once('/') else {
        return false;
    };
    if matches!(
        seg,
        "generic_gameplay" | "error" | "ability_modifier_placeholder"
    ) {
        return true;
    }
    seg.starts_with("items")
        && seg.ends_with("_fx")
        && seg.len() >= 8
        && seg[5..seg.len() - 3].bytes().all(|b| b.is_ascii_digit())
}

/// Why a file goes, or `None` when it stays. `rel` is lower case with forward slashes.
pub fn reason_to_remove(rel: &str) -> Option<&str> {
    if !KEPT_ROOTS.iter().any(|r| rel.starts_with(r)) {
        return Some(rel.split('/').next().unwrap_or(rel));
    }
    if is_shared_particle(rel) {
        return Some("shared particle");
    }
    None
}

fn sorted_entries(dir: &Path) -> Result<Vec<fs::DirEntry>, String> {
    let mut entries = Vec::new();
    for entry in fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))? {
        entries.push(entry.map_err(|e| format!("{}: {e}", dir.display()))?);
    }
    entries.sort_by_key(|e| e.file_name());
    Ok(entries)
}

fn walk(dir: &Path, base: &Path, out: &mut Vec<String>) -> Result<(), String> {
    for entry in sorted_entries(dir)? {
        let full = entry.path();
        let kind = entry
            .file_type()
            .map_err(|e| format!("{}: {e}", full.display()))?;
        if kind.is_dir() {
            walk(&full, base, out)?;
        } else {
            let rel = full
                .strip_prefix(base)
                .map_err(|e| format!("{}: {e}", full.display()))?;
            out.push(rel.to_string_lossy().replace('\\', "/"));
        }
    }
    Ok(())
}

/// Empty folders left behind, deepest first, the addon's own folder kept.
fn prune_empty(dir: &Path, top: &Path) -> Result<(), String> {
    for entry in sorted_entries(dir)? {
        let full = entry.path();
        let kind = entry
            .file_type()
            .map_err(|e| format!("{}: {e}", full.display()))?;
        if kind.is_dir() {
            prune_empty(&full, top)?;
        }
    }
    if dir != top
        && fs::read_dir(dir)
            .map_err(|e| format!("{}: {e}", dir.display()))?
            .next()
            .is_none()
    {
        fs::remove_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    Ok(())
}

pub fn run(args: &[String], out: Out) -> Result<u8, String> {
    let mut root = PathBuf::from(DEFAULT_ROOT);
    let mut apply = false;
    let mut names: Vec<String> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--apply" => apply = true,
            "--root" => {
                i += 1;
                let Some(val) = args.get(i) else {
                    return Err("--root requires a folder path".into());
                };
                root = PathBuf::from(val);
            }
            other => names.push(other.to_string()),
        }
        i += 1;
    }

    if !root.exists() {
        return Err(format!("no such folder: {}", root.display()));
    }

    let addons: Vec<String> = if !names.is_empty() {
        names
    } else {
        let mut found = Vec::new();
        for entry in sorted_entries(&root)? {
            let kind = entry
                .file_type()
                .map_err(|e| format!("{}: {e}", entry.path().display()))?;
            if kind.is_dir() && !entry.path().join("addoninfo.txt").exists() {
                found.push(entry.file_name().to_string_lossy().into_owned());
            }
        }
        found
    };

    let parent = root
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let trash = parent.join("dota_addons_removed");

    let mut total = 0usize;
    for name in &addons {
        let dir = root.join(name);
        if !dir.exists() {
            tell!(out, "{name}: not found, skipped");
            continue;
        }
        let mut files = Vec::new();
        walk(&dir, &dir, &mut files)?;

        let mut gone: Vec<(String, String)> = Vec::new();
        for rel in &files {
            let lower = rel.to_lowercase();
            if let Some(why) = reason_to_remove(&lower) {
                gone.push((rel.clone(), why.to_string()));
            }
        }

        let mut by_why: IndexMap<&str, usize> = IndexMap::new();
        for (_, why) in &gone {
            *by_why.entry(why.as_str()).or_insert(0) += 1;
        }

        let kept = files.len() - gone.len();
        if gone.is_empty() {
            tell!(out, "{name}: {kept} kept, 0 out");
        } else {
            let summary: Vec<String> = by_why.iter().map(|(w, n)| format!("{w} {n}")).collect();
            tell!(
                out,
                "{name}: {kept} kept, {} out ({})",
                gone.len(),
                summary.join(", ")
            );
        }
        for (rel, why) in &gone {
            if why == "shared particle" {
                tell!(out, "    {rel}");
            }
        }

        if apply {
            for (rel, _) in &gone {
                let to = trash.join(name).join(rel);
                if let Some(p) = to.parent() {
                    fs::create_dir_all(p).map_err(|e| format!("{}: {e}", p.display()))?;
                }
                let from = dir.join(rel);
                fs::rename(&from, &to)
                    .map_err(|e| format!("{} -> {}: {e}", from.display(), to.display()))?;
            }
            prune_empty(&dir, &dir)?;
        }
        total += gone.len();
    }

    if apply {
        tell!(out, "\nmoved {total} files to {}", trash.display());
    } else {
        tell!(
            out,
            "\n{total} files would go. Run again with --apply to move them."
        );
    }
    Ok(0)
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU64, Ordering};

    use super::*;

    static SEQ: AtomicU64 = AtomicU64::new(0);

    struct TempGuard(PathBuf);
    impl Drop for TempGuard {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn temp_root(tag: &str) -> TempGuard {
        let id = SEQ.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("mm-ci-clean-{tag}-{}-{id}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        TempGuard(dir)
    }

    fn touch(path: &Path) {
        if let Some(p) = path.parent() {
            fs::create_dir_all(p).unwrap();
        }
        fs::write(path, b"x").unwrap();
    }

    #[test]
    fn reason_to_remove_matches_kept_roots_and_shared_particles() {
        assert_eq!(reason_to_remove("models/heroes/rubick/rubick.vmdl_c"), None);
        assert_eq!(
            reason_to_remove("materials/heroes/rubick/coat.vmat_c"),
            None
        );
        assert_eq!(
            reason_to_remove("particles/units/heroes/hero_rubick/arcana.vpcf_c"),
            None
        );
        assert_eq!(
            reason_to_remove("particles/items_fx/blink_dagger.vpcf_c"),
            Some("shared particle")
        );
        assert_eq!(
            reason_to_remove("particles/items5_fx/lotus.vpcf_c"),
            Some("shared particle")
        );
        assert_eq!(
            reason_to_remove("particles/generic_gameplay/generic_stunned.vpcf_c"),
            Some("shared particle")
        );
        assert_eq!(
            reason_to_remove("particles/error/error.vpcf_c"),
            Some("shared particle")
        );
        assert_eq!(
            reason_to_remove("particles/ability_modifier_placeholder/a.vpcf_c"),
            Some("shared particle")
        );
        assert_eq!(reason_to_remove("particles/itemsa_fx/custom.vpcf_c"), None);
        assert_eq!(
            reason_to_remove("soundevents/game_sounds_heroes.vsndevts_c"),
            Some("soundevents")
        );
        assert_eq!(
            reason_to_remove("tools_thumbnail_cache.bin"),
            Some("tools_thumbnail_cache.bin")
        );
    }

    #[test]
    fn dry_run_and_apply_move_files_and_prune_empty_dirs() {
        let guard = temp_root("apply");
        let addons = guard.0.join("dota_addons");
        let hero = addons.join("rubick_arcana");
        touch(&hero.join("models/heroes/rubick/body.vmdl_c"));
        touch(&hero.join("particles/units/heroes/hero_rubick/own.vpcf_c"));
        touch(&hero.join("particles/items_fx/blink.vpcf_c"));
        touch(&hero.join("soundevents/hero.vsndevts_c"));
        touch(&hero.join("tools_thumbnail_cache.bin"));
        // Valve's own addon carries addoninfo.txt and must be ignored when no names are passed.
        touch(&addons.join("dota_tutorial/addoninfo.txt"));
        touch(&addons.join("dota_tutorial/soundevents/x.vsndevts_c"));

        let mut dry_out = Vec::new();
        let code = run(
            &["--root".into(), addons.to_string_lossy().into_owned()],
            &mut dry_out,
        )
        .unwrap();
        assert_eq!(code, 0);
        let text = String::from_utf8(dry_out).unwrap();
        assert!(text.contains(
            "rubick_arcana: 2 kept, 3 out (shared particle 1, soundevents 1, tools_thumbnail_cache.bin 1)"
        ));
        assert!(text.contains("    particles/items_fx/blink.vpcf_c\n"));
        assert!(text.contains("\n3 files would go. Run again with --apply to move them.\n"));
        assert!(!text.contains("dota_tutorial"));
        assert!(hero.join("soundevents/hero.vsndevts_c").exists());

        let mut apply_out = Vec::new();
        let code = run(
            &[
                "--root".into(),
                addons.to_string_lossy().into_owned(),
                "--apply".into(),
            ],
            &mut apply_out,
        )
        .unwrap();
        assert_eq!(code, 0);
        let trash = guard.0.join("dota_addons_removed");
        assert!(String::from_utf8(apply_out)
            .unwrap()
            .contains(&format!("\nmoved 3 files to {}", trash.display())));
        assert!(hero.join("models/heroes/rubick/body.vmdl_c").exists());
        assert!(!hero.join("soundevents").exists());
        assert!(!hero.join("particles/items_fx").exists());
        assert!(trash
            .join("rubick_arcana/soundevents/hero.vsndevts_c")
            .exists());
        assert!(trash
            .join("rubick_arcana/particles/items_fx/blink.vpcf_c")
            .exists());
        // Valve's addon untouched.
        assert!(addons
            .join("dota_tutorial/soundevents/x.vsndevts_c")
            .exists());
    }

    #[test]
    fn missing_addon_is_skipped_and_missing_root_errors() {
        let guard = temp_root("missing");
        let addons = guard.0.join("dota_addons");
        fs::create_dir_all(&addons).unwrap();
        let mut out = Vec::new();
        let code = run(
            &[
                "--root".into(),
                addons.to_string_lossy().into_owned(),
                "ghost".into(),
            ],
            &mut out,
        )
        .unwrap();
        assert_eq!(code, 0);
        assert!(String::from_utf8(out)
            .unwrap()
            .starts_with("ghost: not found, skipped\n"));

        let missing = guard.0.join("does_not_exist");
        let err = run(
            &["--root".into(), missing.to_string_lossy().into_owned()],
            &mut Vec::new(),
        )
        .unwrap_err();
        assert!(err.starts_with("no such folder: "), "{err}");
    }
}
