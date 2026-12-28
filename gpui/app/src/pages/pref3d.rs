//! Where the 3D view opens by itself, where on a press, and where never (the `preview3d` setting).
//!
//! One switch turns 3D off everywhere: no stage is drawn, so hero3d.rs closes the GPU and its
//! memory goes back (GONE_AFTER). Under it each place has its own way of opening. A press in the
//! view itself (hide, or show) holds for the one mod or hero it was pressed on and is forgotten
//! when another is opened, so the setting stays what the player chose.

use gpui::{div, prelude::*, AnyElement, Context, Div, Window};
use serde_json::{json, Value};

use crate::{Shell, L};

use super::settings::{row, row_first, section};
use super::widgets::{btn, seg_button, seg_group, toggle_sw, Btn, Choice, Part, Size};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Place {
    /// the mod window's stage
    Catalog,
    /// the hero on the Items screen
    Hero,
    /// the hero in the recolour window
    Paint,
    /// the map of the workshop's own map
    Map,
    /// the effects editor's stage
    Effects,
}

impl Place {
    pub const ALL: [Place; 5] = [Place::Catalog, Place::Hero, Place::Paint, Place::Map, Place::Effects];

    pub fn key(self) -> &'static str {
        match self {
            Place::Catalog => "catalog",
            Place::Hero => "hero",
            Place::Paint => "paint",
            Place::Map => "map",
            Place::Effects => "effects",
        }
    }

    pub fn label(self) -> String {
        match self {
            Place::Catalog => L!("Окно мода в каталоге"),
            Place::Hero => L!("Герой в «Предметах»"),
            Place::Paint => L!("Перекраска героя"),
            Place::Map => L!("Своя карта"),
            Place::Effects => L!("Редактор эффектов"),
        }
    }

    fn index(self) -> usize {
        self as usize
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Open {
    /// as soon as the place is opened
    Auto,
    /// on the place's "3D" button
    Button,
    /// never: no button either
    Off,
}

impl Open {
    pub const ALL: [Open; 3] = [Open::Auto, Open::Button, Open::Off];

    pub fn key(self) -> &'static str {
        match self {
            Open::Auto => "auto",
            Open::Button => "button",
            Open::Off => "off",
        }
    }

    fn parse(s: &str) -> Option<Open> {
        Open::ALL.into_iter().find(|o| o.key() == s)
    }

    pub fn label(self) -> String {
        match self {
            Open::Auto => L!("Сразу"),
            Open::Button => L!("По кнопке"),
            Open::Off => L!("Выкл"),
        }
    }
}

/// How many of the stage's pixels the 3D view draws; the window stretches the frame over the rest.
/// People with weak video cards asked for it as for Dota's own "render quality".
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Quality {
    Full,
    Medium,
    Fast,
}

impl Quality {
    pub const ALL: [Quality; 3] = [Quality::Full, Quality::Medium, Quality::Fast];

