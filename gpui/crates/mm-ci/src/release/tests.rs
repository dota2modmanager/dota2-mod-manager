//! The decisions of the release tools, apart from the network: ported from the tests of the
//! scripts they replaced, with the same data and expectations.

use std::collections::{HashMap, HashSet};

use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
use ed25519_dalek::{Signer, SigningKey};
use serde_json::{json, Value};

use super::gate::{describe, evaluate, on_main, required_checks};
use super::plan::{current_plan, release_plan, retarget_feed, retarget_json, stale_release_files};
use super::state::*;
use super::tauri::{check_signature, release_url, tauri_feed, APPIMAGE, DEB, PUBKEY, RPM, SETUP};
use super::virustotal::{hashes_from, report_section, runnable, verdict, with_report, Row, FLAG_AT};
use super::{blake2b, changelog, tokens};

const REQUIRED: [&str; 5] =
    ["test", "windows", "Analyse JavaScript and TypeScript", "Build the AppImage", "Start it against the sandbox"];

fn required() -> Vec<String> {
    REQUIRED.iter().map(|s| s.to_string()).collect()
}

fn check(name: &str, conclusion: Option<&str>, id: u64, app: &str) -> Value {
    let status = if conclusion.is_some() { "completed" } else { "in_progress" };
    json!({ "id": id, "name": name, "status": status, "conclusion": conclusion, "app": { "slug": app } })
}

fn run(name: &str, conclusion: Option<&str>) -> Value {
    check(name, conclusion, 10, "github-actions")
}

fn passing(names: &[&str]) -> Vec<Value> {
    names.iter().map(|n| run(n, Some("success"))).collect()
}

#[test]
fn a_commit_whose_required_checks_all_passed_may_be_released() {
    let r = evaluate(&passing(&REQUIRED), &required());
    assert_eq!(r.state, "pass");
    assert_eq!(r.passed.len(), REQUIRED.len());
}

#[test]
fn tests_failed_on_the_tagged_commit_so_nothing_is_built() {
    let runs = [
        run("test", Some("failure")),
        run("windows", Some("success")),
        run("Analyse JavaScript and TypeScript", Some("cancelled")),
        run("Build the AppImage", Some("success")),
        run("Start it against the sandbox", Some("success")),
        run("deploy", Some("success")),
    ];
    let r = evaluate(&runs, &required());
    assert_eq!(r.state, "fail");
    assert_eq!(r.failed, ["test (failure)", "Analyse JavaScript and TypeScript (cancelled)"]);
    assert!(describe(&r).starts_with("fail  failed: test (failure)"), "{}", describe(&r));
}

#[test]
fn a_check_still_running_or_not_started_means_wait() {
    let mut runs = passing(&REQUIRED[1..]);
    runs.push(run("test", None));
    let running = evaluate(&runs, &required());
    assert_eq!((running.state, running.pending), ("wait", vec!["test".to_string()]));
    let absent = evaluate(&passing(&REQUIRED[..3]), &required());
    assert_eq!(absent.state, "wait");
    assert_eq!(absent.missing, ["Build the AppImage", "Start it against the sandbox"]);
    let failing = [run("test", Some("failure")), run("windows", None)];
    assert_eq!(evaluate(&failing, &required()).state, "fail", "a failure wins over anything still running");
}

#[test]
fn a_re_run_replaces_the_run_before_it() {
    let with = |first: &str, second: &str| {
        let mut runs = passing(&REQUIRED[1..]);
        runs.push(check("test", Some(first), 100, "github-actions"));
        runs.push(check("test", Some(second), 200, "github-actions"));
        evaluate(&runs, &required()).state
    };
    assert_eq!(with("failure", "success"), "pass");
    assert_eq!(with("success", "failure"), "fail");
}

#[test]
fn skipped_is_not_passed_and_another_app_cannot_vouch() {
    let skipped: Vec<Value> = REQUIRED
        .iter()
        .map(|n| run(n, Some(if *n == "windows" { "skipped" } else { "success" })))
        .collect();
    assert_eq!(evaluate(&skipped, &required()).state, "fail");
    let mut runs = passing(&REQUIRED[1..]);
    runs.push(check("test", Some("success"), 10, "some-other-app"));
    let foreign = evaluate(&runs, &required());
    assert_eq!((foreign.state, foreign.missing), ("wait", vec!["test".to_string()]));
}

#[test]
fn the_release_list_is_read_from_the_file_the_ruleset_follows() {
    let root = crate::repo::repo_root().unwrap();
    let list = required_checks(&root, "release").unwrap();
    assert!(list.iter().any(|n| n == "test") && list.iter().any(|n| n == "windows"));
    let pr_only = required_checks(&root, "pullRequestOnly").unwrap();
    for name in required_checks(&root, "branch").unwrap() {
        assert!(pr_only.contains(&name) || list.contains(&name), "\"{name}\" merges but does not release");
    }
    assert!(required_checks(&root, "nothing").is_err());
}

