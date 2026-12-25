//! Tests for dota-bench: every test case ported from the JS/TS suites (fps, hear, scene, schema,
//! verdict) plus byte-for-byte cleanup tests on error, panic, and Ctrl+C.

use std::collections::BTreeMap;
use std::f64::consts::PI;
use std::fs;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

use indexmap::IndexMap;
use mm_core::patcher;
use mm_core::vpk::{self, entry_at};

use super::env::{find_ps_dir, log_since, parse_steam_exe};
use super::fps::{fps_change, mean, read_busy, read_fps, SpotMetrics};
use super::guard::BenchGuard;
use super::hear::{best_match, read_wav, resample, HEARD, RATE};
use super::scene::{
    bind_of, body_of, default_skills_for, follow, frame, read_bars, read_skills, scan_code,
    spawned, unknown_commands, Bar, Skill, DEFAULT_SKILLS,
};
use super::schema::{install_mod, patch_state, place_schema};
use super::verdict::{attack_verdict, read_diffs, AttackVerdict};

const GAMEINFO: &str = "\"GameInfo\"\n{\n\tFileSystem\n\t{\n\t\tSearchPaths\n\t\t{\n\t\t\tGame\t\t\t\tdota\n\t\t\tMod\t\t\t\t\tdota\n\t\t}\n\t}\n}\n";
const BRANCH: &str =
    "\"GameInfo\"\r\n{\r\n\tFileSystem\r\n\t{\r\n\t\tSteamAppId\t\t\t\t570\r\n\t}\r\n}\r\n";
const TABLE: &str = "\"items_game\"\n{\n\t\"items\"\n\t{\n\t}\n}\n";

static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

struct Temp(PathBuf);

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn temp(name: &str) -> Temp {
    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "d2mm-bench-test-{name}-{}-{seq}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    Temp(dir)
}

/// Recursive snapshot of a directory tree: every directory and file (with exact bytes).
fn snapshot(root: &Path) -> BTreeMap<String, Option<Vec<u8>>> {
    fn walk(base: &Path, dir: &Path, out: &mut BTreeMap<String, Option<Vec<u8>>>) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let rel = path
                .strip_prefix(base)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            if path.is_dir() {
                out.insert(format!("{rel}/"), None);
                walk(base, &path, out);
            } else {
                out.insert(rel, Some(fs::read(&path).unwrap()));
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out);
    out
}

fn make_game(name: &str, patched: bool) -> (Temp, PathBuf, PathBuf, PathBuf) {
    let root = temp(name);
    let dir = root.0.join("game");
    fs::create_dir_all(dir.join("dota")).unwrap();
    fs::write(dir.join("dota/pak01_dir.vpk"), b"valve").unwrap();
    fs::write(dir.join("dota/gameinfo.gi"), GAMEINFO).unwrap();
    fs::write(
        dir.join("dota/gameinfo_branchspecific.gi"),
        BRANCH.as_bytes(),
    )
    .unwrap();
    let backup_dir = root.0.join("backups");
    fs::create_dir_all(&backup_dir).unwrap();
    if patched {
        patcher::apply(&dir, patcher::FOLDER, &backup_dir).unwrap();
    }
    let table = root.0.join("items_game.txt");
    fs::write(&table, TABLE).unwrap();
    let pak = dir.join("dota_mods").join("pak01_dir.vpk");
    (root, dir, table, pak)
}

// --- verdict tests (from test/dota-bench-verdict.test.js) ---

#[test]
fn verdict_swinging_vs_fidget_and_diffs_parsing() {
    let swinging = [
        14.2, 15.1, 13.9, 14.7, 16.0, 14.5, 12.8, 15.3, 14.9, 14.0, 15.8, 13.6, 14.4, 16.2, 14.8,
    ];
    let fidget = [
        6.1, 6.4, 5.9, 6.3, 6.0, 6.6, 6.2, 6.5, 5.8, 6.4, 18.9, 19.7, 17.3, 15.2, 6.1,
    ];
    assert_eq!(
        attack_verdict(&swinging),
        AttackVerdict {
            median: Some(14.7),
            swings: Some(true)
        }
    );
    assert_eq!(
        attack_verdict(&fidget).swings,
        Some(false),
        "four pictures of a fidget are no swing"
    );
    assert_eq!(
        attack_verdict(&[]).swings,
        None,
        "nothing measured, nothing said"
    );
    assert_eq!(
        read_diffs("16 in 1290 ms\r\ndiffs: 6.10 14.25 7.00"),
        vec![6.1, 14.25, 7.0]
    );
}

