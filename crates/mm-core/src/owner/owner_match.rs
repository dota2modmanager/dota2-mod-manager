//! Match mode: the item builder's looks left out of the game while it is on, so every other player
//! keeps the cosmetics they chose (schema/match_hold.rs). The switch and what Dota reports are in
//! the status bar (renderer/shell/MatchPill.tsx).
//!
//! Switched on, no hero's looks go into the game. Dota reports the player's match to a listener
//! here (game/gsi.rs), so the status bar can name the hero picked in the draft. Dota reads its paks
//! only when it starts, so that hero's own looks need a restart: Restart & play closes Dota, builds
//! that hero's looks and starts Dota again, and the player reconnects. It runs only when the
//! player presses it. When Dota closes any other way, the looks go back to none.
//!
//! Dota holds its paks open while it runs, and a pak written under it is worse than a wrong look,
//! so a rebuild never happens then. With Dota closed a change builds at once; with it open the change
//! is kept and the build waits for Dota to close (`on_running`), or for the next Play or start of
//! the app, which build whatever is pending the way they always have (`schemaPending`).
//!
//! Every change Dota reports goes to the app's log as Dota said it (the match id aside, gsi.rs
//! log_line).

use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Weak};
use std::thread::JoinHandle;
use std::time::Duration;

use serde_json::{json, Map, Value};

use crate::gsi::Report;
use crate::i18n::t;
use crate::owner::{arg, Owner, R};

pub const CHANNELS: &[&str] = &["match:state", "match:setEnabled", "match:restart"];

pub fn handle(o: &Owner, channel: &str, args: &[Value]) -> Option<R> {
    CHANNELS.contains(&channel).then(|| {
        Ok(match channel {
            "match:setEnabled" => set_enabled(o, crate::js::truthy(&arg(args, 0))),
            "match:restart" => restart(o, crate::js::truthy(&arg(args, 0))),
            // with `true`, Steam's launch options are read again: the dialog opening, the window
            // coming back to the front
            _ => state(o, crate::js::truthy(&arg(args, 0))),
        })
    })
}

/// How long Dota gets to close when asked, before the pill offers to end it.
const CLOSE_MS: u64 = if cfg!(test) { 300 } else { 5000 };
/// How long Dota gets to show up after the app started it, or after the player finished Restart &
/// play by hand, before the hero's looks are let go. The game watch sees the process as soon as it
/// exists, long before the window, so this is a wait for the start and not for the menu. A minute,
/// so a slow machine, or a Steam that has to wake up first, is not given up on.
const REVERT_MS: u64 = 60_000;
/// After Dota is gone, before it is started again: Steam can still count a game it just saw end
/// as running for a moment, and drop the start.
const SETTLE_MS: u64 = if cfg!(test) { 20 } else { 1500 };
/// A Dota that has run this long without a report is called silent: the launch option is missing,
/// or Dota was started before the file was there. Dota takes a while to reach its menu and send its
/// first report: 64 and 94 seconds after Play on the machine this was built on, so a minute called
/// a Dota that was only loading silent.
const SILENT_MS: f64 = 180_000.0;
/// A restart that has not got Dota back into its match after this long is no longer counted: the
/// player did not come back, or there was no match to come back to.
const CYCLE_MAX_MS: f64 = 10.0 * 60.0 * 1000.0;
/// How often the listener looks for a post, and so how long stopping it can take.
const LOOK_MS: u64 = 100;

/// Restart & play from the player's confirmation to Dota being back in its match: the whole cycle of
/// a restart, as the dialog counts it. Joining the match again is the player's click; the cycle ends
/// when Dota reports the match, and is only timed, never waited on.
#[derive(Debug, Clone, Copy)]
struct Cycle {
    at: f64,
    /// a match was reported when the restart began, so the cycle ends when Dota reports one again;
    /// without one it ends when the new Dota is seen
    rejoin: bool,
    /// Dota has been started (the sequence's last step)
    launched: bool,
}

/// How the last cycle ended.
#[derive(Debug, Clone, Copy)]
enum Ended {
    /// back in the match (or, with no match to return to, Dota seen), after this many ms
    Done(f64),
    /// Dota never showed up
    NoStart,
    /// switched off, given up, closed again or not back within `CYCLE_MAX_MS`
    Unfinished,
}

