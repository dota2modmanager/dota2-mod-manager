//! What is not a page (renderer/index.html, styles/shell.css, styles/feedback.css): the title bar
//! with the window's own buttons, the status bar, the progress card over it and the toasts. The
//! window has no frame of the system's, as the Electron one has none: the bar moves it, its edges
//! resize it.

use gpui::{
    div, img, linear_color_stop, linear_gradient, prelude::*, px, relative, svg, AnyElement,
    Context, CursorStyle, Decorations, Div, FontWeight, MouseButton, Pixels, Point, ResizeEdge, SharedString, Window,
};
use serde_json::json;

use crate::motion;
use crate::hands::{Mark, Named};
use crate::icons::icon;
use crate::theme::*;
use crate::pages::widgets::{btn, Btn, Size};
use crate::toast_help::{self, Act};
use crate::{Page, Shell, Toast, L};

/// tokens.css `--tb-h`, `--status-h`
pub const TB_H: f32 = 48.;
/// How far a press on the bar has to go to move the window.
const DRAG_FROM: f64 = 4.;
pub const STATUS_H: f32 = 50.;
/// how far in from the window's edge a press resizes it
const EDGE: f32 = 6.;

/// `.tb-tab`: a place, its underline drawn when it is the open one.
fn tab_look(active: bool) -> Div {
    div()
        .relative()
        .flex_none()
        .h_full()
        .px(px(13.))
        .flex()
        .items_center()
        .gap(px(6.))
        .cursor_pointer()
        .text_size(px(13.5))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(if active { text() } else { muted() })
        .hover(|s| s.text_color(text()))
        .when(active, |d| {
            d.child(
                div()
                    .absolute()
                    .left(px(10.))
                    .right(px(10.))
                    .bottom_0()
                    .h(px(2.))
                    .rounded_t(px(2.))
                    .bg(linear_gradient(90., linear_color_stop(primary(), 0.), linear_color_stop(accent(), 1.)))
                    .shadow(vec![shadow_of(primary_glow(), 0., -2., 12.)]),
            )
        })
}

/// `.tb-badge`
fn badge(n: usize) -> Div {
    div()
        .px(px(6.))
        .py(px(1.))
        .rounded_full()
        .bg(primary_dim())
        .text_color(primary())
        .text_size(px(10.5))
        .line_height(px(14.))
        .child(n.to_string())
}

/// `.tb-new`: the dot of a place with something not seen yet
pub fn new_dot() -> Div {
    div().size(px(7.)).flex_none().rounded_full().bg(primary()).shadow(vec![shadow_of(primary_glow(), 0., 0., 8.)])
}

pub fn resize_edge(pos: Point<Pixels>, size: gpui::Size<Pixels>) -> Option<ResizeEdge> {
    let e = px(EDGE);
    let (top, bottom, left, right) = (pos.y < e, pos.y > size.height - e, pos.x < e, pos.x > size.width - e);
    Some(match (top, bottom, left, right) {
        (true, _, true, _) => ResizeEdge::TopLeft,
        (true, _, _, true) => ResizeEdge::TopRight,
        (_, true, true, _) => ResizeEdge::BottomLeft,
        (_, true, _, true) => ResizeEdge::BottomRight,
        (true, ..) => ResizeEdge::Top,
        (_, true, ..) => ResizeEdge::Bottom,
        (_, _, true, _) => ResizeEdge::Left,
        (_, _, _, true) => ResizeEdge::Right,
        _ => return None,
    })
}

/// Maximizes the window, or puts it back.
fn toggle_maximized(window: &mut Window) {
    #[cfg(windows)]
    crate::win_frame::toggle_maximized(window);
    #[cfg(not(windows))]
    window.zoom_window();
}

pub fn edge_cursor(edge: ResizeEdge) -> CursorStyle {
    match edge {
        ResizeEdge::Top | ResizeEdge::Bottom => CursorStyle::ResizeUpDown,
        ResizeEdge::Left | ResizeEdge::Right => CursorStyle::ResizeLeftRight,
        ResizeEdge::TopLeft | ResizeEdge::BottomRight => CursorStyle::ResizeUpLeftDownRight,
        ResizeEdge::TopRight | ResizeEdge::BottomLeft => CursorStyle::ResizeUpRightDownLeft,
    }
}

impl Shell {
    pub fn titlebar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let width = window.viewport_size().width.to_f64() as f32;
        let (show_sub, search_w, show_title) = self.titlebar_fit(width, window);

