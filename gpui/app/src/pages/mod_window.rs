//! The mod window (renderer/catalog/modal/, styles/modal.css): the picture, what the mod is, its
//! styles, and Install or Remove through the core.

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::{Duration, Instant};

use gpui::{canvas, div, prelude::*, px, AnyElement, Bounds, Context, Pixels, Window};

use crate::data::{self, ModCard};
use crate::theme::*;
use crate::Shell;

pub struct ModWindow {
    pub card: ModCard,
    /// where the card it was opened from sat, to grow out of it and go back into it
    pub from: Option<Bounds<Pixels>>,
    pub opened: Instant,
    /// when the close began; the window is gone once the motion is over
    pub closing: Option<Instant>,
    /// the style picked, when the mod has styles
    pub style: usize,
    pub installing: bool,
}

impl Shell {
    pub fn open_mod(&mut self, card: ModCard, cx: &mut Context<Self>) {
        // the style already in the game, when one is
        let style = card
            .styles
            .iter()
            .position(|st| self.installed_as(&card, Some(st.label.as_str())).is_some())
            .unwrap_or(0);
        let from = card_bounds(&card);
        self.mod_info_open(&card, cx);
        self.modal = Some(ModWindow { card, from, opened: Instant::now(), closing: None, style, installing: false });
        cx.notify();
    }

    /// The close: the window goes back into its card, then is gone.
    pub fn close_mod(&mut self, cx: &mut Context<Self>) {
        if let Some(m) = self.modal.as_mut().filter(|m| m.closing.is_none()) {
            // closed while still opening: back from where it stands
            let p = open_progress(m.opened.elapsed());
            m.closing = Some(Instant::now() - CLOSE.mul_f32(1. - p));
            m.from = card_bounds(&m.card).or(m.from);
        }
        cx.notify();
    }

    /// The library record of this catalog mod in this style, as the core matches them.
    pub fn installed_as(&self, card: &ModCard, style: Option<&str>) -> Option<&data::Installed> {
        self.installed.iter().find(|r| {
            r.category_id == card.cat_id
                && r.catalog_name == card.name.as_ref()
                && (card.styles.is_empty() || r.style_label.as_deref() == style)
        })
    }

