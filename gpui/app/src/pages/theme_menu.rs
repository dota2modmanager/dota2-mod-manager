//! What the mascot does besides showing a face (renderer/ui/theme.ts, ui/theme-menu.ts): the turn
//! that carries a theme change, the rainbow's round of the eight heroes, and the right-button menu
//! that loads, saves and drops a theme of one's own. A custom theme's picture is drawn here too
//! (ui/custom-theme.ts themeCss).

use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{anchored, deferred, div, img, prelude::*, px, AnyElement, Context, FontWeight, ObjectFit, RenderImage};

use super::settings_themes::{load_stored_theme, theme_round, HALLOWEEN_ON};
use crate::feel::Comes;
use crate::icons::icon;
use crate::motion;
use crate::theme::*;
use crate::{L, Shell};

/// `.tb-mascot.spinning`: the turn takes --dur-medium-long, and the theme changes half way.
pub const SPIN: Duration = Duration::from_millis(460);

/// `mascotSpin`: the face's size at `t` of the turn. GPUI cannot turn a picture, so the old face
/// shrinks away, and the new one springs out past its size and settles.
pub fn spin_scale(t: f32) -> f32 {
    if t < 0.5 {
        return 1. - 0.85 * motion::ease_in_out(t * 2.);
    }
    let t = t * 2. - 1.;
    // cubic-bezier's back-out, by its formula
    let back = 1. + 2.7 * (t - 1.).powi(3) + 1.7 * (t - 1.).powi(2);
    0.15 + 0.85 * back
}

/// The mascot's picture taken apart: GPUI plays a moving picture by drawing the whole window at the
/// screen's own rate, so its pictures are drawn one at a time here, on the lights' slow clock.
pub struct Face {
    /// the picture they are of
    of: u64,
    /// each with the moment it ends, ms from the first
    frames: Vec<(Arc<RenderImage>, u32)>,
}

impl Face {
    fn read(of: &gpui::Image) -> Face {
        use image::AnimationDecoder;
        let mut end = 0;
        let decoder = image::codecs::gif::GifDecoder::new(std::io::Cursor::new(&of.bytes));
        let frames = decoder.map(|d| d.into_frames().take_while(Result::is_ok).flatten().collect::<Vec<_>>()).unwrap_or_default();
        let frames = frames
            .into_iter()
            .map(|f| {
                let (ms, of) = f.delay().numer_denom_ms();
                end += (ms / of.max(1)).max(20);
                let mut buf = f.into_buffer();
                // GPUI draws blue first
                buf.pixels_mut().for_each(|p| p.0.swap(0, 2));
                (Arc::new(RenderImage::new(vec![image::Frame::new(buf)])), end)
            })
            .collect();
        Face { of: of.id(), frames }
    }

