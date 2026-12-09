
#[test]
fn every_creation_refusal_is_tried_again_except_the_permanent_ones() {
    use super::passing;
    // the codes the 4.8.x reports show in runs that end on their own, at logon mostly
    for reason in [
        "failed to create webview: WebView2 error: HRESULT 0x80070005 (Access denied)",
        "failed to create webview: WebView2 error: HRESULT 0x80080005",
        "failed to create webview: WebView2 error: WindowsError(Error { code: HRESULT(0x800700AA) })",
        "failed to create webview: WebView2 error: WindowsError(Error { code: HRESULT(0x80070002) })",
        "failed to create webview: WebView2 error: WindowsError(Error { code: HRESULT(0x800705B4) })",
        // RPC_E_DISCONNECTED, reports JGPY9W P66WW3 WV4GTR: a list of codes always misses the next one
        "failed to create webview: WebView2 error: WindowsError(Error { code: HRESULT(0x80010108) })",
        "failed to create webview: WebView2 error: HRESULT 0x80004005",
        "runtime error: Could not find the webview runtime, make sure it is installed",
    ] {
        assert!(passing(reason), "must be tried again: {reason}");
    }
    // not a WebView creation failure at all
    assert!(!passing("Access denied (os error 5) 0x80070005"));
    assert!(!passing("index out of bounds"));
    // permanent: the same try with the same arguments and the same files fails the same way
    assert!(!passing("failed to create webview: WebView2 error: HRESULT 0x80070057 (Invalid argument)"));
    assert!(!passing("failed to create webview: WebView2 error: HRESULT 0x800700C1"));
}

#[test]
fn quiet_tries_wait_longer_and_fill_about_a_minute() {
    use super::wait_before;
    assert_eq!(wait_before(0), None, "a start of the person's own waits for nothing");
    let waits: Vec<u64> = (1..).map_while(wait_before).collect();
    assert!(waits.windows(2).all(|w| w[0] < w[1]), "each try waits longer");
    assert!(waits.iter().all(|w| *w <= 30_000), "no single wait runs away");
    // report 3RC9V7: six refusals over 44 s at logon - the budget has to outlast that
    let total = waits.iter().sum::<u64>();
    assert!((55_000..=60_000).contains(&total), "about a minute in all, got {total} ms");
    assert_eq!(wait_before(waits.len() as u32 + 1), None, "after the last try the box shows");
}

#[test]
fn the_wait_for_the_internet_stays_in_its_budget() {
    use super::{network_wait, Wait};
    assert_eq!(network_wait(true, 0, 60_000, 2_000), Wait::Go);
    assert_eq!(network_wait(false, 0, 60_000, 2_000), Wait::Sleep(2_000));
    assert_eq!(network_wait(false, 59_000, 60_000, 2_000), Wait::Sleep(1_000), "the last sleep ends at the budget");
    assert_eq!(network_wait(false, 60_000, 60_000, 2_000), Wait::GiveUp);
    assert_eq!(network_wait(false, 90_000, 60_000, 2_000), Wait::GiveUp);
}

#[test]
fn the_incident_collects_its_codes_across_the_chain() {
    use super::{code_of, summarize_codes};
    assert_eq!(
        code_of("failed to create webview: WebView2 error: WindowsError(Error { code: HRESULT(0x80010108) })")
            .as_deref(),
        Some("0x80010108")
    );
    assert_eq!(code_of("runtime error: Could not find the webview runtime").as_deref(), None);
    assert_eq!(code_of("a short 0x1234 number").as_deref(), None, "an HRESULT is eight hex digits");
    assert_eq!(summarize_codes(&["0x80070005", "0x80070005", "0x80010108", "0x80070005"]), "0x80070005 x3, 0x80010108");
    assert_eq!(summarize_codes(&[]), "");
}

use super::*;

#[test]
fn the_system_engine_while_it_works() {
    assert_eq!(start(true, 0, false, None), Start::System);
    assert_eq!(start(true, 0, true, None), Start::System, "ours is there, but the system's works");
    assert_eq!(start(true, 1, false, None), Start::System, "one failed start may be a closed app");
}

#[test]
fn ours_when_the_system_has_none_or_failed() {
    assert_eq!(start(false, 0, true, None), Start::Own);
    assert_eq!(start(true, 1, true, None), Start::Own);
    assert_eq!(start(false, 0, false, None), Start::Offer);
    assert_eq!(start(true, 2, false, None), Start::Offer);
}

#[test]
fn the_switch_wins() {
    assert_eq!(start(true, 0, true, Some(true)), Start::Own);
    assert_eq!(start(true, 0, false, Some(true)), Start::Offer);
    assert_eq!(start(false, 5, true, Some(false)), Start::System);
}

fn asset(name: &str, digest: Option<&str>) -> Asset {
    Asset {
        name: name.into(),
        size: 1,
        digest: digest.map(String::from),
        browser_download_url: format!("https://x/{name}"),
    }
}

#[test]
fn the_newest_release_gives_this_systems_file_with_its_hash() {
    let release = || Release {
        tag_name: "v9.9.9".into(),
        assets: vec![
            asset("webview2-setup.exe", Some("sha256:aa")),
            asset("runtime.json", Some("sha256:bb")),
            asset("webview-runtime-linux-x64", Some("sha256:cc")),
        ],
    };
    match asset_name() {
        Some(name) => {
            let (tag, a) = pick(release()).unwrap();
            assert_eq!((tag.as_str(), a.name.as_str()), ("v9.9.9", name));
            assert!(a.sha256().is_some());
        }
        None => assert!(pick(release()).is_err()),
    }
    let unhashed =
        Release { tag_name: "v1".into(), assets: vec![asset("webview2-setup.exe", None), asset("runtime.json", None)] };
    assert!(pick(unhashed).is_err(), "a file without a hash is not run");
    assert!(pick(Release { tag_name: "v1".into(), assets: vec![] }).is_err());
}
