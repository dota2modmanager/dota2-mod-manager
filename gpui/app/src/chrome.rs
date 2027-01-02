//! What is not a page (renderer/index.html, styles/shell.css, styles/feedback.css): the title bar
//! with the window's own buttons, the status bar, the progress card over it and the toasts. The
//! window has no frame of the system's, as the Electron one has none: the bar moves it, its edges
//! resize it.

use gpui::{canvas, 
    div, img, linear_color_stop, linear_gradient, prelude::*, px, relative, svg, AnyElement,
    Context, CursorStyle, Decorations, Div, FontWeight, MouseButton, Pixels, Point, ResizeEdge, SharedString, Window,
};
use serde_json::json;

use crate::feel::Lit;
use crate::motion;
use crate::hands::{Mark, Named};
use crate::icons::icon;
use crate::feel::Comes;
use crate::pages::widgets::Part;
use crate::pages::waiting_pill;
use crate::theme::*;
use crate::pages::widgets::{btn, Btn, Size};
use crate::toast_help::{self, Act};
use crate::{Page, Shell, Toast, L};

/// How far a press on the bar has to go to move the window.
const DRAG_FROM: f64 = 4.;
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
        // the line grows from the middle, and stands clear of the theme's own along the bar's foot
        .child(crate::feel::slid("line", f32::from(u8::from(active)), |t| {
            let foot = if palette().trim_stops.is_some() { 6. } else { 0. };
            let line = div().absolute().left(px(10.)).right(px(10.)).bottom(px(foot)).h(px(2.)).flex().justify_center();
            if t == 0. {
                return line.into_any_element();
            }
            let bar = div()
                .h_full()
                .w(relative(t))
                .rounded(px(2.))
                .bg(linear_gradient(90., linear_color_stop(primary(), 0.), linear_color_stop(accent(), 1.)))
                .shadow(vec![shadow_of(alpha(primary_glow(), t), 0., -2., 12.)]);
            line.child(bar).into_any_element()
        }))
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
        let (show_sub, search_w, show_title, open_w) = self.titlebar_fit(width, window);

        let tab = |id: &'static str, label: String, page: Page, extra: Option<AnyElement>, this: &Self, cx: &mut Context<Self>| {
            tab_look(this.page == page)
                .id(id)
                .named(|| Mark::new(id).on(this.page == page))
                .child(label)
                .children(extra)
                .on_click(cx.listener(move |this, _, _, cx| this.go(page, cx)))
        };
        let installed = self.records_shown();
        let mascot = self.mascot(window, cx);
        let help_at = self.help.at.clone();
        let account = self.account_chip(cx);
        // Windows never says "client", though the window draws the bar there too; macOS draws its
        // own traffic lights on the left, so this window leaves room for them and omits the capsule
        let decorated = !cfg!(target_os = "macos") && (cfg!(windows) || matches!(window.window_decorations(), Decorations::Client { .. }));
        let mac_inset = cfg!(target_os = "macos") && !window.is_fullscreen();

        div()
            .id("titlebar")
            .h(px(crate::panels::top_h()))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(14.))
            .pl(px(if mac_inset { 104. / crate::zoom::get() } else { 14. }))
            .bg(alpha(bg_base(), 0.78))
            .border_b_1()
            .border_color(border())
            .relative()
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
                            .lit(surface_hover(), None)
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
                div().relative().h_full().min_w_0().flex_shrink(1.).flex().child(div()
                    .id("tbNav")
                    .track_scroll(&self.tab_strip)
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
                    }))
                    .children(self.tab_strip_ends(cx)),
            )
            .child(
                div()
                    .flex_none()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .id("helpBtn")
                            .relative()
                            .child(canvas(move |b, _, _| help_at.set(b), |_, _, _, _| {}).absolute().top_0().left_0().size_full())
                            .size(px(32.))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .cursor_pointer()
                            .text_color(if self.help_open { text() } else { faint() })
                            .when(self.help_open, |d| d.bg(state_active()))
                            .hover(|s| s.text_color(text())).lit(state_hover(), None)
                            .child(icon("help", 20.))
                            .on_click(cx.listener(|this, _, _, cx| {
                                let just_shut = this.help_shut.is_some_and(|t| t.elapsed().as_millis() < 250);
                                this.help_open = !this.help_open && !just_shut;
                                cx.notify();
                            })),
                    )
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
                // open while it is written in, and while there is something in it
                let wide = focused || !self.query.is_empty();
                let input = self.search_input.clone();
                div()
                    .id("tbSearch")
                    .w(px(crate::feel::glide("search", if wide { open_w } else { search_w })))
                    .min_w(px(42.))
                    .overflow_hidden()
                    .h(px(32.))
                    .px(px(12.))
                    .flex()
                    .cursor_text()
                    // out of room, the tabs come first: the search gives its width up before they do
                    .flex_shrink(1000.)
                    .on_click(cx.listener(move |_, _, window, cx| {
                        let focus = input.read(cx).focus_handle.clone();
                        focus.focus(window, cx);
                    }))
                    .when(focused, |d| {
                        d.on_mouse_down_out(cx.listener(|_, _, window, cx| {
                            window.blur(cx);
                            cx.notify();
                        }))
                    })
                    .child(crate::feel::veil(surface(), Some(border_strong()), None))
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
                            .shadow(vec![shadow_of(alpha(primary(), 0.22 + 0.5 * (1. - crate::feel::popped("queueBtn"))), 0., 0., 16.)])
                            .cursor_pointer()
                            .lit(gpui::rgba(0), Some(primary()))
                            .on_click(cx.listener(|this, _, _, cx| this.open_queue(cx)))
                    })
                    // empty, it says what it is for: a grey button that answers nothing looks broken
                    .when(!has, |d| {
                        d.border_color(border()).bg(surface()).text_color(faint()).cursor_pointer().lit(gpui::rgba(0), None).on_click(cx.listener(|this, _, _, cx| {
                            this.toast(L!("Список пуст. Добавляй моды плюсом на карточке"), ToastKind::Info, cx);
                        }))
                    })
                    .child(icon("playlist_add_check", 18.))
                    .when(has, |d| d.child(n.to_string()))
            })
            .children(account)
            .when(decorated, |d| d.child(self.window_controls(cx)))
            .when(!decorated, |d| d.child(div().w(px(4.))))
            // over everything on the bar: nothing on it crosses the line
            .children(crate::theme_fx::trim_line(palette()))
    }

    /// tab-strip.ts: when the tabs run out of room the bar gives up the "Dota 2" pill, then the
    /// search's width, then the name, in that order. Measured as it is there, from the words.
    fn titlebar_fit(&self, width: f32, window: &Window) -> (bool, f32, bool, f32) {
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
            tabs += 6. + w(&self.records_shown().to_string(), FONT, 10.5, FontWeight::BOLD) + 12.;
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
        let (sub_on, search, title_on) = if fits(true, true, 210.) {
            (true, 210., true)
        } else if fits(true, false, 210.) {
            (false, 210., true)
        } else if fits(true, false, 140.) {
            (false, 140., true)
        } else {
            (false, 140., false)
        };
        // written in, it takes the room there is left, and none of the tabs'
        let left = width - fixed - tabs - if title_on { title } else { 0. } - if sub_on { sub } else { 0. };
        (sub_on, search, title_on, left.clamp(search, 300.))
    }

    /// The tabs run on past the strip's end: that end fades, and an arrow on it goes there.
    fn tab_strip_ends(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let (at, most) = (-f32::from(self.tab_strip.offset().x), f32::from(self.tab_strip.max_offset().x));
        let end = |id: &'static str, ic: &'static str, right: bool, cx: &mut Context<Self>| {
            let (clear, full) = (alpha(bg_base(), 0.), bg_base());
            div()
                .id(id)
                .named(|| Mark::new(id).over())
                .absolute()
                .top_0()
                .bottom(px(2.))
                .w(px(44.))
                .map(|d| if right { d.right_0().justify_end() } else { d.left_0() })
                .flex()
                .items_center()
                .cursor_pointer()
                // the wheel over it still turns the strip
                .block_mouse_except_scroll()
                .text_color(primary())
                .bg(linear_gradient(if right { 90. } else { 270. }, linear_color_stop(clear, 0.), linear_color_stop(full, 0.6)))
                .child(icon(ic, 20.))
                .on_click(cx.listener(move |this, _, _, cx| {
                    let to = if right { -f32::from(this.tab_strip.max_offset().x) } else { 0. };
                    this.tab_strip.set_offset(gpui::point(px(to), px(0.)));
                    cx.notify();
                }))
                .into_any_element()
        };
        let mut out = vec![];
        if most > 1. && at > 1. {
            out.push(end("tabsLeft", "chevron_left", false, cx));
        }
        if most > 1. && at < most - 1. {
            out.push(end("tabsRight", "chevron_right", true, cx));
        }
        out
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
                .hover(|s| s.text_color(text())).lit(surface_hover(), None)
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
                    .lit(danger(), None)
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

    /// `.tb-mascot`: the face of the hero whose colours the window wears (a snowflake in winter, a wheel of
    /// the theme's colours where it has no hero).
    fn mascot(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let look = if self.settings.theme == "secret" { secret_look() } else { self.settings.theme.as_str() };
        let hero = if look == "rainbow" { Some(crate::data::THEME_HEROES[hue()]) } else { crate::data::mascot_hero(look) };
        let content = match hero {
            Some(hero) => {
                let rel = self.catalog.mascot(hero);
                let pic = self.picture_full(&rel, cx);
                self.mascot_face(pic, window)?
            }
            None if look == "winter" => self.mascot_snowflake(),
            // the settings are not read yet: whose face it is comes with them
            None if look.is_empty() => div().into_any_element(),
            None => self.mascot_wheel(),
        };
        // a press is near: the next hero is read before it is asked for
        if self.mascot_leans()
            && let Some(next) = crate::data::mascot_hero(&self.theme_after())
        {
            let next = self.catalog.mascot(next);
            let _ = self.picture_full(&next, cx);
        }
        // its lean may have begun in this very frame, when the turn ended
        if self.motion.lean.moving() {
            window.request_animation_frame();
        }
        Some(
            div()
                .id("themeMascot")
                .size(px(22.))
                .flex()
                .items_center()
                .justify_center()
                .flex_none()
                .cursor_pointer()
                // the box keeps its place while the face grows out of it
                .child(content)
                .on_hover(cx.listener(|this, over: &bool, _, cx| this.mascot_lean(*over, false, cx)))
                .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| this.mascot_lean(true, true, cx)))
                .on_mouse_down(MouseButton::Right, cx.listener(|this, e: &gpui::MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    this.mascot_menu = Some((f32::from(e.position.x), f32::from(e.position.y)));
                    cx.notify();
                }))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.mascot_lean(true, false, cx);
                    this.next_theme(cx);
                }))
                .into_any_element(),
        )
    }

    /// `.tb-user` signed in, `.tb-login` signed out.
    fn account_chip(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let acc = self.account.as_ref()?;
        let waiting = self.claims_waiting();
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
                .when(waiting > 0, |d| d.child(waiting_pill(waiting)))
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
        let menu = name.filter(|_| self.profile.menu_open).map(|n| self.account_menu(n, cx));
        // a menu with no place of its own is put over the chip, not under it
        Some(div().flex_none().relative().child(chip).children(menu.map(|m| div().absolute().left_0().top(px(32.)).child(m))).into_any_element())
    }

    /// titlebar.ts paintAccount's menu: the profile, the author's cabinet, signing out.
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
        let live = |d: gpui::Stateful<Div>| d.cursor_pointer().hover(|s| s.text_color(text())).lit(state_hover(), None);
        let waiting = self.claims_waiting();
        let panel = div()
            .id("accountMenu")
            .comes("accountMenu")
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
            .child(crate::pages::widgets::shuts_on_scroll(|this, _| this.profile.menu_open = false, cx))
            .child(live(item("accountProfile", "account_circle", L!("Мой профиль"))).on_click(cx.listener(|this, _, _, cx| {
                this.profile.menu_open = false;
                this.go(Page::Profile, cx);
            })))
            // a moderator's waiting author claims, straight to them
            .when(waiting > 0, |d| {
                d.child(live(item("accountClaims", "shield_person", L!("Заявки авторов")).child(waiting_pill(waiting))).on_click(cx.listener(|this, _, _, cx| {
                    this.profile.menu_open = false;
                    this.go(Page::Profile, cx);
                    this.profile.tab_asked = Some(crate::pages::ProfileTab::Moderation);
                })))
            })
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

    /// `#progressBar`: a card over the status bar while the core works, filled as far as it counted.
    pub fn progress_bar(&self, cx: &mut Context<Self>) -> Option<Div> {
        let p = self.progress.as_ref()?;
        let words = match &p.stage {
            Some(stage) if !p.label.is_empty() => format!("{} · {stage}", p.label),
            Some(stage) => stage.clone(),
            None => p.label.clone(),
        };
        let shown = self.motion.progress.map_or(1., |at| motion::ease_out(motion::part(at, motion::MEDIUM)));
        let left = if self.page_has_rail() { crate::panels::rail_w() + 27. } else { 27. };
        Some(
            div()
                .absolute()
                .left(px(left))
                .right(px(22.))
                .bottom(px(crate::panels::bottom_h() + 12. - 14. * (1. - shown)))
                .opacity(shown)
                .px(px(16.))
                .py(px(10.))
                .rounded(px(RADIUS_SM))
                .border_1()
                .border_color(border_strong())
                .bg(alpha(surface_solid(), 0.95))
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

    /// `#toasts`: the last words of the core.
    /// A word that something is done stands in the empty part of the status bar, over nothing. What
    /// asks for something (an error, a message with buttons) is a small note above it. One of each
    /// at most (`put_toast`): a run of installs changes the words and piles nothing up.
    /// While a window covers the page they keep to it (toast_tray.rs).
    pub fn toasts(&mut self, window: &Window, cx: &mut Context<Self>) -> Option<Div> {
        let front = crate::toast_tray::front();
        // the list itself shows what comes
        if self.toasts.is_empty() || self.toast_log.open {
            self.toast_over = front.is_some();
            return None;
        }
        if self.toast_over != front.is_some() {
            // they come anew where they belong now
            self.toast_over = front.is_some();
            let now = std::time::Instant::now();
            self.toasts.retain_mut(|t| {
                t.since = now;
                t.leaving.is_none()
            });
            self.motion.toast = Some(now);
            window.request_animation_frame();
        }
        if let Some(front) = front {
            return Some(self.toast_tray(front, window, cx));
        }
        // up to the buttons on the right of the status bar: match mode and a shuffle add to them
        let free = f32::from(self.tools_at.get().left()) - 4.;
        let above = crate::panels::bottom_h() + 8. + if self.progress.is_some() { 64. } else { 0. };
        let over = if self.toasts.iter().any(|t| asks(t.kind, &t.acts)) { self.note_tall.get() + 8. } else { 0. };
        Some(div().absolute().left_0().bottom_0().children(self.toasts.iter().map(|t| match asks(t.kind, &t.acts) {
            true => self.toast_note(t, above, cx),
            false if self.line_is_tight(t) => self.toast_note(t, above + over, cx),
            false => self.toast_line(t, free, cx),
        })))
    }

    /// Whether the buttons of the status bar leave no room for the message beside them: in a narrow
    /// window, or when it is long, it is a note over the bar.
    fn line_is_tight(&self, t: &Toast) -> bool {
        let room = f32::from(self.tools_at.get().left() - self.says_at.get().left());
        room < 320_f32.max(line_w(&t.text) + if t.more > 0 { 130. } else { 60. })
    }

    /// The status bar's words on Dota, and the colour of the dot before them.
    pub fn dota_says(&self) -> (gpui::Rgba, String) {
        match (&self.dota_path, self.dota_running) {
            (Some(_), true) if self.after_dota.len() > 0 => (warning(), L!("Dota 2 открыта, ждёт изменений: {0}", self.after_dota.len())),
            (Some(_), true) => (warning(), L!("Dota 2 открыта: закрой её, чтобы ставить моды")),
            (Some(_), false) => (success(), L!("Dota 2 найдена")),
            (None, _) => (danger(), L!("Dota 2 не найдена — укажи путь в настройках")),
        }
    }

    pub fn statusbar(&mut self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (dot, label) = self.dota_says();
        let says_at = self.says_at.clone();
        let tools_at = self.tools_at.clone();
        // a plain message takes the place of these words
        let words = self.toasts.iter().find(|t| !self.toast_over && !self.line_is_tight(t) && !asks(t.kind, &t.acts)).map_or(1., crate::toast_line::says);
        let mods_on = !self.master_off;
        let shuffle = self.shuffle_button(f32::from(window.viewport_size().width), cx);
        let match_pill = self.match_pill(cx);
        let group = || {
            div()
                .flex()
                .flex_none()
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
                .text_size(px(TEXT_SM))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(muted())
                .cursor_pointer()
                .hover(|s| s.text_color(text()))
        };
        div()
            .h(px(crate::panels::bottom_h()))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(10.))
            .pl_3()
            .pr_3()
            .border_t_1()
            .border_color(border())
            .bg(alpha(bg_base(), 0.68))
            .text_size(px(TEXT_SM))
            .text_color(muted())
            .child(self.toast_bell(cx))
            // the first to give way in a narrow window: the dot alone says it too
            .child(div().relative().flex().items_center().gap(px(10.)).min_w_0().flex_shrink(30.).child(canvas(move |b, _, _| says_at.set(b), |_, _, _, _| {}).absolute().size_full())
            .child(div().size(px(7.)).flex_none().rounded_full().opacity(words).bg(dot).when(dot == success(), |d| {
                d.shadow(vec![shadow_of(gpui::rgba(0x34d39980), 0., 0., 8.)])
            }))
            .child(div().id("statusWords").min_w_0().opacity(words).truncate().child(label).when(self.dota_running, |d| {
                d.tooltip(crate::pages::tip(L!("Пока игра открыта, она держит свои файлы. Ставь, переключай и удаляй моды как обычно: приложение сделает это само, когда игра закроется.")))
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| this.ask_left_over(true, cx)))
            })))
            .child(
                div()
                    .relative()
                    .child(canvas(move |b, _, _| tools_at.set(b), |_, _, _, _| {}).absolute().top_0().left_0().size_full())
                    .ml_auto()
                    .pl_2()
                    .flex()
                    // in a narrow window match mode's words give way, and no button is lost
                    .min_w_0()
                    .items_center()
                    .gap_2()
                    // while something is shuffling (shuffle_popup.rs)
                    .children(shuffle)
                    .child(match_pill)
                    .child(
                        group()
                            .child(part("openModsFolderBtn").child(Part::First.lit()).child(icon("folder_open", 17.)).when(f32::from(window.viewport_size().width) >= FOLDER_WORD_FROM, |d| d.child(L!("Папка модов"))).tooltip(crate::pages::tip(L!("Папка модов"))).on_click(
                                // the core knows the folder the mods are written into, and says why there is none
                                cx.listener(|this, _, _, cx| {
                                    this.open_mods_folder(cx);
                                }),
                            ))
                            .child(div().w(px(1.)).bg(border()))
                            .child(
                                part("modsMasterBtn")
                                    .child(Part::Last.lit())
                                    .child(L!("Моды:"))
                                    .child(
                                        div()
                                            .ml(px(-4.))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(if mods_on { success() } else { danger() })
                                            .child(if mods_on { L!("вкл") } else { L!("выкл") }),
                                    )
                                    .child(switch(mods_on))
                                    .on_click(cx.listener(|this, _, _, cx| this.switch_mods(cx))),
                            ),
                    )
                    .child(
                        div()
                            .id("launchBtn")
                            .flex_none()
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
                            .relative()
                            .active(|s| s.opacity(0.82))
                            .children(crate::theme_fx::button_light(palette()))
                            .child(crate::feel::veil(alpha(white(), 0.22), None, None))
                            .child(icon("play_arrow", 18.))
                            .child(L!("Играть"))
                            // the core's launch: Steam, with the launch options and the checks before it
                            .on_click(cx.listener(|this, _, _, cx| this.launch_game(cx))),
                    ),
            )
    }
}

