//! What the hands (hands.rs) do and in what order: a list of steps, read from a file, gone through
//! a look at a time. Nothing here knows a window, only what is drawn in it (`Mark`) and a pointer
//! (`Screen`), so the verdicts are tested without one.
//!
//! A click is a person's: the thing has to be drawn, with its middle in sight, standing still,
//! switched on and with nothing over it, and then the button goes down and up there. What the click
//! was for is the next step's to see, so a button that does nothing fails that one.

use std::time::Duration;

use gpui::{point, px, Bounds, Pixels, Point};
use serde_json::{json, Value};

/// How long a step waits when its line in the file does not say.
const STEP: Duration = Duration::from_secs(10);
/// A step is given up on only after this many looks at the window, or half of what its time holds
/// when that is fewer. A machine that stood still for the whole of it has shown nothing yet: the
/// first look at a button can only say that it may be moving.
const LOOKS: u32 = 40;
/// Between two looks (hands.rs).
pub const LOOK: Duration = Duration::from_millis(50);
/// The whole run, when the file does not say.
const RUN: Duration = Duration::from_secs(180);
/// How long the picture of the window is waited for: a machine may have nothing to take it with.
const PICTURE: Duration = Duration::from_secs(20);
/// The most notches of the wheel in one turn.
const NOTCHES: f32 = 5.;
/// Looking for what a list has not drawn: how long it is waited for first and between the turns of
/// the wheel (its glide ends in that time), the notches of a turn, less than the smallest window
/// shows, and the turns down before the first way back.
const SEEK: Duration = Duration::from_millis(500);
const SEEK_NOTCHES: f32 = 2.;
const SEEK_TURNS: u32 = 4;

/// Something with a name, as the last frame drew it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mark {
    pub name: String,
    /// ticked, switched on; None for what is neither
    pub on: Option<bool>,
    /// greyed out: there, and not to be pressed
    pub off: bool,
    pub text: String,
    /// it takes what is under it away from the pointer: a dialog with its scrim, a toast
    pub over: bool,
    pub at: Bounds<Pixels>,
    /// the part of it no scrolled pane cuts off
    pub shown: Bounds<Pixels>,
}

impl Mark {
    pub fn new(name: impl Into<String>) -> Mark {
        Mark { name: name.into(), ..Default::default() }
    }

    pub fn on(mut self, on: bool) -> Mark {
        self.on = Some(on);
        self
    }

    pub fn off(mut self, off: bool) -> Mark {
        self.off = off;
        self
    }

    pub fn text(mut self, text: impl Into<String>) -> Mark {
        self.text = text.into();
        self
    }

    pub fn over(mut self) -> Mark {
        self.over = true;
        self
    }

    fn in_sight(&self) -> bool {
        self.shown.size.width > px(0.) && self.shown.size.height > px(0.)
    }

    fn said(&self) -> String {
        if self.text.is_empty() { self.name.clone() } else { format!("{} \"{}\"", self.name, self.text) }
    }
}

/// The window as the steps see it.
pub trait Screen {
    /// everything named in the last frame, in the order it was drawn
    fn marks(&self) -> Vec<Mark>;
    fn size(&self) -> (Pixels, Pixels);
    /// the pointer moved there, and whether that mark is what it now stands on
    fn hover(&mut self, mark: usize, at: Point<Pixels>) -> bool;
    fn press(&mut self, at: Point<Pixels>);
    /// `notches` of the wheel, down when positive
    fn wheel(&mut self, at: Point<Pixels>, notches: f32);
    /// whether the picture asked for under this number was taken
    fn pictured(&self, number: usize) -> bool;
}

/// What the window's side does after a look.
#[derive(Debug, PartialEq)]
pub enum Next {
    Wait,
    /// let the button go here. The answer is written before it: the click may end the program
    Release(Point<Pixels>),
    /// ask the core, and hand the answer to `answered`
    Call(String, Vec<Value>),
    Done,
}

#[derive(Clone, Debug, PartialEq)]
enum Act {
    Wait,
    Gone,
    Click,
    /// a click if it is not so already, then the change waited for
    Set(bool),
    /// something stands over it: the run's own check that such a click is caught
    Covered,
    Call(String, Vec<Value>),
    Version,
    Picture,
}