// --- fps tests (from test/dota-bench-fps.test.js) ---

#[test]
fn fps_reads_last_1000_frames_average() {
    let line = |fps: &str| {
        format!("11/06 00:10:01 [Client] 1000 frames: {fps} fps, avg time: 3.16ms, abs_range:  14.73ms, total frames: 4135")
    };
    let log = [
        line("250.0"),
        "11/06 00:10:01 [Client] 240 frames: 306.3 fps, avg time: 3.26ms".into(),
        line("316.6"),
        String::new(),
    ]
    .join("\n");
    assert_eq!(read_fps(&log), Some(316.6));
    assert_eq!(
        read_fps("240 frames: 306.3 fps"),
        None,
        "another window of frames is not the figure"
    );
    assert_eq!(read_fps(""), None);
}

#[test]
fn fps_card_busy_and_mean() {
    assert_eq!(read_busy("40, 780"), Some(31.2));
    assert_eq!(read_busy("[N/A], 780"), None);
    assert_eq!(read_busy(""), None);
    assert_eq!(mean(&[Some(30.0), Some(31.0), None]), Some(30.5));
    assert_eq!(mean(&[None]), None);
}

#[test]
fn fps_change_compares_spot_by_spot() {
    let mut run = IndexMap::new();
    run.insert(
        "mid".into(),
        SpotMetrics {
            fps: Some(150.0),
            busy: Some(20.0),
        },
    );
    run.insert(
        "river".into(),
        SpotMetrics {
            fps: Some(100.0),
            busy: None,
        },
    );
    run.insert(
        "new".into(),
        SpotMetrics {
            fps: Some(90.0),
            busy: Some(10.0),
        },
    );

    let mut was = IndexMap::new();
    was.insert(
        "mid".into(),
        SpotMetrics {
            fps: Some(300.0),
            busy: Some(16.0),
        },
    );
    was.insert(
        "river".into(),
        SpotMetrics {
            fps: Some(100.0),
            busy: Some(9.0),
        },
    );

    let got = fps_change(&run, &was);
    assert_eq!(
        got["mid"],
        SpotMetrics {
            fps: Some(-50.0),
            busy: Some(25.0)
        }
    );
    assert_eq!(
        got["river"],
        SpotMetrics {
            fps: Some(0.0),
            busy: None
        }
    );
    assert_eq!(
        got["new"],
        SpotMetrics {
            fps: None,
            busy: None
        }
    );
}

// --- hear tests (from test/dota-bench-hear.test.ts) ---

fn chirp(seconds: usize, from: f64, to: f64) -> Vec<f32> {
    (0..seconds * RATE)
        .map(|i| {
            let t = i as f64 / RATE as f64;
            let s = seconds as f64;
            ((2.0 * PI * (from + (to - from) * t / s / 2.0) * t).sin() * 1.0_f64.min(4.0 * (s - t)))
                as f32
        })
        .collect()
}

fn noise(n: usize, level: f64, seed: &mut u64) -> Vec<f32> {
    (0..n)
        .map(|_| {
            *seed = (*seed * 1_103_515_245 + 12_345) % 2_147_483_648;
            ((*seed as f64 / 2_147_483_648.0 - 0.5) * 2.0 * level) as f32
        })
        .collect()
}

fn make_wav(samples: &[f32], rate: u32, channels: u16, bits: u16) -> Vec<u8> {
    let step = (bits / 8) as usize;
    let mut data = Vec::with_capacity(samples.len() * channels as usize * step);
    for &v in samples {
        for _ in 0..channels {
            if bits == 32 {
                data.extend_from_slice(&v.to_le_bytes());
            } else {
                let s = (f64::from(v) * 32767.0).round() as i16;
                data.extend_from_slice(&s.to_le_bytes());
            }
        }
    }
    let mut out = Vec::with_capacity(44 + data.len());
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&(if bits == 32 { 3u16 } else { 1u16 }).to_le_bytes());
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * u32::from(channels) * step as u32).to_le_bytes());
    out.extend_from_slice(&(channels * step as u16).to_le_bytes());
    out.extend_from_slice(&bits.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(&data);
    out
}

