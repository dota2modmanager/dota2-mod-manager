//! Tests for `mm-ci gen-fingerprints`, `mm-ci index-delta`, `json_lines`, and release file lookup.
//! Ports every test case from `test/index-delta.test.js`, `test/release-files.test.ts`,
//! `test/json-lines.test.js`, and the fingerprinting golden vectors of `test/mm-ci.test.js`,
//! plus an end-to-end run against a fake HTTP seam.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use mm_core::RAW_BASE;
use mm_core::manifest::{Manifest, URLS as MANIFEST_URLS};
use mm_core::safe_zip::write_zip;
use mm_core::vpk;
use serde_json::{json, Map, Value};

use super::delta::{delta_message, identities, run as run_delta};
use super::json_lines::{json_lines, json_lines_file, DEFAULT_INLINE_AT};
use super::logic::{
    encode_uri_component, file_url, fingerprint_buf, read_vpk_bytes, sources_moved, FingerprintResult,
};
use super::run::run_with;
use crate::dota_watch::http::{Http, Response};

fn pak(paths: &[&str]) -> Vec<u8> {
    let entries: Vec<vpk::Entry> = paths.iter().map(|p| vpk::entry_at(p, p.as_bytes().to_vec().into())).collect();
    vpk::build(&entries)
}

fn make_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    write_zip(&entries.iter().map(|(n, d)| ((*n).to_string(), d.to_vec())).collect::<Vec<_>>()).unwrap()
}