#[test]
fn a_commit_that_is_not_on_main_is_refused() {
    assert!(on_main(Some("identical")));
    assert!(on_main(Some("behind")));
    assert!(!on_main(Some("ahead")));
    assert!(!on_main(Some("diverged")));
    assert!(!on_main(None));
}

fn rel_with(tag: &str, extra: Value) -> Value {
    let beta = tag.contains('-');
    let assets: Vec<Value> = BINARIES
        .iter()
        .enumerate()
        .map(|(i, n)| json!({ "name": n, "size": 100 + i + if beta { 50 } else { 0 } }))
        .collect();
    let mut r = json!({
        "tag_name": tag, "draft": false, "prerelease": beta, "published_at": "2026-09-27T10:00:00Z",
        "body": "", "assets": assets,
    });
    for (k, v) in extra.as_object().unwrap() {
        r[k] = v.clone();
    }
    r
}

fn rel(tag: &str) -> Value {
    rel_with(tag, json!({}))
}

fn named(names: &[&str]) -> Value {
    names.iter().map(|n| json!({ "name": n })).collect()
}

#[test]
fn every_release_carries_the_beta_feed_and_the_proof() {
    for name in ["latest.yml", "latest-linux.yml", "portable.yml", "beta.yml", "beta-linux.yml", "SHA256SUMS", "SHA256SUMS.intoto.jsonl"] {
        assert!(required_assets().contains(&name), "{name}");
    }
    let shipped = [
        "Dota-2-Mod-Manager-Portable.exe", "Dota-2-Mod-Manager-Setup.exe", "Dota-2-Mod-Manager-Setup.exe.blockmap",
        "Dota-2-Mod-Manager.AppImage", "dota2-mod-manager.cdx.json", "latest-linux.yml", "latest.yml", "portable.yml",
        "SHA256SUMS", "SHA256SUMS.intoto.jsonl",
    ];
    let rust = [
        "Dota-2-Mod-Manager-amd64.deb", "Dota-2-Mod-Manager-x86_64.rpm", "latest.json", "beta.json",
        "Dota-2-Mod-Manager-Setup.exe.sig", "Dota-2-Mod-Manager.AppImage.sig", "Dota-2-Mod-Manager-amd64.deb.sig",
        "Dota-2-Mod-Manager-x86_64.rpm.sig",
    ];
    let betas = ["beta.yml", "beta-linux.yml"];
    assert_eq!(missing_assets(&[&shipped[..], &rust[..]].concat()), betas);
    assert!(missing_assets(&[&shipped[..], &rust[..], &betas[..]].concat()).is_empty());
    assert_eq!(missing_assets(&[&shipped[..], &betas[..]].concat()), rust);
}

#[test]
fn the_mac_images_are_owed_until_a_release_of_their_own_carries_both() {
    let mac = |names: &[&str], draft: bool| {
        rel_with("mac-v6.4.0", json!({ "assets": named(names), "draft": draft }))
    };
    let v = rel("v6.4.0");
    let owed = |others: Vec<Value>| {
        let mut all = vec![v.clone()];
        all.extend(others);
        mac_owed(&v, &Value::Array(all))
    };
    assert!(owed(vec![]));
    assert!(owed(vec![mac(&MAC[1..], false)]), "the Intel one alone");
    assert!(owed(vec![mac(&MAC, true)]));
    assert!(!owed(vec![mac(&MAC, false)]));
    let old = rel_with("v6.2.1", json!({ "assets": named(&MAC) }));
    assert!(!mac_owed(&old, &json!([old.clone()])), "the ones that carried them themselves");
    let all = json!([mac(&MAC, false), rel("v6.3.0")]);
    assert_eq!(channel_heads(&all).stable.map(version_of), Some("6.3.0"));
}

#[test]
fn versions_sort_the_way_semantic_versioning_says() {
    let mut sorted = vec!["2.8.0", "2.7.1", "2.8.0-beta.10", "2.8.0-beta.2", "2.10.0", "2.8.0-beta.1"];
    sorted.sort_by(|a, b| compare_versions(a, b));
    assert_eq!(sorted, ["2.7.1", "2.8.0-beta.1", "2.8.0-beta.2", "2.8.0-beta.10", "2.8.0", "2.10.0"]);
    assert_eq!(compare_versions("v2.7.1", "2.7.1"), std::cmp::Ordering::Equal);
    assert_eq!(parse_version("not a version"), None);
}

