//! Dota closing seconds after Play (renderer/shell/updates.ts onQuickExit, onBisect): the bar along
//! the bottom of the window names the mods to start with, and offers the hunt when there are none.
//! The core holds the hunt's step, switches the mods and keeps it in the settings (owner_bisect.rs),
//! so it survives a restart of the app; here it is only shown. One bar at a time.

use std::time::Instant;

use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight, Window};
use serde_json::{json, Value};

use crate::chrome::ToastKind;
use crate::pages::widgets::{btn, Btn, Size, framed_bar};
use crate::theme::*;
use crate::{motion, Shell, L};

/// Where the hunt stands (owner_bisect.rs decorate).
#[derive(Clone, Debug, PartialEq)]
pub struct Hunt {
    step: u64,
    pool: u64,
    /// the culprit's name, once there is one
    found: Option<String>,
}

impl Hunt {
    fn from(v: &Value) -> Option<Hunt> {
        v.is_object().then(|| {
            // the core may write a count the way JavaScript does: 2.0
            let n = |k: &str| v[k].as_f64().unwrap_or(0.) as u64;
            let found = v["found"].is_object().then(|| v["found"]["name"].as_str().unwrap_or("").to_string());
            Hunt { step: n("step"), pool: n("pool"), found }
        })
    }
}

/// A game that closed early (game_watch.rs quickExit): the mods put in since it last ran normally,
/// as (id, name), and the files of other programs it loads.
#[derive(Clone, Debug, PartialEq)]
pub struct Exit {
    seconds: u64,
    suspects: Vec<(String, String)>,
    /// the one suspect is this mod of a pack, whose id the suspect has: it alone is switched off
    member: Option<String>,
    foreign: Vec<String>,
    /// Dota's own message (mm-core game/fatal_error.rs): its words, and the library of the game it
    /// names when the install itself is damaged
    said: Option<String>,
    broken: Option<String>,
    /// a hunt was under way: its next step takes the bar over in a moment
    hunting: bool,
}

impl Exit {
    fn from(v: &Value, hunting: bool) -> Exit {
        let list = |k: &str| v[k].as_array().cloned().unwrap_or_default();
        Exit {
            seconds: v["seconds"].as_f64().unwrap_or(0.) as u64,
            suspects: list("suspects")
                .iter()
                .filter_map(|m| Some((m["id"].as_str()?.to_string(), m["name"].as_str().unwrap_or("").to_string())))
                .collect(),
            member: v["suspects"][0]["member"].as_str().map(str::to_string),
            foreign: list("foreignPaks").iter().filter_map(|f| f.as_str().map(str::to_string)).collect(),
            said: v["fatal"]["text"].as_str().map(str::to_string),
            broken: v["fatal"]["broken"].as_str().map(str::to_string),
            hunting,
        }
    }

    /// What the report starts with: what the app saw; the player adds what they did.
    fn note(&self) -> String {
        let mut out = match &self.said {
            Some(said) => L!("Dota закрылась с ошибкой: {0}", said),
            None => L!("Dota закрылась через {0} с после запуска.", self.seconds),
        };
        if !self.suspects.is_empty() {
            let names: Vec<&str> = self.suspects.iter().map(|(_, n)| n.as_str()).collect();
            out = format!("{out} {}", L!("Новые моды: {0}.", names.join(", ")));
        }
        out + "\n\n"
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Bar {
    Exit(Exit),
    Hunt(Hunt),
}

const CHECK_FILES: &str = "steam://validate/570";

/// A button of the bar.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Act {
    /// switch the suspects off
    Off,
    /// begin the hunt
    Half,
    /// Steam's own check of the game's files
    Check,
    Report,
    /// start Dota, which is what the hunt waits for
    Play,
    /// every mod the hunt began with back on
    Back,
    /// a found culprit is acknowledged: the hunt is over, the culprit stays off
    Done,
    Hide,
}

#[derive(Default)]
pub struct Ui {
    bar: Option<Bar>,
    hunt: Option<Hunt>,
    /// its button was pressed and has not answered yet
    pressed: bool,
}

impl Ui {
    /// A hunt that has not named the culprit yet.
    fn hunting(&self) -> bool {
        self.hunt.as_ref().is_some_and(|h| h.found.is_none())
    }

