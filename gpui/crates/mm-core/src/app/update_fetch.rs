//! The updater the driver (updater.rs) aims: it looks at a feed, fetches a newer version into the
//! app's data and keeps it until the shell installs it (update_install.rs).
//!
//! The driver calls [`UpdaterLike::check`] holding its own lock, and an event takes that lock again
//! (owner_update.rs `with`), so nothing here tells an event from inside a call: a look runs on a
//! thread of its own, one at a time. Another asked for meanwhile waits its turn, the same one is
//! already being done, and one for another channel stops the one under way.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use crate::owner::Owner;
use crate::owner_update;
use crate::update_feed::{look, From, Look, Os, Places, Version, OWNER, REPO};
use crate::update_http::{part_of, sha512_of, Client, Stop, Waits};
use crate::update_install::{Cmd, InstallError, Way, When};
use crate::updater::{Feed, UpdaterLike, MIRROR};

/// The folder under the app's data that fetched versions lie in.
pub const FOLDER: &str = "updates";
/// What every file this module puts there starts with; nothing else there is touched.
const PREFIX: &str = "Dota-2-Mod-Manager-";

/// What a look came to, told from its thread.
#[derive(Debug, Clone, PartialEq)]
pub enum News {
    Available(String),
    /// bytes here and bytes in all, once per percent
    Progress(u64, u64),
    Downloaded(String),
    Failed(String),
}

/// A version on the disk, checked against its feed.
#[derive(Debug, Clone, PartialEq)]
pub struct Ready {
    pub version: String,
    pub path: PathBuf,
    pub sha512: Vec<u8>,
    /// when it was fetched, for `InstallFacts::pending_for`
    pub since: Instant,
}

/// What the updater is made of.
pub struct Setup {
    /// the running version
    pub version: String,
    /// where fetched versions are kept
    pub dir: PathBuf,
    pub way: Way,
    /// whose feed is read
    pub os: Os,
    /// the user's proxy, asked anew for each look
    pub proxy: Box<dyn Fn() -> Option<String> + Send + Sync>,
    pub news: Box<dyn Fn(News) + Send + Sync>,
}

/// One look: where, for whom, and whether to fetch what it finds.
#[derive(Debug, Clone, PartialEq)]
struct Job {
    from: From,
    channel: String,
    prerelease: bool,
    fetch: bool,
}

struct State {
    /// what the driver set for the next look
    aim: Job,
    now: Option<Job>,
    next: Option<Job>,
    /// stops the look under way
    stop: Stop,
    working: bool,
    closed: bool,
    installing: bool,
    ready: Option<Ready>,
}

struct Inner {
    setup: Setup,
    places: Arc<Places>,
    waits: Waits,
    state: Mutex<State>,
}

/// The updater: one copy goes to `owner_update::start`, another stays with the shell.
#[derive(Clone)]
pub struct UpdateFetcher(Arc<Inner>);

impl UpdateFetcher {
    /// The updater of a built app: its data, its proxy, its version, and the driver for its events.
    pub fn for_owner(
        o: &Arc<Owner>,
        way: Way,
        progress: impl Fn(u64, u64) + Send + Sync + 'static,
    ) -> UpdateFetcher {
        UpdateFetcher::build(owner_setup(o, way, progress), Places::released(), Waits::default())
    }

    fn build(setup: Setup, places: Places, waits: Waits) -> UpdateFetcher {
        let aim = Job { from: From::Github, channel: "latest".into(), prerelease: false, fetch: false };
        UpdateFetcher(Arc::new(Inner {
            setup,
            places: Arc::new(places),
            waits,
            state: Mutex::new(State {
                aim,
                now: None,
                next: None,
                stop: Stop::default(),
                working: false,
                closed: false,
                installing: false,
                ready: None,
            }),
        }))
    }

    /// The version fetched and waiting.
    pub fn ready(&self) -> Option<Ready> {
        self.0.state().ready.clone()
    }

    /// How long it has waited: `InstallFacts::pending_for`. None once an install began, so a quit
    /// that follows the window's button does not start a second one.
    pub fn pending_for(&self) -> Option<Duration> {
        let s = self.0.state();
        s.ready.as_ref().filter(|_| !s.installing).map(|r| r.since.elapsed())
    }

    /// Whether a look is under way.
    pub fn busy(&self) -> bool {
        self.0.state().working
    }

