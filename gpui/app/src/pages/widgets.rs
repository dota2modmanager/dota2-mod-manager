//! The small controls the pages share (styles/controls.css): the dropdown (ui/Dropdown.tsx), the
//! filter chip (`.fchip`), the two-way switch of a layout (`.layout-toggle`) and the toolbar's box.

use gpui::{anchored, deferred, div, prelude::*, px, AnyElement, Context, Div, FontWeight, SharedString, Stateful};

use crate::icons::icon;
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
        .children(ic.map(|i| icon(i, ics)))
        .child(label.into());
    match kind {
        Btn::Plain => d
            .bg(surface())
            .border_color(border())
            .text_color(text())
            .hover(|s| s.bg(surface_hover()).border_color(border_strong()).shadow(vec![shadow_of(gpui::rgba(0x05030c66), 0., 4., 16.)])),
        Btn::Primary => {
            let d = d
                .border_color(gpui::transparent_black())
                .text_color(on_primary())
                .shadow(vec![shadow_of(primary_glow(), 0., 6., 22.)])
                // themes.css: RGB, Plasma and Toxic light their main buttons from behind
                .relative()
                .children(palette().glow.map(crate::theme_fx::button_rings));
            if let Some((a, b)) = palette().btn {
                let angle = palette().btn_angle;
                d.bg(gpui::linear_gradient(angle, gpui::linear_color_stop(a, 0.), gpui::linear_color_stop(b, 1.)))
                    .hover(move |s| {
                        s.bg(gpui::linear_gradient(
                            angle,
                            gpui::linear_color_stop(mix(a, 0.88, white()), 0.),
                            gpui::linear_color_stop(mix(b, 0.88, white()), 1.),
                        ))
                    })
            } else {
                d.bg(primary()).hover(|s| s.bg(mix(primary(), 0.88, white())))
            }
        }
        Btn::Danger => d
            .bg(surface())
            .border_color(border())
            .text_color(danger())
            .hover(|s| s.bg(alpha(danger(), 0.13)).border_color(danger())),
        Btn::DangerSolid => d.bg(danger()).border_color(gpui::transparent_black()).text_color(gpui::rgb(0x690005)),
        Btn::Ghost => d
            .border_color(gpui::transparent_black())
            .text_color(muted())
            .hover(|s| s.bg(surface()).text_color(text())),
    }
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
        .when(on || some, |d| d.bg(primary()).border_color(primary()))
        .when(!(on || some), |d| d.bg(surface()).border_color(border_strong()).hover(|s| s.border_color(primary())))
        .when(on, |d| d.child(icon("check", 14.).text_color(white()).font_weight(FontWeight::BOLD)))
        .when(some && !on, |d| d.child(div().w(px(9.)).h(px(2.)).rounded(px(1.)).bg(white())))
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
        .border_1()
        .cursor_pointer()
        .when(on, |d| d.bg(primary()).border_color(primary()).shadow(vec![shadow_of(primary_glow(), 0., 0., 12.)]))
        .when(!on, |d| d.bg(surface_hover()).border_color(border_strong()))
        .child(
            div()
                .absolute()
                .top(px(2.))
                .left(px(if on { w - k - 4. } else { 2. }))
                .size(px(k))
                .rounded_full()
                .bg(if on { white() } else { muted() }),
        )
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
        .when(!on, |d| d.border_color(border()).text_color(muted()).hover(|s| s.border_color(border_strong()).text_color(text()).bg(surface())))
        .children(ic.map(|i| icon(i, 13.)))
        .child(label.into())
}

/// `.layout-toggle .seg-btn`: one half of a two-way switch.
pub fn seg_button(id: impl Into<gpui::ElementId>, ic: &str, label: impl Into<SharedString>, on: bool) -> Stateful<Div> {
    div()
        .id(id.into())
        .flex()
        .items_center()
        .gap_2()
        .py_1()
        .px_4()
        // GPUI clips the group to its box, not its round ends: the segment rounds its own lit part
        .rounded_full()
        .text_size(px(TEXT_SM))
        .font_weight(FontWeight::SEMIBOLD)
        .cursor_pointer()
        .when(on, |d| d.bg(primary_dim()).text_color(primary()))
        .when(!on, |d| d.text_color(muted()).hover(|s| s.text_color(text()).bg(surface())))
        .child(icon(ic, 16.))
        .child(label.into())
}

pub fn seg_group() -> Div {
    div().flex().border_1().border_color(border()).rounded_full().overflow_hidden()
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
                    d.bg(bg_elev()).border_color(border()).text_color(text()).hover(|s| s.border_color(border_strong()))
                }
            })
            .child(icon(ic, 16.).text_color(if filter_on || open { primary() } else { faint() }))
            .child(div().flex_1().min_w_0().truncate().child(shown))
            .child(icon(if open { "expand_less" } else { "expand_more" }, 18.).text_color(if filter_on || open { primary() } else { faint() }))
            .on_click(cx.listener(move |this, _, window, cx| {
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
                anchored().snap_to_window_with_margin(px(8.)).child(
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
                        .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                            this.open_dropdown = None;
                            cx.notify();
                        }))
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
                                .hover(|s| s.bg(state_hover()))
                                .child(div().flex_1().truncate().child(c.label))
                                .when(chosen, |d| d.child(icon("check", 16.)))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.open_dropdown = None;
                                    pick(this, v.clone(), cx);
                                    cx.notify();
                                }))
                        })),
                ),
            )
            .with_priority(1)
        });
        // what is anchored takes no room and would open over the trigger: the box puts it below
        div().flex().flex_col().child(trigger).children(menu.map(|m| div().child(m))).into_any_element()
    }
}