    #[cfg(feature = "ui-live")]
    pub fn shown(&self) -> bool {
        self.bar.is_some()
    }

    fn show(&mut self, bar: Option<Bar>) {
        self.bar = bar;
        self.pressed = false;
    }

    fn exited(&mut self, v: &Value) {
        let bar = Bar::Exit(Exit::from(v, self.hunting()));
        self.show(Some(bar));
    }

    /// A step of the hunt; null once it is over, which takes its bar away.
    fn stepped(&mut self, v: &Value) {
        self.hunt = Hunt::from(v);
        self.show(self.hunt.clone().map(Bar::Hunt));
    }
}

/// The first `take` names in quotes, and how many more there are.
fn quoted<'a>(names: impl ExactSizeIterator<Item = &'a str>, take: usize) -> String {
    let more = names.len().saturating_sub(take);
    let shown = names.take(take).map(|n| format!("«{n}»")).collect::<Vec<_>>().join(", ");
    if more > 0 { format!("{shown} {}", L!("и ещё {0}", more)) } else { shown }
}

/// The bar's icon, its bold words and the rest of them.
fn look(bar: &Bar) -> (&'static str, String, String) {
    match bar {
        Bar::Hunt(Hunt { found: Some(name), .. }) => {
            ("check_circle", L!("Виновник найден: «{0}»", name), L!(". Он выключен, остальные моды снова включены."))
        }
        Bar::Hunt(h) => (
            "report",
            L!("Поиск виновника: шаг {0}", h.step),
            L!(". Осталось проверить {0}. Запусти Dota и поиграй хотя бы минуту: приложение сузит поиск.", crate::start_offers::mods_word(h.pool as usize)),
        ),
        Bar::Exit(e) if e.said.is_some() => {
            let said = e.said.as_deref().unwrap_or("");
            let why = if let Some(file) = &e.broken {
                L!(". Файл самой игры, {0}, пропал или повреждён: моды ни при чём. Нажми «Проверить файлы», и Steam скачает его заново.", file)
            } else if !e.suspects.is_empty() {
                L!(". Ей мешает файл мода {0}: выключи его и запусти игру снова.", quoted(e.suspects.iter().map(|(_, n)| n.as_str()), 3))
            } else if !e.foreign.is_empty() {
                L!(". Ей мешает файл другой программы, {0}: убери его из папки модов.", quoted(e.foreign.iter().map(String::as_str), 4))
            } else {
                format!(". {said}")
            };
            ("report", L!("Dota закрылась с ошибкой"), why)
        }
        Bar::Exit(e) => {
            let why = if let [(_, name)] = &e.suspects[..] {
                L!(". После последней нормальной игры поставлен «{0}»: начни с него.", name)
            } else if !e.suspects.is_empty() {
                L!(". После последней нормальной игры поставлены {0}: начни с них.", quoted(e.suspects.iter().map(|(_, n)| n.as_str()), 3))
            } else if e.hunting {
                L!(". Поиск продолжается: приложение переключит следующую половину модов, это займёт минуту.")
            } else if !e.foreign.is_empty() {
                L!(". Игра грузит файлы других программ: {0}, начни с них.", quoted(e.foreign.iter().map(String::as_str), 4))
            } else {
                L!(". Новых модов нет: виновник среди тех, что включены давно.")
            };
            ("report", L!("Dota закрылась через {0} с после запуска", e.seconds), why)
        }
    }
}

/// Its buttons, the main one first.
fn acts(bar: &Bar) -> Vec<Act> {
    match bar {
        Bar::Hunt(h) if h.found.is_some() => vec![Act::Done],
        Bar::Hunt(_) => vec![Act::Play, Act::Back, Act::Hide],
        Bar::Exit(e) if !e.suspects.is_empty() => vec![Act::Off, Act::Report, Act::Hide],
        Bar::Exit(e) if e.broken.is_some() => vec![Act::Check, Act::Report, Act::Hide],
        Bar::Exit(e) if e.hunting => vec![Act::Report, Act::Hide],
        Bar::Exit(_) => vec![Act::Half, Act::Report, Act::Hide],
    }
}

