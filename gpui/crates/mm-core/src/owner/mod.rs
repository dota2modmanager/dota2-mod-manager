//! The app's state in one owner: settings.json, the library, the installer and the services over
//! them, built at start, and the window's channels answered over
//! it (one `owner_*` module per group of channels).
//!
//! The owner is the only writer of settings.json and the library's manifest.json, which is why
//! it takes their channels all together. What only the shell can do (a dialog, a link opened, the
//! window told something) goes through [`Shell`], so the Tauri shell and the tests drive the same
//! code.
//!
//! The state sits behind one lock. The TypeScript main process is one thread, so a channel there
//! never runs beside another; here each runs on a thread of its own and takes its turn at the lock.

// The state the window talks to: one owner of settings, the library and the services, and its channels.
pub mod calls;
pub mod channel_args;
pub mod channel_profile_args;
pub mod core_watch;
pub mod large_answer;
pub mod owner_ability_texts;
pub mod owner_account;
pub mod owner_app;
pub mod owner_bisect;
mod owner_builds;
mod owner_busy;
pub mod owner_community;
pub mod owner_compiler;
pub mod owner_creator;
pub mod owner_cursor_maker;
pub mod owner_event;
pub mod owner_foreign;
pub mod owner_game;
pub mod owner_item_icons;
pub mod hero_builds;
pub mod owner_library;
pub mod owner_links;
pub mod owner_match;
pub mod owner_mod_look;
pub mod owner_mod_parts;
pub mod owner_mod_sounds;
pub mod owner_mods;
pub mod owner_media;
pub mod owner_music;
pub mod owner_own_font;
pub mod owner_packs;
pub mod owner_pictures;
pub mod owner_portraits;
pub mod owner_presence;
pub mod owner_presets;
pub mod owner_preview3d;
pub mod owner_profile;
#[cfg(test)]
#[path = "owner_rebuild_tests.rs"]
mod owner_rebuild_tests;
pub mod owner_report;
pub mod owner_settings;
pub mod owner_shuffle;
pub mod owner_turns;
pub mod owner_social;
pub mod owner_rest;
pub mod owner_start;
pub mod owner_studios;
pub mod owner_support;
pub mod owner_telemetry;
pub mod owner_tools;
pub mod owner_uninstall;
pub mod owner_update;
pub mod owner_watch;
pub mod switches;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock, Weak};

use serde_json::{json, Value};

use crate::game_upkeep::GameUpkeep;
use crate::installer::Installer;
use crate::library::Library;
use crate::schema_service::SchemaService;
use crate::settings::Settings;

/// What only the shell can do.
pub trait Shell: Send + Sync {
    /// `webContents.send(channel, ...args)`: news for the window.
    fn event(&self, channel: &str, args: Vec<Value>);
    /// Something the shell answers: `dialog.open`, `dialog.save`, `dialog.message`,
    /// `shell.openExternal`, `shell.openPath`, `shell.showItemInFolder`, `clipboard.writeText`,
    /// `win.show`, `app.quit` ... (the methods src-tauri/host/host.ts asks for).
    fn request(&self, method: &str, args: Vec<Value>) -> Result<Value, String>;
}

/// How the owner is started.
pub struct Options {
    pub user_data: PathBuf,
    pub app_version: String,
    /// where the build's own files are (the changelogs)
    pub app_root: PathBuf,
    /// the user's Downloads folder, where a save dialog starts
    pub downloads: PathBuf,
    /// the uninstaller's run (uninstall::is_uninstall_run): its window's channels answer
    pub uninstall: bool,
    /// on a first start, the system's languages: the window takes its language from them
    pub system_languages: Option<Vec<String>>,
    /// looking for Dota where Steam keeps it; the harness hands in its own answer
    pub find_game: Box<dyn Fn() -> Option<String> + Send + Sync>,
    /// whether Dota is running; the harness hands in its own answer
    pub dota_running: Box<dyn Fn() -> bool + Send + Sync>,
    pub now: fn() -> f64,
}

/// The state the channels share.
pub struct Core {
    pub user_data: PathBuf,
    pub settings: Settings,
    pub library: Library,
    pub installer: Installer,
    pub schema: SchemaService,
    pub upkeep: GameUpkeep,
    pub remote: Arc<crate::remote_config::RemoteConfig>,
    /// the support prompt counts a launch on its first question of the run
    pub launch_counted: bool,
    /// the tab the window shows, for the Discord status
    pub presence_view: String,
    /// the network, through the user's proxy
    pub net: Arc<crate::net_fetch::Net>,
    /// shared, so a load (a fetch at worst) runs without the lock
    pub catalog: Arc<crate::catalog::Catalog>,
    /// the presets people published, from the last list kept until the Presets screen asks again
    pub community: Arc<crate::community_presets::CommunityPresets>,
    /// the studios' services with indexes of their own (owner_tools.rs)
    pub kept: crate::owner_tools::Kept,
    /// pictures out of the game, shared with the work done without the lock
    pub game_icons: Arc<crate::game_icons::GameIcons>,
    /// pictures off the Dota wikis, for what the game and the mods have none of
    pub wiki: Arc<crate::wiki_icons::WikiIcons>,
    /// the 3D preview: its models made ready, the exporter, and the answers too big for one message
    pub hero_preview: Arc<crate::hero_preview::HeroPreview>,
    pub glb: Arc<crate::model_glb::ModelGlb>,
    pub large: crate::large_answer::LargeAnswers,
    /// the game folder as the settings have it, for the exporter's runs off the lock
    game_now: Arc<std::sync::RwLock<Option<PathBuf>>>,
    /// which catalog mod a file is, by what it hashes to
    pub fingerprints: crate::fingerprints::Fingerprints,
    /// the anti-cheat notice in plain words
    pub notice: crate::notice_text::NoticeText,
    /// how many times each catalog mod was downloaded
    pub download_stats: Arc<crate::download_stats::DownloadStats>,
    /// the event's rewards: the manifest on the project's CDN and its archives (catalog/event_rewards.rs)
    pub event_rewards: Arc<crate::event_rewards::EventRewards>,
    /// the build's app token (the counter's, written beside the build by CI): the gift redeem
    /// proves it is the app with the same one. None in a build that carries no token.
    pub app_token: Option<String>,
    /// likes and follows, through the catalog's account service once the remote config names it
    pub social: Arc<crate::social::Social>,
    /// whether the download counter may count (settings countDownloads), read off the settings' thread
    pub counting: Arc<AtomicBool>,
    /// which of the game's items a mod's models are (install/mod_id.rs), for the game in the settings
    pub mod_id: Arc<crate::mod_id::ModIdentity>,
    /// Cancel on the build bar: what the game wore before the change that started the build
    pub undo: crate::build_undo::BuildUndo,
    /// the repair after a patch asked for last; a retry of an older one stands down
    pub repair_gen: u64,
    /// the window's own errors, for the support report (diag:rendererError)
    pub renderer_errors: Vec<Value>,
    /// whether Dota is open as the window was last told, and the crash watch after Play
    pub watches: crate::owner_watch::Watches,
    /// match mode: a rebuild that waits for Dota to close (owner_match.rs)
    pub match_watch: crate::owner_match::MatchWatch,
    /// shuffle: whether a game was seen open, and the rolls waiting on a build (owner_shuffle.rs)
    pub shuffle: crate::shuffle_undo::Waiting,
    /// the app's log, which the installer writes to as well
    log: Arc<crate::app_log::AppLog>,
    /// the game folder and language folder the installer was made for
    made_for: (Option<PathBuf>, String),
}