    fn now(&self) -> Option<Arc<RenderImage>> {
        let whole = self.frames.last()?.1;
        let at = (crate::theme_fx::round(whole as f32 / 1000.) * whole as f32) as u32;
        self.frames.iter().find(|(_, end)| at < *end).or(self.frames.last()).map(|(i, _)| i.clone())
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum ThemeAction {
    Load,
    Save,
    Drop,
}

/// ui/menu.ts MenuItem: a word with an icon, or a line between groups.
#[derive(Clone)]
pub struct ThemeMenuItem {
    pub label: String,
    pub icon: &'static str,
    pub danger: bool,
    pub separator: bool,
    pub action: ThemeAction,
}

/// theme-menu.ts bindThemeMenu: the items and their order; dropping is offered only with a theme of one's own.
pub fn menu_entries(is_custom: bool, has_custom: bool) -> Vec<ThemeMenuItem> {
    let item = |label: String, icon: &'static str, danger: bool, action: ThemeAction| ThemeMenuItem { label, icon, danger, separator: false, action };
    let mut out = vec![
        item(L!("Загрузить тему из файла…"), "upload_file", false, ThemeAction::Load),
        item(if is_custom { L!("Сохранить тему в файл…") } else { L!("Сохранить эти цвета как тему…") }, "download", false, ThemeAction::Save),
    ];
    if has_custom {
        out.push(ThemeMenuItem { label: String::new(), icon: "", danger: false, separator: true, action: ThemeAction::Drop });
        out.push(item(L!("Убрать свою тему"), "delete", true, ThemeAction::Drop));
    }
    out
}

impl Shell {
    /// The mascot's picture for this moment, `side` px: one of a moving one's, or the picture itself.
    pub fn mascot_face(&mut self, picture: Arc<gpui::Image>, side: f32) -> AnyElement {
        if picture.format != gpui::ImageFormat::Gif {
            return img(picture).size(px(side)).into_any_element();
        }
        if self.face.as_ref().is_none_or(|f| f.of != picture.id()) {
            self.face = Some(Face::read(&picture));
        }
        match self.face.as_ref().and_then(Face::now) {
            Some(frame) => img(frame).size(px(side)).into_any_element(),
            None => img(picture).size(px(side)).into_any_element(),
        }
    }

    /// theme.ts spin: the mascot turns and `swap` runs half way; a turn already under way swaps at once.
    pub fn spin_then(&mut self, swap: impl FnOnce(&mut Self, &mut Context<Self>) + 'static, cx: &mut Context<Self>) {
        if self.motion.spin.is_some_and(|at| at.elapsed() < SPIN) {
            swap(self, cx);
            return;
        }
        self.motion.spin = Some(Instant::now());
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SPIN / 2).await;
            let _ = this.update(cx, |this, cx| swap(this, cx));
        })
        .detach();
    }

    /// The mascot's size now: 1, or what its turn has shrunk it to.
    pub fn mascot_scale(&self) -> f32 {
        self.motion.spin.map_or(1., |at| if at.elapsed() < SPIN { spin_scale(motion::part(at, SPIN)) } else { 1. })
    }

    /// theme.ts: a click goes to the next theme of the round, unless the face is still turning.
    pub fn next_theme(&mut self, cx: &mut Context<Self>) {
        if self.motion.spin.is_some_and(|at| at.elapsed() < SPIN) {
            return;
        }
        let round = theme_round(self.set_ui.custom_theme.is_some(), self.set_ui.secret_on, self.set_ui.blood_on && HALLOWEEN_ON, self.event_on);
        let at = round.iter().position(|id| *id == self.settings.theme);
        let next = round[at.map_or(0, |i| (i + 1) % round.len())].to_string();
        self.wear_theme(next, cx);
    }

    /// At start: the user's own theme, and the loop that moves the rainbow to the next hero every HUE_MS.
    pub fn start_themes(&mut self, cx: &mut Context<Self>) {
        if let Some(t) = load_stored_theme() {
            set_custom_palette(Some(t.palette));
            self.set_ui.custom_theme = Some(t);
            if self.settings.theme == "custom" {
                set_theme("custom");
            }
        }
        cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(Duration::from_millis(HUE_MS)).await;
            let alive = this.update(cx, |this, cx| {
                if rainbow_worn() {
                    let next = hue_at((hue() as u64 + 1) * HUE_MS);
                    this.spin_then(move |_, cx| {
                        set_hue(next);
                        cx.notify();
                    }, cx);
                }
            });
            if alive.is_err() {
                break;
            }
        })
        .detach();
    }

    /// custom-theme.ts themeCss: the theme's picture under the window, the floor colour over it at 82%.
    pub fn theme_backdrop(&self) -> Option<AnyElement> {
        if self.settings.theme != "custom" {
            return None;
        }
        let picture = self.set_ui.custom_theme.as_ref()?.picture.clone()?;
        Some(
            div()
                .absolute()
                .size_full()
                .child(img(picture).size_full().object_fit(ObjectFit::Cover))
                .child(div().absolute().size_full().bg(alpha(palette().surface, 0.82)))
                .into_any_element(),
        )
    }

    /// The menu on the mascot, at the click (ui/menu.ts); a click outside closes it.
    pub fn mascot_menu_layer(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (x, y) = self.mascot_menu?;
        let is_custom = self.settings.theme == "custom";
        let items = menu_entries(is_custom, self.set_ui.custom_theme.is_some());
        Some(
            deferred(
                anchored().position(gpui::point(px(x), px(y))).snap_to_window_with_margin(px(8.)).child(
                    div()
                        .id("mascotMenu")
                        .comes("mascotMenu")
                        .occlude()
                        .min_w(px(232.))
                        .p_1()
                        .rounded(px(RADIUS_SM))
                        .border_1()
                        .border_color(border())
                        .bg(surface_solid())
                        .shadow(vec![shadow_of(shadow_ink(0.55), 0., 10., 34.)])
                        .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                            this.mascot_menu = None;
                            cx.notify();
                        }))
                        .children(items.into_iter().enumerate().map(|(i, it)| {
                            if it.separator {
                                return div().h(px(1.)).my_1().mx_2().bg(border()).into_any_element();
                            }
                            let (is_danger, action) = (it.danger, it.action);
                            div()
                                .id(("mascotMenuItem", i))
                                .flex()
                                .items_center()
                                .gap_2()
                                .px_3()
                                .py_2()
                                .rounded(px(RADIUS_XS))
                                .text_size(px(TEXT_SM))
                                .font_weight(FontWeight::SEMIBOLD)
                                .whitespace_nowrap()
                                .cursor_pointer()
                                .text_color(if is_danger { danger() } else { muted() })
                                .hover(move |s| {
                                    s.bg(if is_danger { alpha(danger(), 0.14) } else { state_hover() })
                                        .text_color(if is_danger { danger() } else { text() })
                                })
                                .child(icon(it.icon, 16.).text_color(if is_danger { danger() } else { primary() }))
                                .child(it.label.clone())
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.mascot_menu = None;
                                    cx.notify();
                                    match action {
                                        ThemeAction::Load => this.load_custom_theme(cx),
                                        ThemeAction::Save => this.save_custom_theme(is_custom, cx),
                                        ThemeAction::Drop => this.drop_custom_theme(is_custom, cx),
                                    }
                                }))
                                .into_any_element()
                        })),
                ),
            )
            .with_priority(1)
            .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_face_shrinks_away_half_way_and_springs_back_past_its_size() {
        assert_eq!(spin_scale(0.), 1.);
        let low = (0..=100).map(|i| spin_scale(i as f32 / 100.)).fold(1., f32::min);
        assert!((low - 0.15).abs() < 0.05);
        assert!((0..=100).map(|i| spin_scale(i as f32 / 100.)).fold(0., f32::max) > 1.05);
        assert!((spin_scale(1.) - 1.).abs() < 1e-3);
    }

    #[test]
    fn dropping_is_offered_only_with_a_theme_of_ones_own() {
        assert_eq!(menu_entries(false, false).len(), 2);
        let with = menu_entries(true, true);
        assert_eq!(with.len(), 4);
        assert!(with[3].danger && with[2].separator);
    }

    #[test]
    fn the_rainbow_goes_round_the_eight() {
        assert_eq!((hue_at(0), hue_at(HUE_MS - 1), hue_at(HUE_MS), hue_at(HUE_MS * 8)), (0, 0, 1, 0));
    }
}