/// What a waited-for mark has to be like.
#[derive(Clone, Debug, Default, PartialEq)]
struct Want {
    on: Option<bool>,
    text: Option<String>,
    /// a number somewhere in its words
    digit: bool,
    width: Option<(f64, f64)>,
}

impl Want {
    /// What is wrong with it, if anything.
    fn miss(&self, m: &Mark) -> Option<String> {
        if let Some(on) = self.on
            && m.on != Some(on)
        {
            return Some(format!("{} is {}", m.name, if on { "off" } else { "on" }));
        }
        if let Some(t) = self.text.as_ref().filter(|t| !m.text.contains(*t)) {
            return Some(format!("{} says \"{}\", without \"{t}\"", m.name, m.text));
        }
        if self.digit && !m.text.chars().any(|c| c.is_ascii_digit()) {
            return Some(format!("{} names no number: \"{}\"", m.name, m.text));
        }
        let wide = f64::from(m.at.size.width);
        self.width.filter(|(from, to)| wide < *from || wide > *to).map(|_| format!("{} is {wide:.0} px wide", m.name))
    }
}

#[derive(Clone, Debug)]
struct Step {
    name: String,
    act: Act,
    /// a mark's name; with `*` at the end, any that starts so
    what: String,
    want: Want,
    wait: Duration,
    /// a failure is written down and the run goes on
    soft: bool,
    /// nothing to do when it is not there
    optional: bool,
    /// it is in a list, which draws only the rows in sight: not there, it is scrolled for
    seek: bool,
}

fn step_of(v: &Value) -> Result<Step, String> {
    let word = |k: &str| v[k].as_str().unwrap_or("").to_string();
    let what = word("what");
    let act = match word("do").as_str() {
        "wait" | "check" => Act::Wait,
        "gone" => Act::Gone,
        "click" => Act::Click,
        "set" => Act::Set(v["on"].as_bool().ok_or("set without on")?),
        "covered" => Act::Covered,
        "call" => Act::Call(word("channel"), v["args"].as_array().cloned().unwrap_or_default()),
        "version" => Act::Version,
        "picture" => Act::Picture,
        other => return Err(format!("no such step: \"{other}\"")),
    };
    if what.is_empty() && !matches!(act, Act::Call(..) | Act::Version | Act::Picture) {
        return Err(format!("a step that names nothing: {v}"));
    }
    let width = (v["minWidth"].is_number() || v["maxWidth"].is_number())
        .then(|| (v["minWidth"].as_f64().unwrap_or(0.), v["maxWidth"].as_f64().unwrap_or(f64::MAX)));
    Ok(Step {
        name: v["name"].as_str().map_or_else(|| format!("{} {what}", word("do")), str::to_string),
        want: Want { on: v["on"].as_bool(), text: v["text"].as_str().map(str::to_string), digit: v["digit"] == true, width },
        wait: if v["do"] == "check" { Duration::ZERO } else { v["ms"].as_u64().map_or(STEP, Duration::from_millis) },
        soft: v["soft"] == true,
        optional: v["optional"] == true,
        seek: v["seek"] == true,
        act,
        what,
    })
}

/// `{ "$from": "/record/id" }` among a call's arguments is that part of the last call's answer.
fn filled(args: &[Value], last: &Value) -> Vec<Value> {
    args.iter().map(|a| a["$from"].as_str().map_or_else(|| a.clone(), |p| last.pointer(p).cloned().unwrap_or(Value::Null))).collect()
}

/// The last mark of that name: a list may measure a row before it places it.
fn find(marks: &[Mark], what: &str) -> Option<usize> {
    let named = |m: &Mark| what.strip_suffix('*').map_or(m.name == what, |start| m.name.starts_with(start));
    marks.iter().rposition(|m| named(m) && m.in_sight()).or_else(|| marks.iter().rposition(named))
}

/// What is drawn over that point of the mark and takes the click from it.
fn over(marks: &[Mark], ix: usize, at: Point<Pixels>) -> Option<&Mark> {
    marks[ix + 1..].iter().rev().find(|m| m.over && m.shown.contains(&at))
}

