//! A new version of the app, in the window (renderer/shell/updates.ts) and out of it. mm-core finds
//! and fetches it (update_fetch.rs) and puts it in place (update_install.rs); here it is told of,
//! installed at a press, and, where that asks nobody anything, installed without one: while the app
//! waits in the tray, or as the person quits (mm_core::updater::when_to_install).
//!
//! Only the window's ordinary run starts this, and only a copy that knows how it is updated: not a
//! checkout's build, not a jailed run.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use futures::channel::mpsc::UnboundedSender;
use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight};
use mm_core::owner::Owner;
use mm_core::update_fetch::UpdateFetcher;
use mm_core::update_install::{this_copy, Cmd, InstallError, Way, When};
use mm_core::updater::{when_to_install, How, InstallFacts, IDLE_LOOK};
use mm_core::owner_update;
use serde_json::{json, Value};

use crate::backend::Event;
use crate::chrome::ToastKind;
use crate::pages::widgets::{btn, Btn, Size, framed_bar};
use crate::theme::*;
use crate::{motion, tray, Shell, L};

/// An install the person asked for failed: `{ message, gone }`.
pub const FAILED: &str = "update:failed";
const MAC_PAGE: &str = "https://github.com/dota2modmanager/dota2-mod-manager/releases/tag/mac-v";

struct Running {
    owner: Arc<Owner>,
    up: UpdateFetcher,
    way: Way,
}

static RUNNING: OnceLock<Running> = OnceLock::new();
/// This quit is not the person's.
static NOT_ON_QUIT: AtomicBool = AtomicBool::new(false);
/// The new version, to be started as the last thing this process does.
static NEXT: Mutex<Option<Cmd>> = Mutex::new(None);

/// Starts looking for new versions.
pub fn start(owner: &Arc<Owner>, events: UnboundedSender<Event>) {
    let way = this_copy();
    if let Way::Never(why) = &way {
        log::info!("no updates for this copy: {why}");
        return;
    }
    // nothing shows how much of it has come, as in the web window
    let up = UpdateFetcher::for_owner(owner, way.clone(), |_, _| {});
    let waits = way.silent(false);
    if RUNNING.set(Running { owner: owner.clone(), up: up.clone(), way }).is_err() {
        return;
    }
    owner_update::start(owner, Box::new(up));
    if waits {
        spawn("update-idle", move || idle(events));
    }
}

fn spawn(name: &str, f: impl FnOnce() + Send + 'static) {
    if let Err(e) = std::thread::Builder::new().name(name.into()).spawn(f) {
        log::warn!("no thread for {name}: {e}");
    }
}

fn quit(events: &UnboundedSender<Event>) {
    let _ = events.unbounded_send(Event { channel: "app.quit".into(), args: vec![] });
}

fn next(cmd: Option<Cmd>) {
    *NEXT.lock().unwrap_or_else(|e| e.into_inner()) = cmd;
}

fn idle(events: UnboundedSender<Event>) {
    loop {
        std::thread::sleep(IDLE_LOOK);
        let Some(r) = RUNNING.get() else { return };
        let Some(how) = decide(r, false) else { continue };
        match alone(r, how) {
            Ok(()) => return quit(&events),
            // fetched again at the next look
            Err(InstallError::Damaged) => {}
            // it would fail every two minutes; the quit tries once more, and the window has its button
            Err(_) => return,
        }
    }
}

fn decide(r: &Running, quitting: bool) -> Option<How> {
    // the game's processes are listed only for a version that waits
    let pending_for = Some(r.up.pending_for()?);
    when_to_install(&facts(
        &r.way,
        Seen {
            pending_for,
            visible: tray::on_screen(),
            busy: r.owner.busy(),
            game_open: !quitting && mm_core::game_watch::dota_is_running(),
        },
        quitting,
    ))
}

/// What there is to see of the app at the moment.
struct Seen {
    pending_for: Option<Duration>,
    visible: bool,
    busy: bool,
    game_open: bool,
}

