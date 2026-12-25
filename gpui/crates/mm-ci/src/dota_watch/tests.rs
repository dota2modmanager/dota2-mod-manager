//! Unit tests ported from test/dota-diff.test.js, test/dota-watch.test.js and
//! test/patch-impact.test.js, plus json-lines layout checks.

use std::path::PathBuf;

use indexmap::IndexMap;
use mm_core::vpk::{build, entry_at};
use serde_json::json;

use super::diff::{
    build_of, by_folder, by_hero, diff_lists, engine_keys, hero_of, line_diff, mod_impact, parse_pak_list,
    search_path_lines, Commit, HeroCount, LineDiff, ModImpact, PakDiff, PakSection, Report, SchemaChange,
    WatchSection,
};
use super::diff_io::vpks_in;
use super::patch_impact::{
    add_build, json_lines, json_lines_file, pending, reach, read_state, render as render_impact, LastBuild,
    ReachEntry, FORMAT,
};
use super::watch::{
    catalog_impact, critical, discord_text, issue_body, last_seen, read_catalog_paths, render_markdown,
    CatalogImpactEntry, CatalogMod, Seen,
};

const PAK_6944: &str = "\
models/heroes/pudge/pudge/pudge_model_vmorf.vtex_c CRC:00aaaaaaaa size:10
panorama/layout/hud/versus/dota_hud_versus_scene_default.vxml_c CRC:0011111111 size:20
scripts/items/items_game.txt CRC:00b9e52257 size:52330745
sounds/vo/tidehunter/tide_attack_01.vsnd_c CRC:0022222222 size:30
";

const PAK_6952: &str = "\
models/heroes/pudge/pudge/head_vmorf.vtex_c CRC:00bbbbbbbb size:11\r\n\
panorama/layout/hud/versus/dota_hud_versus_scene_default.vxml_c CRC:0033333333 size:21\r\n\
scripts/items/items_game.txt CRC:00cddb7ab1 size:52330890\r\n\
sounds/vo/tidehunter/tide_attack_01.vsnd_c CRC:0022222222 size:30\r\n";

fn gameinfo(key: &str) -> String {
    format!(
        "\"GameInfo\"\r\n{{\r\n\tFileSystem\r\n\t{{\r\n\t\tSearchPaths\r\n\t\t{{\r\n\t\t\t// These are optional language paths.\r\n\t\t\t{key}\tdota_*LANGUAGE*\r\n\r\n\t\t\tGame\t\t\t\tdota\r\n\t\t\tMod\t\t\t\t\tdota\r\n\t\t}}\r\n\t}}\r\n}}\r\n"
    )
}

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| (*x).to_string()).collect()
}