fn temp_dir(label: &str) -> PathBuf {
    static SEQ: AtomicUsize = AtomicUsize::new(0);
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("mm-ci-fp-{label}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

// =========================================================================
// json-lines tests (ported from test/json-lines.test.js)
// =========================================================================

fn round_trips(value: &Value) {
    let parsed: Value = serde_json::from_str(&json_lines(value, DEFAULT_INLINE_AT, "")).unwrap();
    assert_eq!(&parsed, value);
}

#[test]
fn json_lines_round_trips_every_shape() {
    let deep: Vec<Value> = (0..40).map(|i| json!({ "i": i, "pad": "x".repeat(20) })).collect();
    for value in [
        json!({ "count": 2, "mods": { "aa": [{ "name": "A", "categoryId": "heroes" }], "bb": [{ "name": "B", "categoryId": "wards" }] } }),
        json!([1, "two", null, true, { "four": [5] }]),
        json!({ "nested": { "deep": { "deeper": { "deepest": deep } } } }),
        json!("a bare string"),
        json!(42),
        json!(null),
        json!({}),
        json!([]),
    ] {
        round_trips(&value);
    }
}

#[test]
fn json_lines_record_keeps_line_and_container_opens() {
    let value = json!({ "mods": { "a": [{ "name": "A" }], "b": [{ "name": "B" }], "c": [{ "name": "C" }] } });
    let out = json_lines(&value, 40, "");
    let lines: Vec<&str> = out.split('\n').collect();
    assert_eq!(lines.iter().filter(|l| l.contains("\"name\"")).count(), 3);
    assert!(lines.iter().any(|l| l.trim().starts_with("\"a\": [{\"name\":\"A\"}]")), "{out}");
}

#[test]
fn json_lines_breaks_wide_records() {
    let mods: Vec<Value> = (0..30).map(|i| json!({ "name": format!("mod {i}"), "categoryId": "heroes" })).collect();
    let wide = json!({ "mods": mods });
    let out = json_lines(&wide, 60, "");
    let lines: Vec<&str> = out.split('\n').collect();
    assert!(lines.len() > 30, "thirty mods should not share a line");
    assert!(lines.iter().all(|l| l.len() < 200), "no line should be a wall");
    round_trips(&wide);
}

#[test]
fn json_lines_small_value_stays_on_one_line() {
    assert_eq!(json_lines(&json!({ "heroes": 2, "mods": 5 }), DEFAULT_INLINE_AT, ""), "{\"heroes\":2,\"mods\":5}");
}

#[test]
fn json_lines_file_ends_on_single_newline() {
    let out = json_lines_file(&json!({ "a": 1 }), DEFAULT_INLINE_AT);
    assert!(out.ends_with("}\n"));
    assert_eq!(out.split('\n').count(), 2);
}

#[test]
fn json_lines_indentation_nests() {
    let out = json_lines(&json!({ "outer": { "inner": { "name": "x".repeat(300) } } }), 20, "");
    assert!(out.starts_with("{\n  \"outer\": {\n    \"inner\": {\n      \"name\":"), "{out}");
}

#[test]
fn json_lines_fingerprint_map_is_one_per_line() {
    let mut mods = Map::new();
    for fp in ["a1", "b2", "c3"] {
        mods.insert(
            fp.into(),
            json!([{ "name": format!("Mod {fp}"), "categoryId": "heroes", "styleLabel": null, "type": "vpk" }]),
        );
    }
    let map = json!({
        "count": 3,
        "mods": mods,
        "fonts": [{ "name": "Monocraft", "categoryId": "fonts", "styleLabel": null, "files": { "a.ttf": "deadbeef" } }],
    });
    let out = json_lines(&map, DEFAULT_INLINE_AT, "");
    let count = out
        .split('\n')
        .filter(|l| {
            let t = l.trim();
            t.starts_with("\"a1\"") || t.starts_with("\"b2\"") || t.starts_with("\"c3\"")
        })
        .count();
    assert_eq!(count, 3);
    round_trips(&map);
}

// =========================================================================
// index-delta tests (ported from test/index-delta.test.js)
// =========================================================================

fn make_index(mods: Value, fonts: Value) -> Value {
    let count = mods.as_object().map_or(0, Map::len);
    json!({ "count": count, "mods": mods, "fonts": fonts })
}

fn mod_entry(name: &str, cat: &str, style: Option<&str>) -> Value {
    json!({ "name": name, "categoryId": cat, "styleLabel": style, "type": "vpk" })
}

#[test]
fn index_delta_added_mods() {
    let before = make_index(json!({ "a": [mod_entry("One", "heroes", None)] }), json!([]));
    let after = make_index(
        json!({
            "a": [mod_entry("One", "heroes", None)],
            "b": [mod_entry("Two", "heroes", None)],
            "c": [mod_entry("Three", "heroes", None)],
        }),
        json!([]),
    );
    assert_eq!(delta_message(Some(&before), Some(&after)), "Index 2 new mods from the catalog");
}

#[test]
fn index_delta_singular_mod() {
    let before = make_index(json!({ "a": [mod_entry("One", "heroes", None)] }), json!([]));
    let after = make_index(
        json!({ "a": [mod_entry("One", "heroes", None)], "b": [mod_entry("Two", "heroes", None)] }),
        json!([]),
    );
    assert_eq!(delta_message(Some(&before), Some(&after)), "Index 1 new mod from the catalog");
}

#[test]
fn index_delta_dropped_mod() {
    let before = make_index(
        json!({ "a": [mod_entry("One", "heroes", None)], "b": [mod_entry("Two", "heroes", None)] }),
        json!([]),
    );
    let after = make_index(json!({ "a": [mod_entry("One", "heroes", None)] }), json!([]));
    assert_eq!(delta_message(Some(&before), Some(&after)), "Drop 1 mod the catalog no longer has");
}

#[test]
fn index_delta_gained_and_lost() {
    let before = make_index(
        json!({ "a": [mod_entry("One", "heroes", None)], "b": [mod_entry("Two", "heroes", None)] }),
        json!([]),
    );
    let after = make_index(
        json!({
            "a": [mod_entry("One", "heroes", None)],
            "c": [mod_entry("Three", "heroes", None)],
            "d": [mod_entry("Four", "heroes", None)],
        }),
        json!([]),
    );
    assert_eq!(delta_message(Some(&before), Some(&after)), "Index 2 new mods, drop 1 that left the catalog");
}

#[test]
fn index_delta_reuploaded_archive_refreshes() {
    let before = make_index(json!({ "oldfp": [mod_entry("One", "heroes", None)] }), json!([]));
    let after = make_index(json!({ "newfp": [mod_entry("One", "heroes", None)] }), json!([]));
    assert_eq!(delta_message(Some(&before), Some(&after)), "Refresh the catalog index");
}

#[test]
fn index_delta_two_entries_sharing_file_count_as_two() {
    let before = make_index(json!({ "a": [mod_entry("GLaDOS", "heroes", None)] }), json!([]));
    let after = make_index(
        json!({ "a": [mod_entry("GLaDOS", "heroes", None), mod_entry("Ru GLaDOS", "heroes", None)] }),
        json!([]),
    );
    assert_eq!(delta_message(Some(&before), Some(&after)), "Index 1 new mod from the catalog");
}

#[test]
fn index_delta_style_is_own_arrival() {
    let before = make_index(json!({ "a": [mod_entry("Pudge", "heroes", None)] }), json!([]));
    let after = make_index(
        json!({ "a": [mod_entry("Pudge", "heroes", None)], "b": [mod_entry("Pudge", "heroes", Some("Red"))] }),
        json!([]),
    );
    assert_eq!(delta_message(Some(&before), Some(&after)), "Index 1 new mod from the catalog");
}

#[test]
fn index_delta_fonts_count_as_mods() {
    let before = make_index(json!({ "a": [mod_entry("One", "heroes", None)] }), json!([]));
    let after = make_index(
        json!({ "a": [mod_entry("One", "heroes", None)] }),
        json!([{ "name": "Monocraft", "categoryId": "fonts", "styleLabel": null, "files": {} }]),
    );
    assert_eq!(delta_message(Some(&before), Some(&after)), "Index 1 new mod from the catalog");
}

#[test]
fn index_delta_missing_or_empty_is_neutral() {
    let one = make_index(json!({ "a": [mod_entry("One", "heroes", None)] }), json!([]));
    let empty = make_index(json!({}), json!([]));
    assert_eq!(delta_message(None, Some(&one)), "Refresh the catalog index");
    assert_eq!(delta_message(None, None), "Refresh the catalog index");
    assert_eq!(delta_message(Some(&empty), Some(&empty)), "Refresh the catalog index");
}

#[test]
fn index_delta_identity_is_category_name_style() {
    let set = identities(&make_index(json!({ "a": [mod_entry("Pudge", "heroes", Some("Red"))] }), json!([])));
    assert_eq!(set.into_iter().collect::<Vec<_>>(), vec!["heroes|Pudge|Red"]);
}

#[test]
fn index_delta_cli_never_fails_on_unreadable_file() {
    let dir = temp_dir("delta-cli");
    let before = dir.join("before.json");
    let after = dir.join("after.json");
    std::fs::write(&before, make_index(json!({ "a": [mod_entry("One", "heroes", None)] }), json!([])).to_string())
        .unwrap();
    std::fs::write(
        &after,
        make_index(
            json!({ "a": [mod_entry("One", "heroes", None)], "b": [mod_entry("Two", "heroes", None)] }),
            json!([]),
        )
        .to_string(),
    )
    .unwrap();

    let mut out = Vec::new();
    let code = run_delta(&[before.to_string_lossy().into(), after.to_string_lossy().into()], &mut out).unwrap();
    assert_eq!(code, 0);
    assert_eq!(String::from_utf8(out).unwrap(), "Index 1 new mod from the catalog\n");

    let mut out2 = Vec::new();
    let code2 = run_delta(&[dir.join("missing.json").to_string_lossy().into(), after.to_string_lossy().into()], &mut out2)
        .unwrap();
    assert_eq!(code2, 0);
    assert_eq!(String::from_utf8(out2).unwrap(), "Refresh the catalog index\n");

    let _ = std::fs::remove_dir_all(&dir);
}

// =========================================================================
// release-files tests (ported from test/release-files.test.ts)
// =========================================================================

#[test]
fn release_files_found_by_name_asset_dotted_newest_first() {
    let text = json!({ "files": [
        { "category": "parts", "name": "Grey Play Button.zip", "asset": "Grey.Play.Button.zip", "url": "https://x/old", "date": 1 },
        { "category": "parts", "name": "Grey Play Button.zip", "asset": "Grey.Play.Button.zip", "url": "https://x/new", "date": 2 },
        { "category": "couriers", "name": "Baby.Roshan.zip", "url": "https://x/roshan", "date": 1 },
        { "category": "couriers", "name": "Plain.zip", "url": "http://x/plain", "date": 1 },
    ] })
    .to_string();
    let m = Manifest::parse(&text).unwrap();
    let at = |cat: &str, name: &str| m.find(cat, name).map(|e| e.url.as_str());
    assert_eq!(at("parts", "Grey Play Button.zip"), Some("https://x/new"));
    assert_eq!(at("Parts", "Grey.Play.Button.zip"), Some("https://x/new"));
    assert_eq!(at("couriers", "Baby Roshan.zip"), Some("https://x/roshan"));
    assert_eq!(at("couriers", "Plain.zip"), None);
    assert_eq!(at("wards", "Grey Play Button.zip"), None);
}

#[test]
fn release_files_sources_moved_threshold() {
    assert!(sources_moved(890, 895));
    assert!(!sources_moved(5, 895));
    assert!(!sources_moved(3, 3));
}

#[test]
fn encode_uri_component_matches_js() {
    assert_eq!(encode_uri_component("Grey Play Button.zip"), "Grey%20Play%20Button.zip");
    assert_eq!(encode_uri_component("a-b_c.d!e~f*g'h(i)j"), "a-b_c.d!e~f*g'h(i)j");
    assert_eq!(encode_uri_component("a+b#c?d%e"), "a%2Bb%23c%3Fd%25e");
    let m = Manifest::default();
    assert_eq!(
        file_url("https://raw.test", &m, "heroes", "https://cdn.test/a.zip"),
        "https://cdn.test/a.zip"
    );
    assert_eq!(
        file_url("https://raw.test", &m, "heroes", "My Mod.zip"),
        "https://raw.test/assets/files/heroes/My%20Mod.zip"
    );
}

// =========================================================================
// Archive fingerprinting golden vectors (ported from test/mm-ci.test.js)
// =========================================================================

#[test]
fn archive_fingerprints_match_golden_vectors() {
    let cases: &[(&[&str], &str, &str, Value)] = &[
        (
            &["models/heroes/pudge/pudge_weapon.vmdl_c", "models/heroes/pudge/pudge.vmdl_c", "materials/models/heroes/pudge/a.vmat_c"],
            "0cd316216834d5cc54f771afdf11158f0daa032b",
            "hero",
            json!([{ "id": "pudge", "name": "Pudge", "slots": ["weapon"], "models": 2 }]),
        ),
        (
            &["models/items/antimage_female/set/antimage_female_head.vmdl_c", "models/items/antimage_female/set/antimage_female_belt.vmdl_c"],
            "ee1245eb30a71dd1ea744b4c9ce0d273b77225d7",
            "hero",
            json!([{ "id": "antimage_female", "name": "Anti-Mage", "slots": ["head", "belt"], "models": 2 }]),
        ),
        (
            &[
                "models/items/axe/a/axe_armor.vmdl_c",
                "models/items/axe/a/axe_weapon.vmdl_c",
                "models/items/axe/a/axe_head.vmdl_c",
                "models/items/axe/a/axe_belt.vmdl_c",
                "models/items/axe/a/axe_back.vmdl_c",
                "models/items/pudge/prop/hook.vmdl_c",
            ],
            "724bfb13cbf3584cbceb378320f5000a28360428",
            "hero",
            json!([{ "id": "axe", "name": "Axe", "slots": ["arms", "weapon", "head", "belt", "back"], "models": 5 }]),
        ),
        (
            &["models/props_gameplay/observer_ward/ward.vmdl_c"],
            "6ec5885a3f6841ac89b2122de2e8aebcf91d60da",
            "wards",
            json!([]),
        ),
        (
            &["models/courier/greevil/greevil.vmdl_c"],
            "c656d64e1eb05054b0a0dcde8904db88b598cd41",
            "courier",
            json!([]),
        ),
        (
            &["panorama/images/heroes/npc_dota_hero_axe_png.vtex_c", "sounds/weapons/hero/axe/a.vsnd_c"],
            "71b846febb473912f50ea08da9be1741fa6f04d7",
            "ui",
            json!([]),
        ),
        (
            &["maps/dota.vmap_c", "материалы/Юникод имя.vmat_c", "README.txt"],
            "4d6f4699e8bc9744eae35b9d819e9123ccb369ef",
            "terrain",
            json!([]),
        ),
    ];

    for (paths, want_fp, want_kind, want_subjects) in cases {
        let mut names: Vec<String> = paths.iter().map(|p| p.to_lowercase()).collect();
        names.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
        let res = read_vpk_bytes(&pak(paths), true).unwrap();
        let FingerprintResult::Vpk { fp, kind, subjects, paths: got_paths } = res else {
            panic!("expected Vpk");
        };
        assert_eq!(fp, *want_fp, "{}", paths[0]);
        assert_eq!(kind, *want_kind);
        assert_eq!(Value::Array(subjects), *want_subjects);
        assert_eq!(got_paths.unwrap(), names);
    }
}

#[test]
fn broken_vpk_returns_err_and_does_not_stop_next_archive() {
    let whole = pak(&["models/heroes/pudge/pudge_weapon.vmdl_c", "models/heroes/pudge/pudge.vmdl_c", "materials/models/heroes/pudge/a.vmat_c"]);
    assert!(read_vpk_bytes(&[], true).is_err());
    assert!(read_vpk_bytes(b"not an archive", true).is_err());
    assert!(read_vpk_bytes(&whole[..20], true).is_err());
    let ok = read_vpk_bytes(&whole, true).unwrap();
    let FingerprintResult::Vpk { fp, .. } = ok else { panic!("expected Vpk") };
    assert_eq!(fp, "0cd316216834d5cc54f771afdf11158f0daa032b");
}

#[test]
fn loose_files_fingerprint_matches_golden_vector() {
    let files: Vec<(String, &[u8])> = vec![
        ("b.cur".into(), b"two"),
        ("a.cur".into(), b"one"),
        ("a.cur".into(), b"again"),
        ("я.ttf".into(), b""),
    ];
    assert_eq!(vpk::fingerprint_files(&files), "88a70c2c6bdb9e6944c207dc70d7dd9e663a2884");
}

#[test]
fn zip_with_corrupt_vpk_falls_through_to_loose_files() {
    let zip = make_zip(&[
        ("pak01_dir.vpk", b"corrupt vpk bytes"),
        ("cursor/arrow.cur", b"cursor-bytes"),
        ("README.txt", b"ignore me"),
    ]);
    let res = fingerprint_buf(&zip, "pack.zip", "cursors").unwrap().unwrap();
    let FingerprintResult::Files { fp, hashes } = res else { panic!("expected Files fallback") };
    assert!(!fp.is_empty());
    assert!(hashes.contains_key("arrow.cur"));
    assert!(!hashes.contains_key("readme.txt"));
}

// =========================================================================
// End-to-end gen-fingerprints run with FakeHttp
// =========================================================================

struct FakeHttp {
    routes: HashMap<String, (u16, Vec<u8>, u64)>,
    requested: Mutex<Vec<String>>,
}

impl FakeHttp {
    fn new() -> Self {
        Self { routes: HashMap::new(), requested: Mutex::new(Vec::new()) }
    }
    fn ok(&mut self, url: impl Into<String>, body: impl Into<Vec<u8>>) {
        self.routes.insert(url.into(), (200, body.into(), 0));
    }
    fn ok_slow(&mut self, url: impl Into<String>, body: impl Into<Vec<u8>>, delay_ms: u64) {
        self.routes.insert(url.into(), (200, body.into(), delay_ms));
    }
    fn status(&mut self, url: impl Into<String>, status: u16) {
        self.routes.insert(url.into(), (status, Vec::new(), 0));
    }
    fn requests(&self) -> Vec<String> {
        self.requested.lock().unwrap().clone()
    }
}

impl Http for FakeHttp {
    fn request(
        &self,
        _what: &str,
        _method: &str,
        url: &str,
        _headers: &[(&str, &str)],
        _body: Option<&[u8]>,
    ) -> Result<Response, String> {
        self.requested.lock().unwrap().push(url.to_string());
        match self.routes.get(url) {
            Some((status, body, delay)) => {
                if *delay > 0 {
                    std::thread::sleep(Duration::from_millis(*delay));
                }
                Ok(Response { status: *status, body: body.clone() })
            }
            None => Ok(Response { status: 404, body: Vec::new() }),
        }
    }
}

#[test]
fn end_to_end_incremental_parallel_and_deterministic() {
    let pudge_vpk = pak(&[
        "models/heroes/pudge/pudge_weapon.vmdl_c",
        "models/heroes/pudge/pudge.vmdl_c",
        "materials/models/heroes/pudge/a.vmat_c",
    ]);
    let pudge_zip = make_zip(&[("pak01_dir.vpk", &pudge_vpk)]);
    let axe_vpk = pak(&["models/items/axe/a/axe_weapon.vmdl_c", "models/items/axe/a/axe_head.vmdl_c"]);
    let terrain_zip = make_zip(&[("maps/dota.vpk", &pak(&["maps/dota.vmap_c"]))]);
    let font_zip = make_zip(&[
        ("MyFont/assets/custom/Main.ttf", b"font-bytes-1"),
        ("MyFont/README.txt", b"ignored"),
    ]);
    let empty_zip = make_zip(&[("README.txt", b"only readme")]);

    let mods_json = json!({
        "modsData": {
            "tools": [
                { "name": "VPKTool", "file": "tool.zip", "meta": { "date": 1 } }
            ],
            "heroes": {
                "groups": [{
                    "mods": [
                        { "name": "Pudge Hook", "file": "Pudge Hook.zip", "meta": { "date": 10 } },
                        { "name": "Pudge Clone", "file": "Pudge Hook.zip", "meta": { "date": 10 } },
                        { "name": "Cached Axe", "file": "axe.vpk", "meta": { "commit-sha": "abc123" } },
                        {
                            "name": "Styled Hero",
                            "meta": { "date": 20 },
                            "styles": [
                                { "label": "Red", "file": "missing.zip" },
                                { "label": "Blue", "file": "axe.vpk" }
                            ]
                        },
                        { "name": "Not Archive", "file": "mod.rar", "meta": { "date": 1 } }
                    ]
                }]
            },
            "terrains": [
                { "name": "Autumn Map", "file": "autumn.zip", "meta": { "date": 5 } }
            ],
            "fonts": [
                { "name": "Zed Font", "file": "zed.zip", "meta": { "date": 3 } },
                { "name": "Empty Zip", "file": "empty.zip", "meta": { "date": 3 } }
            ]
        }
    });

    let manifest_json = json!({
        "files": [
            { "category": "heroes", "name": "Pudge Hook.zip", "url": "https://releases.test/Pudge.Hook.zip", "date": 1 }
        ]
    });

    let hashes_json = json!({
        "heroes/axe.vpk": "sha-axe-1"
    });

    let build_http = |stagger: bool| {
        let mut h = FakeHttp::new();
        h.ok(format!("{RAW_BASE}/assets/data/mods.json"), mods_json.to_string().into_bytes());
        // first manifest URL fails, second succeeds
        h.status(MANIFEST_URLS[0], 503);
        h.ok(MANIFEST_URLS[1], manifest_json.to_string().into_bytes());
        h.ok(format!("{RAW_BASE}/assets/data/mod-hashes.json"), hashes_json.to_string().into_bytes());

        // stagger delays so threads finish in reverse order when conc > 1
        h.ok_slow("https://releases.test/Pudge.Hook.zip", pudge_zip.clone(), if stagger { 40 } else { 0 });
        h.ok_slow(format!("{RAW_BASE}/assets/files/heroes/axe.vpk"), axe_vpk.clone(), if stagger { 5 } else { 0 });
        h.ok_slow(format!("{RAW_BASE}/assets/files/terrains/autumn.zip"), terrain_zip.clone(), if stagger { 20 } else { 0 });
        h.ok_slow(format!("{RAW_BASE}/assets/files/fonts/zed.zip"), font_zip.clone(), if stagger { 10 } else { 0 });
        h.ok(format!("{RAW_BASE}/assets/files/fonts/empty.zip"), empty_zip.clone());
        h.status(format!("{RAW_BASE}/assets/files/heroes/missing.zip"), 404);
        h
    };

    // Pre-seed state with Cached Axe already up-to-date + one stale mod no longer in catalog
    let axe_fp = vpk::fingerprint_vpk(&axe_vpk).unwrap();
    let seed_state = json!({
        "processed": {
            "heroes\u{0000}Cached Axe\u{0000}": {
                "name": "Cached Axe",
                "categoryId": "heroes",
                "styleLabel": null,
                "stamp": "abc123",
                "sha": "sha-axe-1",
                "fp": axe_fp,
                "type": "vpk",
                "subjects": [{ "id": "axe", "name": "Axe", "slots": ["weapon", "head"], "models": 2 }],
                "kind": "hero",
                "paths": ["models/items/axe/a/axe_head.vmdl_c", "models/items/axe/a/axe_weapon.vmdl_c"],
                "error": null
            },
            "heroes\u{0000}Gone Mod\u{0000}": {
                "name": "Gone Mod",
                "categoryId": "heroes",
                "styleLabel": null,
                "stamp": "1",
                "fp": "deadbeef",
                "type": "vpk",
                "subjects": [],
                "paths": [],
                "error": null
            },
            "tools\u{0000}VPKTool\u{0000}": {
                "name": "VPKTool",
                "categoryId": "tools",
                "styleLabel": null,
                "stamp": "1",
                "fp": "cafebabe",
                "type": "vpk"
            }
        }
    });

    let run_once = |label: &str, conc: &str, stagger: bool| {
        let dir = temp_dir(label);
        std::fs::write(dir.join("fingerprints.state.json"), seed_state.to_string()).unwrap();
        let http = build_http(stagger);
        let mut out = Vec::new();
        let args: Vec<String> = ["--conc", conc].iter().map(|s| (*s).into()).collect();
        let code = run_with(&args, &dir, &http, 0, &mut out).unwrap();
        assert_eq!(code, 0);
        let files = (
            std::fs::read_to_string(dir.join("fingerprints.json")).unwrap(),
            std::fs::read_to_string(dir.join("hero-index.json")).unwrap(),
            std::fs::read_to_string(dir.join("mod-paths.json")).unwrap(),
            std::fs::read_to_string(dir.join("fingerprints.state.json")).unwrap(),
            String::from_utf8(out).unwrap(),
            http.requests(),
        );
        let _ = std::fs::remove_dir_all(&dir);
        files
    };

    let (fp1, hi1, mp1, st1, log1, reqs1) = run_once("seq", "1", false);
    let (fp4, hi4, mp4, st4, _log4, _reqs4) = run_once("par", "4", true);

    // Byte-for-byte identical outputs regardless of thread finish order!
    assert_eq!(fp1, fp4, "fingerprints.json differed between --conc 1 and --conc 4");
    assert_eq!(hi1, hi4, "hero-index.json differed between --conc 1 and --conc 4");
    assert_eq!(mp1, mp4, "mod-paths.json differed between --conc 1 and --conc 4");
    assert_eq!(st1, st4, "fingerprints.state.json differed between --conc 1 and --conc 4");

    // Check counts and log lines
    assert!(log1.contains("mods with vpk/zip: 8; this run: 8; up-to-date: 1; to (re)fetch: 7"), "{log1}");
    assert!(log1.contains("done. ok=5 skip=1 fail=1."), "{log1}");
    assert!(log1.contains("some downloads failed — re-run the same command to retry just those."), "{log1}");

    // Cached Axe was NOT downloaded (axe.vpk was only requested ONCE, for Styled Hero [Blue])
    let axe_url = format!("{RAW_BASE}/assets/files/heroes/axe.vpk");
    assert_eq!(reqs1.iter().filter(|u| *u == &axe_url).count(), 1, "unchanged Cached Axe must not be fetched");

    // Verify outputs content
    let fp_val: Value = serde_json::from_str(&fp1).unwrap();
    // Pudge Hook and Pudge Clone share one fingerprint -> 2 identities under that fp
    let pudge_fp = "0cd316216834d5cc54f771afdf11158f0daa032b";
    assert_eq!(fp_val["mods"][pudge_fp].as_array().unwrap().len(), 2);
    // Gone Mod and VPKTool were pruned
    assert!(fp_val["mods"].get("deadbeef").is_none());
    assert!(fp_val["mods"].get("cafebabe").is_none());
    // Zed Font is in fonts array, not mods map
    assert_eq!(fp_val["fonts"].as_array().unwrap().len(), 1);
    assert_eq!(fp_val["fonts"][0]["name"], "Zed Font");

    // Terrain maps/dota.vpk is NOT a *_dir.vpk -> excluded from mod-paths.json
    let mp_val: Value = serde_json::from_str(&mp1).unwrap();
    assert!(mp_val["mods"].get("terrains/Autumn Map").is_none());
    assert!(mp_val["mods"].get("heroes/Pudge Hook").is_some());
    assert!(mp_val["mods"].get("heroes/Styled Hero [Blue]").is_some());

    // Hero index has pudge and axe
    let hi_val: Value = serde_json::from_str(&hi1).unwrap();
    assert_eq!(hi_val["heroes"], 2);
    assert!(hi_val["byHero"]["pudge"]["mods"].as_array().unwrap().len() == 2);
}

#[test]
fn failing_download_preserves_previous_fp_and_sources_moved_exits_err() {
    let dir = temp_dir("moved");
    let mut mods = Vec::new();
    for i in 0..22 {
        mods.push(json!({ "name": format!("Mod {i}"), "file": format!("m{i}.zip"), "meta": { "date": 2 } }));
    }
    let mods_json = json!({ "modsData": { "heroes": mods } });
    // Seed Mod 0 with an old fp + old stamp; download will fail so old fp + stamp must stay!
    let seed = json!({
        "processed": {
            "heroes\u{0000}Mod 0\u{0000}": {
                "name": "Mod 0", "categoryId": "heroes", "styleLabel": null,
                "stamp": "1", "fp": "1111111111111111111111111111111111111111",
                "type": "vpk", "subjects": [], "paths": []
            }
        }
    });
    std::fs::write(dir.join("fingerprints.state.json"), seed.to_string()).unwrap();

    let mut http = FakeHttp::new();
    http.ok(format!("{RAW_BASE}/assets/data/mods.json"), mods_json.to_string().into_bytes());
    http.ok(MANIFEST_URLS[0], json!({ "files": [] }).to_string().into_bytes());
    http.status(format!("{RAW_BASE}/assets/data/mod-hashes.json"), 404);

    let mut out = Vec::new();
    let err = run_with(&["--conc".into(), "4".into()], &dir, &http, 0, &mut out).unwrap_err();
    assert_eq!(err, "22 of 22 downloads failed: the catalog's archives have moved");

    let state: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("fingerprints.state.json")).unwrap()).unwrap();
    assert_eq!(state["processed"]["heroes\u{0000}Mod 0\u{0000}"]["fp"], "1111111111111111111111111111111111111111");
    assert_eq!(state["processed"]["heroes\u{0000}Mod 0\u{0000}"]["stamp"], "1");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn corrupt_state_file_is_ignored_without_failing() {
    let dir = temp_dir("corrupt-state");
    std::fs::write(dir.join("fingerprints.state.json"), "{not valid json").unwrap();
    let mut http = FakeHttp::new();
    http.ok(format!("{RAW_BASE}/assets/data/mods.json"), json!({ "modsData": { "heroes": [] } }).to_string().into_bytes());
    http.ok(MANIFEST_URLS[0], json!({ "files": [] }).to_string().into_bytes());
    http.ok(format!("{RAW_BASE}/assets/data/mod-hashes.json"), "{}".as_bytes().to_vec());

    let mut out = Vec::new();
    let code = run_with(&[], &dir, &http, 0, &mut out).unwrap();
    assert_eq!(code, 0);
    let fp: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("fingerprints.json")).unwrap()).unwrap();
    assert_eq!(fp, json!({ "count": 0, "mods": {}, "fonts": [] }));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn sha_change_refetches_while_terrain_null_paths_stays_cached() {
    let dir = temp_dir("sha-terrain");
    let vpk_bytes = pak(&["models/heroes/pudge/pudge.vmdl_c"]);
    let terrain_fp = "2222222222222222222222222222222222222222";
    let mods_json = json!({
        "modsData": {
            "heroes": [{ "name": "Replaced", "file": "r.vpk", "meta": { "date": 1 } }],
            "terrains": [{ "name": "Map", "file": "m.zip", "meta": { "date": 1 } }],
        }
    });
    let seed = json!({
        "processed": {
            "heroes\u{0000}Replaced\u{0000}": {
                "name": "Replaced", "categoryId": "heroes", "styleLabel": null,
                "stamp": "1", "sha": "old-sha", "fp": "1111111111111111111111111111111111111111",
                "type": "vpk", "subjects": [], "paths": []
            },
            "terrains\u{0000}Map\u{0000}": {
                "name": "Map", "categoryId": "terrains", "styleLabel": null,
                "stamp": "1", "fp": terrain_fp,
                "type": "vpk", "subjects": [], "paths": null
            }
        }
    });
    std::fs::write(dir.join("fingerprints.state.json"), seed.to_string()).unwrap();

    let mut http = FakeHttp::new();
    http.ok(format!("{RAW_BASE}/assets/data/mods.json"), mods_json.to_string().into_bytes());
    http.ok(MANIFEST_URLS[0], json!({ "files": [] }).to_string().into_bytes());
    http.ok(format!("{RAW_BASE}/assets/data/mod-hashes.json"), json!({ "heroes/r.vpk": "new-sha" }).to_string().into_bytes());
    http.ok(format!("{RAW_BASE}/assets/files/heroes/r.vpk"), vpk_bytes.clone());

    let mut out = Vec::new();
    let code = run_with(&[], &dir, &http, 0, &mut out).unwrap();
    assert_eq!(code, 0);
    let log = String::from_utf8(out).unwrap();
    assert!(log.contains("up-to-date: 1; to (re)fetch: 1"), "{log}");
    // terrain with paths: null was NOT re-fetched
    assert!(!http.requests().iter().any(|u| u.ends_with("m.zip")));
    // Replaced WAS re-fetched because its sha changed
    let fp: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("fingerprints.json")).unwrap()).unwrap();
    let new_fp = vpk::fingerprint_vpk(&vpk_bytes).unwrap();
    assert!(fp["mods"].get(&new_fp).is_some());
    assert!(fp["mods"].get(terrain_fp).is_some());
    let _ = std::fs::remove_dir_all(&dir);
}