fn heads_of(releases: &Value) -> (Option<&str>, Option<&str>) {
    let h = channel_heads(releases);
    (h.stable.map(|r| text(r, "tag_name")), h.beta.map(|r| text(r, "tag_name")))
}

#[test]
fn the_newest_release_and_a_beta_only_when_newer() {
    let draft = rel_with("v2.8.0-beta.2", json!({ "draft": true }));
    let out = json!([rel("v2.7.1"), rel("v2.8.0-beta.1"), draft, rel("v2.7.0")]);
    assert_eq!(heads_of(&out), (Some("v2.7.1"), Some("v2.8.0-beta.1")));
    let after = json!([rel("v2.8.0"), rel("v2.8.0-beta.1"), rel("v2.7.1")]);
    assert_eq!(heads_of(&after), (Some("v2.8.0"), None));
    assert_eq!(heads_of(&json!([])), (None, None));
}

#[test]
fn the_mirror_holds_the_release_and_the_beta_beside_it() {
    let releases = json!([rel("v2.7.1"), rel("v2.8.0-beta.1")]);
    let want = mirror_expectation(channel_heads(&releases));
    let by: HashMap<&str, &Want> = want.iter().map(|w| (w.name.as_str(), w)).collect();
    assert_eq!(by["latest.yml"].version.as_deref(), Some("2.7.1"));
    assert_eq!(by["portable.yml"].version.as_deref(), Some("2.7.1"));
    assert_eq!(by["beta.yml"].version.as_deref(), Some("2.8.0-beta.1"));
    assert_eq!(by["beta-linux.yml"].version.as_deref(), Some("2.8.0-beta.1"));
    assert_eq!(by["Dota-2-Mod-Manager-Setup.exe"].size, Some(100));
    assert_eq!(by["Dota-2-Mod-Manager-Setup-beta.exe"].size, Some(150));
    assert_eq!(by["Dota-2-Mod-Manager-beta.AppImage"].size, Some(152));
    let plain = json!([rel("v2.8.0")]);
    assert!(!mirror_expectation(channel_heads(&plain)).iter().any(|w| w.name.contains("-beta")));
    assert!(mirror_expectation(Heads { stable: None, beta: None }).is_empty());
}

#[test]
fn drift_is_read_by_version_and_by_size() {
    let releases = json!([rel("v2.7.1"), rel("v2.8.0-beta.1")]);
    let want = mirror_expectation(channel_heads(&releases));
    let seen_as = |version: Option<&str>, size: Option<u64>| Seen { status: 200, version: version.map(Into::into), size };
    let mut seen: HashMap<String, Seen> = want
        .iter()
        .map(|w| {
            let s = if w.version.is_some() { seen_as(Some("2.7.0"), None) } else { seen_as(None, Some(1)) };
            (w.name.clone(), s)
        })
        .collect();
    seen.insert("Dota-2-Mod-Manager-Setup-beta.exe".into(), Seen { status: 404, ..Seen::default() });
    let drift = mirror_drift(&want, &seen);
    for line in [
        "latest.yml announces 2.7.0, and 2.7.1 is out",
        "beta.yml announces 2.7.0, and 2.8.0-beta.1 is out",
        "Dota-2-Mod-Manager-Setup-beta.exe is not on the mirror (HTTP 404)",
        "Dota-2-Mod-Manager-Setup.exe is 1 bytes, and the release's copy is 100",
    ] {
        assert!(drift.iter().any(|d| d == line), "{line}: {drift:?}");
    }
    let right: HashMap<String, Seen> = want
        .iter()
        .map(|w| (w.name.clone(), seen_as(w.version.as_deref(), w.size)))
        .collect();
    assert!(mirror_drift(&want, &right).is_empty());
    assert_eq!(feed_version("version: 2.8.0-beta.1\nfiles:\n").as_deref(), Some("2.8.0-beta.1"));
    assert_eq!(feed_version("version: '2.7.1'").as_deref(), Some("2.7.1"));
    assert_eq!(feed_version("nothing"), None);
}

#[test]
fn one_plan_puts_the_whole_folder_right() {
    let plan = current_plan("2.7.1", Some("2.8.0-beta.1"));
    let by: HashMap<&str, _> = plan.uploads.iter().map(|u| (u.name.as_str(), u)).collect();
    assert_eq!(by["latest.yml"].version, "2.7.1");
    assert_eq!(by["beta.yml"].version, "2.8.0-beta.1");
    assert!(by["beta.yml"].retarget);
    assert_eq!(by["Dota-2-Mod-Manager-Setup-beta.exe"].asset, "Dota-2-Mod-Manager-Setup.exe");
    assert_eq!(plan.uploads.iter().filter(|u| u.name == "beta.yml").count(), 1);
    let keep = plan.keep.unwrap();
    assert!(keep.contains("updates/Dota-2-Mod-Manager-Setup.exe"));
    assert!(keep.contains("updates/Dota-2-Mod-Manager-Setup-beta.exe"));
    let alone = current_plan("2.8.0", None);
    assert_eq!(alone.uploads.iter().find(|u| u.name == "beta.yml").unwrap().asset, "latest.yml");
    assert!(!alone.keep.unwrap().iter().any(|k| k.contains("-beta")));
}