        let tab = |id: &'static str, label: String, page: Page, extra: Option<AnyElement>, this: &Self, cx: &mut Context<Self>| {
            tab_look(this.page == page)
                .id(id)
                .named(|| Mark::new(id).on(this.page == page))
                .child(label)
                .children(extra)
                .on_click(cx.listener(move |this, _, _, cx| this.go(page, cx)))
        };
        let installed = self.installed.len();
        let mascot = self.mascot(cx);
        let account = self.account_chip(cx);
        // Windows never says "client", though the window draws the bar there too; macOS draws its
        // own traffic lights on the left, so this window leaves room for them and omits the capsule
        let decorated = !cfg!(target_os = "macos") && (cfg!(windows) || matches!(window.window_decorations(), Decorations::Client { .. }));
        let mac_inset = cfg!(target_os = "macos") && !window.is_fullscreen();

        div()
            .id("titlebar")
            .h(px(TB_H))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(14.))
            .pl(px(if mac_inset { 104. / crate::zoom::get() } else { 14. }))
            .bg(alpha(bg_base(), 0.78))
            .border_b_1()
            .border_color(border())
            .children(crate::theme_fx::trim_line(palette()))
            .children(palette().glow.map(crate::theme_fx::titlebar_glow))
            // the bar moves the window: armed by a press, started once the pointer has gone a few
            // pixels, so a click on a tab stays a click though the hand trembles
            .on_mouse_down(MouseButton::Left, cx.listener(|this, e: &gpui::MouseDownEvent, window, _| {
                if e.click_count == 2 {
                    toggle_maximized(window);
                } else {
                    this.drag_armed = Some(e.position);
                }
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, _| this.drag_armed = None))
            .on_mouse_move(cx.listener(|this, e: &gpui::MouseMoveEvent, window, _| {
                let Some(from) = this.drag_armed else { return };
                let far = (e.position - from).magnitude() >= DRAG_FROM;
                if far && e.pressed_button == Some(MouseButton::Left) {
                    this.drag_armed = None;
                    #[cfg(windows)]
                    crate::win_frame::drag(window);
                    #[cfg(not(windows))]
                    window.start_window_move();
                }
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .flex_none()
                    .child(
                        div()
                            .id("tbHome")
                            .h(px(30.))
                            .px_2()
                            .ml(px(-8.))
                            .flex()
                            .items_center()
                            .gap_2()
                            .rounded(px(RADIUS_SM))
                            .cursor_pointer()
                            .hover(|s| s.bg(surface_hover()))
                            .child(svg().path("logo.svg").size(px(20.)).text_color(primary()))
                            .when(show_title, |d| {
                                d.child(
                                    div()
                                        .font_family(HEAD)
                                        .font_weight(FontWeight::BOLD)
                                        .text_size(px(13.5))
                                        .text_color(if self.page == Page::Home { primary() } else { text() })
                                        .child(L!("Менеджер модов")),
                                )
                            })
                            .when(show_sub, |d| {
                                d.child(
                                    div()
                                        .px(px(7.))
                                        .py(px(2.))
                                        .rounded_full()
                                        .border_1()
                                        .border_color(primary_dim())
                                        .bg(primary_dim())
                                        .text_size(px(10.))
                                        .line_height(px(12.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(primary())
                                        .child("DOTA 2"),
                                )
                            })
                            .on_click(cx.listener(|this, _, _, cx| this.go(Page::Home, cx))),
                    )
                    .children(mascot),
            )
            .child(
                // ui/tab-strip.ts: out of room, the strip scrolls sideways (the wheel too) rather
                // than running under the buttons after it
                div()
                    .id("tbNav")
                    .h_full()
                    .flex()
                    .gap(px(2.))
                    .min_w_0()
                    .flex_shrink(1.)
                    .overflow_x_scroll()
                    .child(tab("t-catalog", L!("Каталог"), Page::Catalog, None, self, cx))
                    .child(tab("t-items", L!("Предметы"), Page::Items, None, self, cx))
                    .child(tab(
                        "t-studio",
                        L!("Мастерская"),
                        Page::Workshop,
                        self.studio_new.then(|| new_dot().into_any_element()),
                        self,
                        cx,
                    ))
                    .child(tab(
                        "t-library",
                        L!("Мои моды"),
                        Page::MyMods,
                        (installed > 0).then(|| badge(installed).into_any_element()),
                        self,
                        cx,
                    ))
                    .child(tab("t-presets", L!("Пресеты"), Page::Presets, None, self, cx))
                    .when(self.event_on, |d| {
                        d.child(
                            tab_look(self.page == Page::Event)
                                .id("t-event")
                                .child(icon("ac_unit", 17.))
                                .child(L!("Ивент"))
                                .on_click(cx.listener(|this, _, _, cx| this.go(Page::Event, cx))),
                        )
                    }),
            )
            .child(
                div()
                    .flex_none()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .id("helpBtn")
                            .size(px(32.))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .cursor_pointer()
                            .text_color(if self.help_open { text() } else { faint() })
                            .when(self.help_open, |d| d.bg(state_active()))
                            .hover(|s| s.text_color(text()).bg(state_hover()))
                            .child(icon("help", 20.))
                            .on_click(cx.listener(|this, _, _, cx| {
                                let just_shut = this.help_shut.is_some_and(|t| t.elapsed().as_millis() < 250);
                                this.help_open = !this.help_open && !just_shut;
                                cx.notify();
                            })),
                    )
                    .children(self.help_menu(cx)),
            )
            .child(
                tab_look(self.page == Page::Settings)
                    .id("t-settings")
                    .child(icon("settings", 20.))
                    .on_click(cx.listener(|this, _, _, cx| this.go(Page::Settings, cx))),
            )
            .child(div().flex_1().h_full())
            .child({
                let focused = self.search_input.read(cx).is_focused(window);
                div()
                    .w(px(if focused { 300. } else { search_w }))
                    .min_w(px(42.))
                    .overflow_hidden()
                    .h(px(32.))
                    .px(px(12.))
                    .flex()
                    // out of room, the tabs come first: the search gives its width up before they do
                    .flex_shrink(if focused { 1. } else { 1000. })
                    .items_center()
                    .gap(px(7.))
                    .rounded_full()
                    .bg(surface())
                    .border_1()
                    .border_color(if focused { primary() } else { border() })
                    .child(icon("search", 16.).text_color(faint()))
                    .child(div().flex_1().min_w_0().text_size(px(13.)).child(self.search_input.clone()))
                    .when(!self.query.is_empty(), |d| {
                        d.child(
                            div()
                                .id("clearSearch")
                                .cursor_pointer()
                                .text_color(faint())
                                .hover(|s| s.text_color(text()))
                                .child(icon("close", 14.))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.search_input.update(cx, |i, cx| i.set_text("", cx));
                                })),
                        )
                    })
            })
            .child({
                // `.tb-queue` (shell.css:287-314): the install list; grey until a mod is put on it
                let n = self.queue.items.len();
                let has = n > 0;
                div()
                    .id("queueBtn")
                    .h(px(32.))
                    .px(px(12.))
                    .ml(px(-4.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .rounded_full()
                    .border_1()
                    .text_size(px(12.5))
                    .font_weight(FontWeight::BOLD)
                    .when(has, |d| {
                        d.border_color(alpha(primary(), 0.45))
                            .bg(primary_dim())
                            .text_color(primary())
                            .shadow(vec![shadow_of(alpha(primary(), 0.22), 0., 0., 16.)])
                            .cursor_pointer()
                            .hover(|s| s.border_color(primary()))
                            .on_click(cx.listener(|this, _, _, cx| this.open_queue(cx)))
                    })
                    .when(!has, |d| d.border_color(border()).bg(surface()).text_color(faint()))
                    .child(icon("playlist_add_check", 18.))
                    .when(has, |d| d.child(n.to_string()))
            })
            .children(account)
            .when(decorated, |d| d.child(self.window_controls(cx)))
            .when(!decorated, |d| d.child(div().w(px(4.))))
    }

    /// tab-strip.ts: when the tabs run out of room the bar gives up the "Dota 2" pill, then the
    /// search's width, then the name, in that order. Measured as it is there, from the words.
    fn titlebar_fit(&self, width: f32, window: &Window) -> (bool, f32, bool) {
        let ts = window.text_system();
        let w = |s: &str, family: &'static str, size: f32, weight: FontWeight| -> f32 {
            let mut f = gpui::font(family);
            f.weight = weight;
            let run = gpui::TextRun { len: s.len(), font: f, color: gpui::black(), background_color: None, underline: None, strikethrough: None };
            ts.shape_line(s.to_string().into(), px(size), &[run], None).width.to_f64() as f32
        };
        let tab = |s: &str| w(s, FONT, 13.5, FontWeight::SEMIBOLD) + 26.;
        let mut tabs = [L!("Каталог"), L!("Предметы"), L!("Мастерская"), L!("Мои моды"), L!("Пресеты")]
            .iter()
            .map(|s| tab(s))
            .sum::<f32>()
            + 8.;
        if self.studio_new {
            tabs += 13.;
        }
        if !self.installed.is_empty() {
            tabs += 6. + w(&self.installed.len().to_string(), FONT, 10.5, FontWeight::BOLD) + 12.;
        }
        if self.event_on {
            tabs += tab(&L!("Ивент")) + 23. + 2.;
        }
        let title = w(&L!("Менеджер модов"), HEAD, 13.5, FontWeight::BOLD) + 8.;
        let sub = w("DOTA 2", FONT, 10., FontWeight::SEMIBOLD) + 10. * 0.16 * 6. + 16. + 8.;
        let account = match &self.account {
            None => 0.,
            Some(a) => 14. + 26. + 7. + 17_f32.max(w(a.name.as_deref().unwrap_or(&L!("Войти")), FONT, 12.5, FontWeight::SEMIBOLD).min(96.)),
        };
        // the logo's button, the mascot, help, settings, queue, the window's capsule and the gaps
        let decorated = !cfg!(target_os = "macos") && (cfg!(windows) || matches!(window.window_decorations(), Decorations::Client { .. }));
        let left_pad = if cfg!(target_os = "macos") && !window.is_fullscreen() { 104. / crate::zoom::get() } else { 14. };
        let controls = if decorated { 116. + 10. } else { 18. };
        let fixed = left_pad + 36. + 8. + 22. + 32. + 46. + 40. + controls + account + 14. * 8.;
        let fits = |title_on: bool, sub_on: bool, search: f32| {
            fixed + tabs + search + if title_on { title } else { 0. } + if sub_on { sub } else { 0. } <= width
        };
        if fits(true, true, 210.) {
            (true, 210., true)
        } else if fits(true, false, 210.) {
            (false, 210., true)
        } else if fits(true, false, 140.) {
            (false, 140., true)
        } else {
            (false, 140., false)
        }
    }

    /// `.tb-controls`: minimize, maximize and close in a capsule of their own.
    fn window_controls(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let ctl = |id: &'static str, path: &'static str| {
            div()
                .id(id)
                .w(px(34.))
                .h(px(26.))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .cursor_pointer()
                .text_color(muted())
                .hover(|s| s.bg(surface_hover()).text_color(text()))
                .child(svg().path(path).size(px(12.)).text_color(gpui::Hsla::from(muted())))
        };
        let close_tint = mix(danger(), 0.7, muted());
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(2.))
            .h(px(32.))
            .px(px(3.))
            .mr(px(10.))
            .rounded_full()
            .border_1()
            .border_color(border())
            .bg(surface())
            // a second quick press on a button is not a double click on the bar
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(ctl("winMin", "win-min.svg").on_click(|_, window, _| window.minimize_window()))
            .child(ctl("winMax", "win-max.svg").on_click(|_, window, _| toggle_maximized(window)))
            .child(
                div()
                    .id("winClose")
                    .w(px(34.))
                    .h(px(26.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .cursor_pointer()
                    .group("close")
                    .hover(|s| s.bg(danger()))
                    .child(
                        svg()
                            .path("win-close.svg")
                            .size(px(12.))
                            .text_color(close_tint)
                            .group_hover("close", |s| s.text_color(white())),
                    )
                    .on_click(cx.listener(|this, _, window, cx| {
                        if !this.close_to_tray(window, cx) {
                            window.remove_window();
                        }
                    })),
            )
    }

    /// `.tb-mascot`: the face of the hero whose colours the window wears (or the snowman in winter, ui/theme.ts).
    fn mascot(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let look = if self.settings.theme == "secret" { secret_look() } else { self.settings.theme.as_str() };
        let side = 22. * self.mascot_scale();
        let content = if look == "winter" {
            svg().path("snowman-mascot.svg").size(px(side)).into_any_element()
        } else {
            let hero = if look == "rainbow" { crate::data::THEME_HEROES[hue()] } else { crate::data::mascot_hero(look) };
            let rel = self.catalog.mascot(hero);
            let pic = self.picture_full(&rel, cx)?;
            img(pic).size(px(side)).into_any_element()
        };
        Some(
            div()
                .id("themeMascot")
                .size(px(22.))
                .flex()
                .items_center()
                .justify_center()
                .flex_none()
                .cursor_pointer()
                .child(content)
                .on_mouse_down(MouseButton::Right, cx.listener(|this, e: &gpui::MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    this.mascot_menu = Some((f32::from(e.position.x), f32::from(e.position.y)));
                    cx.notify();
                }))
                .on_click(cx.listener(|this, _, _, cx| this.next_theme(cx)))
                .into_any_element(),
        )
    }

    /// `.tb-user` signed in, `.tb-login` signed out.
    fn account_chip(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let acc = self.account.as_ref()?;
        let chip = div()
            .id("tbAccount")
            .h(px(32.))
            .px(px(13.))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(7.))
            .rounded_full()
            .border_1()
            .border_color(border())
            .bg(surface())
            .text_color(muted())
            .text_size(px(12.5))
            .font_weight(FontWeight::SEMIBOLD)
            .cursor_pointer()
            .hover(|s| s.bg(surface_hover()).border_color(border_strong()).text_color(text()));
        let chip = match &acc.name {
            Some(name) => chip
                .children(acc.avatar.clone().map(|a| img(a).size(px(20.)).rounded_full()))
                .child(div().max_w(px(96.)).truncate().child(name.clone()))
                .on_click(cx.listener(|this, _, _, cx| {
                    // the press that shut the menu (a press outside it) is this same click
                    let just_shut = this.profile.menu_shut.is_some_and(|t| t.elapsed().as_millis() < 250);
                    this.profile.menu_open = !this.profile.menu_open && !just_shut;
                    cx.notify();
                })),
            None => {
                let busy = self.profile.signing_in;
                chip.child(icon("login", 17.)).child(L!("Войти")).when(busy, |d| d.opacity(0.45)).on_click(cx.listener(|this, _, _, cx| this.profile_sign_in(cx)))
            }
        };
        let name = acc.name.clone();
        // the chip, and its menu hung under it
        Some(div().flex_none().flex().flex_col().child(chip).children(name.filter(|_| self.profile.menu_open).map(|n| self.account_menu(n, cx))).into_any_element())
    }

    /// titlebar.ts paintAccount's menu: the profile, the author's cabinet (not ported: dimmed), signing out.
    fn account_menu(&mut self, name: String, cx: &mut Context<Self>) -> AnyElement {
        let item = |id: &'static str, ic: &'static str, label: String| {
            div()
                .id(id)
                .w_full()
                .px_3()
                .py_2()
                .flex()
                .items_center()
                .gap_2()
                .rounded(px(RADIUS_XS))
                .text_size(px(TEXT_SM))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(muted())
                .child(icon(ic, 20.).text_color(primary()))
                .child(label)
        };
        let live = |d: gpui::Stateful<Div>| d.cursor_pointer().hover(|s| s.bg(state_hover()).text_color(text()));
        let panel = div()
            .id("accountMenu")
            .occlude()
            .mt_1()
            .min_w(px(190.))
            .p_1()
            .rounded(px(RADIUS_SM))
            .border_1()
            .border_color(border())
            .bg(surface_solid())
            .shadow(vec![shadow_of(shadow_ink(0.55), 0., 10., 34.)])
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                if this.profile.menu_open {
                    this.profile.menu_open = false;
                    this.profile.menu_shut = Some(std::time::Instant::now());
                    cx.notify();
                }
            }))
            .child(live(item("accountProfile", "account_circle", L!("Мой профиль"))).on_click(cx.listener(|this, _, _, cx| {
                this.profile.menu_open = false;
                this.go(Page::Profile, cx);
            })))
            // renderer/shell/titlebar.ts: the author's desk
            .child(live(item("accountCreator", "edit_note", L!("Кабинет автора"))).on_click(cx.listener(|this, _, _, cx| {
                this.profile.menu_open = false;
                this.open_creator(None, cx);
            })))
            .child(div().h(px(1.)).my_1().bg(border()))
            .child(live(item("accountOut", "logout", L!("Выйти"))).on_click(cx.listener(move |this, _, window, cx| {
                this.profile.menu_open = false;
                this.profile_sign_out(name.clone(), window, cx);
            })));
        gpui::deferred(gpui::anchored().snap_to_window_with_margin(px(8.)).child(panel)).with_priority(2).into_any_element()
    }

    /// The help menu under its button (`.tb-menu`): the wiki and the Discord.
    pub fn help_menu(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.help_open {
            return None;
        }
        let ru = crate::i18n::lang() == crate::i18n::Lang::Ru;
        let item = |id: &'static str, ic: &'static str, label: String, url: String| {
            let out = !url.is_empty();
            div()
                .id(id)
                .w_full()
                .px_3()
                .py_2()
                .flex()
                .items_center()
                .gap_2()
                .rounded(px(RADIUS_XS))
                .text_size(px(TEXT_SM))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(muted())
                .cursor_pointer()
                .hover(|s| s.bg(state_hover()).text_color(text()))
                .child(icon(ic, 20.).text_color(primary()))
                .child(label)
                .when(out, |d| d.child(div().ml_auto().child(icon("open_in_new", 16.).text_color(faint()))))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.help_open = false;
                    if url.is_empty() {
                        this.open_report("", window, cx);
                    } else {
                        let _ = crate::backend::open_with_system(&url);
                    }
                    cx.notify();
                }))
        };
        // ui/help.ts: the catalog's own addresses when its news carry them, these otherwise
        let wiki = self.catalog.news_url("wiki").unwrap_or_else(|| format!("https://d2pfxwiki.pages.dev/{}", if ru { "ru/" } else { "en/" }));
        let discord = self.catalog.news_url("discord.").unwrap_or_else(|| "https://discord.gg/PBvG8D9MxT".into());
        let site = if ru { "https://dota2modmanager.com/ru/" } else { "https://dota2modmanager.com/" };
        let panel = div()
            .id("helpMenu")
            .occlude()
            .mt_1()
            .min_w(px(176.))
            .p_1()
            .rounded(px(RADIUS_SM))
            .border_1()
            .border_color(border())
            .bg(surface_solid())
            .shadow(vec![shadow_of(shadow_ink(0.55), 0., 10., 34.)])
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                if this.help_open {
                    this.help_open = false;
                    this.help_shut = Some(std::time::Instant::now());
                    cx.notify();
                }
            }))
            .child(item("helpReport", "bug_report", L!("Сообщить о проблеме"), String::new()))
            .child(item("helpWiki", "menu_book", L!("Вики"), wiki))
            .child(item("helpDiscord", "forum", "Discord".into(), discord))
            .child(item("helpSite", "public", L!("Сайт программы"), site.into()));
        Some(gpui::deferred(gpui::anchored().snap_to_window_with_margin(px(8.)).child(panel)).with_priority(2).into_any_element())
    }

    /// `#progressBar`: a card over the status bar while the core works, filled as far as it counted.
    pub fn progress_bar(&self, cx: &mut Context<Self>) -> Option<Div> {
        let p = self.progress.as_ref()?;
        let words = match &p.stage {
            Some(stage) if !p.label.is_empty() => format!("{} · {stage}", p.label),
            Some(stage) => stage.clone(),
            None => p.label.clone(),
        };
        let shown = self.motion.progress.map_or(1., |at| motion::ease_out(motion::part(at, motion::MEDIUM)));
        let left = if self.page_has_rail() { crate::pages::RAIL_W + 27. } else { 27. };
        Some(
            div()
                .absolute()
                .left(px(left))
                .right(px(22.))
                .bottom(px(STATUS_H + 12. - 14. * (1. - shown)))
                .opacity(shown)
                .px(px(16.))
                .py(px(10.))
                .rounded(px(RADIUS_SM))
                .border_1()
                .border_color(border_strong())
                .bg(gpui::rgba(0x101018e6))
                .shadow(vec![shadow_of(shadow_ink(0.55), 0., 10., 34.)])
                .child(
                    div()
                        .flex()
                        .mb(px(6.))
                        .text_size(px(12.))
                        .text_color(muted())
                        .child(div().text_color(text()).font_weight(FontWeight::MEDIUM).child(words))
                        .child(div().ml_auto().children(p.count.clone()))
                        .when(p.cancel, |d| {
                            d.child(
                                btn("progressCancel", Btn::Ghost, Size::Xs, None, L!("Отмена"))
                                    .my(px(-4.))
                                    .ml_3()
                                    .on_click(cx.listener(|this, _, _, cx| this.cancel_build(cx))),
                            )
                        }),
                )
                .child(
                    div().h(px(4.)).w_full().rounded(px(3.)).bg(surface_hover()).overflow_hidden().child(
                        div()
                            .h_full()
                            .rounded(px(3.))
                            .bg(linear_gradient(90., linear_color_stop(primary(), 0.), linear_color_stop(accent(), 1.)))
                            .w(relative(p.fraction.unwrap_or(1.).clamp(0., 1.))),
                    ),
                ),
        )
    }

    /// `#toasts`: the last words of the core, top right under the title bar.
    pub fn toasts(&self, cx: &mut Context<Self>) -> Option<Div> {
        if self.toasts.is_empty() {
            return None;
        }
        Some(
            div()
                .absolute()
                .right(px(18.))
                .top(px(TB_H + 8.))
                .flex()
                .flex_col()
                .gap_2()
                .children(self.toasts.iter().map(|t| {
                    let id = t.id;
                    // `slideIn`
                    let shown = motion::ease_out(motion::part(t.since, motion::FADE));
                    div()
                        .id(("toast", id))
                        .named(|| Mark::new("toast").text(t.text.to_string()).over())
                        .opacity(shown)
                        .left(px(40. * (1. - shown)))
                        .max_w(px(380.))
                        .px(px(16.))
                        .py(px(12.))
                        .rounded(px(RADIUS_XS))
                        .border_1()
                        .border_color(border_strong())
                        .bg(gpui::rgba(0x101018eb))
                        .text_size(px(TEXT_SM))
                        .text_color(text())
                        .relative()
                        .overflow_hidden()
                        .child(div().absolute().left_0().top_0().bottom_0().w(px(3.)).bg(match t.kind {
                            ToastKind::Ok => success(),
                            ToastKind::Info => warning(),
                            ToastKind::Error => danger(),
                        }))
                        .cursor_pointer()
                        .group("toast")
                        // the whole message closes on a click; the cross says so
                        .child(
                            div()
                                .flex()
                                .items_start()
                                .gap_3()
                                .child(div().flex_1().min_w_0().child(t.text.clone()))
                                .child(
                                    div()
                                        .flex_none()
                                        .mt(px(2.))
                                        .text_color(faint())
                                        .group_hover("toast", |s| s.text_color(text()))
                                        .child(icon("close", 16.)),
                                ),
                        )
                        .children(self.toast_acts(t, cx))
                        // a button must not vanish under the click: it stays while the pointer is on it
                        .on_hover(cx.listener(move |this, on: &bool, _, cx| this.toast_held(id, *on, cx)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.toasts.retain(|t| t.id != id);
                            cx.notify();
                        }))
                })),
        )
    }

    pub fn statusbar(&mut self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (dot, label) = match (&self.dota_path, self.dota_running) {
            (Some(_), true) => (warning(), L!("Dota 2 открыта: закрой её, чтобы ставить моды")),
            (Some(_), false) => (success(), L!("Dota 2 найдена")),
            (None, _) => (danger(), L!("Dota 2 не найдена — укажи путь в настройках")),
        };
        let mods_on = !self.master_off;
        let reshuffle = self.reshuffle_button(f32::from(window.viewport_size().width), cx);
        let match_pill = self.match_pill(cx);
        let group = || {
            div()
                .flex()
                .items_stretch()
                .h(px(34.))
                .rounded_full()
                .border_1()
                .border_color(border())
                .bg(surface())
                .overflow_hidden()
        };
        let part = |id: &'static str| {
            div()
                .id(id)
                .h_full()
                .px_4()
                .flex()
                .items_center()
                .gap_2()
                // GPUI clips the group to its box, not its round ends
                .rounded_full()
                .text_size(px(TEXT_SM))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(muted())
                .cursor_pointer()
                .hover(|s| s.bg(surface_hover()).text_color(text()))
        };
        div()
            .h(px(STATUS_H))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(10.))
            .pl_4()
            .pr_3()
            .border_t_1()
            .border_color(border())
            .bg(alpha(bg_base(), 0.68))
            .text_size(px(TEXT_SM))
            .text_color(muted())
            .child(div().size(px(7.)).flex_none().rounded_full().bg(dot).when(dot == success(), |d| {
                d.shadow(vec![shadow_of(gpui::rgba(0x34d39980), 0., 0., 8.)])
            }))
            .child(div().id("statusWords").min_w_0().truncate().child(label).when(self.dota_running, |d| {
                d.tooltip(crate::pages::tip(L!("Пока игра открыта, она держит свои файлы, и моды не ставятся и не переключаются. Каталог, избранное и пресеты работают.")))
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| this.ask_left_over(true, cx)))
            }))
            .child(
                div()
                    .ml_auto()
                    .pl_2()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_2()
                    // while something is shuffling (pages/shuffle.rs)
                    .children(reshuffle)
                    .child(match_pill)
                    .child(
                        group()
                            .child(part("openModsFolderBtn").child(icon("folder_open", 17.)).child(L!("Папка модов")).on_click(
                                // the core knows the folder the mods are written into, and says why there is none
                                cx.listener(|this, _, _, cx| {
                                    this.call("misc:openLangFolder", vec![], cx, |this, r, cx| {
                                        if let Err(e) = r {
                                            this.toast(e, ToastKind::Error, cx);
                                        }
                                    });
                                }),
                            ))
                            .child(div().w(px(1.)).bg(border()))
                            .child(
                                part("modsMasterBtn")
                                    .child(L!("Моды:"))
                                    .child(
                                        div()
                                            .ml(px(-4.))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(if mods_on { success() } else { danger() })
                                            .child(if mods_on { L!("вкл") } else { L!("выкл") }),
                                    )
                                    .child(switch(mods_on))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.call("mods:setMaster", vec![json!(!mods_on)], cx, move |this, r, cx| {
                                            if r.is_ok() {
                                                // with the mods off match mode has nothing to narrow
                                                this.set_choosing(false, cx);
                                                if mods_on {
                                                    this.open_match_dialog(false, cx);
                                                }
                                                this.master_off = mods_on;
                                                this.follow_shuffle(cx);
                                                this.load_library(cx);
                                            }
                                        });
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .id("launchBtn")
                            .ml_1()
                            .h(px(34.))
                            .px(px(24.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .gap_1()
                            .rounded_full()
                            .bg(primary())
                            .text_color(on_primary())
                            .text_size(px(TEXT_SM))
                            .font_weight(FontWeight::BOLD)
                            .cursor_pointer()
                            .shadow(vec![shadow_of(primary_glow(), 0., 6., 22.)])
                            .hover(|s| s.bg(mix(primary(), 0.88, white())))
                            .child(icon("play_arrow", 18.))
                            .child(L!("Играть"))
                            // the core's launch: Steam, with the launch options and the checks before it
                            .on_click(cx.listener(|this, _, _, cx| this.launch_game(cx))),
                    ),
            )
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum ToastKind {
    Ok,
    Info,
    Error,
}

impl Shell {
    /// Play: the core's launch, shared by the title bar's button and the tray's menu.
    pub fn launch_game(&mut self, cx: &mut Context<Self>) {
        if !self.settings.dota_path_valid {
            self.toast(L!("Сначала укажи путь к Dota 2 в настройках"), ToastKind::Info, cx);
            return;
        }
        self.call("game:launch", vec![], cx, |this, r, cx| match r {
            Ok(v) => match v["warning"].as_str() {
                Some(w) => this.toast_with(w.to_string(), ToastKind::Info, 9000, vec![Act::SteamDownloads], cx),
                None => this.toast(if this.master_off { L!("Запуск Dota 2 без модов…") } else { L!("Запуск Dota 2 с модами…") }, ToastKind::Ok, cx),
            },
            Err(e) => this.toast(e, ToastKind::Error, cx),
        });
    }

    /// shell/progress.ts: the item table's build stops, and the change that started it goes back.
    fn cancel_build(&mut self, cx: &mut Context<Self>) {
        if let Some(p) = self.progress.as_mut() {
            p.cancel = false;
        }
        cx.notify();
        self.call("schema:cancel", vec![], cx, |this, r, cx| {
            let v = match r {
                Ok(v) => v,
                Err(e) => return this.toast(e, ToastKind::Error, cx),
            };
            if v["ok"] != true {
                if v["reason"] == "unknown" {
                    this.toast(L!("Эту сборку нельзя отменить: приложение не знает, что было в игре до неё"), ToastKind::Error, cx);
                }
                return;
            }
            this.progress = None;
            let left: Vec<&str> = v["left"].as_array().into_iter().flatten().filter_map(|n| n.as_str()).collect();
            if left.is_empty() {
                this.toast(L!("Сборка отменена, моды как были"), ToastKind::Ok, cx);
            } else {
                this.toast_for(L!("Сборка отменена. Не вернулись: {0}", left.join(", ")), ToastKind::Error, 8000, cx);
            }
            this.load_library(cx);
        });
    }

    /// ui/toast.ts `toast(text, kind, ms)`: shown top right, gone after a while or a click.
    pub fn toast(&mut self, text: impl Into<SharedString>, kind: ToastKind, cx: &mut Context<Self>) {
        self.toast_for(text, kind, if kind == ToastKind::Error { 7000 } else { 4000 }, cx);
    }

    /// The same, on show for `ms`.
    pub fn toast_for(&mut self, text: impl Into<SharedString>, kind: ToastKind, ms: u64, cx: &mut Context<Self>) {
        self.toast_with(text, kind, ms, vec![], cx);
    }

    /// The same with buttons of its own; an error without any gets the ones every error has.
    pub fn toast_with(&mut self, text: impl Into<SharedString>, kind: ToastKind, ms: u64, acts: Vec<Act>, cx: &mut Context<Self>) {
        let text = text.into();
        let (acts, ms) = if kind == ToastKind::Error && acts.is_empty() { toast_help::for_error(&text, ms) } else { (acts, ms) };
        self.toast_id += 1;
        let id = self.toast_id;
        let since = std::time::Instant::now();
        self.motion.toast = Some(since);
        self.toasts.push(Toast { id, text, kind, since, acts, ms, wait: 0 });
        if self.toasts.len() > 4 {
            self.toasts.remove(0);
        }
        self.toast_wait(id, cx);
        cx.notify();
    }

    /// Gone after its time, unless another wait was started for it since.
    fn toast_wait(&mut self, id: usize, cx: &mut Context<Self>) {
        let Some(t) = self.toasts.iter_mut().find(|t| t.id == id) else { return };
        t.wait += 1;
        let (wait, ms) = (t.wait, t.ms);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(std::time::Duration::from_millis(ms)).await;
            let _ = this.update(cx, |this, cx| {
                this.toasts.retain(|t| t.id != id || t.wait != wait);
                cx.notify();
            });
        })
        .detach();
    }

    /// ui/toast.ts hold and release: under the pointer it waits, and its time starts over after.
    fn toast_held(&mut self, id: usize, on: bool, cx: &mut Context<Self>) {
        if !on {
            self.toast_wait(id, cx);
        } else if let Some(t) = self.toasts.iter_mut().find(|t| t.id == id) {
            t.wait += 1;
        }
    }
}