/// The owner: the state, and the shell it answers through.
pub struct Owner {
    pub opts: Options,
    pub shell: Arc<dyn Shell>,
    core: Mutex<Core>,
    /// who holds `core` now (core_watch.rs)
    held: Arc<core_watch::Held>,
    log: Arc<crate::app_log::AppLog>,
    started: AtomicBool,
    me: Weak<Owner>,
    /// the item table's builds in the background: the newest asked for, and how many have not answered
    builds: Mutex<owner_builds::Builds>,
    builds_done: Condvar,
    /// one build at a time
    build_turn: Mutex<()>,
    /// held by Cancel on the build bar until what it stopped has gone back (owner_shuffle.rs)
    cancelling: Mutex<()>,
    /// Dota's patches noticed while the app is open, once the shell starts watching (owner_watch.rs)
    pub patch_watcher: OnceLock<Arc<crate::patch_watch::PatchWatcher>>,
    /// the Discord status, once the shell connects it (owner_presence.rs)
    pub presence: OnceLock<crate::discord_presence::Presence>,
    /// auto-update, once the shell starts it over its own updater (owner_update.rs)
    pub updater: OnceLock<crate::owner_update::Driver>,
    /// the usage statistics (app/telemetry.rs, owner/owner_telemetry.rs) and Settings' switch for them
    pub telemetry: crate::telemetry::Telemetry,
    pub telemetry_on: AtomicBool,
    /// a rebuild after a Dota update runs off the lock (rebuild_later); install-like channels wait
    rebuilding: AtomicBool,
    /// turns of channels that write the game being answered now ([`writes_game`])
    writing: AtomicUsize,
    /// the signed config, the same one as the state's, read here without the state's lock
    pub remote: Arc<crate::remote_config::RemoteConfig>,
    /// the newest release the update check found for this system (owner_update.rs), for `minSupported`
    newest: Mutex<Option<String>>,
}

pub type R = Result<Value, String>;

/// A group of channels (one owner_*.rs module): its names, and what answers them.
type Group = (&'static [&'static str], fn(&Owner, &str, &[Value]) -> Option<R>);

/// Every group the owner answers.
/// The channels after which another menu background may be the one in force.
const BACKGROUND_CHANGES: [&str; 14] = [
    "mods:install",
    "mods:update",
    "mods:importDialog",
    "mods:importPaths",
    "mods:importUrl",
    "mods:setEnabled",
    "mods:setEnabledMany",
    "mods:remove",
    "mods:removeMany",
    "mods:move",
    "mods:reorder",
    "packs:combine",
    "presets:apply",
    "background:install",
];