/// What the owner keeps between Dota's posts.
#[derive(Debug, Default)]
pub struct MatchWatch {
    /// set to stop the listener's thread; None while none runs
    stop: Option<Arc<AtomicBool>>,
    thread: Option<JoinHandle<()>>,
    /// a listener is being opened: a second switch meanwhile must not open another
    opening: bool,
    /// the port the listener got, which the file names
    port: Option<u16>,
    /// why detection is not set up: the listener could not open, or the file could not be written
    error: Option<String>,
    /// the file changed while Dota was open: Dota reads it at its next start
    restart: bool,
    /// the last report, while Dota is open
    last: Option<Report>,
    /// where Restart & play is: closing, force (Dota did not close), building, starting
    step: Option<&'static str>,
    /// a build that waits for Dota to close: the pak is open in the game until then
    owed: bool,
    /// Restart & play asked Dota to close and the game watch has not told of it yet: that close is
    /// the app's own, whenever the watch sees it, and is not the match ending
    own_close: bool,
    /// when Dota was first seen running (ms), for calling it silent
    dota_since: Option<f64>,
    /// when the pill offers Force close (ms), while the app waits for Dota to close
    close_until: Option<f64>,
    /// the restart under way, from the confirmation to the match joined again
    cycle: Option<Cycle>,
    /// how the one before it ended, for the dialog to show when nothing is being counted
    last_cycle: Option<Ended>,
    /// when the hero's looks are let go if Dota has not started (ms); the thread that does it only
    /// acts while `revert_gen` still is the number it was started with
    revert_at: Option<f64>,
    revert_gen: u64,
    /// whether Steam starts Dota with -gamestateintegration, as last read (None: not known)
    flag: Option<bool>,
    /// what stands in for closing Dota in a test: no test ever closes a real game
    #[cfg(test)]
    closer: Option<tests::Closer>,
    /// a test's own wait for Dota to show up, in place of `REVERT_MS`
    #[cfg(test)]
    revert_ms: Option<u64>,
}

/// A post taken in: true when it says something the last one did not. A post at all means Dota
/// read the file, so a restart is no longer owed.
fn take(w: &mut MatchWatch, r: Report) -> bool {
    w.restart = false;
    let changed = w.last.as_ref().is_none_or(|l| !l.same_as(&r));
    w.last = Some(r);
    changed
}

/// Dota closed: what it said of the match is over, and the file is read at the next start anyway.
fn closed(w: &mut MatchWatch) -> bool {
    let changed = w.last.is_some() || w.restart;
    w.last = None;
    w.restart = false;
    changed
}

/// The builder's picks that dress this hero and are on.
fn looks_of(records: &[Value], hero: &str) -> usize {
    records
        .iter()
        .filter(|r| {
            crate::schema_build::is_item_pick(r)
                && r.get("enabled") != Some(&Value::Bool(false))
                && crate::match_hold::slot_heroes(r.get("slot").and_then(Value::as_str).unwrap_or("")).contains(&hero)
        })
        .count()
}

/// What the pill needs of the app's state besides the watch.
struct Seen {
    on: bool,
    /// the player has turned it on before: the dialog that explains it opens only until then
    seen: bool,
    /// the hero whose looks the build takes (settings matchHero)
    applied: Option<String>,
    /// the reported hero's looks that are on
    looks: usize,
    /// Dota is running
    running: bool,
}

/// What the pill and the dialog draw from.
fn state_of(w: &MatchWatch, s: &Seen, now: f64) -> Value {
    let last = w.last.as_ref();
    let hero_id = last.and_then(Report::short_hero);
    json!({
        "on": s.on,
        "pending": w.owed,
        "seen": s.seen,
        "listening": s.on && w.stop.is_some() && w.error.is_none(),
        "error": w.error,
        "flag": w.flag,
        "restart": w.restart,
        "heard": last.is_some(),
        "phase": last.and_then(|l| l.phase.clone()),
        "heroId": hero_id,
        "heroName": hero_id.map(crate::hero_names::display_name),
        "applied": s.applied,
        "appliedName": s.applied.as_deref().map(crate::hero_names::display_name),
        "looks": s.looks,
        "step": w.step,
        // the app's clock and the moments it is counting to (ms), for the dialog's countdowns
        "now": now,
        "closeAt": if w.step == Some("closing") { w.close_until } else { None },
        "revertAt": w.revert_at,
        "restartAt": w.cycle.map(|c| c.at),
        "lastRestart": w.last_cycle.map(|e| match e {
            Ended::Done(ms) => json!({ "result": "done", "ms": ms }),
            Ended::NoStart => json!({ "result": "noStart", "ms": 0 }),
            Ended::Unfinished => json!({ "result": "unfinished", "ms": 0 }),
        }),
        "dotaRunning": s.running,
        "silent": s.running && last.is_none() && w.dota_since.is_some_and(|since| now - since >= SILENT_MS),
    })
}

