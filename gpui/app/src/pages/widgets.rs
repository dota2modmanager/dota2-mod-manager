//! The small controls the pages share (styles/controls.css): the dropdown (ui/Dropdown.tsx), the
//! filter chip (`.fchip`), the two-way switch of a layout (`.layout-toggle`) and the toolbar's box.

use gpui::{anchored, deferred, div, prelude::*, px, AnyElement, Context, Div, FontWeight, SharedString, Stateful};

use crate::feel::Lit;
use crate::icons::icon;
use crate::feel::Comes;
use crate::theme::*;
use crate::{Shell, L};

/// One choice of a dropdown: what it sets, and what it reads.
pub struct Choice {
    pub value: String,
    pub label: String,
}

/// `.view-title`: a page's name.
pub fn view_title(t: impl Into<SharedString>) -> Div {
    div().font_family(HEAD).text_size(px(24.)).font_weight(FontWeight::EXTRA_BOLD).child(t.into())
}

/// What a `.btn` is dressed as.
#[derive(Clone, Copy, PartialEq)]
pub enum Btn {
    Plain,
    Primary,
    Danger,
    DangerSolid,
    Ghost,
}

/// Its size: `.btn`, `.btn-sm`, `.btn-xs`.
#[derive(Clone, Copy, PartialEq)]
pub enum Size {
    Md,
    Sm,
    Xs,
}

/// The box of a window the app puts up by itself: the theme's colours run round it as a thin frame.
/// Its parts stand one under another, and one that may scroll gives way when the window is low.
pub fn framed(id: &'static str, width: f32, parts: Vec<gpui::AnyElement>) -> Stateful<Div> {
    let p = palette();
    div()
        .id(id)
        .w(px(width))
        .max_w(gpui::relative(0.94))
        .max_h(gpui::relative(0.92))
        .flex()
        .flex_col()
        .p(px(2.))
        .rounded(px(RADIUS_LG))
        .bg(gpui::linear_gradient(135., gpui::linear_color_stop(p.primary, 0.), gpui::linear_color_stop(alpha(p.accent, 0.35), 1.)))
        .shadow(vec![light_of(gpui::rgba(0x00000099), 0., 24., 60.), light_of(alpha(p.primary, 0.28), 0., 0., 70.)])
        // a press in the box is not one on the overlay behind it, which closes the window
        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(|_, _, cx| cx.stop_propagation())
        .child(div().flex().flex_col().flex_grow(1.).min_h_0().rounded(px(RADIUS_LG - 2.)).bg(surface_solid()).children(parts))
}

/// The coloured head of a `framed` box: a small line, a large title, and `ghost` faint behind them,
/// placed by its own `right` and `top`.
pub fn band(ghost: Div, ic: &str, small: String, title: String) -> Div {
    div()
        .relative()
        .flex_none()
        .overflow_hidden()
        .px(px(30.))
        .pt(px(24.))
        .pb(px(20.))
        .rounded_t(px(RADIUS_LG - 2.))
        .bg(gpui::linear_gradient(100., gpui::linear_color_stop(alpha(primary(), 0.26), 0.), gpui::linear_color_stop(alpha(accent(), 0.05), 1.)))
        .border_b_1()
        .border_color(alpha(primary(), 0.25))
        .child(ghost.absolute().text_color(alpha(primary(), 0.08)))
        .when(!small.is_empty(), |d| {
            d.child(div().flex().items_center().gap(px(6.)).text_size(px(TEXT_SM)).font_weight(FontWeight::SEMIBOLD).text_color(primary()).child(icon(ic, 16.)).child(small))
        })
        .child(
            div()
                .font_family(HEAD)
                .font_weight(FontWeight::EXTRA_BOLD)
                .text_size(px(if title.chars().count() > 24 { TEXT_XL } else { 34. }))
                .line_height(gpui::relative(1.25))
                .child(title),
        )
}