const GROUPS: &[Group] = &[
    (crate::owner_settings::CHANNELS, crate::owner_settings::handle),
    (crate::owner_library::CHANNELS, crate::owner_library::handle),
    (crate::owner::hero_builds::CHANNELS, crate::owner::hero_builds::handle),
    (crate::owner::owner_mod_parts::CHANNELS, crate::owner::owner_mod_parts::handle),
    (crate::owner_mods::CHANNELS, crate::owner_mods::handle),
    (crate::owner_foreign::CHANNELS, crate::owner_foreign::handle),
    (crate::owner_packs::CHANNELS, crate::owner_packs::handle),
    (crate::owner_presets::CHANNELS, crate::owner_presets::handle),
    (crate::owner::owner_community::CHANNELS, crate::owner::owner_community::handle),
    (crate::owner_studios::CHANNELS, crate::owner_studios::handle),
    (crate::owner::owner_music::CHANNELS, crate::owner::owner_music::handle),
    (crate::owner::owner_media::CHANNELS, crate::owner::owner_media::handle),
    (crate::owner_compiler::CHANNELS, crate::owner_compiler::handle),
    (crate::owner_tools::CHANNELS, crate::owner_tools::handle),
    (crate::owner_app::CHANNELS, crate::owner_app::handle),
    (crate::owner_game::CHANNELS, crate::owner_game::handle),
    (crate::owner_bisect::CHANNELS, crate::owner_bisect::handle),
    (crate::owner_match::CHANNELS, crate::owner_match::handle),
    (crate::owner_match::notify::CHANNELS, crate::owner_match::notify::handle),
    (crate::owner::owner_shuffle::CHANNELS, crate::owner::owner_shuffle::handle),
    (crate::owner::owner_turns::CHANNELS, crate::owner::owner_turns::handle),
    (crate::owner_pictures::CHANNELS, crate::owner_pictures::handle),
    (crate::owner::owner_portraits::CHANNELS, crate::owner::owner_portraits::handle),
    (crate::owner::owner_item_icons::CHANNELS, crate::owner::owner_item_icons::handle),
    (crate::owner::owner_ability_texts::CHANNELS, crate::owner::owner_ability_texts::handle),
    (crate::owner::owner_own_font::CHANNELS, crate::owner::owner_own_font::handle),
    (crate::owner::owner_cursor_maker::CHANNELS, crate::owner::owner_cursor_maker::handle),
    (crate::owner_preview3d::CHANNELS, crate::owner_preview3d::handle),
    (crate::owner_mod_look::CHANNELS, crate::owner_mod_look::handle),
    (crate::owner_mod_sounds::CHANNELS, crate::owner_mod_sounds::handle),
    (crate::owner_creator::CHANNELS, crate::owner_creator::handle),
    (crate::owner_social::CHANNELS, crate::owner_social::handle),
    (crate::owner_event::CHANNELS, crate::owner_event::handle),
    (crate::owner::owner_account::CHANNELS, crate::owner::owner_account::handle),
    (crate::owner_profile::CHANNELS, crate::owner_profile::handle),
    (crate::owner_support::CHANNELS, crate::owner_support::handle),
    (crate::owner::owner_report::CHANNELS, crate::owner::owner_report::handle),
    (crate::owner::owner_telemetry::CHANNELS, crate::owner::owner_telemetry::handle),
    (crate::owner_uninstall::CHANNELS, crate::owner_uninstall::handle),
];

/// The language the config's notes are read in, from the app's language: Russian or English.
pub(crate) fn note_lang_now() -> &'static str {
    if crate::i18n::lang() == crate::i18n::Lang::Ru {
        "ru"
    } else {
        "en"
    }
}

/// What a switched-off channel answers instead of running.
pub(crate) fn off_answer(note: String) -> Value {
    let error = if note.is_empty() { crate::i18n::t("Временно отключено", &[]) } else { note };
    json!({ "error": error, "off": true })
}

/// The app's game folder, when one is set.
pub fn game_of(settings: &Settings) -> Option<PathBuf> {
    settings.get("dotaGamePath").filter(|v| crate::js::truthy(v)).map(|v| PathBuf::from(crate::js::string(v)))
}

impl Core {
    /// The installer made again when the game folder or the language folder changed, so it never
    /// writes into the folder the settings no longer name (the TypeScript asks settings each time).
    pub fn sync(&mut self, user_data: &Path) {
        let now = (game_of(&self.settings), self.upkeep.lang_folder().to_string());
        if now == self.made_for {
            return;
        }
        if now.0 != self.made_for.0 {
            if let Some(game) = &now.0 {
                crate::vpk_shared::warm(game);
            }
            self.mod_id = Arc::new(crate::mod_id::ModIdentity::new(now.0.clone()));
            *self.game_now.write().unwrap_or_else(|e| e.into_inner()) = now.0.clone();
        }
        self.installer = make_installer(&now, user_data, &self.mod_id, &self.log);
        self.made_for = now;
    }

    /// The game folder, when one is set.
    pub fn game(&self) -> Option<PathBuf> {
        game_of(&self.settings)
    }

    /// Which installed mods the last Dota update reached, kept in userData.
    pub fn impact(&self) -> crate::update_impact::UpdateImpact {
        crate::update_impact::UpdateImpact { file: self.user_data.join("update-impact.json"), game: self.game() }
    }
}