#[test]
fn hear_sound_quieter_under_noise_is_found_where_it_starts() {
    let mut seed = 7u64;
    let sound = chirp(1, 300.0, 1800.0);
    let mut recording = noise(6 * RATE, 0.15, &mut seed);
    let offset = (2.5 * RATE as f64) as usize;
    for (i, &v) in sound.iter().enumerate() {
        recording[offset + i] += v * 0.4;
    }
    let m = best_match(&sound, &recording);
    assert!(m.score >= HEARD, "score {}", m.score);
    assert!((m.at - 2.5).abs() < 0.01, "at {}", m.at);
}

#[test]
fn hear_another_sound_or_silence_is_not_matched() {
    let mut seed = 7u64;
    let mut recording = noise(6 * RATE, 0.05, &mut seed);
    for (i, &v) in chirp(1, 2000.0, 400.0).iter().enumerate() {
        recording[RATE + i] += v;
    }
    assert!(best_match(&chirp(1, 300.0, 1800.0), &recording).score < HEARD);
    assert_eq!(
        best_match(&chirp(1, 300.0, 1800.0), &vec![0.0; 4 * RATE]).score,
        0.0,
        "silence matches nothing"
    );
}

#[test]
fn hear_wav_formats_resample_to_same_rate() {
    let tone_48: Vec<f32> = (0..48000)
        .map(|i| ((2.0 * PI * 440.0 * i as f64 / 48000.0).sin() * 0.5) as f32)
        .collect();
    let stereo = read_wav(&make_wav(&tone_48, 48000, 2, 32)).unwrap();
    assert_eq!(stereo.rate, 48000);
    assert!((stereo.samples[100] - tone_48[100]).abs() < 1e-6);

    let tone_44: Vec<f32> = (0..44100)
        .map(|i| ((2.0 * PI * 440.0 * i as f64 / 44100.0).sin() * 0.5) as f32)
        .collect();
    let mono = read_wav(&make_wav(&tone_44, 44100, 1, 16)).unwrap();
    let rs_stereo = resample(&stereo);
    let rs_mono = resample(&mono);
    assert_eq!(rs_stereo.len(), RATE);
    assert_eq!(rs_mono.len(), RATE);
    assert!(best_match(&rs_mono[..RATE / 2], &rs_stereo).score > 0.95);
    assert!(read_wav(b"not a wav at all, not even close")
        .unwrap_err()
        .contains("not a WAV"));
}

// --- scene tests (from test/dota-bench-scene.test.js) ---

#[test]
fn scene_bars_spawned_follow_and_body_of() {
    let alone = read_bars("green 906 1012 356\r\n");
    let with_dummy = read_bars("green 906 983 356\r\nred 1001 1099 360\r\nnoise\r\n");
    assert_eq!(
        alone,
        vec![Bar {
            kind: "green".into(),
            x0: 906,
            x1: 1012,
            y: 356,
            x: 959
        }]
    );
    let dummy = spawned(&alone, &with_dummy, "red").unwrap();
    assert_eq!(dummy.x, 1050);
    assert_eq!(
        spawned(&with_dummy, &with_dummy, "red"),
        None,
        "nothing new, no spawn"
    );

    let with_enemy = read_bars("green 500 590 520\nred 600 700 515\nred 1001 1099 360\n");
    let enemy = spawned(&with_dummy, &with_enemy, "red").unwrap();
    assert_eq!(enemy.x, 650);
    assert_eq!(
        follow(&with_enemy, (640, 520), "red", &[&dummy]).unwrap().x,
        650
    );
    assert_eq!(
        follow(&with_enemy, (enemy.x, enemy.y), "red", &[&enemy, &dummy]),
        None,
        "all reds skipped"
    );
    assert_eq!(
        follow(&with_enemy, (alone[0].x, alone[0].y), "green", &[])
            .unwrap()
            .x,
        545
    );
    assert_eq!(body_of(&dummy, 700.0), [1050, 470]);
    assert_eq!(
        body_of(&dummy, 1400.0),
        [1050, 415],
        "farther camera, shorter hero"
    );
}

#[test]
fn scene_frame_clamps_and_enforces_minimums() {
    assert_eq!(
        frame(&[[960, 540]], 0, [100, 50], [1920, 1080]),
        [910, 515, 100, 50]
    );
    assert_eq!(
        frame(&[[500, 500], [1300, 600]], 100, [0, 0], [1920, 1080]),
        [400, 400, 1000, 300]
    );
    assert_eq!(
        frame(&[[20, 1070]], 0, [400, 300], [1920, 1080]),
        [0, 780, 400, 300],
        "pushed back inside"
    );
    assert_eq!(
        frame(&[[0, 0], [5000, 5000]], 0, [640, 480], [1920, 1080]),
        [0, 0, 1920, 1080],
        "no bigger than the window"
    );
}