    /// Install the fetched version (`update_install::install`): off the window's thread, a package
    /// manager may take a minute. After an Ok the program quits, and starts the command it was
    /// given, if any, as the last thing it does. After an Err everything is as it was.
    pub fn install(&self, when: When) -> Result<Option<Cmd>, InstallError> {
        let ready = {
            let mut s = self.0.state();
            if s.installing {
                return Err(InstallError::Already);
            }
            let ready = s.ready.clone().ok_or(InstallError::Nothing)?;
            s.installing = true;
            s.next = None;
            s.stop.set();
            ready
        };
        let done = crate::update_install::install(&self.0.setup.way, &ready, when);
        if let Err(e) = &done {
            let mut s = self.0.state();
            s.installing = false;
            if *e == InstallError::Damaged {
                s.ready = None;
                let _ = std::fs::remove_file(&ready.path);
            }
        }
        done
    }

    /// The program is quitting: the look under way ends within a moment, and none starts again. A
    /// half-fetched version stays on the disk and goes on at the next start.
    pub fn close(&self) {
        let mut s = self.0.state();
        s.closed = true;
        s.next = None;
        s.stop.set();
    }
}

fn owner_setup(o: &Arc<Owner>, way: Way, progress: impl Fn(u64, u64) + Send + Sync + 'static) -> Setup {
    let (settings, tell) = (Arc::downgrade(o), Arc::downgrade(o));
    Setup {
        version: o.opts.app_version.clone(),
        dir: o.opts.user_data.join(FOLDER),
        way,
        os: Os::here(),
        proxy: Box::new(move || {
            let o = settings.upgrade()?;
            let typed = o.core().settings.get("downloadProxy").cloned().unwrap_or_default();
            crate::net_fetch::validate_download_proxy(&typed).ok().flatten()
        }),
        news: Box::new(move |news| {
            let Some(o) = tell.upgrade() else { return };
            match news {
                News::Available(v) => owner_update::available(&o, &v),
                News::Downloaded(v) => owner_update::downloaded(&o, &v),
                News::Failed(e) => owner_update::error(&o, &e),
                News::Progress(at, all) => progress(at, all),
            }
        }),
    }
}

impl UpdaterLike for UpdateFetcher {
    fn set_channel(&mut self, name: &str) {
        self.0.state().aim.channel = name.to_string();
    }

    fn set_allow_prerelease(&mut self, on: bool) {
        self.0.state().aim.prerelease = on;
    }

    fn set_auto_download(&mut self, on: bool) {
        self.0.state().aim.fetch = on;
    }

    fn set_feed(&mut self, feed: Feed) -> Result<(), String> {
        // the addresses themselves are update_feed.rs's: a feed only says which of the two
        let from = match feed {
            Feed::Github { owner: OWNER, repo: REPO } => From::Github,
            Feed::Generic { url: MIRROR } => From::Mirror,
            other => return Err(format!("not a feed of this app: {other:?}")),
        };
        self.0.state().aim.from = from;
        Ok(())
    }

    fn check(&mut self) {
        let mut s = self.0.state();
        if s.closed || s.installing || !self.0.setup.way.looks() {
            return;
        }
        let job = s.aim.clone();
        if let Some(now) = &s.now {
            if *now == job && !s.stop.is_set() {
                return;
            }
            // the person left the channel, or joined it: what it is fetching is no longer wanted
            if now.channel != job.channel {
                s.stop.set();
            }
        }
        s.next = Some(job);
        if !s.working {
            let me = self.0.clone();
            s.working = crate::owner::core_watch::spawn_named("update-look", move || me.work()).is_ok();
        }
    }
}

impl Inner {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The looks asked for, one after another, until there is none.
    fn work(&self) {
        loop {
            let (job, stop) = {
                let mut s = self.state();
                let Some(job) = s.next.take() else {
                    s.working = false;
                    return;
                };
                s.stop = Stop::default();
                s.now = Some(job.clone());
                (job, s.stop.clone())
            };
            let came = self.one(&job, &stop);
            // before the news: a failure on GitHub has the driver ask for the mirror from inside it
            self.state().now = None;
            if stop.is_set() {
                continue;
            }
            match came {
                Ok(Some(version)) => (self.setup.news)(News::Downloaded(version)),
                Ok(None) => {}
                Err(e) => (self.setup.news)(News::Failed(e)),
            }
        }
    }