fn facts(way: &Way, seen: Seen, quitting: bool) -> InstallFacts {
    InstallFacts {
        pending_for: seen.pending_for,
        visible: seen.visible,
        busy: seen.busy,
        game_open: seen.game_open,
        portable: *way == Way::Portable,
        macos: cfg!(target_os = "macos"),
        silent_install: way.silent(quitting),
        quitting,
    }
}

/// Without the person. A failure is only for the log: nobody asked for anything.
fn alone(r: &Running, how: How) -> Result<(), InstallError> {
    owner_update::installing_alone(&r.owner, how);
    match r.up.install(how.into()) {
        Ok(cmd) => {
            next(cmd);
            Ok(())
        }
        Err(e) => {
            r.owner.diag(&format!("the unattended update did not install: {e}"));
            Err(e)
        }
    }
}

/// `app.updateInstall`, the window's button: answered at once, because a package manager may wait
/// for a password for a minute. The program quits after it, or the window hears why not.
pub fn press(events: UnboundedSender<Event>) -> Result<Value, String> {
    spawn("update-install", move || {
        let done = RUNNING.get().map_or(Err(InstallError::Nothing), |r| r.up.install(When::Button));
        match done {
            Ok(cmd) => {
                next(cmd);
                quit(&events);
            }
            Err(e) => {
                let gone = e == InstallError::Damaged;
                if let Some(r) = RUNNING.get() {
                    r.owner.diag(&format!("the update did not install: {e}"));
                    // the damaged file is deleted, and the next look is hours away
                    if gone {
                        owner_update::with(&r.owner, |u| u.round());
                    }
                }
                let args = vec![json!({ "message": words(&e), "gone": gone })];
                let _ = events.unbounded_send(Event { channel: FAILED.into(), args });
            }
        }
    });
    Ok(Value::Null)
}

/// Why an update did not install, for the person who pressed the button.
fn words(e: &InstallError) -> String {
    match e {
        InstallError::Nothing => L!("Обновление ещё не скачано"),
        InstallError::Already => L!("Обновление уже устанавливается"),
        InstallError::Damaged => L!("Скачанное обновление повреждено. Приложение скачает его ещё раз"),
        InstallError::ReadOnly(dir) => L!("В папку {0} нельзя записать обновление. Перенеси программу в свою папку и попробуй снова", dir.display()),
        InstallError::NotAllowed => L!("Система не дала прав на установку обновления. Нажми кнопку ещё раз и введи пароль"),
        InstallError::NoPackageManager => L!("Не нашлось программы, которая ставит пакеты. Скачай новую версию со страницы релиза и установи её сам"),
        InstallError::Failed(why) => L!("Обновление не установилось: {0}", why),
    }
}

/// The uninstaller asked this copy to go: nothing is to be installed after it.
pub fn not_on_quit() {
    NOT_ON_QUIT.store(true, Ordering::Relaxed);
}

/// The program is quitting: a fetch under way ends, and goes on at the next start.
pub fn close() {
    if let Some(r) = RUNNING.get() {
        r.up.close();
    }
}

/// The last window is gone and nothing is on screen: a fetched version goes in now. A quit that
/// follows the button finds none waiting. A session ending does not come here (GPUI ends the
/// process itself), and no installer is started under a shutdown.
pub fn at_quit() {
    close();
    let Some(r) = RUNNING.get().filter(|_| !NOT_ON_QUIT.load(Ordering::Relaxed)) else { return };
    if let Some(how) = decide(r, true) {
        let _ = alone(r, how);
    }
}

/// The new version, once this copy has let go of the data folder. On Windows there is nothing to
/// start here: the installer waits for this process to end and starts the program itself.
pub fn start_again() {
    let cmd = NEXT.lock().unwrap_or_else(|e| e.into_inner()).take();
    if let Some(Err(e)) = cmd.map(|c| c.start()) {
        log::warn!("the new version did not start: {e}");
    }
}

