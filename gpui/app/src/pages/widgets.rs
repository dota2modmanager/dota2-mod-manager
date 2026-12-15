//! The small controls the pages share (styles/controls.css): the dropdown (ui/Dropdown.tsx), the
//! filter chip (`.fchip`), the two-way switch of a layout (`.layout-toggle`) and the toolbar's box.

use gpui::{anchored, deferred, div, prelude::*, px, AnyElement, Context, Div, FontWeight, SharedString, Stateful};

use crate::icons::icon;
use crate::theme::*;
use crate::Shell;

/// One choice of a dropdown: what it sets, and what it reads.
pub struct Choice {
    pub value: String,
    pub label: String,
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
        let open = self.open_dropdown == Some(id);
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
            .max_w(px(220.))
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
            .on_click(cx.listener(move |this, _, _, cx| {
                this.open_dropdown = if this.open_dropdown == Some(id) { None } else { Some(id) };
                cx.notify();
            }));
        let menu = open.then(|| {
            let mut items: Vec<Choice> = vec![];
            if let Some(f) = first.clone() {
                items.push(Choice { value: String::new(), label: f });
            }
            items.extend(choices);
            deferred(
                anchored().snap_to_window_with_margin(px(8.)).child(
                    div()
                        .id((id, 1usize))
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
        div().flex().flex_col().child(trigger).children(menu).into_any_element()
    }
}