#[test]
fn scene_bind_of_dotakeys_backslash_with_no_escape() {
    let lst = "\t\t\"InspectHeroInWorld\"\n\t\t{\n\t\t\t\"Key\"\t\t\"I\"\n\t\t}\n\t\t\"Console\"\n\t\t{\n\t\t\t\"Key\"\t\t\"\\\"\n\t\t\t\"Mode\"\t\t\"0\"\n\t\t}\n\t\t\"AbilityUltimate\"\n\t\t{\n\t\t\t\"Mode\"\t\t\"2\"\n\t\t}\n";
    let console = bind_of(lst, "Console").unwrap();
    assert_eq!(console, "\\");
    assert_eq!(scan_code(&console), Some(0x2B));
    assert_eq!(bind_of(lst, "InspectHeroInWorld").as_deref(), Some("I"));
    assert_eq!(bind_of(lst, "AbilityUltimate"), None, "a block with no key");
    assert_eq!(bind_of("", "Console"), None);
}

#[test]
fn scene_read_skills_and_hero_defaults() {
    assert_eq!(
        read_skills("q, w,R@enemy").unwrap(),
        vec![
            Skill {
                key: "q".into(),
                enemy: false
            },
            Skill {
                key: "w".into(),
                enemy: false
            },
            Skill {
                key: "r".into(),
                enemy: true
            },
        ]
    );
    assert!(read_skills("qq").unwrap_err().contains("not a key"));
    assert!(read_skills("r@ally").unwrap_err().contains("only target"));
    for spec in [
        default_skills_for("terrorblade"),
        default_skills_for("necrolyte"),
        DEFAULT_SKILLS,
    ] {
        assert!(!read_skills(spec).unwrap().is_empty());
    }
    assert!(
        read_skills(default_skills_for("necrolyte"))
            .unwrap()
            .iter()
            .any(|s| s.key == "d" && s.enemy),
        "the Scepter's Death Seeker is aimed"
    );
}

#[test]
fn scene_unknown_commands_matches_whole_names() {
    let log = "10/24 16:16:49 Unknown command: d2mm_bench_1\r\n10/24 16:16:50 Unknown command: dota_camera_yaw\r\n10/24 16:16:50 Unknown command: dota_camera_center_on_hero\r\n";
    assert_eq!(
        unknown_commands(log, &["dota_camera_yaw 90", "dota_camera_center_on_hero"]),
        vec!["dota_camera_yaw", "dota_camera_center_on_hero"]
    );
    assert!(
        unknown_commands(log, &["dota_ability_debug_enable"]).is_empty(),
        "the -wtf one is known"
    );
    assert!(
        unknown_commands(log, &["dota_camera"]).is_empty(),
        "a name is matched whole, not as the start of another"
    );
}

// --- schema tests (from test/dota-bench-schema.test.ts) ---

#[test]
fn schema_refuses_without_search_path_patch_and_writes_nothing() {
    let (_root, dir, table, pak) = make_game("schema-no-patch", false);
    let err = place_schema(&table, &dir, None).unwrap_err();
    assert!(err.contains("safe mode off"), "{err}");
    assert!(!pak.exists());
}

#[test]
fn schema_places_table_and_restores_apps_own() {
    let (_root, dir, table, pak) = make_game("schema-restore", true);
    fs::create_dir_all(pak.parent().unwrap()).unwrap();
    fs::write(&pak, "the app").unwrap();
    let placed = place_schema(&table, &dir, None).unwrap();
    let index = vpk::read_index_file(&pak).unwrap();
    assert_eq!(
        vpk::list_paths(&index).unwrap(),
        vec!["scripts/items/items_game.txt"]
    );
    let raw = fs::read(&pak).unwrap();
    assert!(raw.windows(TABLE.len()).any(|w| w == TABLE.as_bytes()));
    placed.unplace().unwrap();
    assert_eq!(fs::read_to_string(&pak).unwrap(), "the app");
    assert!(!PathBuf::from(format!("{}.bench-kept", pak.display())).exists());
}