impl Owner {
    /// Build every service over userData, put the game folder right, and run the start's upkeep.
    pub fn start(opts: Options, shell: Arc<dyn Shell>) -> Arc<Owner> {
        let ud = opts.user_data.clone();
        let mut lines: Vec<String> = Vec::new();
        // a change the last process died in the middle of is finished or undone first
        let tx = ud.join("tx");
        let rec = crate::file_tx::recover_journals(Some(&tx), &mut |m| lines.push(m));
        if rec.undone > 0 || rec.finished > 0 {
            lines.push(format!("tx recovery: undid {}, finished {}", rec.undone, rec.finished));
        }
        let mut settings = Settings::new(&ud);
        if crate::pumpkin::begin_night_again(&mut settings).unwrap_or(false) {
            lines.push("the night starts again".into());
        }
        if let Some(langs) = &opts.system_languages {
            let _ = settings.set("uiLang", json!(crate::ui_lang::ui_lang_for(langs)));
        }
        crate::i18n::set_lang(crate::i18n::Lang::parse(settings.get("uiLang").and_then(Value::as_str).unwrap_or("")));
        let library = Library::new(&ud);
        let remote = Arc::new(crate::remote_config::RemoteConfig::new(&ud, &opts.app_version, None, Box::new(opts.now)));
        let mut upkeep = GameUpkeep::default();
        // the start's upkeep (game/game_upkeep.rs atStart): the game folder, then the mods' folder
        let _ = crate::game_upkeep::check_game_path(
            &mut settings,
            &|p| crate::installer::validate_game_path(p),
            &mut || (opts.find_game)(),
            &mut |m| lines.push(m),
        );
        upkeep.lang_folder_step(&mut settings, &mut || (opts.dota_running)(), &mut |m| lines.push(m));
        let made_for = (game_of(&settings), upkeep.lang_folder().to_string());
        if let Some(game) = &made_for.0 {
            crate::vpk_shared::warm(game);
        }
        let log = Arc::new(crate::app_log::AppLog::new(&ud));
        let mod_id = Arc::new(crate::mod_id::ModIdentity::new(made_for.0.clone()));
        let installer = make_installer(&made_for, &ud, &mod_id, &log);
        let schema = SchemaService::new(&ud, true);
        let net = Arc::new(crate::net_fetch::Net::new(opts.now));
        // the second copies of the catalog the last config named, before anything is fetched
        net.chain().apply_mirrors(&remote.mirrors());
        if let Ok(Some(p)) =
            crate::net_fetch::validate_download_proxy(settings.get("downloadProxy").unwrap_or(&Value::Null))
        {
            net.set_proxy(Some(&p));
        }
        let now = opts.now;
        let catalog = Arc::new(crate::catalog::Catalog::new(&ud, None, None, Box::new(now)));
        let counting = Arc::new(AtomicBool::new(settings.get("countDownloads") != Some(&Value::Bool(false))));
        let on = counting.clone();
        // the counter's token is built in by CI (gpui/app/build.rs), never committed
        let token = crate::app_files::read_text(&opts.app_root, "build/stats/download-stats.token")
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty());
        let stats_log = log.clone();
        let app_token = token.clone();
        let download_stats = crate::download_stats::DownloadStats::new(
            &ud.join("download-counts.json"),
            Box::new(move || on.load(Ordering::SeqCst)),
            token,
            None,
            net.clone(),
            Box::new(now),
            Box::new(move |m: &str| stats_log.push(m)),
        );
        let event_rewards = Arc::new(crate::event_rewards::EventRewards::new(&ud, None, Box::new(now)));
        let social_log = log.clone();
        let social =
            crate::social::Social::new(&ud, net.clone(), Box::new(now), Box::new(move |m: &str| social_log.push(m)));
        let game_now = Arc::new(std::sync::RwLock::new(made_for.0.clone()));
        let core = Core {
            user_data: ud.clone(),
            settings,
            library,
            installer,
            schema,
            upkeep,
            remote: remote.clone(),
            launch_counted: false,
            presence_view: "catalog".into(),
            net: net.clone(),
            catalog,
            community: Arc::new(crate::community_presets::CommunityPresets::new(&ud)),
            kept: crate::owner_tools::Kept::default(),
            game_icons: Arc::new(crate::game_icons::GameIcons::new(&ud)),
            wiki: Arc::new(crate::wiki_icons::WikiIcons::new(&ud, net.clone(), now, &opts.app_version)),
            hero_preview: Arc::new(crate::hero_preview::HeroPreview::new()),
            glb: Arc::new(model_glb(&ud, &game_now, &log)),
            large: crate::large_answer::LargeAnswers::default(),
            game_now,
            fingerprints: crate::fingerprints::Fingerprints::new(&ud),
            notice: crate::notice_text::NoticeText::default(),
            download_stats,
            event_rewards,
            app_token,
            social,
            counting,
            mod_id,
            undo: crate::build_undo::BuildUndo::default(),
            repair_gen: 0,
            renderer_errors: Vec::new(),
            watches: Default::default(),
            match_watch: Default::default(),
            shuffle: Default::default(),
            log: log.clone(),
            made_for,
        };
        let telemetry = crate::telemetry::Telemetry::new(&ud, crate::telemetry::may_send(&opts.app_root));
        let telemetry_on = AtomicBool::new(core.settings.get("telemetry") != Some(&Value::Bool(false)));
        let owner = Arc::new_cyclic(|me| Owner {
            opts,
            shell,
            core: Mutex::new(core),
            held: Arc::default(),
            log: {
                log.prepend(lines);
                log
            },
            started: AtomicBool::new(false),
            me: me.clone(),
            builds: Mutex::default(),
            builds_done: Condvar::new(),
            build_turn: Mutex::new(()),
            cancelling: Mutex::new(()),
            patch_watcher: OnceLock::new(),
            presence: OnceLock::new(),
            updater: OnceLock::new(),
            telemetry,
            telemetry_on,
            rebuilding: AtomicBool::new(false),
            writing: AtomicUsize::new(0),
            remote,
            newest: Mutex::new(None),
        });
        // the arcana bases downloaded before the app made them all from the game's files
        let old_bases = owner.opts.user_data.join("arcana-bases");
        let _ = core_watch::spawn_named("drop-old-bases", move || {
            let _ = std::fs::remove_dir_all(old_bases);
        });
        owner.start_steps();
        owner.started.store(true, Ordering::SeqCst);
        // the removal lives for a few seconds and counts nothing
        if !owner.opts.uninstall {
            crate::owner::owner_telemetry::start(Arc::downgrade(&owner));
        }
        core_watch::watch(Arc::downgrade(&owner), owner.held.clone());
        owner
    }

    fn start_steps(&self) {
        let mut core = self.core();
        let c = &mut *core;
        let mut lines: Vec<String> = Vec::new();
        let mut filled = None;
        let mut later = Vec::new();
        let mut rebuilt: Vec<String> = Vec::new();
        let wants = {
            let game = c.game();
            let note = c.impact();
            let impact = crate::game_repair::Impact {
                note: &note,
                build: game.as_deref().and_then(crate::patch_watch::client_version),
            };
            let (kept, user_data) = (&mut c.kept, &c.user_data);
            let mut rebuild = |inst: &Installer, lib: &mut Library, ids: &[String]| {
                let mut log = |m: String| rebuilt.push(m);
                crate::owner_tools::rebuild_generated(kept, &game, user_data, inst, lib, ids, &mut later, &mut log)
            };
            let mut log = |m: String| lines.push(m);
            let mut deployed = |f: std::collections::HashSet<String>| filled = Some(f);
            let mut ctx = crate::schema_service::Ctx {
                inst: &c.installer,
                lib: &mut c.library,
                settings: &mut c.settings,
                log: &mut log,
                on_deployed: &mut deployed,
            };
            let running = &self.opts.dota_running;
            c.upkeep.start_steps(
                &mut c.schema,
                &mut ctx,
                &mut || running(),
                Some(&impact),
                Some(&mut rebuild),
                &mut |name, ctx| other_step(name, ctx),
                (self.opts.now)(),
            )
        };
        lines.extend(rebuilt);
        after_deploys(c, filled, &mut lines);
        // the picture Cancel goes back to: the game as it is now, unless a build is still owed
        if !c.settings.get("schemaPending").is_some_and(crate::js::truthy) {
            c.undo.mark(&c.installer, &c.library, &c.settings);
        }
        drop(core);
        for l in lines {
            self.diag(&l);
        }
        self.after_repair(later, wants);
    }

    /// What a repair left to do, off this thread so the window is not held: the item table's build
    /// if it wants one, and the mods named in `later` built again. The build is asked for before
    /// this returns, so [`Owner::settled`] waits for it.
    pub fn after_repair(&self, later: Vec<String>, wants: bool) {
        if wants {
            drop(self.refresh_schema_in_background());
        }
        if later.is_empty() {
            return;
        }
        let Some(me) = self.me.upgrade() else { return };
        // settled waits for this rebuild too, not only the item table's
        me.builds().pending += 1;
        // set before the thread starts, so a repair asked for in between already waits for it
        self.rebuilding.store(true, Ordering::SeqCst);
        owner_shuffle::tell_refusal(self);
        // a thread the OS refuses would leave the build counter up, the install gate closed and
        // every waiter stuck: put both back and say so instead
        if let Err(e) = core_watch::spawn_named("rebuild-after-repair", move || {
            let mut lines = Vec::new();
            me.rebuild_later(
                &later,
                &mut |m| lines.push(m),
                &mut crate::run_process::run,
                &mut crate::run_process::run_low,
            );
            for l in lines {
                me.diag(&l);
            }
            {
                let mut b = me.builds();
                b.pending -= 1;
                me.builds_done.notify_all();
            }
            owner_shuffle::tell_refusal(&me);
        }) {
            self.builds().pending -= 1;
            self.builds_done.notify_all();
            self.rebuilding.store(false, Ordering::SeqCst);
            self.diag(&format!("no thread for the rebuild after the repair: {e}"));
        }
    }

    /// The mods a Dota update left to build again, built off the core's lock: the state is held only
    /// to take a snapshot and to write the results back, never across the compiles and map builds
    /// (one music run is up to an hour). Install-like channels are gated meanwhile ([`Owner::blocked`]),
    /// so nothing else writes the game's files beside this, and each record is re-checked before its
    /// result lands. `run`/`run_low` are the compiles' process runners; a test passes a blocking one.
    fn rebuild_later(
        &self,
        ids: &[String],
        log: &mut dyn FnMut(String),
        run: crate::wine::RunProcess,
        run_low: crate::wine::RunProcess,
    ) -> bool {
        struct Busy<'a>(&'a AtomicBool);
        impl Drop for Busy<'_> {
            fn drop(&mut self) {
                self.0.store(false, Ordering::SeqCst);
            }
        }
        self.rebuilding.store(true, Ordering::SeqCst);
        let _busy = Busy(&self.rebuilding);
        let (mut snap, before) = {
            let c = self.core();
            (snapshot_core(&c), c.library.list().to_vec())
        };
        // the long work, with nothing held
        let any = crate::owner_tools::build_later(&mut snap, ids, log, run, run_low);
        // and the results written, re-checking each record the rebuild touched
        let mut c = self.core();
        merge_library(&mut c.library, &before, &snap.library);
        any
    }

    /// Whether a rebuild after a Dota update is writing the game's files off the lock.
    pub fn rebuilding(&self) -> bool {
        self.rebuilding.load(Ordering::SeqCst)
    }

    /// The state, for one channel's turn.
    pub fn core(&self) -> core_watch::CoreGuard<'_> {
        let mut g = core_watch::CoreGuard::new(self.core.lock().unwrap_or_else(|e| e.into_inner()), &self.held);
        let ud = self.opts.user_data.clone();
        g.sync(&ud);
        g
    }

    /// A line in the app's log.
    pub fn diag(&self, msg: &str) {
        self.log.push(msg);
    }

    /// The log so far, emptied (the harness compares it).
    pub fn take_log(&self) -> Vec<String> {
        self.log.take()
    }

    /// The window's bar at the bottom.
    pub fn progress(&self, evt: Value) {
        self.shell.event("progress", vec![evt]);
    }

    /// One of the window's channels, when it is the owner's.
    pub fn invoke(&self, channel: &str, args: &[Value]) -> Option<R> {
        // the signed config's switches, before anything runs (owner/switches.rs)
        if let Some(off) = self.switched_off(channel) {
            return Some(Ok(off));
        }
        let _turn = core_watch::answering(channel);
        let _writing = owner_busy::writes_game(channel).then(|| owner_busy::Writing::start(&self.writing));
        GROUPS.iter().find_map(|(names, handle)| {
            let answer = handle(self, channel, args)?;
            // the name as the owner spells it, never the window's string, and never an argument
            if let Some(name) = names.iter().find(|n| **n == channel) {
                if self.telemetry_on.load(Ordering::SeqCst) {
                    self.telemetry.count(name);
                }
            }
            if BACKGROUND_CHANGES.contains(&channel) {
                crate::owner_game::fit_background(self);
            }
            if owner_busy::writes_game(channel) {
                self.follow_worn();
            }
            Some(answer)
        })
    }

    /// Every channel the owner answers.
    pub fn channels() -> Vec<&'static str> {
        GROUPS.iter().flat_map(|(names, _)| names.iter().copied()).collect()
    }

    /// The answer of a channel the signed config switched off, or that `minSupported` holds back,
    /// or None to run it. Read without the state's lock: a switch must not wait behind a build.
    pub fn switched_off(&self, channel: &str) -> Option<Value> {
        let Some(switches::Gate::Feature(feature)) = switches::gate_of(channel) else { return None };
        let lang = note_lang_now();
        if let Some(note) = self.remote.off(feature, Some(channel), lang) {
            return Some(off_answer(note));
        }
        self.required().map(|r| {
            let mut a = off_answer(crate::js::string(&r["text"]));
            a["required"] = r;
            a
        })
    }

    /// Whether a feature is off now, by a switch or by `minSupported`: for the work that sends in
    /// the background (telemetry, the Discord status, the catalog's fingerprints), checked where it sends.
    pub fn feature_off(&self, feature: &str) -> bool {
        let lang = note_lang_now();
        self.remote.off(feature, None, lang).is_some() || (feature != "report" && self.required().is_some())
    }

    /// `minSupported` when it locks this copy: `{ version, newest, text }`.
    pub fn required(&self) -> Option<Value> {
        let newest = self.newest.lock().unwrap_or_else(|e| e.into_inner()).clone();
        self.remote.required(newest.as_deref(), note_lang_now())
    }

    /// What the window is told of the switches: every feature and channel off with its note, and
    /// the minimum version when it locks this copy (`config:state`, the `config:changed` event).
    pub fn switch_state(&self) -> Value {
        json!({ "off": self.remote.off_list(note_lang_now()), "required": self.required() })
    }

    /// The update check found a version: `minSupported` may lock or let go now.
    pub fn set_newest(&self, version: &str) {
        let before = self.switch_state();
        *self.newest.lock().unwrap_or_else(|e| e.into_inner()) = Some(version.to_string());
        self.tell_switches(&before);
    }

    /// The window told of the switches when they are not what they were.
    pub fn tell_switches(&self, before: &Value) {
        let now = self.switch_state();
        if &now != before {
            self.diag(&format!("switches changed: {now}"));
            self.shell.event("config:changed", vec![now]);
        }
    }

    /// The answer when a feature may not run now: Dota is open and holds its files, or the remote
    /// config switched it off (catalog/feature_gate.rs).
    pub fn blocked(&self, name: &str) -> Option<Value> {
        // a rebuild after a Dota update writes the game's files off the lock (rebuild_later); an
        // install beside it would race for the same pak slots, so the gated channels wait for it
        if self.rebuilding.load(Ordering::SeqCst) {
            return Some(json!({
                "error": crate::i18n::t("Идёт пересборка модов после обновления Dota 2. Подожди, пока она закончится", &[]),
                "rebuilding": true,
            }));
        }
        // Dota is closed between Restart & play's close and its start, and a pak written then would
        // be under the build or the start: the same gate that holds for an open game holds for that
        if let Some(stop) = crate::owner_match::restarting(self) {
            return Some(stop);
        }
        let open = (self.opts.dota_running)();
        let core = self.core();
        let lang = crate::feature_gate::note_lang(&Value::Object(core.settings.all()));
        crate::feature_gate::gate(open, || core.remote.feature(name, lang))
    }

    /// The game folder changed: the patch watcher looks at the new one.
    pub fn rearm_patch_watch(&self) {
        if let Some(w) = self.patch_watcher.get() {
            w.rearm();
        }
    }

    /// The mods' folder checked against the voice language once more (game/game_upkeep.rs). The start
    /// alone is not enough: Dota writes boot.vcfg when it exits, so an English voice left there by the
    /// last game would keep the mods out of the next one for as long as the app stays in the tray.
    pub fn keep_mod_folder(&self) {
        let running = &self.opts.dota_running;
        let mut lines: Vec<String> = Vec::new();
        {
            let mut core = self.core();
            let c = &mut *core;
            c.upkeep.lang_folder_step(&mut c.settings, &mut || running(), &mut |m| lines.push(m));
            if !running() {
                let gone = c.library.known_files().map(|k| c.installer.drop_empty_paks(&k)).unwrap_or_default();
                if !gone.is_empty() {
                    lines.push(format!("empty paks deleted, Dota stops on them: {}", gone.join(", ")));
                }
            }
        }
        for l in lines {
            self.diag(&l);
        }
    }

    /// Another item put on in Dota, or a mod put on or off over one: the player's look is written
    /// over what is worn now (game/worn_in_dota.rs).
    pub fn follow_worn(&self) {
        let changed = {
            let mut core = self.core();
            let c = &mut *core;
            let ctx = crate::schema_service::Ctx {
                inst: &c.installer,
                lib: &mut c.library,
                settings: &mut c.settings,
                log: &mut |_| {},
                on_deployed: &mut |_| {},
            };
            ctx.worn_changed()
        };
        if changed {
            drop(self.refresh_schema_in_background());
        }
    }

    /// The owner itself, for work that outlives the call (a retry later).
    pub fn me(&self) -> Option<Arc<Owner>> {
        self.me.upgrade()
    }

    /// What a Dota update broke put right (schema/schema_service.rs heal): the search-path patch, or
    /// the game's own file in safe mode; a table that needs building again is built in the
    /// background.
    pub fn heal(&self) -> Value {
        let mut lines: Vec<String> = Vec::new();
        let healed = {
            let mut core = self.core();
            let c = &mut *core;
            let mut filled = None;
            let healed = {
                let mut log = |m: String| lines.push(m);
                let mut deployed = |f: std::collections::HashSet<String>| filled = Some(f);
                let mut ctx = crate::schema_service::Ctx {
                    inst: &c.installer,
                    lib: &mut c.library,
                    settings: &mut c.settings,
                    log: &mut log,
                    on_deployed: &mut deployed,
                };
                c.schema.heal(&mut ctx, true)
            };
            after_deploys(c, filled, &mut lines);
            healed
        };
        for l in lines {
            self.diag(&l);
        }
        if healed.rebuild {
            drop(self.refresh_schema_in_background());
        }
        serde_json::to_value(&healed).unwrap_or(Value::Null)
    }

    /// The answer of a build that has to wait for Dota to load, with the build noted as owed; None
    /// when it may go on.
    fn put_off_table(&self, c: &mut Core) -> Option<Value> {
        if !crate::owner_watch::table_in_use(self, c) {
            return None;
        }
        c.watches.table_owed = true;
        if let Err(e) = c.settings.set("schemaPending", json!(true)) {
            self.diag(&format!("schema: the build put off was not noted: {e}"));
        }
        self.diag("schema: Dota is loading, the table is built after it");
        Some(json!({ "ok": true, "putOff": true }))
    }

    /// One build of the item table, the bar at the bottom counting the picks built anew
    /// (shown after 400 ms, and only when there are picks to build). The state
    /// is held to take what the build needs and to write what it made, not while it is made: a
    /// build takes seconds, and the window's every call waited that long behind it.
    fn refresh_schema(&self, stop: &dyn Fn() -> bool) -> Value {
        use crate::schema_service::{Begun, Ctx, SchemaService};
        let label = crate::i18n::t("Сборка предметов", &[]);
        let started = (self.opts.now)();
        let mut shown = false;
        let mut lines: Vec<String> = Vec::new();
        let mut filled = None;
        // what the build needs, taken
        let job = {
            let mut core = self.core();
            let c = &mut *core;
            if let Some(put_off) = self.put_off_table(c) {
                return put_off;
            }
            let mut log = |m: String| lines.push(m);
            if crate::map_decor::weather_moved(&c.library) {
                let decor = crate::map_decor::MapDecor::new(c.game()).with_user_data(&c.user_data);
                decor.rebuild_now(&c.installer, &mut c.library, &mut log);
            }
            let mut deployed = |f: std::collections::HashSet<String>| filled = Some(f);
            let mut ctx = Ctx {
                inst: &c.installer,
                lib: &mut c.library,
                settings: &mut c.settings,
                log: &mut log,
                on_deployed: &mut deployed,
            };
            c.schema.begin(&mut ctx)
        };
        let out = match job {
            Begun::Done(out) => {
                let mut core = self.core();
                if filled.is_some() {
                    self.written(&core.settings);
                }
                after_deploys(&mut core, filled.take(), &mut lines);
                out
            }
            Begun::Job(job) => {
                // made with nothing held
                let made = {
                    let mut log = |m: String| lines.push(m);
                    let mut progress = |done: usize, total: usize| {
                        if total == 0 || (!shown && (self.opts.now)() - started < 400.0) {
                            return;
                        }
                        shown = true;
                        self.progress(
                            json!({ "type": "count", "label": label, "done": done, "total": total, "cancel": "schema" }),
                        );
                    };
                    SchemaService::make(job, stop, &mut progress, &mut log)
                };
                // and written
                let mut core = self.core();
                let c = &mut *core;
                // Dota was started meanwhile, by Steam or by hand
                if let Some(put_off) = self.put_off_table(c) {
                    if shown {
                        self.progress(json!({ "type": "done" }));
                    }
                    return put_off;
                }
                let out = {
                    let mut log = |m: String| lines.push(m);
                    let mut deployed = |f: std::collections::HashSet<String>| filled = Some(f);
                    let mut ctx = Ctx {
                        inst: &c.installer,
                        lib: &mut c.library,
                        settings: &mut c.settings,
                        log: &mut log,
                        on_deployed: &mut deployed,
                    };
                    c.schema.finish(&mut ctx, made, stop)
                };
                if filled.is_some() {
                    self.written(&c.settings);
                }
                after_deploys(c, filled.take(), &mut lines);
                out
            }
        };
        if shown {
            self.progress(json!({ "type": "done" }));
        }
        for l in lines {
            self.diag(&l);
        }
        serde_json::to_value(out).unwrap_or(Value::Null)
    }
}