struct Temp(PathBuf);
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn temp(name: &str) -> Temp {
    let dir = std::env::temp_dir().join(format!("mm-ci-dw-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    Temp(dir)
}

// ---------- dota-diff tests ----------

#[test]
fn pak01_listing_reads_into_path_crc_size_either_line_ending() {
    let a = parse_pak_list(PAK_6944);
    let b = parse_pak_list(PAK_6952);
    assert_eq!(a.len(), 4);
    assert_eq!(b.len(), 4);
    assert_eq!(b.get("scripts/items/items_game.txt").map(String::as_str), Some("cddb7ab1:52330890"));
}

#[test]
fn diff_sorts_files_into_added_changed_removed_and_leaves_same_alone() {
    let d = diff_lists(&parse_pak_list(PAK_6944), &parse_pak_list(PAK_6952));
    assert_eq!(d.added, ["models/heroes/pudge/pudge/head_vmorf.vtex_c"]);
    assert_eq!(d.removed, ["models/heroes/pudge/pudge/pudge_model_vmorf.vtex_c"]);
    assert_eq!(
        d.modified,
        ["panorama/layout/hud/versus/dota_hud_versus_scene_default.vxml_c", "scripts/items/items_game.txt"]
    );
}

#[test]
fn changes_counted_by_folder_and_non_hero_file_counts_for_none() {
    assert_eq!(
        by_folder(&s(&["a/b/c/d.txt", "a/b/c/e.txt", "a/x/f.txt", "root.txt"]), 3),
        vec![("a/b/c".into(), 2), ("(root)".into(), 1), ("a/x".into(), 1)]
    );
    assert_eq!(hero_of("panorama/layout/hud/x.vxml_c"), None);
}

#[test]
fn changes_counted_by_hero() {
    assert_eq!(hero_of("particles/units/heroes/hero_tidehunter/x.vpcf_c").as_deref(), Some("tidehunter"));
    assert_eq!(hero_of("models/items/pudge/arcana/a.vmdl_c").as_deref(), Some("pudge"));
    let heroes = by_hero(&diff_lists(&parse_pak_list(PAK_6944), &parse_pak_list(PAK_6952)));
    assert_eq!(heroes, vec![HeroCount { hero: "Pudge".into(), added: 1, modified: 0, removed: 1 }]);
}

#[test]
fn hero_is_one_row_whatever_folder_valve_files_it_under() {
    assert_eq!(hero_of("particles/econ/items/nyx_assassin/x.vpcf_c").as_deref(), Some("nerubian_assassin"));
    assert_eq!(hero_of("models/heroes/nerubian_assassin/x.vmdl_c").as_deref(), Some("nerubian_assassin"));
    assert_eq!(hero_of("models/heroes/antimage_female/x.vmdl_c").as_deref(), Some("antimage"));
    assert_eq!(hero_of("particles/econ/items/legion/x.vpcf_c").as_deref(), Some("legion_commander"));
    assert_eq!(hero_of("models/heroes/tiny_03/tiny_03.vmdl_c").as_deref(), Some("tiny"));
    assert_eq!(hero_of("materials/models/heroes/witchdoctor/x.vtex_c").as_deref(), Some("witch_doctor"));
    let heroes = by_hero(&PakDiff {
        added: s(&[
            "models/heroes/nerubian_assassin/a.vmdl_c",
            "particles/econ/items/nyx_assassin/b.vpcf_c",
            "particles/units/heroes/hero_nyx_assassin/c.vpcf_c",
            "models/heroes/antimage/a.vmdl_c",
            "models/heroes/antimage_female/b.vmdl_c",
            "models/heroes/invoker_kid/a.vmdl_c",
        ]),
        modified: s(&["materials/models/heroes/nerubian_assassin/d.vmat_c"]),
        removed: s(&["models/items/invoker/a.vmdl_c"]),
    });
    assert_eq!(
        heroes,
        vec![
            HeroCount { hero: "Nyx Assassin".into(), added: 3, modified: 1, removed: 0 },
            HeroCount { hero: "Anti-Mage".into(), added: 2, modified: 0, removed: 0 },
            HeroCount { hero: "Invoker".into(), added: 1, modified: 0, removed: 1 },
        ]
    );
}

#[test]
fn build_6946_rename_shows_up_in_search_paths_and_comments_do_not() {
    let before = search_path_lines(Some(&gameinfo("Game_Language\t")));
    let after = search_path_lines(Some(&gameinfo("Game_AudioLanguage")));
    assert_eq!(before, s(&["Game_Language dota_*LANGUAGE*", "Game dota", "Mod dota"]));
    assert_eq!(
        line_diff(&before, &after),
        LineDiff { gone: s(&["Game_Language dota_*LANGUAGE*"]), came: s(&["Game_AudioLanguage dota_*LANGUAGE*"]) }
    );
    let comment_edit = gameinfo("Game_AudioLanguage").replace("optional", "OPTIONAL");
    assert_eq!(line_diff(&after, &search_path_lines(Some(&comment_edit))), LineDiff { gone: vec![], came: vec![] });
    assert!(search_path_lines(None).is_empty());
}

#[test]
fn engine_search_path_keys_picked_out_of_string_dump() {
    let old = "gamebin\ngame_language\ngame_lowviolence\nGameUI\nmod\naddonroot_language\nsomething else\n";
    let now = "gamebin\ngame_audiolanguage\ngame_lowviolence\ngame_uilanguage\nmod\naddonroot_audiolanguage\n";
    assert_eq!(engine_keys(Some(old)), s(&["addonroot_language", "game_language", "game_lowviolence", "mod"]));
    assert_eq!(
        line_diff(&engine_keys(Some(old)), &engine_keys(Some(now))),
        LineDiff {
            gone: s(&["addonroot_language", "game_language"]),
            came: s(&["addonroot_audiolanguage", "game_audiolanguage", "game_uilanguage"]),
        }
    );
}

#[test]
fn mod_told_which_files_valve_changed_and_removed() {
    let d = diff_lists(&parse_pak_list(PAK_6944), &parse_pak_list(PAK_6952));
    let m = s(&[
        "Panorama\\Layout\\HUD\\versus\\dota_hud_versus_scene_default.vxml_c",
        "models/heroes/pudge/pudge/pudge_model_vmorf.vtex_c",
        "models/mine/own.vmdl_c",
    ]);
    assert_eq!(
        mod_impact(&m, &d),
        ModImpact {
            modified: s(&["panorama/layout/hud/versus/dota_hud_versus_scene_default.vxml_c"]),
            removed: s(&["models/heroes/pudge/pudge/pudge_model_vmorf.vtex_c"]),
        }
    );
}

#[test]
fn mod_packs_found_in_folders_without_data_volumes_or_valve_pak01() {
    let dir = temp("vpks");
    let bytes = build(&[entry_at("a/b.txt", b"x".to_vec().into())]);
    for n in ["pak01_dir.vpk", "pak01_000.vpk", "pak30_dir.vpk", "readme.txt"] {
        std::fs::write(dir.0.join(n), &bytes).unwrap();
    }
    assert_eq!(vpks_in(std::slice::from_ref(&dir.0)).unwrap(), vec![dir.0.join("pak30_dir.vpk")]);
    assert_eq!(vpks_in(&[dir.0.join("pak01_dir.vpk")]).unwrap(), vec![dir.0.join("pak01_dir.vpk")]);
}

#[test]
fn build_number_comes_out_of_steam_inf() {
    assert_eq!(build_of(Some("ClientVersion=6952\r\nServerVersion=6952\r\n")), Some(6952));
    assert_eq!(build_of(None), None);
}

// ---------- dota-watch tests ----------

const SHA_TEST: &str = "a6e0baf1d9660000000000000000000000000000";

fn sample_report(rename: bool, branch: bool) -> Report {
    let diff = PakDiff {
        added: s(&["models/heroes/pudge/pudge/head_vmorf.vtex_c"]),
        modified: s(&[
            "panorama/layout/hud/dota_hud.vxml_c",
            "panorama/layout/hud/versus/dota_hud_versus_scene_default.vxml_c",
        ]),
        removed: s(&["models/heroes/pudge/pudge/pudge_model_vmorf.vtex_c"]),
    };
    Report {
        from: Commit { sha: "36e1e3d".into(), build: Some(6944), date: "2026-10-05T20:33:26Z".into() },
        to: Commit { sha: "a6e0baf".into(), build: Some(6952), date: "2026-10-07T17:50:35Z".into() },
        compare: "https://github.com/SteamTracking/GameTracking-Dota2/compare/36e1e3d...a6e0baf".into(),
        watch: WatchSection {
            search_paths: if rename {
                LineDiff {
                    gone: s(&["Game_Language dota_*LANGUAGE*"]),
                    came: s(&["Game_AudioLanguage dota_*LANGUAGE*"]),
                }
            } else {
                LineDiff { gone: vec![], came: vec![] }
            },
            engine_keys: if rename {
                LineDiff { gone: s(&["game_language"]), came: s(&["game_audiolanguage", "game_uilanguage"]) }
            } else {
                LineDiff { gone: vec![], came: vec![] }
            },
            branch_changed: branch,
            schema: Some(SchemaChange {
                from: Some("b9e52257:52330745".into()),
                to: Some("cddb7ab1:52330890".into()),
            }),
        },
        pak: PakSection {
            added_count: 1,
            modified_count: 2,
            removed_count: 1,
            added: vec![("models/heroes/pudge/pudge".into(), 1)],
            modified: vec![("panorama/layout/hud".into(), 2)],
            removed: vec![("models/heroes/pudge/pudge".into(), 1)],
            heroes: vec![HeroCount { hero: "pudge".into(), added: 1, modified: 0, removed: 1 }],
            removed_paths: diff.removed.clone(),
        },
        mods: None,
        diff: Some(diff),
    }
}

fn mod_paths_json() -> serde_json::Value {
    json!({
        "count": 3,
        "mods": {
            "heroes/Pudge Arcana": { "name": "Pudge Arcana", "categoryId": "heroes", "styleLabel": null, "dirs": { "models/heroes/pudge/pudge": ["pudge_model_vmorf.vtex_c", "head_vmorf.vtex_c", "pudge.vmdl_c"] } },
            "hud/Golden HUD [Dire]": { "name": "Golden HUD", "categoryId": "hud", "styleLabel": "Dire", "dirs": { "panorama/layout/hud": ["dota_hud.vxml_c"], "panorama/layout/hud/versus": ["dota_hud_versus_scene_default.vxml_c"] } },
            "trees/Pines": { "name": "Pines", "categoryId": "trees", "styleLabel": null, "dirs": { "models/props_tree": ["pine.vmdl_c"] } },
        },
    })
}

#[test]
fn issue_body_says_where_it_stopped_and_reads_it_back() {
    let body = issue_body(6952, SHA_TEST);
    assert_eq!(last_seen(Some(&body)), Some(Seen { build: 6952, sha: SHA_TEST.into() }));
    assert!(body.contains("<!-- dota-watch last=6952 sha=a6e0baf1d9660000000000000000000000000000 -->"));
    assert!(!body.contains("tools/dota-watch.mjs"));
    assert_eq!(last_seen(Some("a body somebody edited by hand")), None);
    assert_eq!(last_seen(None), None);
}

#[test]
fn catalog_file_lists_come_back_as_paths_and_reached_mods_are_counted() {
    let mp = mod_paths_json();
    let catalog = read_catalog_paths(Some(&mp));
    assert_eq!(catalog.get("trees/Pines").unwrap().paths, s(&["models/props_tree/pine.vmdl_c"]));
    let r = sample_report(true, false);
    assert_eq!(
        catalog_impact(&catalog, r.diff.as_ref().unwrap()),
        vec![
            CatalogImpactEntry {
                key: "heroes/Pudge Arcana".into(),
                name: "Pudge Arcana".into(),
                category_id: "heroes".into(),
                style_label: None,
                changed: 1,
                removed: 1,
            },
            CatalogImpactEntry {
                key: "hud/Golden HUD [Dire]".into(),
                name: "Golden HUD".into(),
                category_id: "hud".into(),
                style_label: Some("Dire".into()),
                changed: 2,
                removed: 0,
            },
        ]
    );
    assert!(read_catalog_paths(None).is_empty());
}

#[test]
fn comment_leads_with_search_paths_and_names_catalog_mods() {
    let r = sample_report(true, false);
    let mp = mod_paths_json();
    let impact = catalog_impact(&read_catalog_paths(Some(&mp)), r.diff.as_ref().unwrap());
    let md = render_markdown(&r, Some(&impact), 12, 40);
    assert!(md.find("search paths in `gameinfo.gi` changed").unwrap() < md.find("### pak01").unwrap());
    assert!(md.contains("```diff\n- Game_Language dota_*LANGUAGE*\n+ Game_AudioLanguage dota_*LANGUAGE*\n```"));
    assert!(md.contains("`-game_language` `+game_audiolanguage` `+game_uilanguage`"));
    assert!(md.contains("| Golden HUD (Dire) | hud | 2 | 0 |"));
    assert!(md.contains("Catalog mods that replace files this update changed or removed: 2"));
}

#[test]
fn without_catalog_lists_comment_says_so() {
    let md = render_markdown(&sample_report(false, false), None, 12, 40);
    assert!(md.contains("were not available"));
    assert!(md.contains("Search paths in `gameinfo.gi`: unchanged"));
}

#[test]
fn discord_hears_only_about_what_patch_is_built_from() {
    assert!(critical(&sample_report(true, false)));
    assert!(!critical(&sample_report(false, false)));
    assert!(critical(&sample_report(false, true)));
    let msg = discord_text(&sample_report(true, false), "https://example.test/issues/1#c");
    assert!(msg.starts_with(
        "Dota 6952 changed what the mod patch is built from: gameinfo.gi search paths (-Game_Language dota_*LANGUAGE*; +Game_AudioLanguage dota_*LANGUAGE*), engine search-path keys. https:"
    ));
}

// ---------- patch-impact tests ----------

fn impact_catalog() -> IndexMap<String, CatalogMod> {
    let mut map = IndexMap::new();
    map.insert(
        "huds/Old HUD".into(),
        CatalogMod {
            name: "Old HUD".into(),
            category_id: "huds".into(),
            style_label: None,
            paths: s(&["panorama/layout/hud.vxml_c", "panorama/styles/hud.vcss_c", "panorama/images/a.vtex_c"]),
        },
    );
    map.insert(
        "heroes/Lina [Fire]".into(),
        CatalogMod {
            name: "Lina".into(),
            category_id: "heroes".into(),
            style_label: Some("Fire".into()),
            paths: s(&["models/heroes/lina/lina.vmdl_c", "particles/lina/x.vpcf_c"]),
        },
    );
    map.insert(
        "other/Untouched".into(),
        CatalogMod {
            name: "Untouched".into(),
            category_id: "other".into(),
            style_label: None,
            paths: s(&["sounds/x.vsnd_c"]),
        },
    );
    map
}

#[test]
fn build_reaches_mod_by_files_and_counts_layouts_and_models() {
    let diff = PakDiff {
        modified: s(&["panorama/layout/hud.vxml_c", "panorama/styles/hud.vcss_c", "models/heroes/lina/lina.vmdl_c"]),
        added: s(&["particles/lina/x.vpcf_c"]),
        removed: s(&["panorama/images/a.vtex_c"]),
    };
    let r = reach(&impact_catalog(), &diff);
    let names: Vec<&str> = r.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(names, ["Old HUD", "Lina"]);
    assert_eq!(
        r[0],
        ReachEntry {
            category_id: "huds".into(),
            name: "Old HUD".into(),
            style_label: None,
            changed: 2,
            removed: 1,
            layout: 1,
            models: 0,
        }
    );
    assert_eq!(
        r[1],
        ReachEntry {
            category_id: "heroes".into(),
            name: "Lina".into(),
            style_label: Some("Fire".into()),
            changed: 2,
            removed: 0,
            layout: 0,
            models: 1,
        }
    );
}

#[test]
fn layout_outside_panorama_is_not_interface_file() {
    let mut odd = IndexMap::new();
    odd.insert(
        "x".into(),
        CatalogMod { name: "X".into(), category_id: "other".into(), style_label: None, paths: s(&["maps/thing.vxml_c"]) },
    );
    let r = reach(&odd, &PakDiff { modified: s(&["maps/thing.vxml_c"]), added: vec![], removed: vec![] });
    assert_eq!(r[0].layout, 0);
}

#[test]
fn pending_builds_after_last_oldest_first_each_against_previous() {
    let commits = vec![
        Commit { sha: "e".into(), build: Some(6997), date: "d5".into() },
        Commit { sha: "d".into(), build: Some(6996), date: "d4".into() },
        Commit { sha: "d0".into(), build: Some(6996), date: "d4-older".into() },
        Commit { sha: "c".into(), build: Some(6995), date: "d3".into() },
        Commit { sha: "n".into(), build: None, date: "x".into() },
        Commit { sha: "b".into(), build: Some(6993), date: "d2".into() },
    ];
    let p1_rows = pending(&commits, Some(&LastBuild { build: 6995, sha: "c".into() }), 12);
    let p1: Vec<(&str, &str)> = p1_rows.iter().map(|p| (p.from.sha.as_str(), p.to.sha.as_str())).collect();
    assert_eq!(p1, [("c", "d"), ("d", "e")]);
    assert!(pending(&commits, Some(&LastBuild { build: 6997, sha: "e".into() }), 12).is_empty());
    let p2: Vec<(Option<u64>, Option<u64>)> =
        pending(&commits, None, 2).iter().map(|p| (p.from.build, p.to.build)).collect();
    assert_eq!(p2, [(Some(6995), Some(6996)), (Some(6996), Some(6997))]);
    let p3: Vec<Option<u64>> =
        pending(&commits, Some(&LastBuild { build: 6000, sha: "z".into() }), 2).iter().map(|p| p.to.build).collect();
    assert_eq!(p3, [Some(6995), Some(6996), Some(6997)]);
}

#[test]
fn state_keeps_builds_that_reached_a_mod_newest_first_and_moves_last_on() {
    let mut st = read_state(None);
    st = add_build(
        &st,
        &Commit { sha: "c".into(), build: Some(6995), date: "2026-11-24T00:00:00Z".into() },
        &[ReachEntry {
            category_id: "huds".into(),
            name: "Old HUD".into(),
            style_label: None,
            changed: 2,
            removed: 1,
            layout: 1,
            models: 0,
        }],
        60,
    );
    st = add_build(&st, &Commit { sha: "d".into(), build: Some(6996), date: "2026-11-25T00:00:00Z".into() }, &[], 60);
    assert_eq!(st.last, Some(LastBuild { build: 6996, sha: "d".into() }));
    assert_eq!(st.builds.iter().map(|b| b.build).collect::<Vec<_>>(), [6995]);
    assert_eq!(st.builds[0].mods, vec![json!(["huds", "Old HUD", null, 2, 1, 1, 0])]);
    st = add_build(
        &st,
        &Commit { sha: "e".into(), build: Some(6997), date: "2026-11-26T00:00:00Z".into() },
        &[
            ReachEntry { category_id: "b".into(), name: "B".into(), style_label: None, changed: 1, removed: 0, layout: 0, models: 0 },
            ReachEntry { category_id: "a".into(), name: "A".into(), style_label: None, changed: 1, removed: 0, layout: 0, models: 0 },
        ],
        1,
    );
    assert_eq!(st.builds.iter().map(|b| b.build).collect::<Vec<_>>(), [6997]);
    assert_eq!(
        st.builds[0].mods.iter().map(|m| m[0].as_str().unwrap()).collect::<Vec<_>>(),
        ["a", "b"]
    );
    let rendered = render_impact(&st);
    assert!(rendered.ends_with('\n') && !rendered.ends_with("\n\n"));
    let parsed: serde_json::Value = serde_json::from_str(&rendered).unwrap();
    let back = read_state(Some(&parsed));
    assert_eq!(back, st);
    assert_eq!(back.format, FORMAT);
    assert!(read_state(Some(&json!({ "format": 99, "builds": [] }))).builds.is_empty());
}

#[test]
fn json_lines_layout_matches_js_formatter() {
    assert_eq!(json_lines(&json!({ "heroes": 2, "mods": 5 }), 200, ""), "{\"heroes\":2,\"mods\":5}");
    let out = json_lines_file(&json!({ "a": 1 }), 200);
    assert_eq!(out, "{\"a\":1}\n");
    let nested = json_lines(&json!({ "outer": { "inner": { "name": "x".repeat(300) } } }), 20, "");
    assert!(nested.starts_with("{\n  \"outer\": {\n    \"inner\": {\n      \"name\":"));
    let v = json!({ "mods": { "a": [{ "name": "A" }], "b": [{ "name": "B" }], "c": [{ "name": "C" }] } });
    let rendered = json_lines(&v, 40, "");
    let lines: Vec<&str> = rendered.lines().collect();
    assert_eq!(lines.iter().filter(|l| l.contains("\"name\"")).count(), 3);
    assert!(lines.iter().any(|l| l.trim().starts_with("\"a\": [{\"name\":\"A\"}]")));
}