/// The bar along the bottom of the window.
#[derive(Clone, Debug, PartialEq)]
enum Bar {
    /// a portable copy: the new build can be put beside it
    Portable(String),
    /// and it was: its name and where it lies
    Beside { name: String, path: String },
    /// a Mac: the release page
    Page(String),
    /// fetched, and waiting for the button
    Ready(String),
}

#[derive(Debug, PartialEq)]
enum Said {
    Toast(String),
    Bar(Bar),
}

/// What an `update` event shows.
fn said(news: &Value) -> Option<Said> {
    let version = news["version"].as_str()?.to_string();
    Some(match news["type"].as_str()? {
        "available" => Said::Toast(L!("Найдено обновление v{0} — скачиваю в фоне…", version)),
        "portable" => Said::Bar(Bar::Portable(version)),
        "download" => Said::Bar(Bar::Page(version)),
        "downloaded" => Said::Bar(Bar::Ready(version)),
        _ => return None,
    })
}

#[derive(Default)]
pub struct Ui {
    bar: Option<Bar>,
    /// its button was pressed and has not answered yet
    pressed: bool,
    /// an update is downloading in the background (`type: "available"` before `"downloaded"`)
    downloading: Option<String>,
    /// the user pressed Update in the `minSupported` lock while the download was still running
    install_when_ready: bool,
}

/// The bar's look: its icon, the words before the bold ones, those, the words after, the button and
/// the way out.
fn look(bar: &Bar) -> (&'static str, String, String, String, String, String) {
    let later = || L!("Позже");
    let v = |version: &str| format!("v{version}");
    match bar {
        Bar::Portable(version) => {
            ("system_update_alt", L!("Вышла версия "), v(version), String::new(), L!("Скачать рядом"), later())
        }
        Bar::Beside { name, .. } => (
            "check_circle",
            L!("Новая версия лежит рядом: "),
            name.clone(),
            L!(". Закрой это окно и запусти её."),
            L!("Показать файл"),
            L!("Понятно"),
        ),
        Bar::Page(version) => (
            "system_update_alt",
            L!("Вышла версия v{0}", version) + &L!(". Скачай её со страницы релиза: эта сборка не обновляет себя сама."),
            String::new(),
            String::new(),
            L!("Скачать"),
            later(),
        ),
        Bar::Ready(version) => (
            "system_update_alt",
            L!("Обновление "),
            v(version),
            L!(" готово к установке"),
            L!("Перезапустить и обновить"),
            later(),
        ),
    }
}

impl Shell {
    pub fn update_said(&mut self, news: &Value, cx: &mut Context<Self>) {
        match said(news) {
            Some(Said::Toast(text)) => {
                self.update.downloading = news["version"].as_str().map(String::from);
                if self.switches.required.is_none() {
                    self.toast_for(text, ToastKind::Ok, 6000, cx);
                }
                cx.notify();
            }
            Some(Said::Bar(bar)) => {
                let auto = matches!(bar, Bar::Ready(_)) && self.update.install_when_ready;
                self.show_update(Some(bar), cx);
                if auto {
                    self.update_pressed(cx);
                }
            }
            None => log::debug!("update: {news}"),
        }
    }

    pub fn update_failed(&mut self, why: &Value, cx: &mut Context<Self>) {
        self.update.pressed = false;
        self.update.downloading = None;
        self.update.install_when_ready = false;
        if why["gone"] == true {
            self.update.bar = None;
        }
        self.toast(why["message"].as_str().unwrap_or("").to_string(), ToastKind::Error, cx);
    }

    fn show_update(&mut self, bar: Option<Bar>, cx: &mut Context<Self>) {
        self.update = Ui { bar, pressed: false, downloading: None, install_when_ready: false };
        self.motion.update = Some(Instant::now());
        cx.notify();
    }