/// What follows a table written or dropped (formats/png_paint.rs): the arcanas give way to
/// the builder's picks over the paths they share, and Cancel's picture is taken again.
fn after_deploys(c: &mut Core, filled: Option<std::collections::HashSet<String>>, lines: &mut Vec<String>) {
    let Some(filled) = filled else { return };
    let game = c.game();
    let filled: std::collections::BTreeSet<String> = filled.into_iter().collect();
    let arcana = c.kept.arcana(&game);
    arcana.give_way(&c.installer, &mut c.library, &filled, &mut |m| lines.push(m));
    c.undo.mark(&c.installer, &c.library, &c.settings);
}

/// The 3D preview's exporter over the game in the settings.
fn model_glb(
    ud: &Path,
    game: &Arc<std::sync::RwLock<Option<PathBuf>>>,
    log: &Arc<crate::app_log::AppLog>,
) -> crate::model_glb::ModelGlb {
    let (game, log) = (game.clone(), log.clone());
    crate::model_glb::ModelGlb::new(
        ud,
        Box::new(move || game.read().unwrap_or_else(|e| e.into_inner()).clone()),
        Box::new(move |m| log.push(m)),
    )
}

/// The start's steps that need more than the upkeep holds (game/game_upkeep.rs atStart).
fn other_step(name: &str, ctx: &mut crate::schema_service::Ctx) -> Result<(), String> {
    let game = game_of(ctx.settings);
    match name {
        "cursor reconcile" => {
            crate::cursors::reconcile_cursors(ctx.inst, ctx.lib, game.is_some());
            // a switch turned off by a version that left the fonts in, or cut short
            if game.is_some() {
                if ctx.inst.master_is_off()? { ctx.inst.hold_fonts()? } else { ctx.inst.release_fonts()? };
            }
        }
        "schema migrate" => {
            let Some(game) = game.filter(|_| crate::schema_harvest::wants_migrate(ctx.lib)) else { return Ok(()) };
            let (text, _) = crate::schema::read_game_schema(&game)?;
            let m = crate::schema_harvest::migrate(ctx.inst, ctx.lib, &text);
            if m.changed > 0 {
                (ctx.log)(format!(
                    "schema migrate: {}/{} mods cleaned, {} blocks, ~{} MB freed",
                    m.changed,
                    m.scanned,
                    m.deltas,
                    crate::js::number(m.freed_mb)
                ));
            }
        }
        "cosmetic migrate" => {
            let Some(game) = game else { return Ok(()) };
            let read = || crate::schema::read_game_schema(&game).map(|(t, _)| t);
            let read: &dyn Fn() -> Result<Vec<u8>, String> = &read;
            crate::schema_cosmetics::migrate_cosmetic_settings(ctx.lib, ctx.settings, Some(read));
        }
        "ward rings" => {
            let on = ctx.settings.get("wardRings") == Some(&Value::Bool(true));
            crate::ward_rings::reconcile(game.as_deref(), ctx.inst, ctx.lib, on, ctx.log)?;
        }
        _ => {}
    }
    Ok(())
}