/// A `framed` box with a `band` of its own icon, what it says, and its buttons along the bottom.
pub fn headed(id: &'static str, width: f32, ic: &str, title: String, sub: String, body: Vec<AnyElement>, buttons: Vec<AnyElement>) -> Stateful<Div> {
    let ghost = div().right(px(22.)).top(px(-22.)).child(icon(ic, 150.));
    let head = band(ghost, ic, String::new(), title)
        // clear of the icon behind it
        .when(!sub.is_empty(), |d| d.child(div().mt(px(4.)).pr(px(130.)).text_size(px(14.)).text_color(muted()).child(sub)));
    let body = div().id(SharedString::from(format!("{id}Body"))).min_h_0().overflow_y_scroll().px(px(30.)).py(px(22.)).flex().flex_col().gap(px(14.)).children(body);
    let mut parts = vec![head.into_any_element(), body.into_any_element()];
    if !buttons.is_empty() {
        parts.push(foot(buttons).into_any_element());
    }
    framed(id, width, parts)
}

/// The buttons of a `framed` box, off its words by a line.
pub fn foot(buttons: Vec<AnyElement>) -> Div {
    div().flex_none().flex().justify_end().flex_wrap().gap(px(10.)).px(px(30.)).py(px(16.)).border_t_1().border_color(border()).children(buttons)
}

/// An icon on a square of its colour.
pub fn tile(ic: &str, size: f32, colour: gpui::Rgba) -> Div {
    div().size(px(size)).flex_none().rounded(px(size * 0.3)).bg(alpha(colour, 0.18)).flex().items_center().justify_center().child(icon(ic, size * 0.55).text_color(colour))
}

/// The bar that comes up in the corner (a new version, a game that closed): the frame of `framed`,
/// one line high.
pub fn framed_bar(ic: &str, colour: gpui::Rgba, words: Div, buttons: Vec<AnyElement>) -> Div {
    div()
        .p(px(1.5))
        .rounded(px(RADIUS_LG))
        .bg(gpui::linear_gradient(135., gpui::linear_color_stop(colour, 0.), gpui::linear_color_stop(alpha(colour, 0.35), 1.)))
        .shadow(vec![light_of(shadow_ink(0.55), 0., 10., 34.), light_of(alpha(colour, 0.28), 0., 0., 50.)])
        .text_color(text())
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(14.))
                .px(px(18.))
                .py(px(14.))
                .rounded(px(RADIUS_LG - 1.5))
                .bg(surface_solid())
                .child(tile(ic, 40., colour))
                .child(words)
                .children(buttons),
        )
}

/// `.btn` (controls.css): a pill with an icon and a word.
pub fn btn(id: impl Into<gpui::ElementId>, kind: Btn, size: Size, ic: Option<&str>, label: impl Into<SharedString>) -> Stateful<Div> {
    let (py, pxx, ts, ics) = match size {
        Size::Md => (9., 18., 13.5, 16.),
        Size::Sm => (6., 13., 12.5, 16.),
        Size::Xs => (4., 10., 12., 15.),
    };
    let d = div()
        .id(id)
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .gap(px(7.))
        .py(px(py))
        .px(px(pxx))
        .rounded_full()
        .border_1()
        .text_size(px(ts))
        .line_height(px(ts * 1.25))
        .font_weight(FontWeight::SEMIBOLD)
        .whitespace_nowrap()
        .cursor_pointer()
        .active(|s| s.opacity(0.82))
        .relative();
    // under the words, so it goes in before them
    let veil = |bg, edge| crate::feel::veil(bg, edge, None);
    let words = |d: Stateful<Div>| d.children(ic.map(|i| icon(i, ics))).child(label.into());
    let d = match kind {
        Btn::Plain => d.bg(surface()).border_color(border()).text_color(text()).child(veil(surface_hover(), Some(border_strong()))),
        Btn::Primary => {
            let d = d
                .bg(primary())
                .border_color(gpui::transparent_black())
                .text_color(on_primary())
                .shadow(vec![shadow_of(primary_glow(), 0., 6., 22.)])
                // themes.css: RGB, Plasma and Toxic light their main buttons from behind
                .children(crate::theme_fx::button_light(palette()));
            d.child(veil(alpha(white(), 0.22), None))
        }
        Btn::Danger => d.bg(surface()).border_color(border()).text_color(danger()).child(veil(alpha(danger(), 0.13), Some(danger()))),
        Btn::DangerSolid => d.bg(danger()).border_color(gpui::transparent_black()).text_color(gpui::rgb(0x690005)).child(veil(alpha(white(), 0.22), None)),
        Btn::Ghost => d.border_color(gpui::transparent_black()).text_color(muted()).hover(|s| s.text_color(text())).child(veil(surface(), None)),
    };
    words(d)
}