/// The mods folder's button has its words in a window this wide, px, and its icon alone in a narrower one.
const FOLDER_WORD_FROM: f32 = 1100.;

/// About how wide the status bar's words are, px: enough to tell what fits from what does not.
fn line_w(text: &str) -> f32 {
    text.chars().map(|c| if c >= '\u{2e80}' { 13. } else { 7.4 }).sum()
}

/// A message to act on, not just a word that something is done.
pub fn asks(kind: ToastKind, acts: &[Act]) -> bool {
    kind == ToastKind::Error || !acts.is_empty()
}

/// A plain message replaced sooner than this was not read.
const READ: std::time::Duration = std::time::Duration::from_secs(1);

/// The new message in the place of the one of its sort on show, which is counted if it was not read.
fn put_toast(on_show: &mut Vec<Toast>, mut new: Toast) {
    let sort = asks(new.kind, &new.acts);
    if let Some(i) = on_show.iter().position(|t| asks(t.kind, &t.acts) == sort) {
        let old = on_show.remove(i);
        // the box stays and the words in it change; one on its way back turns round
        new.since = if old.leaving.is_none() { old.since } else { crate::toast_line::began(crate::toast_line::at(&old)) };
        let unread = if sort { new.kind == ToastKind::Error && old.kind == ToastKind::Error } else { old.said.elapsed() < READ };
        if unread {
            new.more = old.more + usize::from(old.text != new.text);
        }
    }
    on_show.push(new);
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ToastKind {
    Ok,
    Info,
    Error,
}

impl Shell {
    pub fn open_mods_folder(&mut self, cx: &mut Context<Self>) {
        self.call("misc:openLangFolder", vec![], cx, |this, r, cx| {
            if let Err(e) = r {
                this.toast(e, ToastKind::Error, cx);
            }
        });
    }

    /// The switch of all the mods at once.
    pub fn switch_mods(&mut self, cx: &mut Context<Self>) {
        let mods_on = !self.master_off;
        self.call("mods:setMaster", vec![json!(!mods_on)], cx, move |this, r, cx| {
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
    }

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
        // the screen that asked says it as an error, and it is only put off (after_dota.rs)
        let put_off = kind == ToastKind::Error && self.after_dota.is_news(&text);
        let (text, kind, ms) = if put_off { (self.after_dota.news().to_string().into(), ToastKind::Info, 6000) } else { (text, kind, ms) };
        let (acts, ms) = if kind == ToastKind::Error && acts.is_empty() { toast_help::for_error(&text, ms) } else { (acts, ms) };
        self.toast_kept(kind, &text, cx);
        self.toast_id += 1;
        let id = self.toast_id;
        let since = std::time::Instant::now();
        self.motion.toast = Some(since);
        put_toast(&mut self.toasts, Toast { id, text, kind, since, said: since, acts, ms, wait: 0, more: 0, leaving: None });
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
                if this.toasts.iter().any(|t| t.id == id && t.wait == wait) {
                    this.toast_leave(id, cx);
                }
            });
        })
        .detach();
    }

    /// ui/toast.ts hold and release: under the pointer it waits, and its time starts over after.
    pub fn toast_held(&mut self, id: usize, on: bool, cx: &mut Context<Self>) {
        if !on {
            self.toast_wait(id, cx);
        } else if let Some(t) = self.toasts.iter_mut().find(|t| t.id == id) {
            t.wait += 1;
            if t.leaving.is_some() {
                t.since = crate::toast_line::began(crate::toast_line::at(t));
            }
            t.leaving = None;
            self.motion.toast = Some(std::time::Instant::now());
        }
    }

    /// On its way out, and gone once it is there.
    pub fn toast_leave(&mut self, id: usize, cx: &mut Context<Self>) {
        let Some(t) = self.toasts.iter_mut().find(|t| t.id == id && t.leaving.is_none()) else { return };
        let at = std::time::Instant::now();
        t.leaving = Some(at);
        self.motion.toast = Some(at);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(crate::toast_line::BACK).await;
            let _ = this.update(cx, |this, cx| {
                this.toasts.retain(|t| t.id != id || t.leaving != Some(at));
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}

#[cfg(test)]
mod toast_tests {
    use super::*;

    #[test]
    fn a_run_of_messages_leaves_the_last_word_and_the_last_error() {
        let mut on_show = Vec::new();
        let mut say = |id: usize, text: &str, kind: ToastKind| {
            let acts = if kind == ToastKind::Error { vec![Act::Report] } else { vec![] };
            put_toast(&mut on_show, Toast { id, text: text.to_string().into(), kind, since: std::time::Instant::now(), said: std::time::Instant::now(), acts, ms: 1, wait: 0, more: 0, leaving: None });
            on_show.iter().map(|t| (t.text.to_string(), t.more)).collect::<Vec<_>>()
        };
        for id in 0..20 {
            assert_eq!(say(id, &format!("mod {id}"), ToastKind::Ok).len(), 1);
        }
        say(20, "no room", ToastKind::Error);
        say(21, "no room", ToastKind::Error);
        say(22, "no network", ToastKind::Error);
        let left = say(23, "done", ToastKind::Info);
        assert_eq!(left, [("no network".to_string(), 1), ("done".to_string(), 20)]);
    }
}