fn is_on(o: &Owner) -> bool {
    crate::match_hold::on(&o.core().settings)
}

fn applied(o: &Owner) -> Option<String> {
    o.core().settings.get("matchHero").and_then(Value::as_str).filter(|h| !h.is_empty()).map(String::from)
}

fn set_applied(o: &Owner, hero: Option<&str>) {
    let mut c = o.core();
    let _ = c.settings.set("matchHero", hero.map_or(Value::Null, |h| json!(h)));
    // with no hero there is no build of one's looks to wait for
    if hero.is_none() {
        let _ = c.settings.set("matchBuilding", json!(false));
    }
}

/// The hero's build is under way (true) or done (false), kept in the settings: an app that quits or
/// crashes in the middle of it must not, at its next start, take the hero for one whose looks are in
/// the game (`matchHero` is what the build is for, which the build reads, so it is set before it).
fn set_building(o: &Owner, on: bool) {
    let _ = o.core().settings.set("matchBuilding", json!(on));
}

/// Steam's launch options read again for whether -gamestateintegration is among them, and kept for
/// the state. Read off the lock: localconfig.vdf can run to a megabyte.
fn refresh_flag(o: &Owner) {
    let game = o.core().game();
    let g = game.as_deref();
    let options = crate::gamelang::launch_options(g);
    let flag = crate::gsi::launch_flag(options.as_deref(), crate::gamelang::steam_account_dir(g).is_some());
    o.core().match_watch.flag = flag;
}

fn state(o: &Owner, check: bool) -> Value {
    if check {
        refresh_flag(o);
        retry_set_up(o);
    }
    let (running, now) = ((o.opts.dota_running)(), (o.opts.now)());
    let mut c = o.core();
    if c.match_watch.cycle.is_some_and(|y| now - y.at > CYCLE_MAX_MS) {
        end_cycle(&mut c.match_watch, now, Ended::Unfinished);
    }
    if !running {
        c.match_watch.dota_since = None;
    } else if c.match_watch.dota_since.is_none() {
        c.match_watch.dota_since = Some(now);
    }
    let seen = c.settings.get("matchNoticeSeen").is_some_and(crate::js::truthy);
    let on = crate::match_hold::on(&c.settings);
    let looks = c.match_watch.last.as_ref().and_then(Report::short_hero).map_or(0, |h| looks_of(c.library.list(), h));
    let applied = c.settings.get("matchHero").and_then(Value::as_str).filter(|h| !h.is_empty()).map(String::from);
    state_of(&c.match_watch, &Seen { on, seen, applied, looks, running }, now)
}

/// The answer to Play and to a second Restart & play while one is under way: Dota is closed and
/// started again by the app, and a second start, or a pak written meanwhile, would collide with it.
pub fn restarting(o: &Owner) -> Option<Value> {
    o.core()
        .match_watch
        .step
        .is_some()
        .then(|| json!({ "error": t("Идёт перезапуск Dota: подожди, пока он закончится", &[]) }))
}

fn tell(o: &Owner) -> Value {
    let s = state(o, false);
    o.shell.event("match:changed", vec![s.clone()]);
    s
}

fn set_step(o: &Owner, step: Option<&'static str>) {
    o.core().match_watch.step = step;
    tell(o);
}

/// The wait for Dota to show up begun: if it has not by `REVERT_MS`, the hero's looks are let go,
/// so a Dota that never started (Steam closed, the start not confirmed) does not leave one hero's
/// looks on and every other hero's off.
fn arm_revert(o: &Owner) {
    if applied(o).is_none() || (o.opts.dota_running)() {
        return;
    }
    #[cfg(test)]
    let wait = o.core().match_watch.revert_ms.unwrap_or(REVERT_MS);
    #[cfg(not(test))]
    let wait = REVERT_MS;
    let gen = {
        let mut c = o.core();
        c.match_watch.revert_gen += 1;
        c.match_watch.revert_at = Some((o.opts.now)() + wait as f64);
        c.match_watch.revert_gen
    };
    tell(o);
    let me = o.me.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(wait));
        if let Some(o) = me.upgrade() {
            revert_due(&o, gen);
        }
    });
}