#[test]
fn a_beta_shares_the_folder_and_never_the_file_names() {
    let beta = release_plan("2.7.0-beta.1");
    assert!(beta.beta);
    let names: Vec<&str> = beta.uploads.iter().map(|u| u.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "beta.yml", "beta-linux.yml", "Dota-2-Mod-Manager-Setup-beta.exe", "Dota-2-Mod-Manager-Portable-beta.exe",
            "Dota-2-Mod-Manager-beta.AppImage", "Dota-2-Mod-Manager-amd64-beta.deb",
            "Dota-2-Mod-Manager-x86_64-beta.rpm", "beta.json",
        ]
    );
    assert_eq!(beta.uploads.iter().filter(|u| u.retarget).count(), 2);
    assert_eq!(beta.uploads.iter().find(|u| u.name == "beta.json").unwrap().json, Some("beta"));
    assert!(!beta.uploads.iter().any(|u| u.name == "latest.yml"));
}

#[test]
fn a_release_carries_the_beta_feed_without_a_second_copy() {
    let out = release_plan("2.7.0");
    assert!(!out.beta);
    let named: Vec<String> = out.uploads.iter().map(|u| format!("{} -> {}", u.asset, u.name)).collect();
    assert_eq!(
        named,
        [
            "latest.yml -> latest.yml",
            "latest-linux.yml -> latest-linux.yml",
            "portable.yml -> portable.yml",
            "Dota-2-Mod-Manager-Setup.exe -> Dota-2-Mod-Manager-Setup.exe",
            "Dota-2-Mod-Manager-Portable.exe -> Dota-2-Mod-Manager-Portable.exe",
            "Dota-2-Mod-Manager.AppImage -> Dota-2-Mod-Manager.AppImage",
            "Dota-2-Mod-Manager-amd64.deb -> Dota-2-Mod-Manager-amd64.deb",
            "Dota-2-Mod-Manager-x86_64.rpm -> Dota-2-Mod-Manager-x86_64.rpm",
            "latest.yml -> beta.yml",
            "latest-linux.yml -> beta-linux.yml",
            "latest.json -> latest.json",
            "latest.json -> beta.json",
        ]
    );
    let binaries = [".exe", ".AppImage", ".deb", ".rpm"];
    assert_eq!(out.uploads.iter().filter(|u| binaries.iter().any(|e| u.name.ends_with(e))).count(), 5);
}

#[test]
fn a_rust_copy_is_sent_to_the_mirrors_own_files() {
    let base = "https://github.com/dota2modmanager/dota2-mod-manager/releases/download/v5.0.0";
    let feed = json!({ "version": "5.0.0", "platforms": {
        "windows-x86_64": { "signature": "sig-w", "url": format!("{base}/Dota-2-Mod-Manager-Setup.exe") },
        "linux-x86_64-deb": { "signature": "sig-d", "url": format!("{base}/Dota-2-Mod-Manager-amd64.deb") },
    } })
    .to_string();
    let platforms = |kind: &str| serde_json::from_str::<Value>(&retarget_json(&feed, kind).unwrap()).unwrap()["platforms"].clone();
    assert_eq!(
        platforms("release"),
        json!({
            "windows-x86_64": { "signature": "sig-w", "url": "https://cdn.dota2modmanager.com/updates/Dota-2-Mod-Manager-Setup.exe" },
            "linux-x86_64-deb": { "signature": "sig-d", "url": "https://cdn.dota2modmanager.com/updates/Dota-2-Mod-Manager-amd64.deb" },
        })
    );
    assert_eq!(
        platforms("beta")["windows-x86_64"]["url"],
        "https://cdn.dota2modmanager.com/updates/Dota-2-Mod-Manager-Setup-beta.exe"
    );
    assert!(retarget_json("not json", "release").is_err());
}

#[test]
fn a_betas_feed_asks_for_its_own_files() {
    let yml = [
        "version: 2.7.0-beta.1", "files:", "  - url: Dota-2-Mod-Manager-Setup.exe", "    sha512: LONGHASH==",
        "    size: 98765432", "path: Dota-2-Mod-Manager-Setup.exe", "sha512: LONGHASH==",
        "releaseDate: 2026-09-20T00:00:00.000Z",
    ]
    .join("\n");
    let out = retarget_feed(&yml);
    assert!(out.contains("url: Dota-2-Mod-Manager-Setup-beta.exe"));
    assert!(out.contains("path: Dota-2-Mod-Manager-Setup-beta.exe"));
    assert!(out.contains("sha512: LONGHASH=="));
    assert_eq!(retarget_feed(&out), out, "running it twice does not produce -beta-beta");
}

