//! Tauri's updater (tauri-plugin-updater) behind mm_core::updater::UpdaterLike
//! (crates/mm-core/src/app/updater.rs): the owner's driver (mm_core::owner_update) aims it
//! at a feed and a channel and hears back what it found. A version is fetched as soon as it is
//! found and waits here until the window's "restart" (update:install) installs it.
//!
//! The feed is a JSON manifest per channel (latest.json, beta.json) beside the release. GitHub's "latest" release is never a prerelease, so the beta
//! channel reads the project's mirror, which carries both.

use std::sync::{Mutex, Weak};

use mm_core::owner::Owner;
use mm_core::updater::{Feed, UpdaterLike, MIRROR};
use tauri::{AppHandle, Manager};
// the plugin's own look is the manifest one; macOS asks the release page instead (check_release_page)
#[cfg(not(target_os = "macos"))]
use tauri_plugin_updater::UpdaterExt;

/// The version fetched and waiting for the restart that installs it: the update, its bytes, the
/// manifest it came from, and when it was fetched.
#[derive(Default)]
pub struct Pending(Mutex<Option<Fetched>>);

// macOS keeps the release page and never fills it
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub struct Fetched {
    update: tauri_plugin_updater::Update,
    bytes: Vec<u8>,
    url: String,
    at: std::time::Instant,
}

/// Where one look goes: the manifest for this channel on this feed.
pub fn manifest_url(feed: &Feed, channel: &str) -> String {
    match feed {
        Feed::Github { owner, repo } if channel != mm_core::beta::BETA_CHANNEL => {
            format!("https://github.com/{owner}/{repo}/releases/latest/download/{channel}.json")
        }
        Feed::Github { .. } => format!("{MIRROR}{channel}.json"),
        Feed::Generic { url } => format!("{url}{channel}.json"),
    }
}

pub struct TauriUpdater {
    app: AppHandle,
    owner: Weak<Owner>,
    channel: String,
    auto_download: bool,
    url: String,
}

impl TauriUpdater {
    pub fn new(app: AppHandle, owner: Weak<Owner>) -> TauriUpdater {
        TauriUpdater { app, owner, channel: "latest".into(), auto_download: true, url: String::new() }
    }
}

impl UpdaterLike for TauriUpdater {
    fn set_channel(&mut self, name: &str) {
        self.channel = name.to_string();
    }
    // the manifest of the channel says which version it is; there is no list to filter
    fn set_allow_prerelease(&mut self, _on: bool) {}
    fn set_auto_download(&mut self, on: bool) {
        self.auto_download = on;
    }
    fn set_feed(&mut self, feed: Feed) -> Result<(), String> {
        let url = manifest_url(&feed, &self.channel);
        url.parse::<tauri::Url>().map_err(|e| e.to_string())?;
        self.url = url;
        Ok(())
    }

    fn check(&mut self) {
        #[cfg(target_os = "macos")]
        {
            self.check_release_page();
        }
        #[cfg(not(target_os = "macos"))]
        {
            self.check_manifest();
        }
    }
}

#[cfg(not(target_os = "macos"))]
impl TauriUpdater {
    /// The feed's manifest, which names that platform's own archive.
    fn check_manifest(&mut self) {
        let (app, owner, url, fetch) = (self.app.clone(), self.owner.clone(), self.url.clone(), self.auto_download);
        tauri::async_runtime::spawn(async move {
            let found = async {
                let endpoint = url.parse::<tauri::Url>().map_err(|e| e.to_string())?;
                let up = app
                    .updater_builder()
                    .endpoints(vec![endpoint])
                    .and_then(|b| b.build())
                    .map_err(|e| e.to_string())?;
                up.check().await.map_err(|e| e.to_string())
            }
            .await;
            let Some(o) = owner.upgrade() else { return };
            let update = match found {
                Ok(Some(u)) => u,
                Ok(None) => return,
                Err(e) => return mm_core::owner_update::error(&o, &e),
            };
            let version = update.version.clone();
            mm_core::owner_update::available(&o, &version);
            if !fetch {
                return;
            }
            match update.download(|_, _| {}, || {}).await {
                Ok(bytes) => {
                    *app.state::<Pending>().0.lock().unwrap_or_else(|e| e.into_inner()) =
                        Some(Fetched { update, bytes, url: url.clone(), at: std::time::Instant::now() });
                    mm_core::owner_update::downloaded(&o, &version);
                }
                Err(e) => mm_core::owner_update::error(&o, &e.to_string()),
            }
        });
    }
}

