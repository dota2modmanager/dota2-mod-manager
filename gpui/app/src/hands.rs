//! Hands on the window for the end-to-end run (gpui/tools/e2e.mjs): the steps of a file
//! (hands_steps.rs) done with the mouse's own events, so what is pressed is the button that ships,
//! through GPUI's hit test, and not its handler. 2.6.5 went out with Install dead and every test
//! green, because nothing pressed it (issue #19).
//!
//! MM_GPUI_HANDS=<file> names the steps, and is read only in a run held to a sandbox
//! (--write-jail): this is in every release, and there it is nothing. The answer goes beside the
//! file, `<file>.answer.json`, rewritten as the run goes on.
//!
//! What the steps name says where it is as it is drawn (`named`), every frame anew, so what is gone
//! from the window is gone from here. With no hands on, a name costs one comparison.

use std::cell::RefCell;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use gpui::{
    canvas, point, px, size, App, Hitbox, HitboxBehavior, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement,
    Pixels, PlatformInput, Point, ScrollDelta, ScrollEvent, Styled, Window,
};

use crate::backend::Backend;
pub use crate::hands_steps::Mark;
use crate::hands_steps::{Next, Run, Screen};

const STEPS: &str = "MM_GPUI_HANDS";
const LOOK: Duration = Duration::from_millis(50);
/// Past the run's own limit the window's thread is taken for stuck.
const STUCK: Duration = Duration::from_secs(15);
/// The exit codes of a run the window did not end: steps that cannot be read, and a stuck window.
const UNREAD: i32 = 20;
const HUNG: i32 = 21;

static FILE: OnceLock<PathBuf> = OnceLock::new();

thread_local! {
    /// what the frame being drawn, or the last one, has named
    static FRAME: RefCell<Vec<(Mark, Hitbox)>> = const { RefCell::new(vec![]) };
}

/// The steps' file, asked for only inside a jail.
fn wanted(jailed: bool, asked: impl FnOnce() -> Option<OsString>) -> Option<PathBuf> {
    if !jailed {
        return None;
    }
    asked().filter(|v| !v.is_empty()).map(PathBuf::from)
}

/// Once, as soon as the jail is up.
pub fn take_up() {
    if let Some(file) = wanted(!mm_core::write_jail::roots().is_empty(), || std::env::var_os(STEPS)) {
        let _ = FILE.set(file);
    }
}

pub fn on() -> bool {
    FILE.get().is_some()
}

/// At the start of a window's render: the frame before it is forgotten.
pub fn frame() {
    if on() {
        FRAME.with_borrow_mut(Vec::clear);
    }
}

pub trait Named: ParentElement + Sized {
    /// Known to the hands by this name while it is drawn. For a mark that is `over`, before the
    /// children: what is drawn after it is not under it.
    fn named(self, mark: impl FnOnce() -> Mark) -> Self {
        if !on() {
            return self;
        }
        let mut mark = mark();
        self.child(
            canvas(
                move |at, window, _| {
                    mark.at = at;
                    let seen = window.content_mask().bounds;
                    mark.shown = if at.intersects(&seen) { at.intersect(&seen) } else { Default::default() };
                    let hitbox = window.insert_hitbox(at, HitboxBehavior::Normal);
                    FRAME.with_borrow_mut(|f| f.push((mark, hitbox)));
                },
                |_, _, _, _| {},
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full(),
        )
    }
}
impl<T: ParentElement> Named for T {}

struct Live<'a> {
    window: &'a mut Window,
    cx: &'a mut App,
}

impl Live<'_> {
    fn send(&mut self, event: PlatformInput) {
        self.window.dispatch_event(event, self.cx);
    }
}

