//! The mod window (renderer/catalog/modal/, styles/modal.css): the picture, what the mod is, its
//! styles, and Install or Remove through the core.

use std::cell::RefCell;

use gpui::{canvas, div, prelude::*, px, AnyElement, Context, Window};

use crate::feel::Lit;
use crate::data::{self, ModCard};
use crate::hands::{Mark, Named};
use crate::theme::*;
use crate::Shell;

pub struct ModWindow {
    pub card: ModCard,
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
        self.mod_info_open(&card, cx);
        self.modal = Some(ModWindow { card, style, installing: false });
        cx.notify();
    }

    pub fn close_mod(&mut self, cx: &mut Context<Self>) {
        crate::sound::stop();
        if self.modal.take().is_some() {
            self.mod_info.movie.stop();
        }
        cx.notify();
    }

    /// The library record (or pack member) of this catalog mod in this style, as the core matches them.
    pub fn installed_as(&self, card: &ModCard, style: Option<&str>) -> Option<InstalledHit> {
        find_installed(&self.installed, card, style)
    }

    /// The window over the page, or nothing when no mod is open.
    pub fn mod_window(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let card = self.modal.as_ref()?.card.clone();
        let body = self.mod_body(&card, window, cx);

        // where the window ends: as wide as its picture (`width_in`), as tall
        // as its content up to the window, in the middle of it
        let view = window.viewport_size();
        let (vw, vh) = (f32::from(view.width), f32::from(view.height));
        let w = width_in(vw, vh);
        let body_h = BODY_H.with(|b| *b.borrow());
        let h = (body_h + 2.).min(vh - 48.);
        let (left, top) = ((vw - w) / 2., ((vh - h) / 2.).max(24.));

        Some(
            crate::toast_tray::covering()
                .id("modal-overlay")
                .named(|| Mark::new("mod-window").text(card.name.to_string()).over())
                .absolute()
                .size_full()
                // the dark around the window takes the pointer: a click there closes it and does
                // not reach the tile under it
                .occlude()
                .bg(gpui::rgba(0x030306b2))
                .on_click(cx.listener(|this, _, _, cx| this.close_mod(cx)))
                .child(
                    div()
                        .id("modal")
                        .absolute()
                        .left(px(left))
                        .top(px(top))
                        .w(px(w))
                        .h(px(h))
                        .rounded(px(12.))
                        .overflow_hidden()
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
                                .child(
                                    // laid out at its final width, the window's growth only clips it
                                    div()
                                        .relative()
                                        .w(px(w - 2.))
                                        .flex_none()
                                        // the body's own height, for where the window ends next frame
                                        .child(
                                            canvas(
                                                |b, window, _| {
                                                    let now = f32::from(b.size.height);
                                                    if BODY_H.replace(now) != now {
                                                        window.request_animation_frame();
                                                    }
                                                },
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
                                .hover(|s| s.text_color(gpui::white())).lit(gpui::rgba(0xe81123d9), None)
                                .text_color(muted())
                                .child(crate::icons::icon("close", 20.))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.close_mod(cx);
                                })),
                        )
,
                )
                .into_any_element(),
        )
    }
}

/// What the window has beside its picture, and above and under it with the margins round the window.
const AROUND_W: f32 = 52.;
const AROUND_H: f32 = 312.;

/// The window's width in an app window of this size: as wide as its picture is, whole, at the
/// height left for it. Under 720 the words have no room, and the window scrolls.
fn width_in(vw: f32, vh: f32) -> f32 {
    ((vh - AROUND_H) * crate::PICTURE + AROUND_W).clamp(720., 1180.).min(vw * 0.94)
}

thread_local! {
    /// the window's body as last laid out, px; a guess before the first one
    static BODY_H: RefCell<f32> = const { RefCell::new(600.) };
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