/// `.studio-new`, `.md-new`: "New", on what the player has not opened yet.
pub fn new_tag() -> Div {
    div()
        .flex_none()
        .px_2()
        .rounded_full()
        .bg(primary())
        .text_color(on_primary())
        .text_size(px(TEXT_XS))
        .font_weight(FontWeight::SEMIBOLD)
        .line_height(px(18.))
        .whitespace_nowrap()
        .child(L!("Новое"))
}

/// A list this long gets a search field on its own (ui/dropdown-logic.ts SEARCH_FROM).
const SEARCH_FROM: usize = 12;

/// The choices whose label holds the query, case aside; an empty one keeps them all.
fn filter_choices(choices: Vec<Choice>, query: &str) -> Vec<Choice> {
    let q = query.trim().to_lowercase();
    if q.is_empty() { choices } else { choices.into_iter().filter(|c| c.label.to_lowercase().contains(&q)).collect() }
}

/// The arrow of something that opens: it turns from `shut` to `opened`, in quarters of a circle
/// clockwise from pointing down.
pub fn chevron(open: bool, shut: f32, opened: f32, size: f32, colour: gpui::Rgba) -> AnyElement {
    crate::feel::slid("chevron", f32::from(u8::from(open)), move |t| {
        let turn = gpui::radians((shut + (opened - shut) * t) * std::f32::consts::FRAC_PI_2);
        gpui::svg().path("chevron.svg").size(px(size)).flex_none().text_color(colour).with_transformation(gpui::Transformation::rotate(turn)).into_any_element()
    })
    .into_any_element()
}

/// `.lib-check`: a tick box, with the dash of "some of them".
pub fn check_box(on: bool, some: bool) -> Div {
    div()
        .size(px(18.))
        .flex_none()
        .rounded(px(6.))
        .border(px(1.5))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .border_color(if on || some { primary() } else { border_strong() })
        .bg(surface())
        .when(!(on || some), |d| d.hover(|s| s.border_color(primary())))
        // the fill grows out of the middle, and the tick with it
        .child(crate::feel::slid("tick", f32::from(u8::from(on || some)), move |t| {
            let mark = match (on, some) {
                (true, _) => Some(icon("check", 14. * t.max(0.01)).text_color(on_primary()).font_weight(FontWeight::BOLD).into_any_element()),
                (_, true) => Some(div().w(px(9. * t)).h(px(2.)).rounded(px(1.)).bg(on_primary()).into_any_element()),
                _ => None,
            };
            let side = 15. * t;
            div()
                .size(px(side))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(4.5 * t))
                .bg(alpha(primary(), t.min(1.)))
                .children(mark)
                .into_any_element()
        }))
}

/// `.toggle` (library.css): the row's switch, lit in the theme's colour when on.
pub fn toggle_sw(on: bool, small: bool) -> Div {
    let (w, h, k) = if small { (34., 19., 13.) } else { (40., 22., 16.) };
    div()
        .relative()
        .w(px(w))
        .h(px(h))
        .flex_none()
        .rounded_full()
        .cursor_pointer()
        .when(on, |d| d.shadow(vec![shadow_of(primary_glow(), 0., 0., 12.)]))
        .child(crate::feel::slid("knob", f32::from(u8::from(on)), move |t| {
            div()
                .size_full()
                .rounded_full()
                .border_1()
                .border_color(mix(primary(), t, border_strong()))
                .bg(mix(primary(), t, surface_hover()))
                .child(div().absolute().top(px((h - k) / 2. - 1.)).left(px(2. + (w - k - 6.) * t)).size(px(k)).rounded_full().bg(mix(on_primary(), t, muted())))
                .into_any_element()
        }))
}

/// `.toolbar`: the box the controls over a grid sit in.
pub fn toolbar() -> Div {
    div()
        .mb_4()
        .py(px(11.))
        .px(px(14.))
        .bg(surface())
        .border_1()
        .border_color(border())
        .rounded(px(RADIUS_LG))
        .flex()
        .flex_col()
}