    pub fn key(self) -> &'static str {
        match self {
            Quality::Full => "full",
            Quality::Medium => "medium",
            Quality::Fast => "fast",
        }
    }

    pub fn label(self) -> String {
        match self {
            Quality::Full => L!("Чёткая"),
            Quality::Medium => L!("Средняя"),
            Quality::Fast => L!("Быстрая"),
        }
    }

    /// The part of the stage's width and height that is drawn: 70 % is half the pixels, 50 % a quarter.
    pub fn part(self) -> f32 {
        match self {
            Quality::Full => 1.,
            Quality::Medium => 0.7,
            Quality::Fast => 0.5,
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Prefs3d {
    /// 3D anywhere at all
    pub on: bool,
    pub quality: Quality,
    /// the pets of the worn items beside the hero, as on the game's page
    pub pets: bool,
    open: [Open; 5],
}

impl Default for Prefs3d {
    fn default() -> Self {
        Prefs3d { on: true, quality: Quality::Full, pets: true, open: [Open::Auto; 5] }
    }
}

impl Prefs3d {
    /// Out of `settings:get`. Before this setting there was only `modPreview3d`, the mod
    /// window's switch, which the Electron app still reads and writes: it stands for the catalog.
    pub fn from_settings(v: &Value) -> Prefs3d {
        let mut p = Prefs3d::default();
        let saved = &v["preview3d"];
        if saved.is_object() {
            p.on = saved["on"].as_bool().unwrap_or(true);
            p.quality = Quality::ALL.into_iter().find(|q| Some(q.key()) == saved["quality"].as_str()).unwrap_or(Quality::Full);
            p.pets = saved["pets"].as_bool().unwrap_or(true);
            for place in Place::ALL {
                if let Some(o) = saved[place.key()].as_str().and_then(Open::parse) {
                    p.open[place.index()] = o;
                }
            }
        } else if v["modPreview3d"] == false {
            p.open[Place::Catalog.index()] = Open::Off;
        }
        p
    }

    pub fn to_json(&self) -> Value {
        let mut o = serde_json::Map::new();
        o.insert("on".into(), json!(self.on));
        o.insert("quality".into(), json!(self.quality.key()));
        o.insert("pets".into(), json!(self.pets));
        for place in Place::ALL {
            o.insert(place.key().into(), json!(self.open[place.index()].key()));
        }
        Value::Object(o)
    }

    /// Whether 3D opens somewhere without a press.
    pub fn by_itself(&self) -> bool {
        Place::ALL.into_iter().any(|p| self.open(p) == Open::Auto)
    }

    /// Every place that opened by itself opens on a press; one turned off stays off.
    fn on_a_press(mut self) -> Prefs3d {
        for o in self.open.iter_mut().filter(|o| **o == Open::Auto) {
            *o = Open::Button;
        }
        self
    }

    /// How the place opens as set, whatever the main switch says.
    pub fn chosen(&self, place: Place) -> Open {
        self.open[place.index()]
    }

    /// How the place opens now.
    pub fn open(&self, place: Place) -> Open {
        if self.on {
            self.chosen(place)
        } else {
            Open::Off
        }
    }

    pub fn set(&mut self, place: Place, open: Open) {
        self.open[place.index()] = open;
    }

    /// The main switch on, and this place no longer off: the others go by their own choice.
    fn turned_on(&self, place: Place) -> Prefs3d {
        let mut p = Prefs3d { on: true, ..self.clone() };
        if p.chosen(place) == Open::Off {
            p.set(place, Open::Auto);
        }
        p
    }
}

/// The presses made in the views themselves.
#[derive(Default)]
pub struct Once3d {
    /// per place: the subject pressed on, and whether it is shown
    pressed: Vec<(Place, String, bool)>,
    /// the place and subject on the stage now, for its tools
    pub on_stage: Option<(Place, String)>,
}

impl Once3d {
    fn get(&self, place: Place, subject: &str) -> Option<bool> {
        self.pressed.iter().find(|p| p.0 == place && p.1 == subject).map(|p| p.2)
    }

    fn set(&mut self, place: Place, subject: &str, shown: bool) {
        // one subject per place is remembered: opening another forgets the press
        self.pressed.retain(|p| p.0 != place);
        self.pressed.push((place, subject.to_string(), shown));
    }
}

/// The id of the "Show in 3D" button of each place, for the window's drivers and tests.
fn open_id(place: Place) -> (&'static str, usize) {
    ("preview3dOpen", place.index())
}

impl Shell {
    /// Whether `place` draws `subject` in 3D now.
    pub(super) fn show3d(&self, place: Place, subject: &str) -> bool {
        if self.off("preview3d").is_some() || (place == Place::Map && self.off("map").is_some()) {
            return false;
        }
        match self.settings.preview3d.open(place) {
            Open::Off => false,
            open => self.once3d.get(place, subject).unwrap_or(open == Open::Auto),
        }
    }

    /// The stage a place draws: the 3D view from `stage` when it is to be shown, else the
    /// picture, with the button that shows it in 3D unless 3D is off there.
    pub(super) fn gate3d(
        &mut self,
        place: Place,
        subject: &str,
        picture: AnyElement,
        window: &mut Window,
        cx: &mut Context<Self>,
        stage: impl FnOnce(&mut Self, AnyElement, &mut Window, &mut Context<Self>) -> AnyElement,
    ) -> AnyElement {
        if let Some(note) = self.off("preview3d").or_else(|| (place == Place::Map).then(|| self.off("map")).flatten()) {
            return div()
                .size_full()
                .relative()
                .flex()
                .items_center()
                .justify_center()
                .child(picture)
                .child(div().absolute().left_3().right_3().bottom_3().flex().justify_center().child(crate::switches::off_badge(note)))
                .into_any_element();
        }
        if self.show3d(place, subject) {
            self.once3d.on_stage = Some((place, subject.to_string()));
            return stage(self, picture, window, cx);
        }
        let subject = subject.to_string();
        // turned off, the view says so: a player who forgot the switch takes the 3D for broken
        let show = if self.settings.preview3d.open(place) == Open::Off {
            btn(open_id(place), Btn::Plain, Size::Sm, Some("view_in_ar"), L!("3D выключено. Включить")).on_click(cx.listener(move |this, _, _, cx| {
                this.once3d.set(place, &subject, true);
                this.set_prefs3d(this.settings.preview3d.turned_on(place), cx);
            }))
        } else {
            btn(open_id(place), Btn::Primary, Size::Sm, Some("view_in_ar"), L!("Показать в 3D")).on_click(cx.listener(move |this, _, _, cx| {
                this.once3d.set(place, &subject, true);
                cx.notify();
            }))
        };
        div()
            .size_full()
            .relative()
            .flex()
            .items_center()
            .justify_center()
            .child(picture)
            .child(div().absolute().left_3().right_3().bottom_3().flex().justify_center().child(show))
            .into_any_element()
    }

    /// The stage's own 3D switch: hides the view for this subject, and its menu sets how the
    /// place opens from now on, or turns 3D off everywhere.
    pub(super) fn tools3d(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (place, subject) = self.once3d.on_stage.clone()?;
        let now = self.settings.preview3d.chosen(place);
        let choices = vec![
            Choice { value: "hide".into(), label: L!("Скрыть 3D") },
            Choice { value: "auto".into(), label: L!("Открывать сразу") },
            Choice { value: "button".into(), label: L!("Открывать по кнопке") },
            Choice { value: "off".into(), label: L!("Не показывать здесь") },
            Choice { value: "all".into(), label: L!("Выключить 3D везде") },
        ];
        let pick = move |this: &mut Self, value: String, cx: &mut Context<Self>| {
            let mut prefs = this.settings.preview3d.clone();
            match value.as_str() {
                "hide" => {
                    this.once3d.set(place, &subject, false);
                    return cx.notify();
                }
                "all" => prefs.on = false,
                v => prefs.set(place, Open::parse(v).unwrap_or(Open::Auto)),
            }
            this.set_prefs3d(prefs, cx);
        };
        Some(self.dropdown(MENU, "view_in_ar", now.key(), None, Some(String::new()), choices, pick, cx))
    }

    /// The answer to a video driver that crashes on 3D: no view opens until it is asked for.
    pub fn open_3d_on_a_press(&mut self, cx: &mut Context<Self>) {
        self.set_prefs3d(self.settings.preview3d.clone().on_a_press(), cx);
    }

    /// Keep the new way 3D opens, and `modPreview3d` beside it for the Electron app.
    pub(super) fn set_prefs3d(&mut self, prefs: Prefs3d, cx: &mut Context<Self>) {
        let before = std::mem::replace(&mut self.settings.preview3d, prefs.clone());
        let catalog = prefs.open(Place::Catalog) != Open::Off;
        if let Some(t) = self.settings.toggles.iter_mut().find(|t| t.key == "modPreview3d") {
            t.on = catalog;
        }
        cx.notify();
        self.call("settings:set", vec![json!("preview3d"), prefs.to_json()], cx, move |this, r, cx| match r {
            Ok(_) => {
                this.call("settings:set", vec![json!("modPreview3d"), json!(catalog)], cx, |_, _, _| {});
            }
            Err(e) => {
                this.settings.preview3d = before;
                this.toast(e, crate::chrome::ToastKind::Error, cx);
            }
        });
    }
}

const MENU: &str = "preview3dMenu";

impl Shell {
    /// Settings, "3D-превью": the main switch, then how each place opens.
    pub fn settings_3d(&mut self, cx: &mut Context<Self>) -> Div {
        let prefs = self.settings.preview3d.clone();
        let main = div().id("preview3dToggle").cursor_pointer().child(toggle_sw(prefs.on, false)).on_click(cx.listener({
            let prefs = prefs.clone();
            move |this, _, _, cx| {
                let mut p = prefs.clone();
                p.on = !p.on;
                this.set_prefs3d(p, cx);
            }
        }));
        let hint = L!("Выключено: нигде нет 3D, вместо него картинки, и видеокарта с памятью (около 1 ГБ) свободны. «По кнопке»: картинка и кнопка «Показать в 3D». В самом 3D есть кнопка, чтобы скрыть его один раз, и меню, чтобы поменять это здесь.");
        let mut s = section("view_in_ar", L!("3D-превью")).child(row_first(L!("3D-превью"), hint).child(main));
        let group = Quality::ALL.into_iter().fold(seg_group(), |g, quality| {
            let ic = match quality {
                Quality::Full => "high_quality",
                Quality::Medium => "tune",
                Quality::Fast => "speed",
            };
            let b = seg_button(("preview3dQuality", quality as usize), ic, quality.label(), prefs.quality == quality, Part::of(quality as usize, Quality::ALL.len()));
            g.child(b.when(prefs.on, |b| {
                let prefs = prefs.clone();
                b.on_click(cx.listener(move |this, _, _, cx| this.set_prefs3d(Prefs3d { quality, ..prefs.clone() }, cx)))
            }))
        });
        let hint = L!("Если 3D тормозит, выбери «Быструю»: картинка мягче, зато видеокарта рисует вчетверо меньше точек.");
        s = s.child(row(L!("Качество картинки"), hint).child(div().when(!prefs.on, |d| d.opacity(0.45)).child(group)));
        for place in Place::ALL {
            let now = prefs.chosen(place);
            let group = Open::ALL.into_iter().fold(seg_group(), |g, open| {
                let ic = match open {
                    Open::Auto => "play_arrow",
                    Open::Button => "touch_app",
                    Open::Off => "block",
                };
                let id = ("preview3dOpenAs", place as usize * 3 + open as usize);
                let b = seg_button(id, ic, open.label(), now == open, Part::of(Open::ALL.iter().position(|o| *o == open).unwrap_or(0), Open::ALL.len()));
                g.child(b.when(prefs.on, |b| {
                    let prefs = prefs.clone();
                    b.on_click(cx.listener(move |this, _, _, cx| {
                        let mut p = prefs.clone();
                        p.set(place, open);
                        this.set_prefs3d(p, cx);
                    }))
                }))
            });
            let group = div().when(!prefs.on, |d| d.opacity(0.45)).child(group);
            s = s.child(row(place.label(), "").child(group));
        }
        let pets = div().id("preview3dPets").when(!prefs.on, |d| d.opacity(0.45)).child(toggle_sw(prefs.pets, !prefs.on)).when(prefs.on, |d| {
            let prefs = prefs.clone();
            d.cursor_pointer().on_click(cx.listener(move |this, _, _, cx| this.set_prefs3d(Prefs3d { pets: !prefs.pets, ..prefs.clone() }, cx)))
        });
        s = s.child(row(L!("Питомцы рядом с героем"), L!("Если надетая вещь приводит питомца, он стоит рядом, как на странице героя в Dota.")).child(pets));
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_old_switch_stands_for_the_catalog() {
        let p = Prefs3d::from_settings(&json!({ "modPreview3d": false }));
        assert!(p.on);
        assert_eq!(p.open(Place::Catalog), Open::Off);
        assert_eq!(p.open(Place::Hero), Open::Auto);
        // once the new setting is there it wins
        let p = Prefs3d::from_settings(&json!({ "modPreview3d": false, "preview3d": { "catalog": "button" } }));
        assert_eq!(p.open(Place::Catalog), Open::Button);
        assert_eq!(p.quality, Quality::Full);
    }

    #[test]
    fn a_press_opens_every_place_but_the_ones_turned_off() {
        let mut p = Prefs3d::default();
        p.set(Place::Map, Open::Off);
        assert!(p.by_itself());
        let p = p.on_a_press();
        assert!(!p.by_itself());
        assert_eq!((p.open(Place::Hero), p.open(Place::Map)), (Open::Button, Open::Off));
        assert!(!Prefs3d { on: false, ..Prefs3d::default() }.by_itself(), "3D is off everywhere");
    }

    #[test]
    fn the_main_switch_turns_every_place_off_and_keeps_them() {
        let mut p = Prefs3d::default();
        p.set(Place::Paint, Open::Button);
        p.quality = Quality::Fast;
        p.pets = false;
        p.on = false;
        assert!(Place::ALL.iter().all(|&pl| p.open(pl) == Open::Off));
        assert_eq!(p.chosen(Place::Paint), Open::Button);
        let back = Prefs3d::from_settings(&json!({ "preview3d": p.to_json() }));
        assert_eq!(back, p);
        let kept = mm_core::channel_args::check_args("settings:set", &[json!("preview3d"), p.to_json()]);
        assert_eq!(kept, None, "the core keeps what the window writes");
    }

    #[test]
    fn a_press_holds_for_one_subject() {
        let mut once = Once3d::default();
        once.set(Place::Hero, "npc_dota_hero_axe", false);
        assert_eq!(once.get(Place::Hero, "npc_dota_hero_axe"), Some(false));
        once.set(Place::Hero, "npc_dota_hero_lina", true);
        assert_eq!(once.get(Place::Hero, "npc_dota_hero_axe"), None);
        assert_eq!(once.get(Place::Catalog, "npc_dota_hero_lina"), None);
    }
}