/// What a person would see, for the reader of a failed run.
fn on_screen(marks: &[Mark]) -> String {
    let mut said: Vec<String> = vec![];
    // over a hundred heroes are said as a number
    let hero = |m: &&Mark| m.name.starts_with("hero:");
    for m in marks.iter().filter(|m| m.in_sight() && !hero(m)) {
        let line = m.said();
        if !said.contains(&line) {
            said.push(line);
        }
    }
    let heroes = marks.iter().filter(hero).count();
    if heroes > 0 {
        said.push(format!("{heroes} heroes"));
    }
    if said.is_empty() { "nothing named".into() } else { said.join(", ") }
}

enum Aim {
    Ready(Point<Pixels>),
    Turn(Point<Pixels>, f32),
    /// not yet, and why
    No(String),
}

/// A step gone through.
#[derive(Debug)]
struct Done {
    name: String,
    ok: bool,
    detail: String,
    /// how long it took, for whoever makes the run shorter
    took: Duration,
}

pub struct Run {
    steps: Vec<Step>,
    limit: Duration,
    /// the last click ends the program itself, with its own exit code (the removal window)
    pub stays: bool,
    /// the window made this big first, whatever the screen
    pub size: Option<(f32, f32)>,
    version: String,
    jail: Vec<String>,
    at: usize,
    began: Option<Duration>,
    /// the looks this step has had
    looks: u32,
    /// where the mark stood at the look before, to press only what stands still
    stood: Option<(String, Bounds<Pixels>)>,
    held: Option<Point<Pixels>>,
    /// when a thing in a list was last there or scrolled for, and the turns made for it
    sought: Option<(Duration, u32)>,
    clicked: bool,
    asked: bool,
    got: Option<Result<Value, String>>,
    last: Value,
    why: String,
    /// the toasts since the last press: the reason is often in one that is gone by the failure
    heard: Vec<String>,
    /// when the picture being waited for was asked for
    picture: Option<Duration>,
    pictures: usize,
    ended: bool,
    done: Vec<Done>,
    said_version: Option<String>,
}

impl Run {
    pub fn read(text: &str, version: String, jail: Vec<String>) -> Result<Run, String> {
        let v: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
        let steps = v["steps"].as_array().ok_or("no steps")?.iter().map(step_of).collect::<Result<Vec<_>, _>>()?;
        if steps.is_empty() {
            return Err("no steps".into());
        }
        Ok(Run {
            steps,
            limit: v["ms"].as_u64().map_or(RUN, Duration::from_millis),
            stays: v["stays"] == true,
            size: v["size"][0].as_f64().zip(v["size"][1].as_f64()).map(|(w, h)| (w as f32, h as f32)),
            version,
            jail,
            at: 0,
            began: None,
            looks: 0,
            stood: None,
            held: None,
            sought: None,
            clicked: false,
            asked: false,
            got: None,
            last: Value::Null,
            why: String::new(),
            heard: vec![],
            picture: None,
            pictures: 0,
            ended: false,
            done: vec![],
            said_version: None,
        })
    }

    pub fn limit(&self) -> Duration {
        self.limit
    }

    pub fn passed(&self) -> bool {
        self.finished() && self.done.iter().all(|s| s.ok)
    }

    fn finished(&self) -> bool {
        self.picture.is_none() && (self.ended || self.at >= self.steps.len())
    }

    /// What goes into the answer's file after every look.
    pub fn answer(&self) -> Value {
        let steps: Vec<Value> = self.done.iter().map(|s| json!({ "name": s.name, "ok": s.ok, "detail": s.detail, "ms": s.took.as_millis() as u64 })).collect();
        json!({
            "done": self.finished(),
            "steps": steps,
            "version": self.said_version,
            "jail": self.jail,
            // the picture asked for now, and none when none is
            "picture": self.picture.map(|_| self.pictures),
        })
    }

    /// The core's answer to the last `Next::Call`.
    pub fn answered(&mut self, answer: Result<Value, String>) {
        self.got = Some(answer);
    }