/// The wait over, or no longer wanted: a thread still sleeping finds its number outdated.
fn disarm_revert(w: &mut MatchWatch) -> bool {
    w.revert_gen += 1;
    w.revert_at.take().is_some()
}

/// The cycle over, however it ended. Whoever ends it first decides; a second call changes nothing.
fn end_cycle(w: &mut MatchWatch, now: f64, how: Ended) {
    let Some(c) = w.cycle.take() else { return };
    w.last_cycle = Some(match how {
        Ended::Done(_) => Ended::Done((now - c.at).max(0.0)),
        other => other,
    });
}

fn revert_due(o: &Owner, gen: u64) {
    {
        let mut c = o.core();
        if c.match_watch.revert_gen != gen || c.match_watch.revert_at.is_none() {
            return;
        }
        c.match_watch.revert_at = None;
    }
    // it did start, only the watch has not told yet: that close or open is its to handle
    if (o.opts.dota_running)() {
        tell(o);
        return;
    }
    o.diag("match mode: Dota did not start in time");
    end_cycle(&mut o.core().match_watch, (o.opts.now)(), Ended::NoStart);
    release(o);
    tell(o);
}

/// The hero's looks let go after a Dota that never started: nothing is on for any hero, the build as
/// match mode first leaves it. Switching match mode off and on does the same by the player's hand.
fn release(o: &Owner) {
    if let Some(hero) = applied(o) {
        o.diag(&format!("match mode: {hero}'s looks come off"));
        set_applied(o, None);
    }
    {
        let now = (o.opts.now)();
        let mut c = o.core();
        disarm_revert(&mut c.match_watch);
        end_cycle(&mut c.match_watch, now, Ended::Unfinished);
    }
    rebuild(o);
}

/// `{ ok: true, ...state }`, or `{ error }`.
fn answer(r: Result<Value, String>) -> Value {
    match r {
        Ok(v) => {
            let mut out = Map::new();
            out.insert("ok".into(), Value::Bool(true));
            if let Some(o) = v.as_object() {
                out.extend(o.clone());
            }
            Value::Object(out)
        }
        Err(e) => json!({ "error": e }),
    }
}

/// The looks built again for what match mode now holds back: at once with Dota closed, and when it
/// closes otherwise. `schemaPending` also has the next Play and the next start build it, should the
/// app close first.
fn rebuild(o: &Owner) {
    if (o.opts.dota_running)() {
        let mut c = o.core();
        c.match_watch.owed = true;
        let _ = c.settings.set("schemaPending", json!(true));
        drop(c);
        o.diag("match mode: the looks are built again once Dota closes");
    } else {
        o.core().match_watch.owed = false;
        drop(o.refresh_schema_in_background());
    }
}

/// The token the file gives Dota, made once and kept.
fn token(o: &Owner) -> String {
    let mut c = o.core();
    if let Some(t) = c.settings.get("matchModeToken").and_then(Value::as_str).filter(|t| !t.is_empty()) {
        return t.to_string();
    }
    let made = uuid::Uuid::new_v4().simple().to_string();
    let _ = c.settings.set("matchModeToken", json!(made));
    made
}

/// The file in place for the game in the settings, naming `port`; a change while Dota is open is
/// owed a restart.
fn put_file(o: &Owner, port: u16) -> Result<(), String> {
    let Some(game) = o.core().game() else {
        return Err(t("Сначала укажи путь к Dota 2 в настройках", &[]));
    };
    let token = token(o);
    match crate::gsi::write_cfg(&game, port, &token) {
        Ok(changed) => {
            if changed {
                o.diag(&format!("match mode: wrote {}", crate::gsi::cfg_path(&game).display()));
                if (o.opts.dota_running)() {
                    o.core().match_watch.restart = true;
                }
            }
            Ok(())
        }
        Err(e) => Err(t("Не удалось записать файл для Dota: {0}", &[json!(e.to_string())])),
    }
}