impl Screen for Live<'_> {
    fn marks(&self) -> Vec<Mark> {
        FRAME.with_borrow(|f| f.iter().map(|(m, _)| m.clone()).collect())
    }

    fn size(&self) -> (Pixels, Pixels) {
        let s = self.window.viewport_size();
        (s.width, s.height)
    }

    fn hover(&mut self, mark: usize, at: Point<Pixels>) -> bool {
        let hitbox = FRAME.with_borrow(|f| f.get(mark).map(|(_, h)| h.clone()));
        self.send(PlatformInput::MouseMove(MouseMoveEvent { position: at, pressed_button: None, modifiers: Modifiers::default() }));
        hitbox.is_some_and(|h| h.is_hovered_at(at, self.window))
    }

    fn press(&mut self, at: Point<Pixels>) {
        self.send(PlatformInput::MouseDown(MouseDownEvent {
            button: MouseButton::Left,
            position: at,
            modifiers: Modifiers::default(),
            click_count: 1,
            first_mouse: false,
        }));
    }

    fn wheel(&mut self, at: Point<Pixels>, notches: f32) {
        // three lines a notch, as Windows and X11 send it (smooth_scroll.rs)
        let delta = ScrollDelta::Lines(point(0., -3. * notches));
        self.send(PlatformInput::Scroll(ScrollEvent { position: at, delta, ..Default::default() }));
    }

    fn pictured(&self, number: usize) -> bool {
        FILE.get().is_some_and(|f| beside(f, &format!("picture-{number}")).exists())
    }
}

fn beside(file: &Path, end: &str) -> PathBuf {
    let mut name = file.as_os_str().to_os_string();
    name.push(format!(".{end}"));
    PathBuf::from(name)
}

/// The answer put in place whole: the run's other side reads it while it is being rewritten.
fn write_answer(file: &Path, answer: &serde_json::Value) -> Result<(), String> {
    let (to, new) = (beside(file, "answer.json"), beside(file, "answer.new"));
    mm_core::write_jail::guard(&to)?;
    std::fs::write(&new, answer.to_string()).and_then(|()| std::fs::rename(&new, &to)).map_err(|e| e.to_string())
}

/// The steps gone through on this window, and the program ended after them; the removal window's
/// last click ends it by itself.
pub fn start(backend: Backend, window: &Window, cx: &mut App) {
    let Some(file) = FILE.get() else { return };
    let read = std::fs::read_to_string(file).map_err(|e| e.to_string());
    let mut run = match read.and_then(|t| Run::read(&t, crate::place::version(), mm_core::write_jail::roots())) {
        Ok(run) => run,
        Err(e) => {
            log::error!("hands: {}: {e}", file.display());
            std::process::exit(UNREAD);
        }
    };
    let patience = run.limit() + STUCK;
    std::thread::spawn(move || {
        std::thread::sleep(patience);
        log::error!("hands: the window does not answer");
        std::process::exit(HUNG);
    });
    let handle = window.window_handle();
    cx.spawn(async move |cx| {
        let began = Instant::now();
        let mut said = serde_json::Value::Null;
        if let Some((w, h)) = run.size {
            let _ = handle.update(cx, |_, window, _| window.resize(size(px(w), px(h))));
        }
        loop {
            cx.background_executor().timer(LOOK).await;
            let Ok(next) = handle.update(cx, |_, window, cx| run.look(began.elapsed(), &mut Live { window, cx })) else { break };
            let answer = run.answer();
            if answer != said {
                match write_answer(file, &answer) {
                    Ok(()) => said = answer,
                    // the other side may hold it open for a moment: written at the next look
                    Err(e) => log::warn!("hands: {e}"),
                }
            }
            match next {
                Next::Wait => {}
                Next::Release(at) => {
                    let up = MouseUpEvent { button: MouseButton::Left, position: at, modifiers: Modifiers::default(), click_count: 1 };
                    let _ = handle.update(cx, |_, window, cx| window.dispatch_event(PlatformInput::MouseUp(up), cx));
                }
                Next::Call(channel, args) => {
                    let backend = backend.clone();
                    let got = cx.background_executor().spawn(async move { backend.call(&channel, args) }).await;
                    run.answered(got);
                }
                Next::Done => break,
            }
        }
        if !(run.stays && run.passed()) {
            cx.update(crate::tray::quit);
        }
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outside_a_jail_the_variable_is_not_even_read() {
        assert_eq!(wanted(false, || panic!("read")), None);
        assert_eq!(wanted(true, || Some("steps.json".into())), Some(PathBuf::from("steps.json")));
        assert_eq!(wanted(true, || Some("".into())), None);
        assert_eq!(wanted(true, || None), None);
    }

    #[test]
    fn a_name_is_not_even_made_without_hands() {
        assert!(!on());
        let _ = gpui::div().named(|| panic!("the name was made"));
    }

    #[test]
    fn the_answer_lies_beside_the_steps() {
        assert_eq!(beside(Path::new("a/1.json"), "answer.json"), PathBuf::from("a/1.json.answer.json"));
    }
}