#[test]
fn a_beta_clears_out_only_its_own_copies() {
    let there = [
        "updates/latest.yml", "updates/beta.yml", "updates/Dota-2-Mod-Manager-Setup.exe",
        "updates/Dota-2-Mod-Manager-Setup-beta.exe",
    ];
    let kept = |k: &[&str]| k.iter().map(|s| s.to_string()).collect::<HashSet<String>>();
    let beta = kept(&["updates/beta.yml", "updates/Dota-2-Mod-Manager-Setup-beta.exe"]);
    assert!(stale_release_files(&there, &beta, true).is_empty());
    let mut more = there.to_vec();
    more.push("updates/Dota-2-Mod-Manager-Portable-beta.exe");
    assert_eq!(
        stale_release_files(&more, &kept(&["updates/beta.yml"]), true),
        ["updates/Dota-2-Mod-Manager-Setup-beta.exe", "updates/Dota-2-Mod-Manager-Portable-beta.exe"]
    );
    let release = kept(&["updates/latest.yml", "updates/beta.yml", "updates/Dota-2-Mod-Manager-Setup.exe"]);
    assert_eq!(stale_release_files(&there, &release, false), ["updates/Dota-2-Mod-Manager-Setup-beta.exe"]);
}

#[test]
fn the_discord_post_is_cut_by_characters_and_keeps_its_link() {
    let description = |notes: &str| {
        discord_payload("x", "u", notes)["embeds"][0]["description"].as_str().unwrap().to_string()
    };
    let post = discord_payload("2.8.0", "https://example.com/r", &"Ж".repeat(5000));
    let cut = post["embeds"][0]["description"].as_str().unwrap();
    assert!(cut.encode_utf16().count() < 4096);
    assert!(!cut.contains('\u{fffd}'));
    assert!(cut.ends_with("[**Open Release Page**](https://example.com/r)"));
    assert_eq!(post["embeds"][0]["title"], "2.8.0");
    assert!(description("").starts_with("A new release has been published!"));
    assert!(!description(&format!("Notes.\n{ANNOUNCED}")).contains("announced"));
    assert_eq!(description(&format!("Notes.\n\n{SIGNING_POLICY}\n")), "Notes.\n\n[**Open Release Page**](u)");
    let words = "word ".repeat(700);
    assert!(description(&words).starts_with(&format!("{}…\n", "word ".repeat(640).trim_end())));
}

#[test]
fn the_changelog_section_is_the_one_release_yml_puts_on_the_page() {
    let log = "# Changelog\n\n## 2.8.0-beta.1\n\nBeta notes.\n\n## 2.8.0\n\nThe release.\n\n## 2.7.1\n\nOlder.\n";
    assert_eq!(changelog_section(log, "2.8.0"), "The release.");
    assert_eq!(changelog_section(log, "2.8.0-beta.1"), "Beta notes.");
    assert_eq!(changelog_section(log, "2.8.1"), "");
    assert_eq!(changelog_section("## 2.8.0\r\n\r\nWindows lines.\r\n", "2.8.0"), "Windows lines.");
    let above = "## 2.8.0-beta.1\n\nthe beta\n\n## 2.8.0\n\nthe release\n\n## 2.7.1\n\nthe one before\n";
    assert_eq!(changelog_section(above, "2.8.0"), "the release");
    assert_eq!(changelog_section(above, "2.8.0-beta.1"), "the beta");
    assert_eq!(changelog_section(above, "2.7.1"), "the one before");
}

#[test]
fn a_changelog_section_of_another_shape_is_told_apart() {
    let ru = "### Главное\n\n- **Раз.** Два.\n\n### Исправлено\n\n- **Три** работает.";
    let wrong = |en: &str, version: &str| {
        let read = |file: &str| {
            let body = if file == "CHANGELOG.md" { en } else { ru };
            Ok(format!("# x\n\n## 6.2.0\n\n{body}\n"))
        };
        changelog::problems(&read, version).unwrap().join("\n")
    };
    let of = |en: &str| wrong(en, "6.2.0");
    assert_eq!(of("Words.\n\n### Highlights\n\n- **One.** Two\n  lines.\n\n### Fixed\n\n- **Three** works."), "");
    assert!(of("### Fixed\n\n- **Three** works.\n\n### Highlights\n\n- **One.** Two.").contains("in the order"));
    assert!(of("### New\n\n- **One.** Two.").contains("without \"Highlights\""));
    assert!(of("### Map\n\n- **One.** Two.").contains("heading \"Map\""));
    assert!(of("### Highlights\n\n- One.").contains("without **bold**"));
    assert!(of("### Highlights\n\n- **One** two.").contains("\"**Title.**"));
    assert!(of(&format!("### Highlights\n\n{}", "- **One.** Two.\n".repeat(6))).contains("at most 5"));
    assert!(of("### Highlights\n\n- **One.** Two.").contains("different changes"));
    assert_eq!(wrong("- a", "6.0.0"), "", "an older section stays as it was");
}