/// The ports to try: the one used last first. A test run asks the system for any free one, so it
/// never takes the port a running app, or a game, may have.
fn port_list(last: Option<u16>) -> Vec<u16> {
    if cfg!(test) {
        vec![0]
    } else {
        crate::gsi::ports(last)
    }
}

/// Detection set up: the listener open, then the file written with the port it got. An error is
/// kept for the pill; the looks are paused all the same.
fn set_up(o: &Owner) {
    let result = match open(o) {
        Ok(Some(port)) => put_file(o, port),
        // another switch is binding it, and sets up when it is done
        Ok(None) => return,
        Err(e) => Err(e),
    };
    // a retry that fails the same way says nothing new
    let before = o.core().match_watch.error.clone();
    if let Err(e) = &result {
        if before.as_deref() != Some(e.as_str()) {
            o.diag(&format!("match mode: {e}"));
        }
    }
    o.core().match_watch.error = result.err();
}

/// Detection that failed to set up (the ports taken, the file not writable) tried again, so a port
/// let go of, or a game path set, clears the warning without switching match mode off and on. Called
/// from the dialog's refresh, which runs only while the dialog is open.
fn retry_set_up(o: &Owner) {
    let owed = is_on(o) && o.core().match_watch.error.is_some();
    if owed {
        set_up(o);
    }
}

/// The listener, unless one runs: the port it has. None while another call is still binding it.
fn open(o: &Owner) -> Result<Option<u16>, String> {
    let last = {
        let mut c = o.core();
        if c.match_watch.stop.is_some() {
            return Ok(c.match_watch.port);
        }
        if c.match_watch.opening {
            return Ok(None);
        }
        c.match_watch.opening = true;
        c.settings.get("matchPort").and_then(Value::as_u64).and_then(|p| u16::try_from(p).ok())
    };
    let bound = crate::gsi::listen_on(&port_list(last));
    let (listener, port) = match bound {
        Ok(b) => b,
        Err(e) => {
            o.core().match_watch.opening = false;
            o.diag(&format!("match mode: no listener: {e}"));
            return Err(if e.kind() == std::io::ErrorKind::AddrInUse {
                t(
                    "Порты {0}-{1} заняты другими программами: Dota не сможет сообщить о матче",
                    &[json!(crate::gsi::PORT), json!(crate::gsi::PORT + crate::gsi::PORT_SPAN - 1)],
                )
            } else {
                e.to_string()
            });
        }
    };
    let stop = Arc::new(AtomicBool::new(false));
    let token = token(o);
    let me = o.me.clone();
    let thread = {
        let stop = stop.clone();
        std::thread::spawn(move || run(&me, &listener, &stop, &token))
    };
    {
        let mut c = o.core();
        c.match_watch.opening = false;
        c.match_watch.stop = Some(stop);
        c.match_watch.thread = Some(thread);
        c.match_watch.port = Some(port);
        let _ = c.settings.set("matchPort", json!(port));
    }
    o.diag(&format!("match mode: listening on 127.0.0.1:{port}"));
    Ok(Some(port))
}

/// The listener stopped, and the port let go of before this returns.
fn stop(o: &Owner) {
    let (flag, thread) = {
        let mut c = o.core();
        c.match_watch.port = None;
        (c.match_watch.stop.take(), c.match_watch.thread.take())
    };
    if let Some(flag) = &flag {
        flag.store(true, Ordering::SeqCst);
    }
    if let Some(thread) = thread {
        let _ = thread.join();
    }
    if flag.is_some() {
        o.diag("match mode: listener stopped");
    }
}

/// The listener's loop: each post answered, read, and told when it changes something. It ends
/// when match mode goes off or the owner is gone.
fn run(me: &Weak<Owner>, listener: &TcpListener, stop: &AtomicBool, token: &str) {
    if listener.set_nonblocking(true).is_err() {
        return;
    }
    while !stop.load(Ordering::SeqCst) {
        match listener.accept() {
            Ok((mut sock, _)) => {
                // Windows hands the accepted socket the listener's mode
                let _ = sock.set_nonblocking(false);
                let body = crate::gsi::take_post(&mut sock);
                drop(sock);
                let Some(o) = me.upgrade() else { break };
                if let Some(r) = body.and_then(|b| crate::gsi::parse(&b, token)) {
                    took(&o, r);
                }
            }
            Err(_) => {
                if me.strong_count() == 0 {
                    break;
                }
                std::thread::sleep(Duration::from_millis(LOOK_MS));
            }
        }
    }
}

