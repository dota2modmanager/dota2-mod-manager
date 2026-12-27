//! Every rule of `mm-ci rollback`, ported from `test/rollback.test.ts` with the same data, plus
//! round-trip, signing, date and `--file` CLI tests. Never reads `CATALOG_KEY` from the environment.

use std::path::PathBuf;

use ed25519_dalek::SigningKey;
use mm_core::{beta, catalog_signature, remote_config};
use serde_json::{json, Value};

use super::logic::*;
use super::sign::*;
use super::{random_salt, run_with, run_with_release_check, sig_path_of};
use crate::bases::base64_of;

const TODAY: &str = "2026-09-16";
const TESTER: &str = "123456789012345678";
const GITLAB: &str = "https://gitlab.com/rotten/mirror/-/raw/main/assets/files/";

fn empty() -> Value {
    json!({ "features": {}, "notices": [] })
}

fn install_270() -> BlockArgs<'static> {
    BlockArgs {
        feature: "install",
        versions: "2.7.0",
        until: "2026-09-30",
        en: "Installing is paused in 2.7.0. Update to 2.7.1.",
        ru: "В 2.7.0 установка на паузе. Обнови до 2.7.1.",
        url: None,
    }
}

fn test_keypair(seed_byte: u8) -> (String, String) {
    let key = SigningKey::from_bytes(&[seed_byte; 32]);
    let mut pkcs8 = vec![0x30, 0x2e, 0x02, 0x01, 0x00, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x04, 0x22, 0x04, 0x20];
    pkcs8.extend_from_slice(&key.to_bytes());
    let pem = format!("-----BEGIN PRIVATE KEY-----\n{}\n-----END PRIVATE KEY-----\n", base64_of(&pkcs8));
    let mut spki = vec![0x30, 0x2a, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x03, 0x21, 0x00];
    spki.extend_from_slice(key.verifying_key().as_bytes());
    (pem, base64_of(&spki))
}