#[test]
fn the_watch_holds_a_release_to_what_came_after_it_began() {
    assert!(watched(&rel("v2.8.0")));
    assert!(!watched(&rel_with("v2.7.1", json!({ "published_at": "2026-09-24T12:58:26Z" }))));
    assert!(announced(&json!({ "body": format!("x\n\n{ANNOUNCED}\n") })));
    assert!(!announced(&json!({ "body": "x" })));
    let row = Row { name: "a.exe".into(), url: Some("u".into()), flagged: 0.0, engines: 72.0 };
    let body = with_report("Notes.", &report_section(&[row], "2026-09-17"));
    assert!(scanned(&json!({ "body": body })));
    assert!(!scanned(&json!({ "body": "Notes." })));
    assert!(!scanned(&json!({ "body": null })));
}

#[test]
fn the_hashes_come_from_the_releases_own_sums() {
    let sums = [
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855  Dota-2-Mod-Manager-Setup.exe",
        "5f70bf18a086007016e948b04aed3b82103a36bea41755b6cddfaf10ace3c6ef *Dota-2-Mod-Manager.AppImage",
        "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08  SHA256SUMS.intoto.jsonl",
        "not a line at all",
    ]
    .join("\n");
    let all = hashes_from(&sums);
    let names: Vec<&str> = all.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names, ["Dota-2-Mod-Manager-Setup.exe", "Dota-2-Mod-Manager.AppImage", "SHA256SUMS.intoto.jsonl"]);
    assert_eq!(all[0].1, "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
    let run: Vec<&str> = names.into_iter().filter(|n| runnable(n)).collect();
    assert_eq!(run, ["Dota-2-Mod-Manager-Setup.exe", "Dota-2-Mod-Manager.AppImage"]);
    let hex = "a".repeat(64);
    let both = hashes_from(&format!("{}  a.exe\r\n{hex} *b.AppImage\n{hex}  c.jsonl\n", hex.to_uppercase()));
    assert_eq!(both[0], ("a.exe".to_string(), hex.clone()));
    let names: Vec<&str> = both.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names, ["a.exe", "b.AppImage", "c.jsonl"]);
}

#[test]
fn a_couple_of_engines_is_not_a_red_release() {
    let stats = |m, s, h, u| json!({ "malicious": m, "suspicious": s, "harmless": h, "undetected": u });
    const { assert!(FLAG_AT >= 3.0) };
    let quiet = verdict(&stats(0, 0, 12, 60));
    assert_eq!((quiet.flagged, quiet.engines, quiet.red), (0.0, 72.0, false));
    let usual = verdict(&stats(2, 1, 10, 59));
    assert_eq!((usual.flagged, usual.engines, usual.red), (3.0, 72.0, false));
    assert!(verdict(&stats(9, 0, 5, 58)).red);
    let none = verdict(&Value::Null);
    assert_eq!((none.malicious, none.suspicious, none.engines, none.flagged, none.red), (0.0, 0.0, 0.0, 0.0, false));
}

fn row(flagged: f64) -> Row {
    Row { name: "a.exe".into(), url: Some("u".into()), flagged, engines: 72.0 }
}

#[test]
fn the_report_is_a_table_with_a_link_per_file() {
    let rows = [
        Row {
            name: "Dota-2-Mod-Manager-Setup.exe".into(),
            url: Some("https://www.virustotal.com/gui/file/abc".into()),
            flagged: 1.0,
            engines: 72.0,
        },
        Row { name: "Dota-2-Mod-Manager.AppImage".into(), url: None, flagged: 0.0, engines: 0.0 },
    ];
    let section = report_section(&rows, "2026-09-17");
    assert!(section.contains("### Checked with VirusTotal"));
    assert!(section.contains("| `Dota-2-Mod-Manager-Setup.exe` | 72 | 1 of 72 | [open](https://www.virustotal.com/gui/file/abc) |"));
    assert!(section.contains("| `Dota-2-Mod-Manager.AppImage` | - | not analysed yet | not available |"));
    assert!(section.contains("Read on 2026-09-17"));
}