#[test]
fn schema_recovers_kept_table_from_dead_run_and_rejects_bad_input() {
    let (_root, dir, table, pak) = make_game("schema-dead-run", true);
    fs::create_dir_all(pak.parent().unwrap()).unwrap();
    fs::write(&pak, "the dead run").unwrap();
    fs::write(format!("{}.bench-kept", pak.display()), "the app").unwrap();
    let placed = place_schema(&table, &dir, None).unwrap();
    placed.unplace().unwrap();
    assert_eq!(fs::read_to_string(&pak).unwrap(), "the app");
    let err = place_schema(&dir.join("dota/gameinfo.gi"), &dir, None).unwrap_err();
    assert!(err.contains("neither a VPK nor an items_game"), "{err}");
}

#[test]
fn schema_heals_unsigned_patch_when_safe_mode_off_and_refuses_otherwise() {
    let (_root, dir, table, _pak) = make_game("schema-heal", true);
    let sig = patcher::paths(&dir).signatures;
    fs::create_dir_all(sig.parent().unwrap()).unwrap();
    fs::write(&sig, format!("DIGEST:{}\r\n", "C".repeat(40))).unwrap();
    let err = place_schema(&table, &dir, None).unwrap_err();
    assert!(err.contains("safe mode off"), "{err}");

    let backup = temp("schema-heal-backup");
    let placed = place_schema(&table, &dir, Some(&backup.0)).unwrap();
    assert!(patch_state(&dir, None).unwrap().signed);
    placed.unplace().unwrap();
}

// --- cleanup tests: byte-for-byte restoration on error, panic, and emergency Ctrl+C ---

#[test]
fn cleanup_after_error_leaves_game_folder_byte_for_byte_identical() {
    let (root, dir, table, pak) = make_game("cleanup-err", true);
    // Existing user mods in dota_russian and existing deployed schema in dota_mods.
    let lang = dir.join("dota_russian");
    fs::create_dir_all(&lang).unwrap();
    fs::write(lang.join("pak02_dir.vpk"), b"existing user mod 02").unwrap();
    fs::write(lang.join("pak30_dir.vpk"), b"existing user mod 30").unwrap();
    fs::create_dir_all(pak.parent().unwrap()).unwrap();
    fs::write(&pak, b"existing deployed schema bytes\x00\xff").unwrap();

    let mod_vpk = root.0.join("bench_mod_dir.vpk");
    fs::write(
        &mod_vpk,
        vpk::build(&[entry_at("panorama/test.txt", b"bench mod".to_vec().into())]),
    )
    .unwrap();

    let before = snapshot(&dir);

    let err = (|| -> Result<(), String> {
        let guard = BenchGuard::isolated();
        let placed = install_mod(&mod_vpk, &dir, "russian")?;
        // Allocates a free slot, never overwriting pak02_dir.vpk.
        assert_ne!(
            placed.file.file_name().and_then(|n| n.to_str()),
            Some("pak02_dir.vpk")
        );
        assert!(placed.file.exists());
        guard.set_placed(placed);

        let schema = place_schema(&table, &dir, None)?;
        guard.set_schema(schema);
        assert_ne!(snapshot(&dir), before, "install mutated the game folder");

        // Simulated failure during the run after both mod and schema are installed.
        Err("bench: simulated failure after install".into())
    })()
    .unwrap_err();
    assert!(err.contains("simulated failure"));

    assert_eq!(
        snapshot(&dir),
        before,
        "game folder must be byte-for-byte identical after error"
    );
}

#[test]
fn cleanup_after_panic_leaves_game_folder_byte_for_byte_identical() {
    let (root, dir, table, _pak) = make_game("cleanup-panic", true);
    // Neither dota_russian nor dota_mods exists beforehand.
    let mod_vpk = root.0.join("bench_mod_dir.vpk");
    fs::write(
        &mod_vpk,
        vpk::build(&[entry_at("panorama/p.txt", b"panic test".to_vec().into())]),
    )
    .unwrap();

    let before = snapshot(&dir);

    let res = catch_unwind(AssertUnwindSafe(|| {
        let guard = BenchGuard::isolated();
        let placed = install_mod(&mod_vpk, &dir, "russian").unwrap();
        guard.set_placed(placed);
        let schema = place_schema(&table, &dir, None).unwrap();
        guard.set_schema(schema);
        assert_ne!(snapshot(&dir), before, "install must mutate before panic");
        panic!("simulated panic after install");
    }));
    let payload = res.unwrap_err();
    let msg = payload.downcast_ref::<&str>().copied().unwrap_or("");
    assert_eq!(msg, "simulated panic after install");

    assert_eq!(
        snapshot(&dir),
        before,
        "game folder must be byte-for-byte identical after panic"
    );
}

