//! The mod window (renderer/catalog/modal/, styles/modal.css): the picture, what the mod is, its
//! styles, and Install or Remove through the core.

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::{Duration, Instant};

use gpui::{canvas, div, prelude::*, px, AnyElement, Bounds, Context, Pixels, Window};

use crate::feel::Lit;
use crate::data::{self, ModCard};
use crate::hands::{Mark, Named};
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

/// A catalog mod found in the library: either its own record or a member inside a pack
/// (renderer/core/installed.ts applyInstalled).
#[derive(Clone, Debug, PartialEq)]
pub struct InstalledHit {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    pub pack: Option<(String, String)>,
    pub covered: Option<String>,
    pub schema_off: bool,
    pub pre_patch: bool,
}

pub fn find_installed(installed: &[data::Installed], card: &ModCard, style: Option<&str>) -> Option<InstalledHit> {
    if let Some(r) = installed.iter().find(|r| {
        r.category_id == card.cat_id
            && r.catalog_name == card.name.as_ref()
            && (card.styles.is_empty() || r.style_label.as_deref() == style)
    }) {
        let covered = r.tags.iter().find(|t| t.kind == data::TagKind::Covered).map(|t| t.title.clone());
        let schema_off = r.tags.iter().any(|t| t.kind == data::TagKind::Warn && t.icon == Some("error"));
        return Some(InstalledHit {
            id: r.id.clone(),
            name: r.name.to_string(),
            enabled: r.enabled,
            pack: None,
            covered,
            schema_off,
            pre_patch: r.pre_patch,
        });
    }
    installed.iter().filter(|p| p.pack).find_map(|p| {
        let m = p.members.iter().find(|m| {
            m.category_id == card.cat_id
                && m.name == card.name.as_ref()
                && (card.styles.is_empty() || m.style_label.as_deref() == style)
        })?;
        Some(InstalledHit {
            id: m.id.clone(),
            name: m.name.clone(),
            enabled: m.enabled && p.enabled,
            pack: Some((p.id.clone(), p.name.to_string())),
            covered: None,
            schema_off: false,
            pre_patch: false,
        })
    })
}

impl Shell {
    pub fn open_mod(&mut self, card: ModCard, cx: &mut Context<Self>) {
        // mod-window.ts: open on the look the card was showing, else the installed one, else 0
        let key = super::mod_window_info::fav_key(&card.cat_id, &card.name);
        let style = self
            .cat
            .picked_styles
            .get(&key)
            .copied()
            .filter(|&i| i < card.styles.len())
            .or_else(|| card.styles.iter().position(|st| self.installed_as(&card, Some(st.label.as_str())).is_some()))
            .unwrap_or(0);
        let from = card_bounds(&card);
        self.mod_info_open(&card, cx);
        self.modal = Some(ModWindow { card, from, opened: Instant::now(), closing: None, style, installing: false });
        cx.notify();
    }

    /// The close: the window goes back into its card, then is gone.
    pub fn close_mod(&mut self, cx: &mut Context<Self>) {
        crate::sound::stop();
        if let Some(m) = self.modal.as_mut().filter(|m| m.closing.is_none()) {
            // closed while still opening: back from where it stands
            let p = open_progress(m.opened.elapsed());
            m.closing = Some(Instant::now() - CLOSE.mul_f32(1. - p));
            m.from = card_bounds(&m.card).or(m.from);
        }
        cx.notify();
    }

    /// The library record (or pack member) of this catalog mod in this style, as the core matches them.
    pub fn installed_as(&self, card: &ModCard, style: Option<&str>) -> Option<InstalledHit> {
        find_installed(&self.installed, card, style)
    }