#[test]
fn a_second_report_replaces_the_first_and_keeps_the_announced_line() {
    let section = |flagged| report_section(&[row(flagged)], "2026-09-17");
    let notes = "### A technical release\r\n\r\nNothing in the window looks different.\r\n";
    let first = with_report(notes, &section(0.0));
    let second = with_report(&first, &section(2.0));
    assert_eq!(second.split(VIRUSTOTAL_MARK).count(), 2);
    assert!(second.contains("2 of 72") && !second.contains("0 of 72"));
    assert!(second.starts_with("### A technical release"));
    assert!(with_report("", &report_section(&[], "2026-09-17")).starts_with(VIRUSTOTAL_MARK));
    let told = format!("{}\n{ANNOUNCED}\n", with_report("Notes.", &section(0.0)));
    let again = with_report(&told, &section(1.0));
    assert_eq!(again.split(ANNOUNCED).count(), 2);
    assert!(again.contains("1 of 72"));
    assert_eq!(with_report(&again, &report_section(&[], "2026-09-17")).split(ANNOUNCED).count(), 2);
}

#[test]
fn latest_json_carries_each_signed_platform() {
    let signatures: HashMap<&str, String> =
        [(SETUP, "sig-windows\n"), (APPIMAGE, "sig-linux"), (DEB, "sig-deb"), (RPM, "sig-rpm")]
            .map(|(f, s)| (f, s.to_string()))
            .into();
    let url = |f: &str| release_url("3.9.0", f);
    let feed = tauri_feed("3.9.0", "What changed", "2026-11-14T10:00:00.000Z", &signatures, &url).unwrap();
    let base = "https://github.com/dota2modmanager/dota2-mod-manager/releases/download/v3.9.0";
    // byte for byte what JSON.stringify(feed, null, 2) and a newline gave
    let entry = |platform: &str, sig: &str, file: &str| {
        format!("    \"{platform}\": {{\n      \"signature\": \"{sig}\",\n      \"url\": \"{base}/{file}\"\n    }}")
    };
    let expected = format!(
        "{{\n  \"version\": \"3.9.0\",\n  \"notes\": \"What changed\",\n  \"pub_date\": \"2026-11-14T10:00:00.000Z\",\n  \"platforms\": {{\n{},\n{},\n{},\n{}\n  }}\n}}\n",
        entry("windows-x86_64", "sig-windows", SETUP),
        entry("linux-x86_64", "sig-linux", APPIMAGE),
        entry("linux-x86_64-deb", "sig-deb", DEB),
        entry("linux-x86_64-rpm", "sig-rpm", RPM),
    );
    assert_eq!(feed, expected);
    let none = tauri_feed("3.9.0", "", "", &HashMap::new(), &url).unwrap_err();
    assert!(none.contains("TAURI_SIGNING_PRIVATE_KEY"));
}

/// A minisign public key and signature in the shape `tauri signer` writes them.
fn minisign(file: &[u8], seed: u8, id: [u8; 8], alg: &[u8]) -> (String, String) {
    let key = SigningKey::from_bytes(&[seed; 32]);
    let public = [&b"Ed"[..], &id, key.verifying_key().as_bytes()].concat();
    let public = STANDARD.encode(format!("untrusted comment: minisign public key\n{}\n", STANDARD.encode(public)));
    let message = if alg == b"ED" { blake2b::digest(&mut &file[..]).unwrap().to_vec() } else { file.to_vec() };
    let signature = key.sign(&message).to_bytes();
    let trusted = "timestamp:1\tfile:x";
    let global = key.sign(&[&signature[..], trusted.as_bytes()].concat()).to_bytes();
    let text = format!(
        "untrusted comment: signature\n{}\ntrusted comment: {trusted}\n{}\n",
        STANDARD.encode([alg, &id, &signature].concat()),
        STANDARD.encode(global)
    );
    (public, STANDARD.encode(text))
}

fn wrong_with(public: &str, sig: &str, file: &[u8]) -> &'static str {
    check_signature(public, sig, &mut &file[..]).unwrap().unwrap_or("")
}

#[test]
fn a_build_signed_with_the_rust_copies_key_passes_and_any_other_is_stopped() {
    let file = b"an installer";
    let id = [1, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd, 0xef];
    for alg in [&b"ED"[..], b"Ed"] {
        let (public, sig) = minisign(file, 1, id, alg);
        assert_eq!(wrong_with(&public, &sig, file), "");
        assert!(wrong_with(&public, &sig, b"another installer").contains("does not match the file"));
        let (_, other) = minisign(file, 2, [0xfe; 8], alg);
        assert!(wrong_with(&public, &other, file).contains("another key"));
        let (_, same_id) = minisign(file, 2, id, alg);
        assert!(wrong_with(&public, &same_id, file).contains("does not match the file"));
        let text = String::from_utf8(STANDARD.decode(&sig).unwrap()).unwrap().replace("file:x", "file:y");
        assert!(wrong_with(&public, &STANDARD.encode(text), file).contains("trusted comment"));
        assert!(wrong_with(&public, "", file).contains("not a minisign signature"));
    }
    let nonsense = STANDARD.encode("nonsense\nAAAA\n");
    assert!(wrong_with(&nonsense, "", b"").contains("not a minisign"));
    let key = String::from_utf8(STANDARD.decode(PUBKEY).unwrap()).unwrap();
    assert!(key.contains("minisign public key: EF0A61C43BAF254E\n"));
}