    /// Button label and busy state for the `minSupported` lock modal (switches.rs).
    pub fn required_update_button(&self) -> (String, bool) {
        if self.update.pressed {
            return (L!("Обновляю…"), true);
        }
        if self.update.install_when_ready {
            return (L!("Скачиваю обновление…"), true);
        }
        match &self.update.bar {
            Some(Bar::Ready(_)) => (L!("Перезапустить и обновить"), false),
            Some(Bar::Portable(_)) => (L!("Скачать рядом"), false),
            Some(Bar::Beside { .. }) => (L!("Показать файл"), false),
            Some(Bar::Page(_)) => (L!("Открыть страницу релиза"), false),
            None if self.update.downloading.is_some() => (L!("Обновить"), false),
            None => (L!("Открыть страницу релиза"), false),
        }
    }

    /// Starts the normal update from the `minSupported` lock modal, or opens the release page on
    /// macOS and wherever the app cannot update itself.
    pub fn required_update_pressed(&mut self, cx: &mut Context<Self>) {
        if self.update.bar.is_some() {
            self.update_pressed(cx);
            return;
        }
        if self.update.downloading.is_some() {
            self.update.install_when_ready = true;
            cx.notify();
            return;
        }
        if let Some(req) = self.switches.required.as_ref() {
            let url = crate::switches::release_page_url(req, cfg!(target_os = "macos"));
            self.open_external(&url, cx);
        }
    }

    /// The bar is up: another one stands over it (crash_hunt.rs).
    pub fn update_shown(&self) -> bool {
        self.update.bar.is_some()
    }

    fn update_pressed(&mut self, cx: &mut Context<Self>) {
        let Some(bar) = self.update.bar.clone() else { return };
        match bar {
            Bar::Portable(_) => {
                self.update.pressed = true;
                self.call("update:fetchPortable", vec![], cx, |this, r, cx| match r {
                    Ok(v) => {
                        let text = |k: &str| v[k].as_str().unwrap_or("").to_string();
                        this.show_update(Some(Bar::Beside { name: text("name"), path: text("path") }), cx);
                    }
                    Err(e) => {
                        this.update.pressed = false;
                        // the download's own progress has mostly said it already (main.rs on_event)
                        if !this.toasts.iter().any(|t| t.text.as_ref() == e) {
                            this.toast(e, ToastKind::Error, cx);
                        }
                    }
                });
            }
            Bar::Beside { path, .. } => self.call("update:revealPortable", vec![json!(path)], cx, |this, r, cx| {
                if let Err(e) = r {
                    this.toast(e, ToastKind::Error, cx);
                }
            }),
            Bar::Page(version) => self.open_external(&format!("{MAC_PAGE}{version}"), cx),
            Bar::Ready(_) => {
                self.update.pressed = true;
                self.call("update:install", vec![], cx, |_, _, _| {});
            }
        }
        cx.notify();
    }