/// A copy of the state for [`Owner::rebuild_later`] to build over with the core let go: the settings
/// and library cloned (the library's writes deferred to the merge), the installer made again over the
/// same game, and the studios' services fresh. Only what `build_later` reads is real; the rest is
/// carried along so the snapshot is a whole Core. The shared `Arc`s are the same ones the window uses.
fn snapshot_core(c: &Core) -> Core {
    let ud = c.user_data.clone();
    let mut library = c.library.clone();
    library.deferred = true;
    Core {
        installer: make_installer(&c.made_for, &ud, &c.mod_id, &c.log),
        settings: c.settings.clone(),
        library,
        schema: crate::schema_service::SchemaService::new(&ud, true),
        upkeep: Default::default(),
        kept: Default::default(),
        large: Default::default(),
        notice: Default::default(),
        undo: Default::default(),
        watches: Default::default(),
        match_watch: Default::default(),
        shuffle: Default::default(),
        fingerprints: crate::fingerprints::Fingerprints::new(&ud),
        renderer_errors: Vec::new(),
        launch_counted: false,
        presence_view: String::new(),
        repair_gen: 0,
        user_data: ud,
        remote: c.remote.clone(),
        net: c.net.clone(),
        catalog: c.catalog.clone(),
        community: c.community.clone(),
        game_icons: c.game_icons.clone(),
        wiki: c.wiki.clone(),
        hero_preview: c.hero_preview.clone(),
        glb: c.glb.clone(),
        game_now: c.game_now.clone(),
        download_stats: c.download_stats.clone(),
        social: c.social.clone(),
        event_rewards: c.event_rewards.clone(),
        app_token: c.app_token.clone(),
        counting: c.counting.clone(),
        mod_id: c.mod_id.clone(),
        log: c.log.clone(),
        made_for: c.made_for.clone(),
    }
}