/// The newest release on the project's page, as the API's tag answers it. Only the macOS look reads
/// it, and clippy's -D warnings on Windows and Linux fails the build over a constant nothing uses.
#[cfg(target_os = "macos")]
const RELEASE_API: &str = "https://api.github.com/repos/dota2modmanager/dota2-mod-manager/releases/latest";

/// The version of the newest stable release, or None when GitHub does not answer.
#[cfg(target_os = "macos")]
fn latest_release(o: &mm_core::owner::Owner) -> Option<String> {
    let (status, body) =
        o.core().net.direct("GET", RELEASE_API, &[("accept", "application/vnd.github+json")], None, 8000).ok()?;
    if !(200..300).contains(&status) {
        return None;
    }
    let released = serde_json::from_slice::<serde_json::Value>(&body).ok()?;
    let tag = released.get("tag_name")?.as_str()?.trim().trim_start_matches('v').to_string();
    (!tag.is_empty()).then_some(tag)
}

/// The macOS look, kept apart from the manifest one on purpose.
///
/// The plugin's manifest names an archive per platform and the plugin then verifies its minisign
/// signature before installing. This build publishes neither (createUpdaterArtifacts is off), and
/// an unsigned bundle would invalidate itself by swapping its own app, so there is nothing to
/// fetch: the look asks for the newest release's version and the window offers its page. The beta
/// channel is not offered here either, because GitHub's "latest release" is never a prerelease.
#[cfg(target_os = "macos")]
impl TauriUpdater {
    fn check_release_page(&mut self) {
        let (app, owner) = (self.app.clone(), self.owner.clone());
        tauri::async_runtime::spawn(async move {
            let inner = owner.clone();
            let found = tauri::async_runtime::spawn_blocking(move || inner.upgrade().and_then(|o| latest_release(&o)))
                .await
                .ok()
                .flatten();
            let (Some(version), Some(o)) = (found, owner.upgrade()) else { return };
            if mm_core::remote_config::cmp_version(&version, &app.package_info().version.to_string()) > 0 {
                mm_core::owner_update::available(&o, &version);
            }
        });
    }
}

/// The window's "restart and update": the fetched version installs (on Windows its installer
/// takes over and this process ends) and the app starts again.
pub fn install(app: &AppHandle) -> Result<serde_json::Value, String> {
    let Some(Fetched { update, bytes, .. }) = app.state::<Pending>().0.lock().unwrap_or_else(|e| e.into_inner()).take()
    else {
        return Err("no update has been fetched".into());
    };
    update.install(bytes).map_err(|e| e.to_string())?;
    app.restart();
}

/// The owner the unattended install asks whether it is busy (set when the updater starts).
static OWNER: std::sync::OnceLock<Weak<Owner>> = std::sync::OnceLock::new();

/// Telemetry: two days after a release most installs still ran the old version, because the app
/// lives in the tray and nobody clicks "restart". On Windows a fetched version now installs itself
/// when nobody is looking (mm_core::updater::when_to_install): in the tray for a while with
/// nothing running, or at a real quit. Started with the updater (src/backend.rs).
pub fn watch_idle(app: AppHandle, owner: Weak<Owner>) {
    let _ = OWNER.set(owner);
    if !cfg!(windows) {
        return;
    }
    let spawned = std::thread::Builder::new().name("update-idle".into()).spawn(move || loop {
        std::thread::sleep(mm_core::updater::IDLE_LOOK);
        if let Some(how) = decide(&app, false) {
            install_alone(&app, how);
        }
    });
    if let Err(e) = spawned {
        mm_core::say!("[mm-shell] no thread for the idle update: {e}");
    }
}