    /// One look: the version now on the disk, or None when there is nothing newer or it is not
    /// this copy's to fetch.
    fn one(&self, job: &Job, stop: &Stop) -> Result<Option<String>, String> {
        let running = Version::parse(&self.setup.version)
            .ok_or_else(|| format!("this copy's version is not semver: {}", self.setup.version))?;
        let proxy = (self.setup.proxy)();
        let client = Client::new(self.places.clone(), job.from, proxy.as_deref(), self.waits, stop.clone());
        let ask = Look {
            places: &self.places,
            from: job.from,
            channel: &job.channel,
            allow_prerelease: job.prerelease,
            os: self.setup.os,
            arch: std::env::consts::ARCH,
        };
        let found = look(&ask, &mut |url, accept| client.text(url, accept))?;
        if stop.is_set() {
            return Ok(None);
        }
        if found.version <= running {
            self.tidy(None);
            return Ok(None);
        }
        let version = found.version.to_string();
        let ext = self.setup.way.extension().filter(|_| job.fetch);
        // before anything is said: a release without this copy's file is a failed look
        let file = ext.map(|ext| found.file(ext)).transpose()?;
        (self.setup.news)(News::Available(version.clone()));
        let (Some(ext), Some(file)) = (ext, file) else { return Ok(None) };

        // named by the version and not by the feed: the mirror calls a beta's file something else,
        // and goes on with what GitHub began
        let dest = self.setup.dir.join(format!("{PREFIX}{version}.{ext}"));
        let whole = std::fs::File::open(&dest).and_then(|mut f| sha512_of(&mut f)).is_ok_and(|s| s == file.sha512);
        if !whole {
            let mut told = 0;
            client.download(&found.url(file), &dest, file.size, &file.sha512, &mut |at, all| {
                let percent = at * 100 / all.max(1);
                if percent != std::mem::replace(&mut told, percent) {
                    (self.setup.news)(News::Progress(at, all));
                }
            })?;
        }
        {
            let mut s = self.state();
            if stop.is_set() {
                return Ok(None);
            }
            // seen again four hours later, it has waited since it was fetched
            let since = s.ready.as_ref().filter(|r| r.path == dest && r.sha512 == file.sha512).map(|r| r.since);
            s.ready = Some(Ready {
                version: version.clone(),
                path: dest.clone(),
                sha512: file.sha512.clone(),
                since: since.unwrap_or_else(Instant::now),
            });
        }
        self.tidy(Some(&dest));
        Ok(Some(version))
    }