    /// The window over the page, or nothing when no mod is open.
    pub fn mod_window(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        // the motion: 0 is the card, 1 the window in its place
        let p = {
            let m = self.modal.as_ref()?;
            match m.closing {
                Some(at) if at.elapsed() >= CLOSE => {
                    self.modal = None;
                    self.mod_info.movie.stop();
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
        // the window's corners, opening from the card's
        let radius = lerp(RADIUS_LG, 12., p);
        let body = self.mod_body(&card, window, cx);

        // where the window ends: min(1180, 94% of the window) wide (modal.css .mod-page), as tall
        // as its content up to the window, in the middle of it
        let view = window.viewport_size();
        let (vw, vh) = (f32::from(view.width), f32::from(view.height));
        let w_end = (vw * 0.94).min(1180.);
        let body_h = BODY_H.with(|b| *b.borrow());
        let h_end = (body_h + 2.).min(vh - 48.);
        let (left_end, top_end) = ((vw - w_end) / 2., ((vh - h_end) / 2.).max(24.));
        // where it starts: the card's place and size; without one, a little smaller in the same
        // place, fading in
        let (left0, top0, w0, h0) = match from {
            Some(b) => (f32::from(b.origin.x), f32::from(b.origin.y), f32::from(b.size.width), f32::from(b.size.height)),
            None => {
                let s = 0.92;
                (left_end + w_end * (1. - s) / 2., top_end + h_end * (1. - s) / 2., w_end * s, h_end * s)
            }
        };
        let (left, top, w, h) = (lerp(left0, left_end, p), lerp(top0, top_end, p), lerp(w0, w_end, p), lerp(h0, h_end, p));
        // the window over the card at the start of the way, the card through it at the end
        let opacity = if from.is_some() { (p / 0.25).min(1.) } else { p };
        let body_opacity = ((p - 0.35) / 0.5).clamp(0., 1.);
        let closing = self.modal.as_ref().is_some_and(|m| m.closing.is_some());

        Some(
            crate::toast_tray::covering()
                .id("modal-overlay")
                .named(|| Mark::new("mod-window").text(card.name.to_string()).over())
                .absolute()
                .size_full()
                // the dark around the window takes the pointer: a click there closes it and does
                // not reach the tile under it
                .occlude()
                .bg(gpui::rgba(0x0303_0600 | ((0.7 * p * 255.) as u32)))
                .on_click(cx.listener(|this, _, _, cx| this.close_mod(cx)))
                .child(
                    div()
                        .id("modal")
                        .absolute()
                        .left(px(left))
                        .top(px(top))
                        .w(px(w))
                        .h(px(h))
                        .rounded(px(radius))
                        .overflow_hidden()
                        .opacity(opacity)
                        .bg(surface_solid())
                        .border_1()
                        .border_color(win_edge())
                        .shadow(win_light())
                        // a click inside is not a click on the dark around it
                        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(
                            div()
                                .id("modal-body")
                                .size_full()
                                .overflow_y_scroll()
                                .opacity(body_opacity)
                                .child(
                                    // laid out at its final width, the window's growth only clips it
                                    div()
                                        .relative()
                                        .w(px(w_end - 2.))
                                        .flex_none()
                                        // the body's own height, for where the window ends next frame
                                        .child(
                                            canvas(
                                                |b, _, _| BODY_H.with(|h| *h.borrow_mut() = f32::from(b.size.height)),
                                                |_, _, _, _| {},
                                            )
                                            .absolute()
                                            .size_full(),
                                        )
                                        .child(body),
                                ),
                        )
                        .child(
                            div()
                                .id("modal-close")
                                .named(|| Mark::new("mod-close"))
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
                                .hover(|s| s.text_color(gpui::white())).lit(gpui::rgba(0xe81123d9), None)
                                .text_color(muted())
                                .child(crate::icons::icon("close", 20.))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.close_mod(cx);
                                })),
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
    static BODY_H: RefCell<f32> = const { RefCell::new(600.) };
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installed_lookup_finds_mods_inside_packs_and_inherits_pack_enabled() {
        let list = serde_json::json!({
            "installed": [{
                "id": "pack1", "name": "Общий пак", "kind": "pack", "categoryId": "heroes", "enabled": true,
                "files": [{ "root": "lang", "relPath": "pak40_dir.vpk" }],
                "members": [
                    { "id": "m1", "name": "Bare Axe", "categoryId": "heroes", "enabled": true },
                    { "id": "m2", "name": "Stylish", "categoryId": "heroes", "styleLabel": "Red", "enabled": false }
                ]
            }]
        });
        let (installed, _, _) = data::installed_from(&list, &data::CatalogData::default());
        let plain = ModCard {
            name: "Bare Axe".into(), cat_id: "heroes".into(), cat_label: "Heroes".into(),
            ..Default::default()
        };
        let hit = find_installed(&installed, &plain, None).expect("packed mod must be found");
        assert_eq!(hit.id, "m1");
        assert!(hit.enabled);
        assert_eq!(hit.pack, Some(("pack1".into(), "Общий пак".into())));

        let styled = ModCard {
            name: "Stylish".into(),
            styles: vec![data::Style { label: "Red".into(), color: None, file: None, preview_name: None, preview: None }],
            ..plain
        };
        let hit2 = find_installed(&installed, &styled, Some("Red")).expect("packed styled mod must be found");
        assert!(!hit2.enabled);
        assert!(find_installed(&installed, &styled, Some("Blue")).is_none());
    }
}