    fn end_step(&mut self, verdict: Result<(), String>, marks: &[Mark], now: Duration) {
        let Some(step) = self.steps.get(self.at) else { return };
        let (name, soft) = (step.name.clone(), step.soft);
        self.at += 1;
        let took = now.saturating_sub(self.began.take().unwrap_or(now));
        self.looks = 0;
        self.stood = None;
        self.held = None;
        self.sought = None;
        self.clicked = false;
        self.asked = false;
        self.why.clear();
        match verdict {
            Ok(()) => self.done.push(Done { name, ok: true, detail: String::new(), took }),
            Err(why) => {
                let heard = if self.heard.is_empty() { String::new() } else { format!("; it said: {}", self.heard.join(" | ")) };
                let detail = format!("{why}{heard}; waited {:.1} s; on screen: {}", took.as_secs_f32(), on_screen(marks));
                self.done.push(Done { name, ok: false, detail, took });
                self.ended |= !soft;
                self.shoot(now);
            }
        }
    }

    fn shoot(&mut self, now: Duration) {
        self.pictures += 1;
        self.picture = Some(now);
    }

    /// One look at the window, `now` since the run began.
    pub fn look(&mut self, now: Duration, screen: &mut impl Screen) -> Next {
        if let Some(asked) = self.picture {
            if !screen.pictured(self.pictures) && now.saturating_sub(asked) < PICTURE {
                return Next::Wait;
            }
            self.picture = None;
        }
        if self.finished() {
            return Next::Done;
        }
        let marks = screen.marks();
        for m in marks.iter().filter(|m| m.name == "toast") {
            if !self.heard.contains(&m.text) {
                self.heard.push(m.text.clone());
            }
        }
        let step = self.steps[self.at].clone();
        self.looks += 1;
        let enough = LOOKS.min((step.wait.as_millis() / LOOK.as_millis() / 2) as u32);
        let late = now.saturating_sub(*self.began.get_or_insert(now)) >= step.wait && self.looks > enough;
        if now >= self.limit {
            self.ended = true;
            let why = format!("the whole run is over its {} s; {}", self.limit.as_secs(), self.why);
            self.end_step(Err(why), &marks, now);
            return Next::Wait;
        }
        let there = find(&marks, &step.what);
        if step.seek {
            self.seek(there.is_some(), now, screen);
        }
        let verdict = match &step.act {
            Act::Version => {
                self.said_version = Some(self.version.clone());
                Ok(())
            }
            Act::Picture => {
                self.at += 1;
                self.looks = 0;
                self.shoot(now);
                return Next::Wait;
            }
            Act::Call(channel, args) => match self.got.take() {
                // an answer is final, however soon it came
                Some(answer) => {
                    let answer = answer.and_then(|v| v["error"].as_str().map(str::to_string).map_or(Ok(v), Err));
                    let verdict = answer.map(|v| self.last = v);
                    self.end_step(verdict, &marks, now);
                    return Next::Wait;
                }
                None if self.asked => return Next::Wait,
                None => {
                    self.asked = true;
                    return Next::Call(channel.clone(), filled(args, &self.last));
                }
            },
            _ if there.is_none() && step.optional => Ok(()),
            Act::Gone => match there {
                None => Ok(()),
                Some(i) => Err(format!("{} is still there", marks[i].said())),
            },
            Act::Wait => match there {
                None => Err(format!("{} is not there", step.what)),
                Some(i) => step.want.miss(&marks[i]).map_or(Ok(()), Err),
            },
            Act::Covered => match there {
                None => Err(format!("{} is not there", step.what)),
                Some(i) if over(&marks, i, marks[i].at.center()).is_some() => Ok(()),
                Some(_) => Err(format!("nothing stands over {}", step.what)),
            },
            Act::Set(on) if there.is_some_and(|i| marks[i].on == Some(*on)) => Ok(()),
            Act::Set(on) if self.clicked => Err(format!("{} did not turn {} after the click", step.what, if *on { "on" } else { "off" })),
            Act::Click | Act::Set(_) => match self.held.take() {
                Some(at) => {
                    // the button went down a look ago: is the same thing still under it?
                    if there.is_some_and(|i| marks[i].at.contains(&at) && over(&marks, i, at).is_none() && screen.hover(i, at)) {
                        if step.act == Act::Click {
                            self.end_step(Ok(()), &marks, now);
                        } else {
                            self.clicked = true;
                        }
                    } else {
                        // it slid from under the pointer, so this is no click of it: aim again
                        self.stood = None;
                        self.why = format!("{} moved from under the press", step.what);
                    }
                    return Next::Release(at);
                }
                None => match self.aim(&marks, there, screen) {
                    Aim::Ready(at) => {
                        self.heard.clear();
                        screen.press(at);
                        self.held = Some(at);
                        return Next::Wait;
                    }
                    Aim::Turn(at, notches) => {
                        screen.wheel(at, notches);
                        Err(format!("{} is out of sight and does not scroll into it", step.what))
                    }
                    Aim::No(why) => Err(why),
                },
            },
        };
        match verdict {
            Ok(()) => self.end_step(Ok(()), &marks, now),
            Err(why) if late => self.end_step(Err(why), &marks, now),
            Err(why) => self.why = why,
        }
        Next::Wait
    }