/// `.tb-line .sep`
pub fn sep() -> Div {
    div().w(px(1.)).h(px(22.)).bg(border())
}

/// `.fchip`: a filter that is on or off.
pub fn fchip(id: impl Into<gpui::ElementId>, ic: Option<&str>, label: impl Into<SharedString>, on: bool) -> Stateful<Div> {
    div()
        .id(id.into())
        .flex()
        .items_center()
        .gap(px(5.))
        .px(px(14.))
        .py(px(6.))
        .rounded_full()
        .border_1()
        .text_size(px(12.))
        .font_weight(FontWeight::SEMIBOLD)
        .cursor_pointer()
        .when(on, |d| d.bg(primary_dim()).border_color(primary()).text_color(primary()).shadow(vec![shadow_of(alpha(primary(), 0.24), 0., 0., 18.)]))
        .when(!on, |d| {
            d.border_color(border()).text_color(muted()).hover(|s| s.text_color(text())).child(crate::feel::veil(surface(), Some(border_strong()), None))
        })
        .active(|s| s.opacity(0.8))
        .children(ic.map(|i| icon(i, 13.)))
        .child(label.into())
}

/// Which end of a switch of several parts a part is: only the switch's own ends are round, and the
/// line between two parts is straight on both sides.
#[derive(Clone, Copy, PartialEq)]
pub enum Part {
    First,
    Middle,
    Last,
    /// the only one: round on both sides
    Whole,
}

impl Part {
    /// The `i`-th of `n` parts.
    pub fn of(i: usize, n: usize) -> Part {
        match i {
            0 if n == 1 => Part::Whole,
            0 => Part::First,
            i if i + 1 == n => Part::Last,
            _ => Part::Middle,
        }
    }

    pub fn round<T: gpui::Styled>(self, d: T) -> T {
        match self {
            Part::First => d.rounded_l_full(),
            Part::Middle => d,
            Part::Last => d.rounded_r_full(),
            Part::Whole => d.rounded_full(),
        }
    }

    /// Its light under the pointer. GPUI clips a box to its edges, not to its round ends, so each
    /// part's light has its own.
    pub fn lit(self) -> crate::feel::Felt {
        crate::feel::felt("over", move |t| self.round(div().absolute().size_full().top_0().left_0()).bg(alpha(surface_hover(), t)).into_any_element())
    }
}

/// `.layout-toggle .seg-btn`: one part of a switch of several, `seg_group` holding them.
pub fn seg_button(id: impl Into<gpui::ElementId>, ic: &str, label: impl Into<SharedString>, on: bool, part: Part) -> Stateful<Div> {
    let d = div()
        .id(id.into())
        .relative()
        .flex()
        .items_center()
        .gap_2()
        .py_1()
        .px_4()
        .text_size(px(TEXT_SM))
        .font_weight(FontWeight::SEMIBOLD)
        .cursor_pointer()
        .when(!matches!(part, Part::First | Part::Whole), |d| d.border_l_1().border_color(border()));
    d.child(crate::feel::slid("lit", f32::from(u8::from(on)), move |t| part.round(div().absolute().size_full().top_0().left_0()).bg(alpha(primary_dim(), t)).into_any_element()))
        .when(!on, |d| {
            d.child(crate::feel::felt("over", move |t| part.round(div().absolute().size_full().top_0().left_0()).bg(alpha(surface(), t)).into_any_element()))
                .text_color(muted())
                .hover(|s| s.text_color(text()))
        })
        .when(on, |d| d.text_color(primary()))
        .child(icon(ic, 16.))
        .child(label.into())
}

pub fn seg_group() -> Div {
    div().flex().border_1().border_color(border()).rounded_full()
}