fn took(o: &Owner, r: Report) {
    let line = r.log_line();
    let in_match = r.phase.is_some();
    let now = (o.opts.now)();
    let changed = {
        let mut c = o.core();
        // the restarted Dota is back in the match: the cycle is over, the player's click on
        // Reconnect and all
        if in_match && c.match_watch.cycle.is_some_and(|y| y.launched && y.rejoin) {
            end_cycle(&mut c.match_watch, now, Ended::Done(0.0));
        }
        take(&mut c.match_watch, r)
    };
    if changed {
        o.diag(&line);
        tell(o);
    }
}

fn set_enabled(o: &Owner, on: bool) -> Value {
    let step = o.core().match_watch.step;
    // a restart under way is not interrupted. One that waits on a Dota that would not close is let
    // go of by switching match mode off, which is how the player gives it up.
    if step.is_some_and(|s| s != "force" || on) {
        return answer(Ok(state(o, false)));
    }
    if step.is_some() {
        let mut c = o.core();
        c.match_watch.step = None;
        c.match_watch.own_close = false;
        end_cycle(&mut c.match_watch, (o.opts.now)(), Ended::Unfinished);
    }
    if on {
        {
            let mut c = o.core();
            let _ = c.settings.set("matchMode", json!(true));
            // the dialog that explains it has done its work once the player has turned it on
            let _ = c.settings.set("matchNoticeSeen", json!(true));
        }
        set_up(o);
        refresh_flag(o);
    } else {
        take_down(o);
    }
    o.diag(&format!("match mode: {}", if on { "on" } else { "off" }));
    rebuild(o);
    answer(Ok(tell(o)))
}

/// Everything match mode keeps outside the settings let go of: the listener, the file in the game,
/// what Dota said. The settings and the build are the caller's.
fn take_down(o: &Owner) {
    let now = (o.opts.now)();
    stop(o);
    if let Some(game) = o.core().game() {
        match crate::gsi::remove_cfg(&game) {
            Ok(true) => o.diag("match mode: removed the file for Dota"),
            Ok(false) => {}
            Err(e) => o.diag(&format!("match mode: the file for Dota stayed: {e}")),
        }
    }
    let mut c = o.core();
    let _ = c.settings.set("matchMode", json!(false));
    let _ = c.settings.set("matchHero", Value::Null);
    let _ = c.settings.set("matchBuilding", json!(false));
    c.match_watch.error = None;
    disarm_revert(&mut c.match_watch);
    end_cycle(&mut c.match_watch, now, Ended::Unfinished);
    closed(&mut c.match_watch);
}

/// "Remove everything the app put into the game" (owner_library.rs) took the file out and turned
/// match mode off in the settings: the listener goes too, and the window is told.
pub fn removed_everything(o: &Owner) {
    stop(o);
    {
        let mut c = o.core();
        c.match_watch.error = None;
        disarm_revert(&mut c.match_watch);
        end_cycle(&mut c.match_watch, (o.opts.now)(), Ended::Unfinished);
        closed(&mut c.match_watch);
        c.match_watch.owed = false;
    }
    tell(o);
}

/// Restart & play: the reported hero's looks built in place of whatever the game has, with Dota
/// closed for it and started again. With no hero reported, it is the pause of every hero's looks
/// that is built (the file is read at the start). On its own thread, the state held for no more
/// than a step; the pill follows it in `step`. With `force`, Dota is ended rather than asked.
fn restart(o: &Owner, force: bool) -> Value {
    if !is_on(o) {
        return answer(Err(t("Матч-режим выключен", &[])));
    }
    let hero = {
        let c = o.core();
        if c.match_watch.step.is_some_and(|s| s != "force") {
            drop(c);
            return answer(Ok(state(o, false)));
        }
        let reported = c.match_watch.last.as_ref().and_then(Report::short_hero).map(String::from);
        let kept = c.settings.get("matchHero").and_then(Value::as_str).filter(|h| !h.is_empty()).map(String::from);
        // pressing Force close is the same restart again: the hero it was for stays
        if c.match_watch.step.is_some() {
            reported.or(kept)
        } else {
            reported
        }
    };
    set_applied(o, hero.as_deref());
    set_building(o, hero.is_some());
    let now = (o.opts.now)();
    let forced_again = o.core().match_watch.step == Some("force");
    o.diag(&format!(
        "match mode: restart and play as {}{}",
        hero.as_deref().unwrap_or("no hero"),
        if force { ", Dota ended" } else { "" }
    ));
    {
        let mut c = o.core();
        // Force close is the same restart again and keeps its start; any other press is a new cycle
        if forced_again {
            c.match_watch.step = Some("closing");
        } else {
            end_cycle(&mut c.match_watch, now, Ended::Unfinished);
            let rejoin = c.match_watch.last.as_ref().is_some_and(|l| l.phase.is_some());
            c.match_watch.cycle = Some(Cycle { at: now, rejoin, launched: false });
            c.match_watch.step = Some("closing");
        }
        // this restart is the build the switch was waiting for
        c.match_watch.owed = false;
        disarm_revert(&mut c.match_watch);
    }
    let me = o.me.clone();
    std::thread::spawn(move || {
        if let Some(o) = me.upgrade() {
            sequence(&o, hero.as_deref(), force);
        }
    });
    answer(Ok(tell(o)))
}

