//! The mod window (renderer/catalog/modal/, styles/modal.css): the picture, what the mod is, its
//! styles, and Install or Remove through the core.

use gpui::{div, img, prelude::*, px, rgb, rgba, AnyElement, Context, FontWeight, ObjectFit, SharedString};
use serde_json::json;

use crate::data::{self, ModCard};
use crate::theme::*;
use crate::Shell;

/// What the catalog lists but the core does not install as a mod: the tools run as programs, the
/// guides and sites are reading. Their windows are not ported yet.
const NOT_INSTALLED: &[&str] = &["tools", "guides", "sites", "news"];

pub struct ModWindow {
    pub card: ModCard,
    /// the style picked, when the mod has styles
    pub style: usize,
    pub confirm_remove: bool,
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
        self.modal = Some(ModWindow { card, style, confirm_remove: false, installing: false });
        cx.notify();
    }

    /// The library record of this catalog mod in this style, as the core matches them.
    fn installed_as(&self, card: &ModCard, style: Option<&str>) -> Option<&data::Installed> {
        self.installed.iter().find(|r| {
            r.category_id == card.cat_id
                && r.catalog_name == card.name.as_ref()
                && (card.styles.is_empty() || r.style_label.as_deref() == style)
        })
    }

    fn install(&mut self, cx: &mut Context<Self>) {
        let Some(m) = self.modal.as_mut() else { return };
        m.installing = true;
        let c = &m.card;
        let st = c.styles.get(m.style);
        let payload = json!({
            "categoryId": c.cat_id,
            "name": c.name.as_ref(),
            "styleLabel": st.map(|s| s.label.clone()),
            "fileRef": st.and_then(|s| s.file.clone()).or_else(|| c.file.clone()),
            "preview": st.and_then(|s| s.preview_name.clone()).or_else(|| c.preview_name.clone()),
        });
        self.call("mods:install", vec![payload], cx, |this, r, cx| {
            if let Some(m) = this.modal.as_mut() {
                m.installing = false;
            }
            if let Ok(v) = r {
                // what the install put out of the game to make room, as the web window toasts it
                let replaced: Vec<&str> = v["replaced"].as_array().into_iter().flatten().filter_map(|x| x.as_str()).collect();
                if !replaced.is_empty() {
                    this.notice = Some(format!("Replaced: {}", replaced.join(", ")));
                }
            }
            this.load_library(cx);
        });
    }

    fn remove_open_mod(&mut self, cx: &mut Context<Self>) {
        let Some(m) = self.modal.as_mut() else { return };
        if !m.confirm_remove {
            m.confirm_remove = true;
            cx.notify();
            return;
        }
        m.confirm_remove = false;
        let style = m.card.styles.get(m.style).map(|s| s.label.clone());
        let card = m.card.clone();
        let Some(id) = self.installed_as(&card, style.as_deref()).map(|r| r.id.clone()) else { return };
        self.call("mods:remove", vec![json!(id)], cx, |this, _, cx| this.load_library(cx));
    }

    /// The window over the page, or nothing when no mod is open.
    pub fn mod_window(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let m = self.modal.as_ref()?;
        let card = m.card.clone();
        let (style_ix, confirm_remove, installing) = (m.style, m.confirm_remove, m.installing);
        let style = card.styles.get(style_ix);
        let picture_rel = style.and_then(|s| s.preview.clone()).or_else(|| card.preview.clone());
        let picture = match picture_rel.as_deref().and_then(|r| self.picture_full(r, cx)) {
            Some(image) => img(image).size_full().object_fit(ObjectFit::Cover).into_any_element(),
            None => div().size_full().bg(bg_deep()).into_any_element(),
        };
        let installed = self.installed_as(&card, style.map(|s| s.label.as_str())).map(|r| r.enabled);
        let installable = !NOT_INSTALLED.contains(&card.cat_id.as_str());

        let meta: Vec<SharedString> = [Some(card.cat_label.to_string()), data::short_date(card.date)]
            .into_iter()
            .flatten()
            .map(SharedString::from)
            .collect();

        let action: AnyElement = if !installable {
            div().text_size(px(13.)).text_color(faint()).child("Opens in the Electron app for now").into_any_element()
        } else if installing {
            div().text_color(muted()).child("Installing…").into_any_element()
        } else if let Some(enabled) = installed {
            div()
                .flex()
                .items_center()
                .gap_3()
                .child(
                    div()
                        .text_size(px(14.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(success())
                        .child(if enabled { "Installed" } else { "Installed, switched off" }),
                )
                .child(
                    pill_button(if confirm_remove { "Remove from the game?" } else { "Remove" })
                        .id("modal-remove")
                        .text_color(danger())
                        .on_click(cx.listener(|this, _, _, cx| this.remove_open_mod(cx))),
                )
                .into_any_element()
        } else {
            div()
                .id("modal-install")
                .h(px(40.))
                .px_6()
                .flex()
                .items_center()
                .rounded_full()
                .bg(primary())
                .text_color(on_primary())
                .font_weight(FontWeight::BOLD)
                .cursor_pointer()
                .hover(|s| s.opacity(0.9))
                .child("Install")
                .on_click(cx.listener(|this, _, _, cx| this.install(cx)))
                .into_any_element()
        };

        let styles = card.styles.iter().enumerate().map(|(ix, st)| {
            let active = ix == style_ix;
            div()
                .id(("style", ix))
                .h(px(30.))
                .px_3()
                .flex()
                .items_center()
                .gap_2()
                .rounded_full()
                .border_1()
                .border_color(if active { primary() } else { border() })
                .when(active, |d| d.bg(primary_dim()))
                .cursor_pointer()
                .text_size(px(13.))
                .font_weight(FontWeight::SEMIBOLD)
                .when_some(st.color, |d, c| d.child(div().size(px(10.)).rounded_full().bg(rgb(c))))
                .child(st.label.clone())
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(m) = this.modal.as_mut() {
                        m.style = ix;
                        m.confirm_remove = false;
                    }
                    cx.notify();
                }))
        });

        Some(
            div()
                .id("modal-overlay")
                .absolute()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(rgba(0x05030cb3))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.modal = None;
                    cx.notify();
                }))
                .child(
                    div()
                        .id("modal")
                        .w(px(860.))
                        .max_h_full()
                        .flex()
                        .flex_col()
                        .rounded_xl()
                        .overflow_hidden()
                        .bg(surface_solid())
                        .border_1()
                        .border_color(border_strong())
                        .shadow_lg()
                        // a click inside is not a click on the dark around it
                        .on_click(|_, _, cx| cx.stop_propagation())
                        .child(
                            div()
                                .h(px(480.))
                                .w_full()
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
                                        .bg(rgba(0x0f0e13cc))
                                        .border_1()
                                        .border_color(border())
                                        .cursor_pointer()
                                        .child("✕")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.modal = None;
                                            cx.notify();
                                        })),
                                ),
                        )
                        .child(
                            div()
                                .p_6()
                                .flex()
                                .flex_col()
                                .gap_3()
                                .child(div().text_size(px(22.)).font_weight(FontWeight::BOLD).child(card.name.clone()))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .text_size(px(13.))
                                        .text_color(muted())
                                        .child(meta.join(" · "))
                                        .when(!card.author.is_empty(), |d| {
                                            d.child(
                                                div()
                                                    .px_2()
                                                    .rounded_full()
                                                    .border_1()
                                                    .border_color(border())
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .child(card.author.clone()),
                                            )
                                        }),
                                )
                                .when(!card.styles.is_empty(), |d| d.child(div().flex().flex_wrap().gap_2().children(styles)))
                                .child(div().pt_1().flex().child(action)),
                        ),
                )
                .into_any_element(),
        )
    }
}
