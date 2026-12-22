use std::path::PathBuf;

use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
use ed25519_dalek::{Signer, SigningKey};
use mm_core::vpk;
use serde_json::{json, Value};

use super::*;

fn call(args: &[&str], input: &str) -> Result<String, String> {
    let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    let mut out = Vec::new();
    run(&args, &mut input.as_bytes(), &mut out)?;
    Ok(String::from_utf8(out).unwrap())
}

fn json_of(args: &[&str], input: &str) -> Value {
    serde_json::from_str(&call(args, input).unwrap()).unwrap()
}

fn scratch(name: &str, bytes: &[u8]) -> PathBuf {
    let file = std::env::temp_dir().join(format!("mm-ci-test-{}-{name}", std::process::id()));
    std::fs::write(&file, bytes).unwrap();
    file
}

fn pudge() -> Vec<u8> {
    vpk::build(&[vpk::entry_at("models/heroes/pudge/pudge_weapon.vmdl_c", b"a hook".to_vec().into())])
}

#[test]
fn a_broken_file_answers_with_an_error_and_the_next_one_is_still_read() {
    let good = scratch("good.vpk", &pudge());
    let bad = scratch("bad.vpk", b"not an archive");
    let out = call(&["fingerprint"], &format!("{}\n{}\n", bad.display(), good.display())).unwrap();
    let lines: Vec<Value> = out.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    assert!(lines[0]["error"].is_string() && lines[0].get("fp").is_none());
    assert_eq!(lines[1]["fp"], json!(vpk::fingerprint_vpk(&pudge()).unwrap()));
    assert_eq!(lines[1]["paths"], json!(["models/heroes/pudge/pudge_weapon.vmdl_c"]));
    assert_eq!(lines[1]["subjects"][0]["id"], "pudge");
    assert_eq!(json_of(&["vpk-paths", good.to_str().unwrap()], ""), lines[1]["paths"]);
    let _ = (std::fs::remove_file(good), std::fs::remove_file(bad));
}

#[test]
fn loose_files_hash_by_the_name_they_are_installed_under() {
    let held = scratch("loose", b"glyphs");
    let request = json!({ "files": [{ "name": "a.ttf", "path": held.to_str().unwrap() }] });
    let out = json_of(&["fingerprint"], &format!("{request}\n"));
    assert_eq!(out["fp"], json!(vpk::fingerprint_files(&[("a.ttf".to_string(), b"glyphs")])));
    let _ = std::fs::remove_file(held);
}

#[test]
fn a_folder_of_another_spelling_is_the_same_hero() {
    let out = json_of(&["hero-names"], "nyx_assassin\nantimage_female\n");
    assert_eq!(
        out["nyx_assassin"],
        json!({ "canon": "nerubian_assassin", "name": "Nyx Assassin", "key": "nyxassassin" })
    );
    assert_eq!(out["antimage_female"]["canon"], "antimage");
}

#[test]
fn every_pin_names_its_copy_in_the_bucket() {
    let pins = json_of(&["toolchain-pins"], "");
    let vrf = pins.as_array().unwrap().iter().find(|p| p["name"] == "vrf" && p["build"] == "win32-x64").unwrap();
    assert_eq!(vrf["fallback"], "vrf-20.1.zip");
}

#[test]
fn a_signature_is_checked_against_the_key_it_is_given() {
    let key = SigningKey::from_bytes(&[7; 32]);
    let mut der = vec![0x30, 0x2a, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x03, 0x21, 0x00];
    der.extend_from_slice(key.verifying_key().as_bytes());
    let ask = |data: &[u8], public: &str| {
        let request = json!({ "verify": {
            "data": STANDARD.encode(data), "sig": STANDARD.encode(key.sign(b"the config").to_bytes()), "key": public,
        } });
        json_of(&["config", "check"], &request.to_string())["verify"].clone()
    };
    assert_eq!(ask(b"the config", &STANDARD.encode(&der)), true);
    assert_eq!(ask(b"another", &STANDARD.encode(&der)), false);
    let pinned = json_of(&["config", "check"], "{}")["constants"]["publicKey"].as_str().unwrap().to_string();
    assert_eq!(ask(b"the config", &pinned), false);
}

#[test]
fn an_unknown_command_is_an_error() {
    assert!(call(&["sign"], "").unwrap_err().starts_with("usage"));
    assert!(call(&["config", "check"], "nonsense").is_err());
}