/// What the off-lock rebuild changed in the library, written to the real one: each record it touched,
/// but only while the real one still matches what the snapshot was taken from (`before`). A record
/// changed beside the rebuild keeps that change and the rebuild's result is dropped. Installs are
/// gated meanwhile, so this is the rare case, not the rule.
fn merge_library(real: &mut Library, before: &[Value], rebuilt: &Library) {
    let after = rebuilt.list();
    let _ = real.batch(|lib| {
        for rec in after {
            let id = &rec["id"];
            let was = before.iter().find(|r| &r["id"] == id);
            if was == Some(rec) {
                continue;
            }
            let now = lib.find(id);
            let unchanged = match (now, was) {
                (Some(n), Some(w)) => n == w,
                (None, None) => true,
                _ => false,
            };
            let exists = now.is_some();
            if !unchanged {
                continue;
            }
            if exists {
                let _ = lib.update(id, rec, None);
            } else if let Some(arr) = lib.data.get_mut("installed").and_then(Value::as_array_mut) {
                arr.push(rec.clone());
            }
        }
        for was in before {
            let id = &was["id"];
            if after.iter().any(|r| &r["id"] == id) {
                continue;
            }
            if lib.find(id) == Some(was) {
                let _ = lib.remove_record(id, None);
            }
        }
    });
}