fn label(act: Act, one: bool) -> String {
    match act {
        Act::Off if one => L!("Выключить его"),
        Act::Off => L!("Выключить их"),
        Act::Half => L!("Выключить половину модов"),
        Act::Check => L!("Проверить файлы"),
        Act::Report => L!("Сообщить"),
        Act::Play => L!("Играть"),
        Act::Back => L!("Остановить и вернуть моды"),
        Act::Done | Act::Hide => L!("Понятно"),
    }
}

impl Shell {
    /// `game:quickExit`
    pub fn dota_closed_early(&mut self, v: &Value, cx: &mut Context<Self>) {
        self.hunt.exited(v);
        self.hunt_drawn(cx);
    }

    /// `game:bisect`: the step switched mods, so the list is read again.
    pub fn hunt_said(&mut self, v: &Value, cx: &mut Context<Self>) {
        self.hunt.stepped(v);
        self.hunt_drawn(cx);
        self.load_library(cx);
    }

    /// At start: a hunt that outlived the window.
    pub fn hunt_resume(&mut self, cx: &mut Context<Self>) {
        self.call("game:bisectState", vec![], cx, |this, r, cx| {
            // an event that came first knows better
            if let Ok(v) = r && v["state"].is_object() && this.hunt.bar.is_none() {
                this.hunt.stepped(&v["state"]);
                this.hunt_drawn(cx);
            }
        });
    }

    fn hunt_drawn(&mut self, cx: &mut Context<Self>) {
        self.motion.hunt = Some(Instant::now());
        cx.notify();
    }

    fn hunt_pressed(&mut self, act: Act, window: &mut Window, cx: &mut Context<Self>) {
        match act {
            Act::Hide => self.hunt.show(None),
            Act::Play => self.launch_game(cx),
            Act::Check => match crate::backend::open_with_system(CHECK_FILES) {
                Ok(_) => self.hunt.show(None),
                Err(e) => self.toast(e, ToastKind::Error, cx),
            },
            Act::Report => {
                if let Some(Bar::Exit(e)) = &self.hunt.bar {
                    let note = e.note();
                    self.open_report(&note, window, cx);
                }
            }
            Act::Off => {
                let Some(Bar::Exit(e)) = &self.hunt.bar else { return };
                let ids: Vec<&str> = e.suspects.iter().map(|(id, _)| id.as_str()).collect();
                let (channel, args) = match &e.member {
                    Some(m) => ("packs:setMemberEnabled", vec![json!(ids[0]), json!(m), json!(false)]),
                    None => ("mods:setEnabledMany", vec![json!(ids), json!(false)]),
                };
                self.hunt.pressed = true;
                self.call(channel, args, cx, |this, r, cx| {
                    this.hunt.show(None);
                    match r {
                        Ok(v) => {
                            // a pack does not count: it switched the one it was asked to
                            let n = v["changed"].as_f64().unwrap_or(1.) as u64;
                            this.toast_for(L!("Выключено: {0}. Запусти Dota ещё раз", n), ToastKind::Ok, 6000, cx);
                        }
                        Err(e) => this.toast(e, ToastKind::Error, cx),
                    }
                    this.load_library(cx);
                });
            }
            // the bar changes with the "game:bisect" these three send
            Act::Half => {
                self.hunt.pressed = true;
                self.call("game:bisectStart", vec![], cx, |this, r, cx| this.hunt_answered(r, None, cx));
            }
            Act::Back => {
                self.hunt.pressed = true;
                self.call("game:bisectRestore", vec![], cx, |this, r, cx| {
                    this.hunt_answered(r, Some(L!("Все моды снова включены")), cx);
                });
            }
            Act::Done => {
                self.hunt.pressed = true;
                self.call("game:bisectRestore", vec![], cx, |this, r, cx| this.hunt_answered(r, None, cx));
            }
        }
        cx.notify();
    }