#[cfg(not(test))]
fn close_dota(_o: &Owner, force: bool) -> Result<(), String> {
    crate::game_watch::close_dota(force)
}

#[cfg(test)]
fn close_dota(o: &Owner, force: bool) -> Result<(), String> {
    let closer = o.core().match_watch.closer.clone();
    closer.map_or_else(|| Err("no stand-in for closing Dota was set".into()), |c| (c.0)(force))
}

/// Wait up to `ms` for Dota to be gone.
fn closes_within(o: &Owner, ms: u64) -> bool {
    let until = std::time::Instant::now() + Duration::from_millis(ms);
    while (o.opts.dota_running)() {
        if std::time::Instant::now() >= until {
            return false;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    true
}

fn sequence(o: &Owner, hero: Option<&str>, force: bool) {
    if (o.opts.dota_running)() {
        set_step(o, Some("closing"));
        {
            let mut c = o.core();
            // a close within a minute of Play would read as a crash, and one the game watch tells of
            // after the restart is over would read as the match ending: this one is the app's own
            c.watches.crash.expected_close();
            c.match_watch.own_close = true;
        }
        if let Err(e) = close_dota(o, force) {
            o.diag(&format!("match mode: closing Dota: {e}"));
        }
        o.core().match_watch.close_until = Some((o.opts.now)() + CLOSE_MS as f64);
        tell(o);
        if !closes_within(o, CLOSE_MS) {
            o.diag("match mode: Dota did not close");
            set_step(o, Some("force"));
            return;
        }
        std::thread::sleep(Duration::from_millis(SETTLE_MS));
    }
    build_and_start(o, hero);
}

/// The build of what the restart is for, then Dota started. Both the restart that closed Dota in
/// time and the one finished after a late close end here.
fn build_and_start(o: &Owner, hero: Option<&str>) {
    set_step(o, Some("building"));
    let started = (o.opts.now)();
    let out = o.refresh_schema_in_background().recv().unwrap_or(Value::Null);
    let ms = ((o.opts.now)() - started).max(0.0).round();
    // a build that failed or was cancelled still starts the game: a missed reconnect costs an
    // abandon, a missing look costs nothing
    let error = out.get("error").and_then(Value::as_str).map(String::from);
    if let (Some(hero), Some(_)) = (applied(o), error.as_ref()) {
        // but the game does not have this hero's looks, so the pill must not say it does: the hero is
        // let go, and the build is owed for when Dota closes (or the next Play or start)
        o.diag(&format!("match mode: {hero}'s looks are not in the game, they come off"));
        set_applied(o, None);
        let mut c = o.core();
        c.match_watch.owed = true;
        let _ = c.settings.set("schemaPending", json!(true));
    }
    set_building(o, false);
    o.diag(&format!(
        "match mode: built {} in {ms} ms{}",
        hero.unwrap_or("no hero"),
        error.as_deref().map(|e| format!(", {e}")).unwrap_or_default()
    ));
    o.shell.event(
        "match:built",
        vec![json!({
            "heroId": hero,
            "heroName": hero.map(crate::hero_names::display_name),
            "ms": ms,
            "error": error,
        })],
    );
    set_step(o, Some("starting"));
    if let Some(c) = o.core().match_watch.cycle.as_mut() {
        c.launched = true;
    }
    crate::owner_app::launch(o);
    set_step(o, None);
    arm_revert(o);
}

/// Dota opened or closed, as the game watch saw it (owner_watch.rs). Every close but Restart &
/// play's own puts the build back to no hero's looks: a player quitting in the middle of a match
/// looks the same to the app as a crash, and nobody should be left in the player's looks. After a
/// crash the pill offers Restart & play again.
pub fn on_running(o: &Owner, open: bool) {
    if open {
        {
            let mut c = o.core();
            c.match_watch.dota_since = Some((o.opts.now)());
            // a close the watch never saw was over before this start
            c.match_watch.own_close = false;
            // it started: the wait for it is over
            disarm_revert(&mut c.match_watch);
            // a restart with no match to return to is over once the new Dota is there
            let now = (o.opts.now)();
            if c.match_watch.cycle.is_some_and(|y| y.launched && !y.rejoin) {
                end_cycle(&mut c.match_watch, now, Ended::Done(0.0));
            }
        }
        if is_on(o) {
            tell(o);
            // three minutes without a report from a running Dota is called silent: told when it is
            let me = o.me.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(SILENT_MS as u64 + 500));
                if let Some(o) = me.upgrade() {
                    if is_on(&o) {
                        tell(&o);
                    }
                }
            });
        }
        return;
    }
    let (step, own, owed, told) = {
        let mut c = o.core();
        let w = &mut c.match_watch;
        let step = w.step;
        let own = std::mem::take(&mut w.own_close);
        let owed = std::mem::take(&mut w.owed);
        (step, own, owed, closed(w))
    };
    // a close while the pill offered Force close: Dota took its time, or the player closed it. Either
    // way it is Restart & play that goes on
    if step == Some("force") {
        finish_late(o, told);
        return;
    }
    // Restart & play's own close: the sequence builds and starts the game itself, whether it is
    // under way or already done when the game watch tells of the close
    if own || step.is_some() {
        return;
    }
    // a Dota that started and closed again within the wait is a close like any other
    {
        let now = (o.opts.now)();
        let mut c = o.core();
        disarm_revert(&mut c.match_watch);
        end_cycle(&mut c.match_watch, now, Ended::Unfinished);
    }
    let mut build = owed;
    if is_on(o) {
        if let Some(hero) = applied(o) {
            o.diag(&format!("match mode: Dota closed, {hero}'s looks come off"));
            set_applied(o, None);
            build = true;
        }
    }
    if told {
        o.diag("match mode: Dota closed");
    }
    if build {
        drop(o.refresh_schema_in_background());
    }
    if told || build {
        tell(o);
    }
}