struct Temp(PathBuf);

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn temp(name: &str) -> Temp {
    let dir = std::env::temp_dir().join(format!("mm-ci-rollback-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    Temp(dir)
}

fn run_cli(
    args: &[&str],
    today: &str,
    key_file: Option<&std::path::Path>,
    pinned: Option<&str>,
) -> Result<String, String> {
    let args: Vec<String> = args.iter().map(|s| (*s).to_string()).collect();
    let mut out = Vec::new();
    run_with(&args, today, key_file, pinned, &mut out)?;
    Ok(String::from_utf8(out).unwrap())
}

#[test]
fn a_block_names_the_broken_versions_the_last_day_and_the_reason_in_both_languages() {
    let mut args = install_270();
    args.versions = "2.7.0-2.7.1";
    let (config, id) = add_block(&empty(), &args, TODAY).unwrap();
    let norm = remote_config::normalize(&config);

    let blocks = norm["blocks"].as_array().unwrap();
    let notices = norm["notices"].as_array().unwrap();
    assert_eq!(blocks.len(), 1);
    assert_eq!(blocks[0]["id"], id);
    assert_eq!(blocks[0]["feature"], args.feature);
    assert_eq!(blocks[0]["en"], args.en);
    assert_eq!(blocks[0]["ru"], args.ru);
    assert_eq!(blocks[0]["minVersion"], "2.7.0");
    assert_eq!(blocks[0]["maxVersion"], "2.7.1");
    assert_eq!(blocks[0]["until"], args.until);

    assert_eq!(notices.len(), 1);
    assert_eq!(notices[0]["id"], id);
    assert_eq!(notices[0]["level"], "warn");
    assert_eq!(notices[0]["en"], args.en);
    assert_eq!(notices[0]["ru"], args.ru);
    assert_eq!(notices[0]["minVersion"], "2.7.0");
    assert_eq!(notices[0]["maxVersion"], "2.7.1");
    assert_eq!(notices[0]["until"], args.until);
    assert_eq!(norm["features"], json!({}));
}

#[test]
fn a_block_aimed_at_versions_that_cannot_read_it_is_refused_with_what_to_do_instead() {
    assert!(remote_config::cmp_version(remote_config::BLOCKS_SINCE, "2.6.12") > 0);
    let mut a = install_270();
    a.versions = "2.6.12";
    assert!(add_block(&empty(), &a, TODAY).unwrap_err().contains("2.6.13"));
    let mut b = install_270();
    b.versions = "2.6.0-2.7.0";
    let err = add_block(&empty(), &b, TODAY).unwrap_err();
    assert!(err.contains("everywhere") && err.contains("npm run rollback --"), "{err}");
}

#[test]
fn switching_off_everywhere_and_restoring_updates_features() {
    let off = switch_off(&empty(), "voice", "Voices are paused.", "Озвучка на паузе.").unwrap();
    assert_eq!(remote_config::normalize(&off)["features"]["voice"]["off"], true);
    let on = switch_on(&off, "voice").unwrap();
    assert_eq!(remote_config::normalize(&on)["features"], json!({}));
    let err = switch_on(&on, "voice").unwrap_err();
    assert!(err.contains("not switched off") && err.contains("npm run rollback --"), "{err}");
}

#[test]
fn lifting_a_block_takes_its_notice_with_it_and_leaves_the_others() {
    let (config, _) = add_block(&empty(), &install_270(), TODAY).unwrap();
    let mut cos = install_270();
    cos.feature = "cosmetics";
    let (both, id) = add_block(&config, &cos, TODAY).unwrap();

    let lifted = lift_block(&both, &id).unwrap();
    let features: Vec<&str> = lifted["blocks"].as_array().unwrap().iter().map(|b| b["feature"].as_str().unwrap()).collect();
    assert_eq!(features, ["install"]);
    let notice_ids: Vec<&str> = lifted["notices"].as_array().unwrap().iter().map(|n| n["id"].as_str().unwrap()).collect();
    assert_eq!(notice_ids, [lifted["blocks"][0]["id"].as_str().unwrap()]);
    let err = lift_block(&lifted, &id).unwrap_err();
    assert!(err.contains("nothing has the id") && err.contains("npm run rollback --"), "{err}");
}

#[test]
fn pruning_takes_out_only_what_is_past_its_day() {
    let mut first = install_270();
    first.until = "2026-09-20";
    let (config, _) = add_block(&empty(), &first, TODAY).unwrap();
    let mut second = install_270();
    second.feature = "cosmetics";
    second.until = "2026-10-20";
    let (config, _) = add_block(&config, &second, TODAY).unwrap();

    let (pruned, gone) = prune_expired(&config, "2026-09-25");
    let features: Vec<&str> = pruned["blocks"].as_array().unwrap().iter().map(|b| b["feature"].as_str().unwrap()).collect();
    assert_eq!(features, ["cosmetics"]);
    assert_eq!(pruned["notices"].as_array().unwrap().len(), 1);
    assert_eq!(gone.len(), 1);
}

#[test]
fn nonsense_is_refused_before_anything_is_written() {
    let mut cases: Vec<(BlockArgs<'static>, &str)> = Vec::new();
    let mut c = install_270();
    c.feature = "selfDestruct";
    cases.push((c, "not a switch"));
    let mut c = install_270();
    c.ru = "  ";
    cases.push((c, "--en and --ru"));
    let mut c = install_270();
    c.until = "next week";
    cases.push((c, "--until must be a day"));
    let mut c = install_270();
    c.until = "2026-09-01";
    cases.push((c, "already past"));
    let mut c = install_270();
    c.versions = "2.7.1-2.7.0";
    cases.push((c, "comes after"));
    let mut c = install_270();
    c.versions = "latest";
    cases.push((c, "--versions must look like"));
    let mut c = install_270();
    c.url = Some("http://example.com");
    cases.push((c, "https"));

    for (bad, why) in cases {
        let err = add_block(&empty(), &bad, TODAY).unwrap_err();
        assert!(err.contains(why), "expected \"{why}\" in \"{err}\"");
    }
}

#[test]
fn dates_follow_node_24_date_parse() {
    // Node 24 Date.parse("2026-02-31T00:00:00Z") overflows to 2026-03-03 rather than returning NaN
    assert!(is_valid_day("2026-02-31"));
    assert!(is_valid_day("2026-09-30"));
    for bad in ["2026-00-01", "2026-13-01", "2026-01-00", "2026-01-32", "2026-9-01", "soon"] {
        assert!(!is_valid_day(bad), "{bad}");
    }
}

#[test]
fn a_block_with_a_damaged_last_day_is_dropped_not_held_forever() {
    let out = remote_config::normalize(&json!({
        "blocks": [
            { "id": "a", "feature": "install", "minVersion": "2.7.0", "until": "soon" },
            { "id": "b", "feature": "install", "minVersion": "2.7.0" },
            { "id": "c", "feature": "selfDestruct", "until": "2026-09-30" },
        ]
    }));
    assert_eq!(out["blocks"], json!([]));
}

#[test]
fn the_file_is_written_with_lf_only_and_app_json_round_trips_byte_for_byte() {
    let text = serialize(&add_block(&empty(), &install_270(), TODAY).unwrap().0);
    assert!(!text.contains('\r'));
    assert!(text.ends_with('\n'));

    let app_json = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../config/app.json");
    let raw = std::fs::read(&app_json).unwrap();
    let parsed: Value = serde_json::from_slice(&raw).unwrap();
    assert_eq!(serialize(&parsed).into_bytes(), raw, "config/app.json must round-trip byte for byte");
}

#[test]
fn a_key_the_app_does_not_pin_is_refused_and_key_material_never_leaks() {
    let (pem, pinned) = test_keypair(7);
    let bytes = serialize(&empty()).into_bytes();

    let sig = sign_for(&bytes, &pem, Some(&pinned)).unwrap();
    assert!(sig.ends_with('\n'));
    assert!(catalog_signature::verify(&bytes, &sig, &pinned));
    assert!(sign_for(&bytes, &pem, None).unwrap_err().contains("not the one the app pins"));

    let secret = "SECRET-KEY-BYTES-MUST-NOT-APPEAR";
    let err = sign_for(&bytes, secret, Some(&pinned)).unwrap_err();
    assert!(!err.contains(secret), "{err}");
}

#[test]
fn the_list_says_what_the_file_is_doing_today() {
    assert_eq!(describe(&empty(), TODAY), ["nothing is switched off and nobody is told anything"]);

    let mut args = install_270();
    args.until = "2026-09-20";
    let (config, _) = add_block(&empty(), &args, TODAY).unwrap();
    let config = switch_off(&config, "voice", "Voices are paused.", "x").unwrap();
    let lines = describe(&config, "2026-09-25");
    assert!(lines.iter().any(|l| l.starts_with("OFF EVERYWHERE") && l.contains("voice")));
    assert!(lines.iter().any(|l| l.starts_with("expired") && l.contains("install in 2.7.0")));
}

#[test]
fn an_account_goes_on_the_list_as_a_hash_and_never_as_itself() {
    let (config, already) = invite(&empty(), TESTER, random_salt).unwrap();
    assert!(!already);
    let ids = config["beta"]["ids"].as_array().unwrap();
    assert_eq!(ids.len(), 1);
    let hash = ids[0].as_str().unwrap();
    assert_eq!(hash.len(), 64);
    assert!(hash.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)));
    assert!(config["beta"]["salt"].as_str().unwrap().len() >= 16);
    assert!(!serialize(&config).contains(TESTER));
}

#[test]
fn the_salt_is_made_once_a_second_invitation_keeps_the_first() {
    let (one, _) = invite(&empty(), TESTER, random_salt).unwrap();
    let (two, _) = invite(&one, "234567890123456789", random_salt).unwrap();
    assert_eq!(two["beta"]["salt"], one["beta"]["salt"]);
    assert_eq!(two["beta"]["ids"].as_array().unwrap().len(), 2);
    assert_eq!(two["beta"]["ids"][0], one["beta"]["ids"][0]);

    let (again, already) = invite(&two, TESTER, random_salt).unwrap();
    assert!(already);
    assert_eq!(again["beta"]["ids"].as_array().unwrap().len(), 2);
}

#[test]
fn what_the_tool_writes_is_what_the_app_lets_in() {
    let written: Value = serde_json::from_str(&serialize(&invite(&empty(), TESTER, random_salt).unwrap().0)).unwrap();
    let norm = remote_config::normalize(&written);
    let salt = norm["beta"]["salt"].as_str().unwrap();
    assert_eq!(norm["beta"]["ids"], json!([beta::id_hash(TESTER, salt)]));
}

#[test]
fn a_typo_is_refused_rather_than_written() {
    for bad in ["fleece", "12345", "", "1234567890123456789012345"] {
        assert!(invite(&empty(), bad, random_salt).unwrap_err().contains("Discord account id"), "{bad}");
    }
    let spaced = format!(" {TESTER} ");
    assert_eq!(invite(&empty(), &spaced, random_salt).unwrap().0["beta"]["ids"].as_array().unwrap().len(), 1);
}

#[test]
fn the_tool_stops_where_the_app_stops_reading_testers() {
    let mut config = empty();
    for i in 0..remote_config::MAX_TESTERS {
        let id = format!("{}", 100_000_000_000_000_000u64 + i as u64);
        config = invite(&config, &id, random_salt).unwrap().0;
    }
    assert_eq!(config["beta"]["ids"].as_array().unwrap().len(), remote_config::MAX_TESTERS);
    assert!(invite(&config, "999999999999999999", random_salt).unwrap_err().contains("take somebody off"));
}

#[test]
fn taking_somebody_off_needs_their_id_and_an_empty_list_leaves_no_block() {
    let (config, _) = invite(&empty(), TESTER, random_salt).unwrap();
    let (config, _) = invite(&config, "234567890123456789", random_salt).unwrap();

    let (gone, found) = uninvite(&config, TESTER).unwrap();
    assert!(found);
    assert_eq!(gone["beta"]["ids"].as_array().unwrap().len(), 1);
    assert_eq!(describe(&gone, TODAY), ["beta            1 account(s) offered the unreleased build"]);

    let (none, _) = uninvite(&gone, "234567890123456789").unwrap();
    assert!(none.get("beta").is_none());
    assert!(!uninvite(&config, "345678901234567890").unwrap().1);
    assert!(uninvite(&empty(), TESTER).unwrap_err().contains("nobody is on the list"));
}

#[test]
fn a_mirror_the_app_would_ignore_is_refused() {
    let (config, id) = add_mirror(&empty(), GITLAB, "").unwrap();
    assert_eq!(id, "gitlab.com");
    assert_eq!(config["mirrors"], json!([{ "id": "gitlab.com", "base": GITLAB }]));
    assert_eq!(
        remote_config::normalize(&config)["mirrors"],
        json!([{ "id": "gitlab.com", "base": GITLAB, "host": "gitlab.com" }])
    );

    for bad in [
        "http://plain.example/files/",
        "https://no-slash.example/files",
        GITLAB,
        "https://raw.githubusercontent.com/h6rd/x/main/assets/files/",
    ] {
        assert!(add_mirror(&config, bad, "").unwrap_err().contains("would not take"), "{bad}");
    }
}

#[test]
fn the_tool_stops_where_the_app_stops_reading_mirrors() {
    let mut config = empty();
    for i in 0..4 {
        config = add_mirror(&config, &format!("https://m{i}.example/files/"), "").unwrap().0;
    }
    assert_eq!(config["mirrors"].as_array().unwrap().len(), 4);
    assert!(add_mirror(&config, "https://one-more.example/files/", "").unwrap_err().contains("take one out first"));
}

#[test]
fn a_mirror_comes_out_by_id_or_host_and_last_one_leaves_no_key() {
    let (config, _) = add_mirror(&empty(), GITLAB, "rotten").unwrap();
    let (config, _) = add_mirror(&config, "https://other.example/files/", "").unwrap();
    assert_eq!(
        describe(&config, TODAY),
        [
            "mirror          rotten: https://gitlab.com/rotten/mirror/-/raw/main/assets/files/",
            "mirror          other.example: https://other.example/files/",
        ]
    );

    let by_id = drop_mirror(&config, "rotten").unwrap();
    assert_eq!(by_id["mirrors"][0]["id"], "other.example");
    assert!(drop_mirror(&by_id, "other.example").unwrap().get("mirrors").is_none());
    assert_eq!(drop_mirror(&config, "gitlab.com").unwrap()["mirrors"][0]["id"], "other.example");
    assert!(drop_mirror(&empty(), "rotten").unwrap_err().contains("no mirror here"));
}

#[test]
fn a_mod_marked_as_misbehaving_is_read_and_comes_off_again() {
    let pudge = IssueArgs {
        cat: "heroes",
        mod_name: "Pudge Arcana",
        en: "Artifacts on the back",
        ru: "Артефакты на спине",
        until: Some(""),
        revoked: false,
    };
    let config = mark_issue(&empty(), &pudge).unwrap();
    let updated = IssueArgs { en: "Back fixed, hook still wrong", until: Some("2026-10-01"), ..pudge };
    let config = mark_issue(&config, &updated).unwrap();
    assert_eq!(
        remote_config::normalize(&config)["issues"],
        json!([{
            "cat": "heroes",
            "mod": "Pudge Arcana",
            "ru": "Артефакты на спине",
            "en": "Back fixed, hook still wrong",
            "until": "2026-10-01",
        }])
    );
    assert_eq!(
        describe(&config, TODAY),
        ["issue           heroes / Pudge Arcana: Back fixed, hook still wrong (until 2026-10-01)"]
    );

    assert!(mark_issue(&empty(), &IssueArgs { ru: "", ..pudge }).unwrap_err().contains("--en and --ru"));
    assert!(mark_issue(&empty(), &IssueArgs { cat: "", ..pudge }).unwrap_err().contains("category id"));
    assert!(mark_issue(&empty(), &IssueArgs { until: Some("soon"), ..pudge }).unwrap_err().contains("YYYY-MM-DD"));
    assert!(clear_issue(&config, "heroes", "Someone else").unwrap_err().contains("no issue here"));
    assert!(clear_issue(&config, "heroes", "Pudge Arcana").unwrap().get("issues").is_none());
}

#[test]
fn revoked_marks_the_mod_for_removal_and_listing_says_so() {
    let meta = IssueArgs {
        cat: "heroes",
        mod_name: "Gridstudio Hero Meta",
        en: "Black screen in a match",
        ru: "Чёрный экран в матче",
        until: None,
        revoked: true,
    };
    let config = mark_issue(&empty(), &meta).unwrap();
    assert_eq!(remote_config::normalize(&config)["issues"][0]["revoked"], true);
    assert_eq!(describe(&config, TODAY), ["revoked         heroes / Gridstudio Hero Meta: Black screen in a match"]);
    let plain = mark_issue(&empty(), &IssueArgs { revoked: false, ..meta }).unwrap();
    assert!(remote_config::normalize(&plain)["issues"][0].get("revoked").is_none());
}

#[test]
fn the_note_at_the_head_of_the_file_names_every_switch() {
    let note = readme();
    for name in remote_config::SWITCHABLE {
        assert!(note.contains(name), "{name} is not in the note");
    }
    assert!(note.contains(remote_config::BLOCKS_SINCE));
    assert!(note.contains("npm run rollback"));
    assert!(!note.contains("tools/rollback.mjs"));
}

#[test]
fn cli_signs_refuses_wrong_key_and_leaves_first_file_on_sig_failure() {
    let dir = temp("cli");
    let cfg = dir.0.join("app.json");
    let sig = sig_path_of(&cfg);
    std::fs::write(&cfg, serialize(&empty())).unwrap();
    let cfg_s = cfg.to_str().unwrap();

    let (pem, pinned) = test_keypair(11);
    let (other_pem, _) = test_keypair(12);
    let key_ok = dir.0.join("ok.pem");
    let key_bad = dir.0.join("bad.pem");
    std::fs::write(&key_ok, &pem).unwrap();
    std::fs::write(&key_bad, &other_pem).unwrap();

    // wrong key refuses before writing anything
    let before = std::fs::read(&cfg).unwrap();
    let err = run_cli(
        &["everywhere", "voice", "--en", "Paused", "--ru", "Пауза", "--file", cfg_s],
        TODAY,
        Some(&key_bad),
        Some(&pinned),
    )
    .unwrap_err();
    assert!(err.contains("not the one the app pins"), "{err}");
    assert_eq!(std::fs::read(&cfg).unwrap(), before);
    assert!(!sig.exists());

    // right key writes and signs, with _readme first
    let out = run_cli(
        &["everywhere", "voice", "--en", "Paused", "--ru", "Пауза", "--file", cfg_s],
        TODAY,
        Some(&key_ok),
        Some(&pinned),
    )
    .unwrap();
    assert!(out.contains("written and signed with the key the app pins"), "{out}");
    let written = std::fs::read(&cfg).unwrap();
    let written_sig = std::fs::read_to_string(&sig).unwrap();
    assert!(catalog_signature::verify(&written, &written_sig, &pinned));
    let parsed: Value = serde_json::from_slice(&written).unwrap();
    assert_eq!(parsed.as_object().unwrap().keys().next().map(String::as_str), Some("_readme"));

    // a signature that cannot be written: the config goes back too, or every copy would ignore it
    std::fs::remove_file(&sig).unwrap();
    std::fs::create_dir(&sig).unwrap();
    let err = run_cli(&["restore", "voice", "--file", cfg_s], TODAY, Some(&key_ok), Some(&pinned)).unwrap_err();
    assert!(err.contains("app.json.sig") && err.contains("is as it was"), "{err}");
    assert_eq!(std::fs::read(&cfg).unwrap(), written);

    // sign without key is refused; unsigned write warns; sign keeps raw bytes untouched
    std::fs::remove_dir(&sig).unwrap();
    assert!(run_cli(&["sign", "--file", cfg_s], TODAY, None, Some(&pinned)).unwrap_err().contains("CATALOG_KEY"));
    let unsigned = run_cli(&["--file", cfg_s, "mirror", GITLAB, "--id", "rotten"], TODAY, None, Some(&pinned)).unwrap();
    assert!(unsigned.contains("WRITTEN BUT NOT SIGNED") && unsigned.contains("npm run rollback -- sign"), "{unsigned}");
    let raw_before_sign = std::fs::read(&cfg).unwrap();
    let signed_out = run_cli(&["sign", "--file", cfg_s], TODAY, Some(&key_ok), Some(&pinned)).unwrap();
    assert!(signed_out.contains("written with the key the app pins"), "{signed_out}");
    assert_eq!(std::fs::read(&cfg).unwrap(), raw_before_sign);
    assert!(catalog_signature::verify(&raw_before_sign, &std::fs::read_to_string(&sig).unwrap(), &pinned));
    assert!(run_cli(&["nonsense", "--file", cfg_s], TODAY, None, None).unwrap_err().contains("no command \"nonsense\""));
}

#[test]
fn removing_keys_preserves_order_and_pkcs8_v2_pem_is_accepted() {
    let mut cfg = json!({ "_readme": "x", "features": {}, "notices": [], "beta": null, "mirrors": [{ "id": "a", "base": GITLAB }], "cloud": { "api": "https://x.dev" } });
    cfg["beta"] = invite(&empty(), TESTER, random_salt).unwrap().0["beta"].clone();
    let after = uninvite(&cfg, TESTER).unwrap().0;
    let keys: Vec<&str> = after.as_object().unwrap().keys().map(String::as_str).collect();
    assert_eq!(keys, ["_readme", "features", "notices", "mirrors", "cloud"]);

    let key = SigningKey::from_bytes(&[9; 32]);
    let mut v2 = vec![0x30, 0x51, 0x02, 0x01, 0x01, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x04, 0x22, 0x04, 0x20];
    v2.extend_from_slice(&key.to_bytes());
    v2.extend_from_slice(&[0x81, 0x21, 0x00]);
    v2.extend_from_slice(key.verifying_key().as_bytes());
    let pem = format!("-----BEGIN PRIVATE KEY-----\n{}\n-----END PRIVATE KEY-----\n", base64_of(&v2));
    assert_eq!(parse_private_key(&pem).unwrap().to_bytes(), key.to_bytes());
}

#[test]
fn new_feature_names_and_single_channels_are_accepted_and_typos_list_known_names() {
    // new feature switch + restore
    let off = switch_off(&empty(), "preview3d", "3D paused.", "3D на паузе.").unwrap();
    assert_eq!(remote_config::normalize(&off)["features"]["preview3d"]["off"], true);
    let on = switch_on(&off, "preview3d").unwrap();
    assert_eq!(remote_config::normalize(&on)["features"], json!({}));

    // single switchable channel in everywhere and block
    let ch = switch_off(&empty(), "channel:social:mark", "Marks paused.", "Оценки на паузе.").unwrap();
    assert_eq!(remote_config::normalize(&ch)["features"]["channel:social:mark"]["off"], true);
    let mut b = install_270();
    b.feature = "channel:presets:apply";
    b.versions = "6.11.0";
    let (blocked, id) = add_block(&empty(), &b, TODAY).unwrap();
    assert!(id.contains("channel:presets:apply"));
    assert_eq!(remote_config::normalize(&blocked)["blocks"][0]["feature"], "channel:presets:apply");

    // typo refuses and lists known feature names
    let err = switch_off(&empty(), "preview3dd", "x", "x").unwrap_err();
    assert!(err.contains("preview3d") && err.contains("minigames") && err.contains("channel:<name>"), "{err}");

    // Always channel cannot be switched off
    let err = switch_off(&empty(), "channel:mods:remove", "x", "x").unwrap_err();
    assert!(err.contains("Always") && err.contains("install"), "{err}");

    // nonexistent channel is refused
    let err = switch_off(&empty(), "channel:no:such", "x", "x").unwrap_err();
    assert!(err.contains("not a switch") && err.contains("install"), "{err}");
}

#[test]
fn require_sets_and_clears_min_supported_and_checks_published_release_unless_forced() {
    let args = RequireArgs {
        version: "6.12.0",
        en: "Update to 6.12.0.",
        ru: "Обнови до 6.12.0.",
        until: Some("2026-10-01"),
        force: false,
    };

    // unpublished release is refused without --force
    let err = require_version(&empty(), &args, TODAY, |_| Ok(false)).unwrap_err();
    assert!(err.contains("no published release") && err.contains("--force"), "{err}");
    let err = require_version(&empty(), &args, TODAY, |_| Err("offline".into())).unwrap_err();
    assert!(err.contains("offline") && err.contains("--force"), "{err}");

    // --force bypasses the release check
    let forced = require_version(&empty(), &RequireArgs { force: true, ..args }, TODAY, |_| {
        panic!("release check must not run with --force")
    })
    .unwrap();
    assert_eq!(remote_config::normalize(&forced)["minSupported"]["version"], "6.12.0");

    // published release succeeds, describes, prunes when past until, and clears with require off
    let set = require_version(&empty(), &args, TODAY, |v| Ok(v == "6.12.0")).unwrap();
    assert_eq!(remote_config::normalize(&set)["minSupported"]["until"], "2026-10-01");
    assert_eq!(describe(&set, TODAY), ["require         >= 6.12.0 (until 2026-10-01): Update to 6.12.0."]);
    assert_eq!(describe(&set, "2026-10-02"), ["expired         >= 6.12.0 (until 2026-10-01): Update to 6.12.0."]);
    let (pruned, gone) = prune_expired(&set, "2026-10-02");
    assert!(pruned.get("minSupported").is_none());
    assert_eq!(gone, ["minSupported (6.12.0)"]);

    let cleared = clear_require(&set).unwrap();
    assert!(cleared.get("minSupported").is_none());
    assert!(clear_require(&cleared).unwrap_err().contains("no minimum version"));

    // bad version, missing text, past/invalid until are refused
    assert!(require_version(&empty(), &RequireArgs { version: "latest", ..args }, TODAY, |_| Ok(true)).unwrap_err().contains("6.12.0"));
    assert!(require_version(&empty(), &RequireArgs { ru: " ", ..args }, TODAY, |_| Ok(true)).unwrap_err().contains("--en and --ru"));
    assert!(require_version(&empty(), &RequireArgs { until: Some("soon"), ..args }, TODAY, |_| Ok(true)).unwrap_err().contains("--until must be a day"));
    assert!(require_version(&empty(), &RequireArgs { until: Some("2026-09-01"), ..args }, TODAY, |_| Ok(true)).unwrap_err().contains("already past"));

    // CLI round-trip for require, --force and require off
    let dir = temp("require");
    let cfg = dir.0.join("app.json");
    std::fs::write(&cfg, serialize(&empty())).unwrap();
    let cfg_s = cfg.to_str().unwrap();
    let run_req = |argv: &[&str], published: bool| -> Result<String, String> {
        let argv: Vec<String> = argv.iter().map(|s| (*s).to_string()).collect();
        let mut out = Vec::new();
        run_with_release_check(&argv, TODAY, None, None, &|_| Ok(published), &mut out)?;
        Ok(String::from_utf8(out).unwrap())
    };
    assert!(run_req(&["require", "6.12.0", "--en", "Update", "--ru", "Обнови", "--file", cfg_s], false)
        .unwrap_err()
        .contains("no published release"));
    let out = run_req(&["require", "6.12.0", "--en", "Update", "--ru", "Обнови", "--force", "--file", cfg_s], false).unwrap();
    assert!(out.contains("require") && out.contains("6.12.0"), "{out}");
    let out = run_req(&["require", "off", "--file", cfg_s], false).unwrap();
    assert!(out.contains("nothing is switched off"), "{out}");
}