    /// A refusal leaves the bar for another press; mods that would not switch are told of.
    fn hunt_answered(&mut self, r: Result<Value, String>, done: Option<String>, cx: &mut Context<Self>) {
        self.hunt.pressed = false;
        match r {
            Err(e) => self.toast(e, ToastKind::Error, cx),
            Ok(v) => match (v["errors"][0].as_str(), done) {
                (Some(e), _) => self.toast(e.to_string(), ToastKind::Error, cx),
                (None, Some(words)) => self.toast_for(words, ToastKind::Ok, 6000, cx),
                (None, None) => {}
            },
        }
    }

    /// feedback.css `.update-bar`, over the one about a new version when both are up.
    pub fn hunt_layer(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let bar = self.hunt.bar.as_ref()?;
        let (ic, bold, rest) = look(bar);
        let shown = self.motion.hunt.map_or(1., |at| motion::ease_out(motion::part(at, motion::FADE)));
        // a game that crashed is a trouble, not news: not in the colour of the update's bar
        let colour = match bar {
            Bar::Exit(_) => warning(),
            Bar::Hunt(h) if h.found.is_some() => success(),
            Bar::Hunt(_) => primary(),
        };
        let one = matches!(bar, Bar::Exit(e) if e.suspects.len() == 1);
        let pressed = self.hunt.pressed;
        let short = matches!(bar, Bar::Hunt(h) if h.found.is_some());
        let words = div()
            .child(div().font_family(HEAD).text_size(px(TEXT_BASE)).font_weight(FontWeight::BOLD).child(bold))
            .child(div().text_size(px(TEXT_SM)).text_color(muted()).child(rest.trim_start_matches(['.', '。', ' ']).to_string()));
        let buttons = acts(bar).into_iter().enumerate().map(|(i, act)| {
            let kind = if matches!(act, Act::Off | Act::Half | Act::Play | Act::Check) { Btn::Primary } else { Btn::Ghost };
            // a press under way holds what switches mods; the bar can still be put away
            let held = pressed && !matches!(act, Act::Hide | Act::Report | Act::Check);
            let button = btn(("huntAct", i), kind, Size::Sm, None, label(act, one))
                .when(held, |d| d.opacity(0.5).cursor_default())
                .when(!held, |d| d.on_click(cx.listener(move |this, _, window, cx| this.hunt_pressed(act, window, cx))));
            button.into_any_element()
        });
        let buttons: Vec<_> = buttons.collect();
        Some(
            framed_bar(ic, colour, words.when(!short, |d| d.flex_1().min_w_0()), buttons)
                .id("huntBar")
                .absolute()
                .right(px(18. - 40. * (1. - shown)))
                .bottom(px(if self.update_shown() { 60. + 80. } else { 60. }))
                // the words are a sentence or three: they wrap rather than run off the window
                .when(!short, |d| d.w(px((f32::from(window.viewport_size().width) - 36.).min(960.))))
                .opacity(shown)
                .occlude()
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hunt(step: u64, pool: u64) -> Value {
        json!({ "step": step, "pool": pool, "found": null })
    }

    fn exit(suspects: Value, foreign: Value) -> Value {
        json!({ "seconds": 12, "suspects": suspects, "foreignPaks": foreign })
    }

    #[test]
    fn new_mods_are_the_first_suspects_then_other_programs_then_the_hunt() {
        let of = |v: Value| Bar::Exit(Exit::from(&v, false));
        let new = of(exit(json!([{ "id": "a", "name": "Alpha" }]), json!(["pak10_dir.vpk"])));
        assert_eq!(acts(&new), [Act::Off, Act::Report, Act::Hide]);
        assert!(look(&new).2.contains("Alpha") && !look(&new).2.contains("pak10"));
        let foreign = of(exit(json!([]), json!(["pak10_dir.vpk"])));
        assert!(look(&foreign).2.contains("pak10_dir.vpk"));
        assert_eq!(acts(&foreign), [Act::Half, Act::Report, Act::Hide]);
        let none = of(json!({ "seconds": 12, "suspects": [] }));
        assert_eq!(acts(&none), [Act::Half, Act::Report, Act::Hide]);
        assert!(look(&none).1.contains("12"));
    }

    #[test]
    fn what_dota_said_names_the_mod_the_other_program_or_the_game_itself() {
        let of = |fatal: Value, suspects: Value, foreign: Value| {
            let mut v = exit(suspects, foreign);
            v["fatal"] = fatal;
            Bar::Exit(Exit::from(&v, false))
        };
        let mine = of(json!({ "text": "FATAL ERROR: x", "broken": null }), json!([{ "id": "a", "name": "Alpha" }]), json!([]));
        assert!(look(&mine).2.contains("Alpha"));
        assert_eq!(acts(&mine), [Act::Off, Act::Report, Act::Hide]);
        let game = of(json!({ "text": "FATAL ERROR: x", "broken": "rendersystemdx11.dll" }), json!([]), json!([]));
        assert!(look(&game).2.contains("rendersystemdx11.dll"));
        assert_eq!(acts(&game), [Act::Check, Act::Report, Act::Hide], "no mod is hunted for a damaged game");
        let unknown = of(json!({ "text": "FATAL ERROR: out of memory", "broken": null }), json!([]), json!([]));
        assert!(look(&unknown).2.contains("out of memory"));
        let Bar::Exit(e) = &unknown else { unreachable!() };
        assert!(e.note().contains("out of memory"), "the report starts with it too");
    }

    #[test]
    fn a_long_list_of_suspects_is_cut_and_counted() {
        let names = ["a", "b", "c", "d", "e"];
        let said = quoted(names.into_iter(), 3);
        assert!(said.starts_with("«a», «b», «c» ") && said.contains('2') && !said.contains("«d»"));
        assert_eq!(quoted(names[..3].iter().copied(), 3), "«a», «b», «c»");
    }

    #[test]
    fn the_hunt_goes_step_by_step_to_the_culprit_and_leaves_with_its_bar() {
        let mut ui = Ui::default();
        ui.exited(&exit(json!([]), json!([])));
        ui.pressed = true;
        ui.stepped(&hunt(1, 8));
        assert!(ui.hunting() && !ui.pressed);
        assert_eq!(acts(ui.bar.as_ref().unwrap()), [Act::Play, Act::Back, Act::Hide]);
        // closed early again: no second hunt is offered over the one under way
        ui.exited(&exit(json!([]), json!([])));
        assert_eq!(acts(ui.bar.as_ref().unwrap()), [Act::Report, Act::Hide]);
        ui.stepped(&hunt(2, 4));
        let (_, bold, rest) = look(ui.bar.as_ref().unwrap());
        assert!(bold.contains('2') && rest.contains('4'));
        ui.stepped(&json!({ "step": 4, "on": 0, "pool": 1, "total": 8, "found": { "id": "x", "name": "Bad" } }));
        assert!(!ui.hunting());
        assert_eq!(acts(ui.bar.as_ref().unwrap()), [Act::Done]);
        assert!(look(ui.bar.as_ref().unwrap()).1.contains("Bad"));
        ui.stepped(&Value::Null);
        assert!(ui.bar.is_none() && ui.hunt.is_none());
    }

    #[test]
    fn a_hidden_hunt_is_still_a_hunt() {
        let mut ui = Ui::default();
        ui.stepped(&hunt(1, 8));
        ui.show(None);
        assert!(ui.bar.is_none() && ui.hunting());
    }

    #[test]
    fn the_report_starts_with_what_the_app_saw() {
        let e = Exit::from(&exit(json!([{ "id": "a", "name": "Alpha" }, { "id": "b", "name": "Beta" }]), json!([])), false);
        assert!(e.note().contains("12") && e.note().contains("Alpha, Beta") && e.note().ends_with("\n\n"));
    }
}