/// Dota closed while the pill offered Force close: it was slow to close, or the player closed it. The
/// restart goes on from there, the hero's looks built and Dota started, as if it had closed in time.
fn finish_late(o: &Owner, told: bool) {
    if told {
        o.diag("match mode: Dota closed");
    }
    o.diag("match mode: Dota closed late, the restart goes on");
    let hero = applied(o);
    set_step(o, Some("building"));
    let me = o.me.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(SETTLE_MS));
        if let Some(o) = me.upgrade() {
            build_and_start(&o, hero.as_deref());
        }
    });
}

/// At the app's start, with match mode on: the listener opened and the file put right (a new game
/// folder, a port that changed). A hero kept from a match Dota is no longer open for is let go:
/// whether that match ended cannot be known, and nobody should be left in the player's looks.
pub fn start(o: &Arc<Owner>) {
    if !is_on(o) {
        return;
    }
    set_up(o);
    refresh_flag(o);
    // a restart that was cut short (the app quit or crashed while it built): the hero's looks never
    // went into the game, whether or not Dota runs now, so the hero is let go and the build is owed
    let cut_short = applied(o).is_some() && o.core().settings.get("matchBuilding").is_some_and(crate::js::truthy);
    if cut_short {
        if let Some(hero) = applied(o) {
            o.diag(&format!("match mode: the restart for {hero} was cut short, {hero}'s looks come off"));
        }
        set_applied(o, None);
        rebuild(o);
        return;
    }
    if applied(o).is_some() && !(o.opts.dota_running)() {
        set_applied(o, None);
        drop(o.refresh_schema_in_background());
    }
}

#[cfg(test)]
#[path = "owner_match_tests.rs"]
mod tests;