    /// The window over the page, or nothing when no mod is open.
    pub fn mod_window(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        // the motion: 0 is the card, 1 the window in its place
        let p = {
            let m = self.modal.as_ref()?;
            match m.closing {
                Some(at) if at.elapsed() >= CLOSE => {
                    self.modal = None;
                    return None;
                }
                Some(at) => 1. - ease_in(at.elapsed().as_secs_f32() / CLOSE.as_secs_f32()),
                None => open_progress(m.opened.elapsed()),
            }
        };
        let m = self.modal.as_ref()?;
        let still_moving = m.closing.is_some() || p < 1.;
        if still_moving {
            window.request_animation_frame();
        }
        let from = m.from;
        let card = m.card.clone();
        let style = card.styles.get(m.style);
        let picture_rel = style.and_then(|s| s.preview.clone()).or_else(|| card.preview.clone());
        // the window's corners, opening from the card's
        let radius = lerp(RADIUS_LG, 12., p);
        let r = px(radius - 1.);
        let picture = crate::cover_of(
            picture_rel.as_deref().and_then(|rel| self.picture_full(rel, cx)),
            gpui::Corners { top_left: r, top_right: r, bottom_left: px(0.), bottom_right: px(0.) },
        );
        let body = self.mod_body(&card, window, cx);

        // where the window ends: 860 wide at most, its picture 16:9, in the middle of the window
        let view = window.viewport_size();
        let (vw, vh) = (f32::from(view.width), f32::from(view.height));
        let w_end = (vw - 48.).min(860.);
        let pic_end = w_end * 9. / 16.;
        let body_h = BODY_H.with(|b| *b.borrow());
        let h_end = (pic_end + body_h).min(vh - 48.);
        let (left_end, top_end) = ((vw - w_end) / 2., ((vh - h_end) / 2.).max(24.));
        // where it starts: the card, its picture 16:10 and the rest of it cut to the card's height;
        // without one, a little smaller in the same place, fading in
        let (left0, top0, w0, pic0, body0) = match from {
            Some(b) => {
                let (x, y, w, h) = (f32::from(b.origin.x), f32::from(b.origin.y), f32::from(b.size.width), f32::from(b.size.height));
                (x, y, w, w * 10. / 16., (h - w * 10. / 16.).max(0.))
            }
            None => {
                let s = 0.92;
                (left_end + w_end * (1. - s) / 2., top_end + h_end * (1. - s) / 2., w_end * s, pic_end * s, body_h * s)
            }
        };
        let (left, top, w) = (lerp(left0, left_end, p), lerp(top0, top_end, p), lerp(w0, w_end, p));
        let pic_h = lerp(pic0, pic_end, p).min(vh - 48.);
        let body_max = lerp(body0, (h_end - pic_end).max(0.) + 0.5, p);
        // the window over the card at the start of the way, the card through it at the end
        let opacity = if from.is_some() { (p / 0.25).min(1.) } else { p };
        let body_opacity = ((p - 0.35) / 0.5).clamp(0., 1.);
        let closing = self.modal.as_ref().is_some_and(|m| m.closing.is_some());

        Some(
            div()
                .id("modal-overlay")
                .absolute()
                .size_full()
                // the dark around the window takes the pointer: a click there closes it and does
                // not reach the tile under it
                .occlude()
                .bg(gpui::rgba(0x030306_00 | ((0.7 * p * 255.) as u32)))
                .on_click(cx.listener(|this, _, _, cx| this.close_mod(cx)))
                .child(
                    div()
                        .id("modal")
                        .absolute()
                        .left(px(left))
                        .top(px(top))
                        .w(px(w))
                        .flex()
                        .flex_col()
                        .rounded(px(radius))
                        .overflow_hidden()
                        .opacity(opacity)
                        .bg(surface_solid())
                        .border_1()
                        .border_color(border_strong())
                        .shadow_lg()
                        // a click inside is not a click on the dark around it
                        .on_click(|_, _, cx| cx.stop_propagation())
                        .child(
                            div()
                                .h(px(pic_h))
                                .w_full()
                                .flex_none()
                                .relative()
                                .child(picture)
                                .child(
                                    div()
                                        .id("modal-close")
                                        .absolute()
                                        .top_3()
                                        .right_3()
                                        .size(px(36.))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .rounded_full()
                                        .bg(gpui::rgba(0x0f0e13cc))
                                        .border_1()
                                        .border_color(border())
                                        .cursor_pointer()
                                        .opacity(body_opacity)
                                        .hover(|s| s.bg(gpui::rgba(0xe81123d9)).text_color(gpui::white()))
                                        .child("✕")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            cx.stop_propagation();
                                            this.close_mod(cx);
                                        })),
                                ),
                        )
                        .child(
                            div()
                                .id("modal-body")
                                .max_h(px(body_max))
                                .overflow_y_scroll()
                                .opacity(body_opacity)
                                .child(
                                    div()
                                        .relative()
                                        .p_6()
                                        .flex()
                                        .flex_col()
                                        .gap_3()
                                        // the body's own height, for where the window ends next frame
                                        .child(
                                            canvas(
                                                |b, _, _| BODY_H.with(|h| *h.borrow_mut() = f32::from(b.size.height)),
                                                |_, _, _, _| {},
                                            )
                                            .absolute()
                                            .size_full(),
                                        )
                                        .children(body),
                                ),
                        )
                        .when(closing, |d| d.occlude()),
                )
                .into_any_element(),
        )
    }
}

/// modal-motion.ts: the opening's 320 ms (--dur-slow) on --ease-out, the closing shorter.
const OPEN: Duration = Duration::from_millis(320);
const CLOSE: Duration = Duration::from_millis(220);

fn open_progress(t: Duration) -> f32 {
    ease_out(t.as_secs_f32() / OPEN.as_secs_f32())
}

/// --ease-out, cubic-bezier(0.16, 1, 0.3, 1): fast away, a long soft landing.
pub fn ease_out(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    1. - (1. - t).powi(4)
}

/// --ease-in: slow away, fast at the end.
pub fn ease_in(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * t
}

pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

thread_local! {
    /// each card's place on screen as last drawn, by its category and name
    static CARDS: RefCell<HashMap<(String, String), Bounds<Pixels>>> = RefCell::new(HashMap::new());
    /// the window's body as last laid out, px; a guess before the first one
    static BODY_H: RefCell<f32> = const { RefCell::new(190.) };
}

/// Kept by each card as it is drawn (card.rs), for the window to grow out of.
pub fn note_card_bounds(card: &ModCard, b: Bounds<Pixels>) {
    CARDS.with(|c| c.borrow_mut().insert((card.cat_id.clone(), card.name.to_string()), b));
}

fn card_bounds(card: &ModCard) -> Option<Bounds<Pixels>> {
    CARDS.with(|c| c.borrow().get(&(card.cat_id.clone(), card.name.to_string())).copied())
}

/// The cards drawn this frame start over: a card scrolled away is not grown out of.
pub fn forget_cards() {
    CARDS.with(|c| c.borrow_mut().clear());
}