    /// The wheel turned for a row that is not drawn: down the list, back past where it began, and
    /// further each time. On a small screen what stands over My mods' rows is taller than the
    /// window, and grows as it loads.
    fn seek(&mut self, there: bool, now: Duration, screen: &mut impl Screen) {
        let (since, turns) = *self.sought.get_or_insert((now, 0));
        if there {
            self.sought = None;
        } else if now.saturating_sub(since) >= SEEK {
            let (w, h) = screen.size();
            // the ways end after 1, 3, 6, 10... times SEEK_TURNS
            let way = (0..).find(|n| turns < SEEK_TURNS * (n + 1) * (n + 2) / 2).unwrap_or(0);
            let down = way % 2 == 0;
            screen.wheel(point(w / 2., h / 2.), if down { SEEK_NOTCHES } else { -SEEK_NOTCHES });
            self.sought = Some((now, turns + 1));
        }
    }

    /// Whether the mark can be pressed now, and where.
    fn aim(&mut self, marks: &[Mark], there: Option<usize>, screen: &mut impl Screen) -> Aim {
        let Some(i) = there else {
            self.stood = None;
            return Aim::No(format!("{} is not there", self.steps[self.at].what));
        };
        let m = &marks[i];
        if m.off {
            return Aim::No(format!("{} is greyed out", m.said()));
        }
        let stood = self.stood.replace((m.name.clone(), m.at));
        if stood != self.stood {
            return Aim::No(format!("{} does not stand still", m.name));
        }
        let at = m.at.center();
        if !m.shown.contains(&at) {
            // counted anew once the wheel's glide is over
            self.stood = None;
            let (w, h) = screen.size();
            if m.in_sight() && m.shown.top() <= at.y && at.y < m.shown.bottom() {
                // cut off at the side: the title bar's tabs scroll sideways under the wheel
                let on = m.shown.center();
                return Aim::Turn(on, f32::from(at.x - on.x).signum());
            }
            // wholly past its strip's end: something of the same row that is in sight shows where the
            // strip is (Windows' runner, 1024 wide: the tabs ran out of room before "My mods")
            let beside = |n: &&Mark| n.in_sight() && n.at.top() == m.at.top() && n.at.size.height == m.at.size.height;
            if !m.in_sight()
                && let Some(n) = marks.iter().find(beside)
            {
                let on = n.shown.center();
                return Aim::Turn(on, f32::from(at.x - on.x).signum());
            }
            let middle = if m.in_sight() { m.shown.center().y } else { h / 2. };
            let far = f32::from(at.y - middle);
            let notches = (far.abs() / crate::smooth_scroll::NOTCH_PX).ceil().clamp(1., NOTCHES) * far.signum();
            return Aim::Turn(point(at.x.clamp(px(1.), w - px(1.)), h / 2.), notches);
        }
        if let Some(cover) = over(marks, i, at) {
            // the arrow on the tabs' end covers the last tab in sight: the strip is turned on under it
            // (a Mac's runner, where the window's own buttons take some of the bar)
            let on = match cover.name.as_str() {
                "tabsRight" => 1.,
                "tabsLeft" => -1.,
                _ => 0.,
            };
            if on != 0. {
                self.stood = None;
                return Aim::Turn(at, on);
            }
            return Aim::No(format!("{} is under {}, which would get the click", m.name, cover.said()));
        }
        if !screen.hover(i, at) {
            return Aim::No(format!("something without a name stands over {}", m.name));
        }
        Aim::Ready(at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::size;

    fn at(x: f32, y: f32, w: f32, h: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(x), px(y)), size(px(w), px(h)))
    }