/// The installer over a game folder and language folder, asking the game's item table what a mod's
/// models are (formats/png_paint.rs).
fn make_installer(
    at: &(Option<PathBuf>, String),
    user_data: &Path,
    mod_id: &Arc<crate::mod_id::ModIdentity>,
    log: &Arc<crate::app_log::AppLog>,
) -> Installer {
    let mut inst = Installer::new(at.0.clone(), &at.1).with_user_data(user_data);
    inst.journal_dir = Some(user_data.join("tx"));
    let (mid, log) = (mod_id.clone(), log.clone());
    inst.identify = Some(Box::new(move |paths: &[String]| {
        let mut lines = Vec::new();
        let g = mid.identify(paths.iter().map(String::as_str), &mut |l| lines.push(l));
        log.extend(lines);
        g.map(|g| crate::installer_folder::Guess { items: g.items, slots: g.slots, hero_names: g.hero_names })
    }));
    inst
}

/// `args[i]`, or null.
pub fn arg(args: &[Value], i: usize) -> Value {
    args.get(i).cloned().unwrap_or(Value::Null)
}

/// Bytes a channel was handed: `{$b64}` off the wire, a plain list of numbers, or a typed array as
/// JSON (`{"0": 1, ...}`); None for nothing at all.
pub fn bytes_of(v: &Value) -> Result<Option<Vec<u8>>, String> {
    use base64::Engine;
    if !crate::js::truthy(v) {
        return Ok(None);
    }
    match v {
        Value::Object(o) if o.len() == 1 && o.get("$b64").is_some_and(Value::is_string) => {
            base64::engine::general_purpose::STANDARD
                .decode(o["$b64"].as_str().unwrap_or(""))
                .map(Some)
                .map_err(|e| e.to_string())
        }
        Value::Array(a) => Ok(Some(a.iter().map(|x| x.as_u64().unwrap_or(0) as u8).collect())),
        Value::Object(o) => {
            let mut v: Vec<(usize, u8)> =
                o.iter().filter_map(|(k, x)| Some((k.parse().ok()?, x.as_u64().unwrap_or(0) as u8))).collect();
            v.sort();
            Ok(Some(v.into_iter().map(|(_, b)| b).collect()))
        }
        _ => Ok(Some(Vec::new())),
    }
}

#[cfg(test)]
mod owner_workshop_tests;