#[test]
fn cleanup_on_emergency_ctrl_c_restores_byte_for_byte_and_is_idempotent() {
    let (root, dir, table, pak) = make_game("cleanup-ctrlc", true);
    fs::create_dir_all(pak.parent().unwrap()).unwrap();
    fs::write(&pak, b"original schema").unwrap();
    let mod_vpk = root.0.join("bench_mod_dir.vpk");
    fs::write(
        &mod_vpk,
        vpk::build(&[entry_at("panorama/c.txt", b"ctrlc".to_vec().into())]),
    )
    .unwrap();

    let before = snapshot(&dir);

    {
        let guard = BenchGuard::isolated();
        guard.set_placed(install_mod(&mod_vpk, &dir, "russian").unwrap());
        guard.set_schema(place_schema(&table, &dir, None).unwrap());
        assert_ne!(snapshot(&dir), before);

        // Simulate Windows CTRL_CLOSE_EVENT / second Ctrl+C handler running before Drop.
        guard.emergency_cleanup().unwrap();
        assert_eq!(snapshot(&dir), before);
        // Dropping `guard` now must be a clean no-op and keep everything identical.
    }
    assert_eq!(snapshot(&dir), before);
}

#[test]
fn install_mod_refuses_when_all_slots_are_occupied_and_writes_nothing() {
    let (root, dir, _table, _pak) = make_game("slots-full", false);
    let lang = dir.join("dota_russian");
    fs::create_dir_all(&lang).unwrap();
    for n in 2..=99 {
        fs::write(lang.join(format!("pak{n:02}_dir.vpk")), b"taken").unwrap();
    }
    let mod_vpk = root.0.join("bench_mod_dir.vpk");
    fs::write(&mod_vpk, b"mod").unwrap();
    let before = snapshot(&dir);
    let err = install_mod(&mod_vpk, &dir, "russian").unwrap_err();
    assert!(
        !err.contains("no Dota 2 files"),
        "should fail on full slots, not missing game: {err}"
    );
    assert_eq!(snapshot(&dir), before);
}

// --- helper tests ---

#[test]
fn helpers_find_ps_dir_parse_steam_and_log_since() {
    let ps_dir = find_ps_dir().unwrap();
    assert!(ps_dir.join("idle.ps1").is_file());
    assert!(ps_dir.join("bars.ps1").is_file());

    let reg = "\r\nHKEY_CURRENT_USER\\Software\\Valve\\Steam\r\n    SteamExe    REG_SZ    e:/steam/steam.exe\r\n";
    assert_eq!(parse_steam_exe(reg).as_deref(), Some("e:/steam/steam.exe"));
    assert_eq!(parse_steam_exe("nothing here"), None);

    let tmp = temp("log-since");
    let log = tmp.0.join("console.log");
    fs::write(&log, "hello log").unwrap();
    let old = SystemTime::now()
        .checked_sub(Duration::from_secs(60))
        .unwrap();
    let future = SystemTime::now() + Duration::from_secs(60);
    assert_eq!(log_since(&log, old), "hello log");
    assert_eq!(log_since(&log, future), "");
    assert_eq!(log_since(&tmp.0.join("missing.log"), old), "");
}

/// A mod the game still holds: the bench says so with the path, and does not claim it is out.
#[test]
#[cfg(windows)]
fn a_mod_that_cannot_be_taken_out_is_an_error_not_a_silent_success() {
    use std::os::windows::fs::OpenOptionsExt;
    let (_t, game, vpk, _table) = make_game("held", false);
    let placed = install_mod(&vpk, &game, "russian").unwrap();
    let file = placed.file.clone();
    let held = fs::OpenOptions::new().read(true).share_mode(1).open(&file).unwrap();
    let guard = BenchGuard::isolated();
    guard.set_placed(placed);
    let mut said = Vec::new();
    let err = guard.finish(&mut said).unwrap_err();
    assert!(err.contains(&file.display().to_string()), "{err}");
    assert!(!String::from_utf8_lossy(&said).contains("taken out"));
    drop(held);
}