#[test]
fn blake2b_gives_the_rfcs_answers_and_the_same_in_any_reading() {
    let hex = |b: &[u8]| crate::hex(&blake2b::digest(&mut &b[..]).unwrap());
    assert_eq!(hex(b"abc"), "ba80a53f981c4d0d6a2797b69f12f6e94c212f14685ac4b74b12bb6fdbffa2d17d87c5392aab792dc252d5de4533cc9518d38aa8dbf1925ab92386edd4009923");
    assert_eq!(hex(b""), "786a02f742015903c6c6fd852552d272912f4740e15847618a86e217f71f5419d25e1031afee585313896444934eb04b903a685b1448b755d56f701afe9be2ce");
    // Node 24's createHash('blake2b512') of these many bytes of 'x', around the block's edge
    struct OneByOne<'a>(&'a [u8]);
    impl std::io::Read for OneByOne<'_> {
        fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
            let n = self.0.len().min(1).min(out.len());
            out[..n].copy_from_slice(&self.0[..n]);
            self.0 = &self.0[n..];
            Ok(n)
        }
    }
    for len in [127, 128, 129, 256, 200_000] {
        let data = vec![b'x'; len];
        assert_eq!(blake2b::digest(&mut OneByOne(&data)).unwrap(), blake2b::digest(&mut &data[..]).unwrap(), "{len}");
    }
}

/// The file's layout: magic, IV, authentication tag, ciphertext.
fn open(raw: &[u8]) -> String {
    use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM};
    assert_eq!(&raw[..8], b"D2MMUP01");
    let key = LessSafeKey::new(UnboundKey::new(&AES_256_GCM, &tokens::upload_file_key()).unwrap());
    let mut data = [&raw[36..], &raw[20..36]].concat();
    let iv = Nonce::try_assume_unique_for_key(&raw[8..20]).unwrap();
    String::from_utf8(key.open_in_place(iv, Aad::empty(), &mut data).unwrap().to_vec()).unwrap()
}

const SAMPLE: &str = "d2pfx_test_0123456789abcdef";

#[test]
fn the_upload_token_reads_back_has_no_readable_copy_and_is_removed_without_the_secret() {
    let dir = crate::package::release::make_temp_dir("mm-upload-token-").unwrap();
    let _guard = crate::package::release::TempDirGuard(dir.clone());
    let path = dir.join("build").join("uploader-token.bin");
    let call = |given: &str| {
        let mut out = Vec::new();
        let code = tokens::uploader(given, &path, &mut out).unwrap();
        (code, String::from_utf8(out).unwrap())
    };
    let (code, said) = call(SAMPLE);
    assert!(code == 0 && !said.contains(SAMPLE), "the build log carries it");
    let raw = std::fs::read(&path).unwrap();
    assert!(!String::from_utf8_lossy(&raw).contains(SAMPLE), "readable with strings");
    assert!(open(&raw) == SAMPLE);
    assert_eq!(call("too short").0, 1);
    assert_eq!(call(" ").0, 0);
    assert!(!path.exists());
    let fixture = crate::repo::repo_root().unwrap().join("gpui/crates/mm-core/tests/fixtures/uploader-token.bin");
    assert!(open(&std::fs::read(fixture).unwrap()) == SAMPLE, "the app's own fixture");
}

#[test]
fn the_counter_token_is_written_as_it_is_and_never_printed() {
    let dir = crate::package::release::make_temp_dir("mm-stats-token-").unwrap();
    let _guard = crate::package::release::TempDirGuard(dir.clone());
    let path = dir.join("stats").join("download-stats.token");
    let call = |given: &str| {
        let mut out = Vec::new();
        let code = tokens::stats(given, &path, &mut out).unwrap();
        (code, String::from_utf8(out).unwrap())
    };
    assert_eq!(call("").0, 0);
    assert!(!path.exists());
    assert_eq!(call("has a space in it, long enough").0, 1);
    let (code, said) = call(&format!("  {SAMPLE}\n"));
    assert!(code == 0 && !said.contains(SAMPLE));
    assert!(std::fs::read_to_string(&path).unwrap() == SAMPLE);
}