/// Put first into a menu's own box: the menu shuts once the page is scrolled from under it, or it
/// would stay in the air over something else. A scroll inside the menu is its own.
pub fn shuts_on_scroll(shut: impl Fn(&mut Shell, &mut Context<Shell>) + 'static, cx: &Context<Shell>) -> AnyElement {
    let shell = cx.entity().downgrade();
    gpui::canvas(
        |_, _, _| {},
        move |place, _, window, _| {
            window.on_mouse_event(move |e: &gpui::ScrollEvent, phase, _, cx| {
                // before the page takes the scroll: the wheel's glide sends its own (smooth_scroll.rs)
                if phase == gpui::DispatchPhase::Capture && !place.contains(&e.position) {
                    let _ = shell.update(cx, |this, cx| {
                        shut(this, cx);
                        cx.notify();
                    });
                }
            });
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
    .into_any_element()
}

/// A menu that shuts on a scroll, and may scroll itself.
pub fn hung(menu: impl IntoElement, shut: impl Fn(&mut Shell, &mut Context<Shell>) + 'static, cx: &Context<Shell>) -> Div {
    div().relative().child(shuts_on_scroll(shut, cx)).child(menu)
}

/// What stands in the middle of a list the search or the filters left nothing in, with the button
/// that brings it back. `filters`: more than the search's words may be hiding things.
pub fn nothing_found(id: &'static str, filters: bool, clear: impl Fn(&mut Shell, &mut Context<Shell>) + 'static, cx: &Context<Shell>) -> Div {
    let (hint, ic, label) = if filters {
        (L!("Попробуй другое слово или сбрось поиск и фильтры."), "filter_alt_off", L!("Сбросить фильтры"))
    } else {
        (L!("Попробуй другое слово или очисти поиск."), "close", L!("Очистить поиск"))
    };
    div()
        .w_full()
        .flex()
        .flex_col()
        .items_center()
        .gap_2()
        .px_5()
        .py(px(64.))
        .text_center()
        .text_color(muted())
        .child(icon("search_off", 52.).text_color(faint()))
        .child(div().font_family(HEAD).text_size(px(TEXT_XL)).font_weight(FontWeight::BOLD).text_color(text()).child(L!("Ничего не найдено")))
        .child(div().text_size(px(TEXT_BASE)).child(hint))
        .child(btn(id, Btn::Plain, Size::Md, Some(ic), label).mt_2().on_click(cx.listener(move |this, _, _, cx| {
            clear(this, cx);
            cx.notify();
        })))
}

impl Shell {
    /// ui/Dropdown.tsx: a pill showing what is picked (or `display`), opening its menu under it.
    /// `id` names it in `self.open_dropdown`; a pick calls `pick` with the value.
    #[allow(clippy::too_many_arguments)]
    pub fn dropdown(
        &self,
        id: &'static str,
        ic: &str,
        value: &str,
        first: Option<String>,
        display: Option<String>,
        choices: Vec<Choice>,
        pick: impl Fn(&mut Self, String, &mut Context<Self>) + Clone + 'static,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.dropdown_max(id, ic, value, first, display, choices, 220., pick, cx)
    }

    /// Same dropdown with a custom trigger max-width (settings.css `.set-ctl .custom-select-trigger` uses 320px).
    #[allow(clippy::too_many_arguments)]
    pub fn dropdown_max(
        &self,
        id: &'static str,
        ic: &str,
        value: &str,
        first: Option<String>,
        display: Option<String>,
        choices: Vec<Choice>,
        max_w: f32,
        pick: impl Fn(&mut Self, String, &mut Context<Self>) + Clone + 'static,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let open = self.open_dropdown == Some(id);
        let long = choices.len() + usize::from(first.is_some()) >= SEARCH_FROM;
        let filter_on = !value.is_empty() && first.is_some();
        let shown = display.unwrap_or_else(|| {
            choices
                .iter()
                .find(|c| c.value == value)
                .map(|c| c.label.clone())
                .or(first.clone())
                .unwrap_or_default()
        });
        let trigger = div()
            .id(id)
            .max_w(px(max_w))
            .flex()
            .items_center()
            .gap(px(7.))
            .pl(px(12.))
            .pr(px(10.))
            .py(px(6.))
            .rounded_full()
            .border_1()
            .text_size(px(12.5))
            .font_weight(FontWeight::SEMIBOLD)
            .cursor_pointer()
            .map(|d| {
                if filter_on {
                    d.bg(primary_dim()).border_color(primary()).text_color(primary())
                } else if open {
                    d.bg(bg_elev()).border_color(primary()).text_color(text()).shadow(vec![shadow_of(alpha(primary(), 0.18), 0., 0., 14.)])
                } else {
                    d.bg(bg_elev()).border_color(border()).text_color(text()).child(crate::feel::veil(surface(), Some(border_strong()), None))
                }
            })
            .child(icon(ic, 16.).text_color(if filter_on || open { primary() } else { faint() }))
            .child(div().flex_1().min_w_0().truncate().child(shown))
            .child(chevron(open, 0., 2., 18., if filter_on || open { primary() } else { faint() }))
            .on_click(cx.listener(move |this, e: &gpui::ClickEvent, window, cx| {
                // the press of this very click has shut the list: the second click closes it
                if this.drop_shut.take().is_some_and(|(shut, at)| shut == id && gpui::ClickEvent::position(e) == at) {
                    return;
                }
                this.open_dropdown = if this.open_dropdown == Some(id) { None } else { Some(id) };
                if long && this.open_dropdown.is_some() {
                    this.drop_input.update(cx, |i, cx| i.set_text("", cx));
                    let focus = this.drop_input.read(cx).focus_handle.clone();
                    focus.focus(window, cx);
                }
                cx.notify();
            }));
        let menu = open.then(|| {
            let mut items: Vec<Choice> = vec![];
            if let Some(f) = first.clone() {
                items.push(Choice { value: String::new(), label: f });
            }
            items.extend(choices);
            if long {
                items = filter_choices(items, self.drop_input.read(cx).text());
            }
            let search = long.then(|| {
                div()
                    .mb_1()
                    .px_3()
                    .py(px(6.))
                    .flex()
                    .items_center()
                    .gap_2()
                    .border_b_1()
                    .border_color(border())
                    .text_size(px(TEXT_SM))
                    .child(icon("search", 15.).text_color(faint()))
                    .child(div().flex_1().min_w_0().child(self.drop_input.clone()))
            });
            let none = items.is_empty().then(|| div().px_3().py(px(7.)).text_size(px(TEXT_SM)).text_color(faint()).child(L!("Ничего не найдено")));
            deferred(
                anchored().snap_to_window_with_margin(px(8.)).child(hung(
                    div()
                        .id((id, 1usize))
                        // a choice is not also a click on the card under it
                        .occlude()
                        .mt_1()
                        .min_w(px(160.))
                        .max_w(px(290.))
                        .max_h(px(260.))
                        .overflow_y_scroll()
                        .p_1()
                        .rounded(px(RADIUS_SM))
                        .border_1()
                        .border_color(border())
                        .bg(surface_solid())
                        .shadow(vec![shadow_of(shadow_ink(0.55), 0., 10., 34.)])
                        .on_mouse_down_out(cx.listener(move |this, e: &gpui::MouseDownEvent, _, cx| {
                            this.open_dropdown = None;
                            this.drop_shut = Some((id, e.position));
                            cx.notify();
                        }))
                        .comes(id)
                        .children(search)
                        .children(none)
                        .children(items.into_iter().enumerate().map(|(i, c)| {
                            let chosen = c.value == value;
                            let pick = pick.clone();
                            let v = c.value.clone();
                            div()
                                .id((id, 100 + i))
                                .px_3()
                                .py(px(7.))
                                .rounded(px(RADIUS_XS))
                                .flex()
                                .items_center()
                                .gap_2()
                                .text_size(px(TEXT_SM))
                                .cursor_pointer()
                                .text_color(if chosen { primary() } else { text() })
                                .when(chosen, |d| d.bg(primary_dim()))
                                .lit(state_hover(), None)
                                .child(div().flex_1().truncate().child(c.label))
                                .when(chosen, |d| d.child(icon("check", 16.)))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.open_dropdown = None;
                                    pick(this, v.clone(), cx);
                                    cx.notify();
                                }))
                        })),
                    |this, _| this.open_dropdown = None,
                    cx,
                )),
            )
            .with_priority(1)
        });
        // what is anchored takes no room and would open over the trigger: the box puts it below
        div().flex().flex_col().child(trigger).children(menu.map(|m| div().child(m))).into_any_element()
    }
}
