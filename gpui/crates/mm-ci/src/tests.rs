use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
use ed25519_dalek::{Signer, SigningKey};
use mm_core::{beta, catalog_signature, hero_names, remote_config};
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

#[test]
fn a_folder_of_another_spelling_is_the_same_hero() {
    let cases = [
        ("axe", "axe", "Axe", "axe"),
        ("antimage_female", "antimage", "Anti-Mage", "antimage"),
        ("nevermore", "nevermore", "Shadow Fiend", "shadowfiend"),
        ("wisp", "wisp", "Io", "io"),
        ("tiny_05", "tiny_05", "Tiny 05", "tiny05"),
        ("some_new-hero", "some_new-hero", "Some New-Hero", "somenewhero"),
        ("nyx_assassin", "nerubian_assassin", "Nyx Assassin", "nyxassassin"),
    ];
    for (id, canon, name, key) in cases {
        assert_eq!(hero_names::canonical(id), canon, "{id}");
        assert_eq!(hero_names::display_name(id), name, "{id}");
        assert_eq!(hero_names::key(id), key, "{id}");
    }
}

#[test]
fn every_pin_names_its_copy_in_the_bucket() {
    let pins = json_of(&["toolchain-pins"], "");
    let vrf = pins.as_array().unwrap().iter().find(|p| p["name"] == "vrf" && p["build"] == "win32-x64").unwrap();
    assert_eq!(vrf["fallback"], "vrf-20.1.zip");
}

#[test]
fn signed_config_rules_hold() {
    for (a, b, sign) in [("2.6.12", "2.6.13", -1), ("10.0.0", "2.0.0", 1), ("2.7", "2.7.0", 0)] {
        assert_eq!(remote_config::cmp_version(a, b).signum(), sign, "{a} against {b}");
    }
    assert_eq!(
        beta::id_hash(" 123456789012345678 ", "salt"),
        "1f875b2b55f806ac62083a2a28cb3c61caa00e5b875229e4ae84620e69a8c787"
    );

    let nothing = json!({ "features": {}, "notices": [], "blocks": [], "beta": null, "mirrors": [], "issues": [], "cloud": null });
    for raw in [json!(null), json!(7), json!([]), json!({})] {
        assert_eq!(remote_config::normalize(&raw), nothing);
    }
    assert_eq!(
        remote_config::normalize(&json!({ "features": { "install": { "off": true, "en": "x" }, "other": { "off": true }, "voice": { "off": 1 } } }))["features"],
        json!({ "install": { "off": true, "ru": "", "en": "x" } })
    );
    let mirrors: Vec<Value> = [
        "https://a.example/x/",
        "https://a.example/x/",
        "http://b.example/",
        "https://u@c.example/",
        "https://d.example/?q=1",
        "https://raw.githubusercontent.com/x/",
        "https://e.example/file",
        "nonsense",
    ]
    .iter()
    .map(|base| json!({ "base": base }))
    .collect();
    let normalized = remote_config::normalize(&json!({ "mirrors": mirrors }));
    let got_mirrors: Vec<&str> = normalized["mirrors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["base"].as_str().unwrap())
        .collect();
    assert_eq!(got_mirrors, vec!["https://a.example/x/"]);
    assert_eq!(remote_config::normalize(&json!({ "cloud": { "api": "http://api.example/" } }))["cloud"], Value::Null);
    assert_eq!(
        remote_config::normalize(&json!({ "beta": { "salt": "s", "ids": [format!("  {} ", "A".repeat(64)), "short", 7] } }))["beta"]["ids"],
        json!(["a".repeat(64)])
    );

    let key = SigningKey::from_bytes(&[7; 32]);
    let mut der = vec![0x30, 0x2a, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x03, 0x21, 0x00];
    der.extend_from_slice(key.verifying_key().as_bytes());
    let pub_b64 = STANDARD.encode(&der);
    let sig_b64 = STANDARD.encode(key.sign(b"the config").to_bytes());
    assert!(catalog_signature::verify(b"the config", &format!("{sig_b64}\n"), &pub_b64));
    assert!(!catalog_signature::verify(b"the config", "", &pub_b64));
    assert!(!catalog_signature::verify(b"another", &sig_b64, &pub_b64));
    assert!(!catalog_signature::verify(b"the config", &sig_b64, "junk"));
    assert!(!catalog_signature::verify(b"the config", &sig_b64, remote_config::CONFIG_PUBLIC_KEY));
}

#[test]
fn an_unknown_command_is_an_error() {
    assert!(call(&["sign"], "").unwrap_err().starts_with("usage"));
    assert!(call(&["fingerprint"], "").unwrap_err().starts_with("usage"));
    assert!(call(&["hero-names"], "").unwrap_err().starts_with("usage"));
}