/// A real quit (the tray's Quit, the window's Quit): a fetched version installs on the way out.
/// Called from RunEvent::Exit; does nothing unless the shell marked the quit as the person's own.
pub fn at_quit(app: &AppHandle) {
    if let Some(how) = decide(app, true) {
        install_alone(app, how);
    }
}

/// macOS updates through the release page; when_to_install never picks it.
#[cfg(target_os = "macos")]
fn install_alone(_app: &AppHandle, _how: mm_core::updater::How) {}

fn decide(app: &AppHandle, quitting: bool) -> Option<mm_core::updater::How> {
    let owner = OWNER.get()?.upgrade()?;
    let pending_for =
        app.state::<Pending>().0.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|f| f.at.elapsed());
    pending_for?;
    let visible = app.get_webview_window("main").is_some_and(|w| w.is_visible().unwrap_or(true));
    let facts = mm_core::updater::InstallFacts {
        pending_for,
        visible,
        busy: owner.busy(),
        game_open: (owner.opts.dota_running)(),
        portable: mm_core::portable_update::portable_dir().is_some(),
        macos: cfg!(target_os = "macos"),
        silent_install: cfg!(windows),
        quitting,
    };
    mm_core::updater::when_to_install(&facts)
}

/// Runs the installer silently. RestartHidden asks it to start the app again in the tray, the way
/// a start at sign-in does; NoRestart leaves it closed. The update is rebuilt with those installer
/// arguments from its manifest (restore_update), since they are fixed when an updater is built.
/// On success the plugin ends this process; on failure the version stays for the window's button.
#[cfg(not(target_os = "macos"))]
fn install_alone(app: &AppHandle, how: mm_core::updater::How) {
    let Some(f) = app.state::<Pending>().0.lock().unwrap_or_else(|e| e.into_inner()).take() else { return };
    let mut args = vec!["/S"];
    if how == mm_core::updater::How::RestartHidden {
        args.extend(["/R", "/ARGS", mm_core::tray::BACKGROUND_ARG]);
    }
    let rebuilt = (|| {
        let endpoint = f.url.parse::<tauri::Url>().map_err(|e| e.to_string())?;
        let up = app
            .updater_builder()
            .endpoints(vec![endpoint])
            .map_err(|e| e.to_string())?
            .installer_args(args)
            .build()
            .map_err(|e| e.to_string())?;
        up.restore_update(f.update.raw_json.clone())
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "no update in the manifest".to_string())
    })();
    let update = match rebuilt {
        Ok(u) => u.restart_after_install(false),
        Err(e) => {
            mm_core::say!("[mm-shell] the unattended update was not prepared: {e}");
            *app.state::<Pending>().0.lock().unwrap_or_else(|e| e.into_inner()) = Some(f);
            return;
        }
    };
    if let Some(owner) = OWNER.get().and_then(Weak::upgrade) {
        mm_core::owner_update::installing_alone(&owner, how);
    }
    if let Err(e) = update.install(&f.bytes) {
        mm_core::say!("[mm-shell] the unattended update did not install: {e}");
        *app.state::<Pending>().0.lock().unwrap_or_else(|e| e.into_inner()) = Some(f);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_channel_reads_its_own_manifest_and_the_beta_never_reads_github_latest() {
        let gh = Feed::Github { owner: "dota2modmanager", repo: "dota2-mod-manager" };
        assert_eq!(
            manifest_url(&gh, "latest"),
            "https://github.com/dota2modmanager/dota2-mod-manager/releases/latest/download/latest.json"
        );
        assert_eq!(manifest_url(&gh, "beta"), format!("{MIRROR}beta.json"));
        assert_eq!(manifest_url(&Feed::Generic { url: MIRROR }, "latest"), format!("{MIRROR}latest.json"));
    }
}