    fn mark(name: &str, b: Bounds<Pixels>) -> Mark {
        Mark { at: b, shown: b, ..Mark::new(name) }
    }

    /// A window of 1000 by 800 whose Install works, or does not.
    #[derive(Default)]
    struct Fake {
        dead: bool,
        dialog: bool,
        /// something over the page that has no name
        blocked: bool,
        installed: bool,
        grey: bool,
        /// how far down the page Install stands, and how far the page is scrolled
        down: f32,
        scrolled: f32,
        /// a list: what is out of sight is not even drawn
        list: bool,
        /// how much of Install its strip cuts off at the right
        cut: f32,
        /// how much of Install the strip's arrow lies over
        arrow: f32,
        pressed: Option<Point<Pixels>>,
        clicks: usize,
        /// how often it was looked at since a dead click: its toast goes away
        looks: std::cell::Cell<usize>,
    }

    impl Screen for Fake {
        fn marks(&self) -> Vec<Mark> {
            let window = at(0., 0., 1000., 800.);
            let b = at(400., 300. + self.down - self.scrolled, 100., 40.);
            let mut button = mark(if self.installed { "mod-remove" } else { "mod-install" }, b).off(self.grey).on(self.installed);
            button.shown = if b.intersects(&window) { b.intersect(&window) } else { Bounds::default() };
            if self.cut > 0. {
                button.shown.size.width = px((100. - self.cut).max(0.));
            }
            let mut out = if self.list && !b.intersects(&window) { vec![] } else { vec![button] };
            if self.cut > 0. {
                out.push(mark("beside", at(290., 300., 100., 40.)));
            }
            if self.arrow > 0. {
                out.push(mark("tabsRight", at(500. - self.arrow, 300., self.arrow, 40.)).over());
            }
            if self.dead && self.clicks > 0 {
                self.looks.set(self.looks.get() + 1);
                if self.looks.get() < 20 {
                    out.push(mark("toast", at(700., 50., 200., 40.)).over().text("Сначала укажи путь"));
                }
            }
            if self.dialog {
                out.push(mark("dialog", window).over().text("Поддержи проект"));
                out.push(mark("dialog-yes", at(500., 500., 80., 30.)));
            }
            out
        }
        fn size(&self) -> (Pixels, Pixels) {
            (px(1000.), px(800.))
        }
        fn hover(&mut self, _: usize, _: Point<Pixels>) -> bool {
            !self.blocked
        }
        fn press(&mut self, at: Point<Pixels>) {
            self.pressed = Some(at);
        }
        fn wheel(&mut self, at: Point<Pixels>, notches: f32) {
            if self.arrow > 0. {
                self.arrow -= notches * 100.;
                return;
            }
            if self.cut > 0. {
                assert!(self.marks().iter().any(|m| m.shown.contains(&at)), "the wheel is turned over the strip");
                self.cut -= notches * 100.;
                return;
            }
            self.scrolled = (self.scrolled + notches * 100.).max(0.);
        }
        fn pictured(&self, _: usize) -> bool {
            true
        }
    }

    /// The steps gone through at 20 looks a second, the button let go as the window does it.
    fn go(steps: Value, f: &mut Fake) -> Run {
        let mut run = Run::read(&json!({ "steps": steps, "ms": 60_000 }).to_string(), "6.0.0".into(), vec!["jail".into()]).unwrap();
        for look in 0..2000 {
            match run.look(Duration::from_millis(look * 50), f) {
                Next::Wait => {}
                Next::Release(at) => {
                    assert_eq!(f.pressed.take(), Some(at), "let go where it was pressed");
                    f.clicks += 1;
                    f.installed |= !f.dead;
                }
                Next::Call(channel, args) => run.answered(if channel == "bad" { Err("no".into()) } else { Ok(json!({ "record": { "id": args[0] } })) }),
                Next::Done => return run,
            }
        }
        panic!("it never ended");
    }