    /// Remove the versions no longer wanted, halves of them included. Only files this module named.
    fn tidy(&self, keep: Option<&Path>) {
        let ready = self.state().ready.as_ref().map(|r| r.path.clone());
        let kept = |p: &Path| [keep, ready.as_deref()].into_iter().flatten().any(|k| p == k || p == part_of(k));
        for e in std::fs::read_dir(&self.setup.dir).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let kind = name.strip_suffix(".part").unwrap_or(&name);
            let ours = name.starts_with(PREFIX)
                && [".exe", ".AppImage", ".deb", ".rpm"].iter().any(|ext| kind.ends_with(ext));
            if ours && e.file_type().is_ok_and(|t| t.is_file()) && !kept(&e.path()) {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::update_http::testing::*;
    use base64::Engine;
    use std::sync::mpsc;

    /// The file this system's copy would fetch, and the way it would.
    fn mine() -> (&'static str, Way) {
        match Os::here() {
            Os::Linux => ("Dota-2-Mod-Manager.AppImage", Way::AppImage("/nowhere/a.AppImage".into())),
            _ => ("Dota-2-Mod-Manager-Setup.exe", Way::Nsis),
        }
    }

    fn feed(version: &str, name: &str, file: &[u8]) -> String {
        let s = base64::engine::general_purpose::STANDARD.encode(sum(file));
        format!("version: {version}\nfiles:\n  - url: {name}\n    sha512: {s}\n    size: {}\npath: {name}\nsha512: {s}\nreleaseDate: '2026-12-22T10:00:00.000Z'\n", file.len())
    }

    fn atom(tags: &[&str]) -> String {
        tags.iter().map(|t| format!("<entry><link href=\"https://github.com/o/r/releases/tag/{t}\"/></entry>")).collect()
    }

    /// GitHub and the mirror with 6.1.0 out, and 6.2.0-beta.1 for the testers.
    fn project(path: &str, at: u64) -> Reply {
        let (stable, beta) = (bytes(120_000), bytes(130_000));
        let (dir, name) = path.rsplit_once('/').unwrap_or_default();
        match (dir, name) {
            ("/gh/releases", "latest") => Reply::new(200, "{\"tag_name\":\"v6.1.0\"}"),
            ("/gh", "releases.atom") => Reply::new(200, atom(&["v6.2.0-beta.1", "v6.1.0"])),
            ("/gh/releases/download/v6.1.0" | "/updates", n) if n.starts_with("latest") => {
                Reply::new(200, feed("6.1.0", mine().0, &stable))
            }
            ("/gh/releases/download/v6.2.0-beta.1", n) if n.starts_with("beta") => {
                Reply::new(200, feed("6.2.0-beta.1", mine().0, &beta))
            }
            ("/gh/releases/download/v6.1.0" | "/updates", n) if n == mine().0 => Reply::file(&stable, at),
            // GitHub hands the file itself out from another host
            ("/gh/releases/download/v6.2.0-beta.1", n) if n == mine().0 => Reply::to("/asset/beta"),
            ("/asset", "beta") => Reply::file(&beta, at),
            _ => Reply::new(404, "Not Found"),
        }
    }

    struct Bench {
        up: UpdateFetcher,
        news: mpsc::Receiver<News>,
        dir: PathBuf,
    }

    impl Drop for Bench {
        fn drop(&mut self) {
            self.up.close();
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    fn bench(s: &Server, version: &str) -> Bench {
        let dir = temp("update-fetch");
        let (tx, news) = mpsc::channel();
        let setup = Setup {
            version: version.into(),
            dir: dir.join(FOLDER),
            way: mine().1,
            // a Mac fetches nothing, so there the tests fetch as Windows does
            os: if Os::here() == Os::Linux { Os::Linux } else { Os::Windows },
            proxy: Box::new(|| None),
            news: Box::new(move |n| {
                let _ = tx.send(n);
            }),
        };
        let mut up = UpdateFetcher::build(setup, Places::on(&s.url), quick());
        up.set_auto_download(true);
        Bench { up, news, dir }
    }

    impl Bench {
        fn aim(&mut self, channel: &str) {
            self.up.set_channel(channel);
            self.up.set_allow_prerelease(channel == "beta");
        }

        /// Look, and everything told until it is over, progress left out.
        fn check(&mut self) -> Vec<News> {
            self.up.check();
            self.settle()
        }

        fn settle(&self) -> Vec<News> {
            wait(|| !self.up.busy());
            self.news.try_iter().filter(|n| !matches!(n, News::Progress(..))).collect()
        }

        fn files(&self) -> Vec<String> {
            let dir = std::fs::read_dir(self.dir.join(FOLDER)).into_iter().flatten().flatten();
            let mut names: Vec<_> = dir.map(|e| e.file_name().to_string_lossy().into_owned()).collect();
            names.sort();
            names
        }
    }

    fn wait(done: impl Fn() -> bool) {
        let began = Instant::now();
        while !done() {
            assert!(began.elapsed() < Duration::from_secs(20), "still waiting");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn named(version: &str) -> String {
        format!("{PREFIX}{version}.{}", mine().1.extension().unwrap())
    }

    fn found(version: &str) -> Vec<News> {
        vec![News::Available(version.into()), News::Downloaded(version.into())]
    }

    #[test]
    fn a_newer_version_is_fetched_once_and_older_ones_are_cleared_away() {
        let s = Server::start(project);
        let mut b = bench(&s, "6.0.0");
        let dir = b.dir.join(FOLDER);
        std::fs::create_dir_all(&dir).unwrap();
        for old in [named("5.9.0"), named("6.0.5") + ".part", "notes.txt".into(), "other.exe".into()] {
            std::fs::write(dir.join(old), b"x").unwrap();
        }
        assert_eq!(b.check(), found("6.1.0"));
        assert_eq!(b.files(), [named("6.1.0"), "notes.txt".into(), "other.exe".into()]);
        let ready = b.up.ready().unwrap();
        assert_eq!(std::fs::read(&ready.path).unwrap(), bytes(120_000));
        // the next round finds it there, and it has waited since the first
        assert_eq!(b.check(), found("6.1.0"));
        assert_eq!(b.up.ready().unwrap(), ready);
        assert_eq!(s.hits(mine().0), 1);
        // so does the next start
        let (again, setup) = (b.up.clone(), &b.up.0.setup);
        assert!(again.pending_for().is_some() && setup.dir == dir);
        b.up.0.state().ready = None;
        assert_eq!(b.check(), found("6.1.0"));
        assert_eq!(s.hits(mine().0), 1);
        // a file changed since is fetched again
        std::fs::write(&ready.path, b"changed").unwrap();
        assert_eq!(b.check(), found("6.1.0"));
        assert_eq!(s.hits(mine().0), 2);
    }

    #[test]
    fn the_same_version_and_an_older_one_are_nothing() {
        let s = Server::start(project);
        for running in ["6.1.0", "6.1.1", "6.2.0-beta.1", "7.0.0"] {
            assert_eq!(bench(&s, running).check(), [], "{running}");
        }
        // a prerelease of what is out is older than it
        assert_eq!(bench(&s, "6.1.0-beta.4").check(), found("6.1.0"));
        assert!(matches!(&bench(&s, "dev").check()[..], [News::Failed(_)]));
    }

    #[test]
    fn each_channel_gets_its_own_version_and_a_change_of_mind_is_followed() {
        let s = Server::start(project);
        let mut b = bench(&s, "6.0.0");
        b.aim("beta");
        assert_eq!(b.check(), found("6.2.0-beta.1"));
        assert_eq!(b.files(), [named("6.2.0-beta.1")]);
        b.aim("latest");
        assert_eq!(b.check(), found("6.1.0"));
        assert_eq!(b.files(), [named("6.1.0")]);
    }

    #[test]
    fn a_portable_or_a_mac_copy_is_only_told() {
        let s = Server::start(project);
        let mut b = bench(&s, "6.0.0");
        b.up.set_auto_download(false);
        assert_eq!(b.check(), [News::Available("6.1.0".into())]);
        assert!(b.up.ready().is_none());
        assert_eq!(s.hits(mine().0), 0);
    }

    #[test]
    fn a_wrong_sum_or_name_is_a_failure_and_leaves_nothing() {
        for bad_name in [false, true] {
            let s = Server::start(move |path, at| match path.rsplit('/').next().unwrap_or("") {
                "latest" => Reply::new(200, "{\"tag_name\":\"v6.1.0\"}"),
                n if n.ends_with(".yml") => {
                    let name = if bad_name { "../../Startup/x.exe" } else { mine().0 };
                    Reply::new(200, feed("6.1.0", name, &bytes(9_000)))
                }
                _ => Reply::file(&vec![1; 9_000], at),
            });
            let mut b = bench(&s, "6.0.0");
            let news = b.check();
            assert!(matches!(news.last(), Some(News::Failed(_))), "{news:?}");
            assert_eq!(news.len(), if bad_name { 1 } else { 2 });
            assert!(b.up.ready().is_none() && b.files().is_empty());
        }
    }

    #[test]
    fn two_checks_at_once_fetch_once() {
        let s = Server::start(|path, at| {
            std::thread::sleep(Duration::from_millis(50));
            project(path, at)
        });
        let mut b = bench(&s, "6.0.0");
        b.up.check();
        wait(|| s.hits("/latest") == 1);
        b.up.check();
        b.up.check();
        assert_eq!(b.settle(), found("6.1.0"));
        assert_eq!((s.hits("/latest"), s.hits(mine().0)), (1, 1));
    }

    /// A server that sends half of the stable build and goes silent; the beta comes whole.
    fn stuck(path: &str, at: u64) -> Reply {
        let r = project(path, at);
        if path.ends_with(mine().0) && path.contains("v6.1.0") {
            return Reply { cut: Some(60_000), silent: true, ..r };
        }
        r
    }

    #[test]
    fn another_channel_stops_the_download_under_way() {
        let s = Server::start(stuck);
        let mut b = bench(&s, "6.0.0");
        b.up.check();
        wait(|| s.hits(mine().0) == 1);
        b.aim("beta");
        let news = b.check();
        assert_eq!(news[news.len() - 2..], found("6.2.0-beta.1"));
        assert!(!news.iter().any(|n| matches!(n, News::Failed(_))), "{news:?}");
    }

    #[test]
    fn closing_ends_a_stuck_download_in_a_moment_and_starts_no_other() {
        let s = Server::start(stuck);
        let mut b = bench(&s, "6.0.0");
        b.up.check();
        let part = b.dir.join(FOLDER).join(named("6.1.0") + ".part");
        wait(|| std::fs::metadata(&part).is_ok_and(|m| m.len() == 60_000));
        let began = Instant::now();
        b.up.close();
        assert_eq!(b.settle(), [News::Available("6.1.0".into())]);
        assert!(began.elapsed() < Duration::from_secs(2));
        assert_eq!(b.check(), []);
        assert!(part.exists(), "the next start goes on from it");
    }

    #[test]
    fn only_the_two_feeds_of_this_app_are_taken() {
        let s = Server::start(project);
        let mut up = bench(&s, "6.0.0").up.clone();
        assert!(up.set_feed(Feed::Github { owner: OWNER, repo: REPO }).is_ok());
        assert!(up.set_feed(Feed::Generic { url: MIRROR }).is_ok());
        assert!(up.set_feed(Feed::Github { owner: "somebody", repo: REPO }).is_err());
        assert!(up.set_feed(Feed::Generic { url: "https://evil.example/updates/" }).is_err());
    }

    #[test]
    fn a_file_changed_before_the_install_is_refused_and_forgotten() {
        let s = Server::start(project);
        let mut b = bench(&s, "6.0.0");
        assert_eq!(b.up.install(When::Button), Err(InstallError::Nothing));
        b.check();
        let ready = b.up.ready().unwrap();
        std::fs::write(&ready.path, bytes(119_999)).unwrap();
        assert_eq!(b.up.install(When::Button), Err(InstallError::Damaged));
        assert!(b.up.ready().is_none() && !ready.path.exists());
        assert_eq!(b.check(), found("6.1.0"));
        // while one install runs there is no second, and none is due at quit
        b.up.0.state().installing = true;
        assert_eq!(b.up.install(When::Quit), Err(InstallError::Already));
        assert_eq!(b.up.pending_for(), None);
    }

    /// The whole way through the owner's driver: its lock is held across `check` and taken again by
    /// every event, and GitHub's failure asks for the mirror from inside one.
    #[test]
    #[cfg(not(target_os = "macos"))]
    fn github_down_the_driver_goes_to_the_mirror_without_a_deadlock() {
        use crate::owner::{Options, Shell};
        use serde_json::{json, Value};

        #[derive(Default)]
        struct Told(Mutex<Vec<Value>>);
        impl Shell for Told {
            fn event(&self, channel: &str, args: Vec<Value>) {
                if channel == "update" {
                    self.0.lock().unwrap().extend(args);
                }
            }
            fn request(&self, _: &str, _: Vec<Value>) -> Result<Value, String> {
                Ok(Value::Null)
            }
        }

        let s = Server::start(|path, at| match path.starts_with("/gh") {
            true => Reply::new(503, "down"),
            false => project(path, at),
        });
        let ud = temp("update-owner");
        std::fs::write(ud.join("settings.json"), r#"{"uiLang":"en"}"#).unwrap();
        let told = Arc::new(Told::default());
        let o = Owner::start(
            Options {
                user_data: ud.clone(),
                app_version: "6.0.0".into(),
                app_root: ud.clone(),
                downloads: ud.clone(),
                uninstall: false,
                system_languages: None,
                find_game: Box::new(|| None),
                dota_running: Box::new(|| false),
                now: crate::net_fetch::now_ms,
            },
            told.clone(),
        );
        let up = UpdateFetcher::build(owner_setup(&o, mine().1, |_, _| {}), Places::on(&s.url), quick());
        owner_update::start(&o, Box::new(up.clone()));
        wait(|| up.ready().is_some() && !up.busy());
        let news = [
            json!({ "type": "available", "version": "6.1.0" }),
            json!({ "type": "downloaded", "version": "6.1.0" }),
        ];
        assert_eq!(*told.0.lock().unwrap(), news);
        assert_eq!((s.hits("/gh/releases/latest"), s.hits(mine().0)), (1, 1));
        let why = owner_update::report(&o).unwrap()["lastError"].as_str().unwrap().to_string();
        assert!(why.contains("503"), "{why}");
        // many hands at once: each call and each event wants the driver's lock
        std::thread::scope(|t| {
            for _ in 0..4 {
                t.spawn(|| {
                    for _ in 0..10 {
                        owner_update::with(&o, |u| u.recheck());
                    }
                });
            }
        });
        wait(|| !up.busy());
        assert_eq!(s.hits(mine().0), 1);
        up.close();
        drop(o);
        let _ = std::fs::remove_dir_all(&ud);
    }
}