    /// feedback.css `.update-bar`
    pub fn update_layer(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        // the minimum-version lock modal already carries the update button
        if self.switches.required.is_some() {
            return None;
        }
        let (ic, before, bold, after, yes, no) = look(self.update.bar.as_ref()?);
        let shown = self.motion.update.map_or(1., |at| motion::ease_out(motion::part(at, motion::FADE)));
        let pressed = self.update.pressed;
        let words = div()
            .text_size(px(TEXT_BASE))
            .flex()
            .whitespace_nowrap()
            .child(before)
            .child(div().font_weight(FontWeight::BOLD).child(bold))
            .child(after);
        let buttons = vec![
            btn("updateYes", Btn::Primary, Size::Sm, None, yes)
                        .when(pressed, |d| d.opacity(0.5).cursor_default())
                        .when(!pressed, |d| d.on_click(cx.listener(|this, _, _, cx| this.update_pressed(cx))))
            .into_any_element(),
            btn("updateNo", Btn::Ghost, Size::Sm, None, no).on_click(cx.listener(|this, _, _, cx| {
                    this.update.bar = None;
                    cx.notify();
                }))
            .into_any_element(),
        ];
        Some(
            framed_bar(ic, primary(), words, buttons)
                .id("updateBar")
                .absolute()
                .right(px(18. - 40. * (1. - shown)))
                .bottom(px(60.))
                .opacity(shown)
                .occlude()
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_piece_of_news_has_its_own_look() {
        let of = |kind: &str| said(&json!({ "type": kind, "version": "6.1.0" }));
        assert!(matches!(of("available"), Some(Said::Toast(t)) if t.contains("6.1.0")));
        assert_eq!(of("portable"), Some(Said::Bar(Bar::Portable("6.1.0".into()))));
        assert_eq!(of("download"), Some(Said::Bar(Bar::Page("6.1.0".into()))));
        assert_eq!(of("downloaded"), Some(Said::Bar(Bar::Ready("6.1.0".into()))));
        assert_eq!(of("something else"), None);
        assert_eq!(said(&json!({ "type": "downloaded" })), None);
    }

    #[cfg(not(target_os = "macos"))]
    fn seen(minutes: u64) -> Seen {
        Seen { pending_for: Some(Duration::from_secs(minutes * 60)), visible: false, busy: false, game_open: false }
    }

    #[test]
    #[cfg(not(target_os = "macos"))]
    fn a_quit_installs_what_asks_for_nothing_and_leaves_the_app_closed() {
        let at = |way: &Way, s: Seen| when_to_install(&facts(way, s, true));
        let image = Way::AppImage("/home/u/a.AppImage".into());
        for way in [&Way::Nsis, &image] {
            assert_eq!(at(way, Seen { visible: true, ..seen(0) }), Some(How::NoRestart), "{way:?}");
            assert_eq!(at(way, Seen { busy: true, ..seen(0) }), None, "{way:?}");
            assert_eq!(at(way, Seen { pending_for: None, ..seen(0) }), None, "{way:?}");
        }
        for way in [Way::Deb("/x".into()), Way::Portable, Way::Manual] {
            assert_eq!(at(&way, seen(60)), None, "{way:?}");
        }
    }

    #[test]
    #[cfg(not(target_os = "macos"))]
    fn in_the_tray_only_the_windows_installer_goes_ahead_and_only_unseen() {
        let at = |way: &Way, s: Seen| when_to_install(&facts(way, s, false));
        assert_eq!(at(&Way::Nsis, seen(11)), Some(How::RestartHidden));
        assert_eq!(at(&Way::Nsis, seen(5)), None);
        assert_eq!(at(&Way::Nsis, Seen { visible: true, ..seen(11) }), None);
        assert_eq!(at(&Way::Nsis, Seen { game_open: true, ..seen(11) }), None);
        assert_eq!(at(&Way::AppImage("/a".into()), seen(11)), None);
    }

    #[test]
    fn a_failed_install_is_told_in_both_languages() {
        let all = [
            InstallError::Nothing,
            InstallError::Already,
            InstallError::Damaged,
            InstallError::ReadOnly("/opt/d2mm".into()),
            InstallError::NotAllowed,
            InstallError::NoPackageManager,
            InstallError::Failed("code 100".into()),
        ];
        // whatever language another test left the window in
        assert!(all.iter().all(|e| !words(e).is_empty()));
        assert!(words(&all[3]).contains("/opt/d2mm") && words(&all[6]).contains("code 100"));
        for ru in [
            "Обновление ещё не скачано",
            "Обновление уже устанавливается",
            "Скачанное обновление повреждено. Приложение скачает его ещё раз",
            "В папку {0} нельзя записать обновление. Перенеси программу в свою папку и попробуй снова",
            "Система не дала прав на установку обновления. Нажми кнопку ещё раз и введи пароль",
            "Не нашлось программы, которая ставит пакеты. Скачай новую версию со страницы релиза и установи её сам",
            "Обновление не установилось: {0}",
        ] {
            assert!(crate::i18n::table_has("en", ru) && crate::i18n::table_has("zh", ru), "{ru}");
        }
    }

    #[test]
    fn a_copy_that_does_not_update_quits_with_nothing_to_do() {
        at_quit();
        start_again();
        assert!(RUNNING.get().is_none());
    }
}