    fn install() -> Value {
        json!([{ "do": "click", "what": "mod-install" }, { "do": "wait", "what": "mod-remove", "name": "Install finishes" }])
    }

    fn failed(run: &Run) -> (String, String) {
        run.done.iter().find(|s| !s.ok).map(|s| (s.name.clone(), s.detail.clone())).expect("a failed step")
    }

    #[test]
    fn a_working_install_passes() {
        let mut f = Fake::default();
        let run = go(install(), &mut f);
        assert!(run.passed(), "{:?}", run.done);
        assert_eq!(f.clicks, 1);
        assert_eq!(run.answer()["done"], true);
    }

    #[test]
    fn a_dead_install_fails_and_says_what_was_on_screen() {
        // 2.6.5: the button was drawn, lit up under the pointer and did nothing
        let mut f = Fake { dead: true, ..Default::default() };
        let run = go(install(), &mut f);
        assert_eq!(f.clicks, 1);
        assert!(!run.passed());
        let (name, why) = failed(&run);
        assert_eq!(name, "Install finishes");
        assert!(why.contains("mod-remove is not there; it said: Сначала укажи путь; waited 10.0 s; on screen: mod-install"), "{why}");
    }

    #[test]
    fn a_machine_that_froze_through_a_step_is_looked_at_again() {
        // the runner stood still for 11 s between the first look and the second
        let after = |f: &mut Fake| {
            let mut run = Run::read(&json!({ "steps": install(), "ms": 60_000 }).to_string(), "6.0.0".into(), vec!["jail".into()]).unwrap();
            for look in 0..1000 {
                let froze = if look > 0 { 11_000 } else { 0 };
                match run.look(Duration::from_millis(froze + look * 50), f) {
                    Next::Release(_) => {
                        f.clicks += 1;
                        f.installed = true;
                    }
                    Next::Done => return run,
                    _ => {}
                }
            }
            panic!("it never ended");
        };
        let run = after(&mut Fake::default());
        assert!(run.passed(), "{:?}", run.done);
        // and a button that cannot be pressed is still a failure
        let run = after(&mut Fake { blocked: true, ..Default::default() });
        assert!(!run.passed());
    }

    #[test]
    fn a_button_under_a_dialog_is_not_pressed() {
        let dialog = || Fake { dialog: true, ..Default::default() };
        let mut f = dialog();
        let run = go(install(), &mut f);
        assert_eq!((f.clicks, f.installed), (0, false));
        let (name, why) = failed(&run);
        assert_eq!(name, "click mod-install");
        assert!(why.contains("mod-install is under dialog \"Поддержи проект\""), "{why}");
        assert_eq!(run.done.len(), 1, "nothing after it is tried");
        // the dialog's own button is over its scrim
        assert!(go(json!([{ "do": "click", "what": "dialog-yes" }]), &mut dialog()).passed());
        assert!(go(json!([{ "do": "covered", "what": "mod-install" }]), &mut dialog()).passed());
        assert!(!go(json!([{ "do": "covered", "what": "mod-install" }]), &mut Fake::default()).passed());
    }

    #[test]
    fn a_button_under_something_unnamed_or_greyed_out_is_not_pressed() {
        for mut f in [Fake { blocked: true, ..Default::default() }, Fake { grey: true, ..Default::default() }] {
            assert!(!go(install(), &mut f).passed());
            assert_eq!(f.clicks, 0);
        }
    }

    #[test]
    fn what_is_out_of_sight_is_scrolled_to() {
        let mut f = Fake { down: 1700., ..Default::default() };
        assert!(go(install(), &mut f).passed());
        assert!(f.scrolled > 1200., "{}", f.scrolled);
        assert!(go(install(), &mut Fake { scrolled: 900., ..Default::default() }).passed(), "and back up");
        let mut f = Fake { cut: 90., ..Default::default() };
        assert!(go(install(), &mut f).passed(), "and sideways");
        assert_eq!(f.scrolled, 0.);
        let mut f = Fake { cut: 250., ..Default::default() };
        assert!(go(install(), &mut f).passed(), "and when none of it shows");
        assert_eq!(f.scrolled, 0.);
        let mut f = Fake { arrow: 70., ..Default::default() };
        assert!(go(install(), &mut f).passed(), "and from under the arrow of its strip");
        assert_eq!((f.scrolled, f.clicks), (0., 1));
    }

    #[test]
    fn a_row_its_list_has_not_drawn_is_scrolled_for() {
        // Windows' runner, 1024 by 768: the rewards came in over the list and pushed the row out
        let press = |seek: bool| json!([{ "do": "set", "what": "mod-*", "on": true, "seek": seek }]);
        let below = || Fake { down: 900., list: true, ..Default::default() };
        let mut f = below();
        assert!(go(press(true), &mut f).passed());
        assert_eq!(f.clicks, 1);
        assert!(go(press(true), &mut Fake { scrolled: 900., list: true, ..Default::default() }).passed(), "and back up");
        let mut still = below();
        let (_, why) = failed(&go(press(false), &mut still));
        assert_eq!(still.scrolled, 0.);
        assert!(why.contains("mod-* is not there; waited 10.0 s; on screen: nothing named"), "{why}");
        // what is in no list at all is still a failure, at the step's own limit
        let (_, why) = failed(&go(json!([{ "do": "wait", "what": "row", "seek": true, "ms": 3000 }]), &mut below()));
        assert!(why.contains("row is not there; waited 3.0 s"), "{why}");
    }

    #[test]
    fn a_soft_failure_lets_the_rest_be_checked() {
        let steps = json!([
            { "do": "check", "what": "mod-install", "on": true, "soft": true },
            { "do": "check", "what": "mod-install", "on": false },
            { "do": "check", "what": "mod-install", "minWidth": 90, "maxWidth": 110 },
            { "do": "check", "what": "nothing", "optional": true },
            { "do": "check", "what": "mod-install", "digit": true, "soft": true },
            { "do": "gone", "what": "dialog*" },
            { "do": "version" },
        ]);
        let run = go(steps, &mut Fake::default());
        assert_eq!(run.done.iter().map(|s| s.ok).collect::<Vec<_>>(), [false, true, true, true, false, true, true]);
        assert_eq!(run.answer()["version"], "6.0.0");
    }

    #[test]
    fn a_call_can_use_the_answer_before_it() {
        let steps = json!([
            { "do": "call", "channel": "mods:install", "args": ["m1"] },
            { "do": "call", "channel": "mods:setEnabled", "args": [{ "$from": "/record/id" }, false] },
        ]);
        let run = go(steps, &mut Fake::default());
        assert!(run.passed(), "{:?}", run.done);
        assert_eq!(run.last["record"]["id"], "m1");
        let bad = go(json!([{ "do": "call", "channel": "bad" }]), &mut Fake::default());
        assert_eq!(bad.done.len(), 1);
        assert!(!bad.passed());
    }

    #[test]
    fn a_switch_is_pressed_only_when_it_stands_the_other_way() {
        let set = |on: bool| json!([{ "do": "set", "what": "mod-*", "on": on }]);
        let mut f = Fake::default();
        assert!(go(set(false), &mut f).passed());
        assert_eq!(f.clicks, 0);
        assert!(go(set(true), &mut f).passed());
        assert_eq!(f.clicks, 1);
        assert!(!go(set(true), &mut Fake { dead: true, ..Default::default() }).passed());
    }

    #[test]
    fn a_file_with_a_mistake_in_it_is_refused() {
        for text in ["", "{}", r#"{"steps":[]}"#, r#"{"steps":[{"do":"clack","what":"x"}]}"#, r#"{"steps":[{"do":"click"}]}"#] {
            assert!(Run::read(text, String::new(), vec![]).is_err(), "{text}");
        }
    }
}
