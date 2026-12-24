//! The preset card's right-button menu (views/presets.ts menu, ui/menu.ts): update, rename, the
//! community publish or take-down, and delete. The items are pure and tested; the layer is the
//! row menu's (lib_menu.rs), deferred and anchored at the click, kept inside the window.

use gpui::{anchored, deferred, div, prelude::*, px, AnyElement, Context, FontWeight};

use super::preset_community::CommunityShare;
use super::widgets::hung;
use crate::feel::Comes;
use crate::icons::icon;
use crate::theme::*;
use crate::{L, Shell};

/// One thing the menu can do; the card it does it to is the menu's own id.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum PresetAction {
    Update,
    Rename,
    Publish,
    Unpublish,
    Delete,
}

/// ui/menu.ts MenuItem: a word with an icon, or a line between groups.
#[derive(Clone)]
pub struct PresetMenuItem {
    pub label: String,
    pub icon: &'static str,
    pub danger: bool,
    pub separator: bool,
    pub action: PresetAction,
}

/// The menu open over the list, at the click's window coordinates.
pub struct PresetMenu {
    pub id: String,
    pub x: f32,
    pub y: f32,
    pub items: Vec<PresetMenuItem>,
}

fn entry(label: String, icon: &'static str, action: PresetAction) -> PresetMenuItem {
    PresetMenuItem { label, icon, danger: false, separator: false, action }
}

/// views/presets.ts menu: the items and their order, the community one only when it is on.
pub fn menu_entries(share: CommunityShare) -> Vec<PresetMenuItem> {
    let mut out = vec![
        entry(L!("Обновить по текущему состоянию"), "save", PresetAction::Update),
        entry(L!("Переименовать"), "edit", PresetAction::Rename),
    ];
    match share {
        CommunityShare::Off => {}
        CommunityShare::Published => out.push(entry(L!("Снять с публикации в сообществе"), "cloud_off", PresetAction::Unpublish)),
        _ => out.push(entry(L!("Опубликовать в сообществе"), "public", PresetAction::Publish)),
    }
    out.push(PresetMenuItem { label: String::new(), icon: "", danger: false, separator: true, action: PresetAction::Delete });
    out.push(PresetMenuItem { label: L!("Удалить"), icon: "delete", danger: true, separator: false, action: PresetAction::Delete });
    out
}

impl Shell {
    /// views/presets.ts menu: the card's menu at the click (right button on an own card).
    pub fn open_preset_menu(&mut self, id: &str, at: gpui::Point<gpui::Pixels>, cx: &mut Context<Self>) {
        let Some(p) = self.presets.iter().find(|p| p["id"].as_str() == Some(id)) else { return };
        let share = self.community_share(p);
        self.preset_ui.menu = Some(PresetMenu { id: id.to_string(), x: f32::from(at.x), y: f32::from(at.y), items: menu_entries(share) });
        cx.notify();
    }

    /// controls.css .ctx-menu: over everything, kept inside the window, a click outside closes it.
    pub fn preset_menu_layer(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let menu = self.preset_ui.menu.as_ref()?;
        let items = menu.items.clone();
        Some(
            deferred(
                anchored().position(gpui::point(px(menu.x), px(menu.y))).snap_to_window_with_margin(px(8.)).child(hung(
                    div()
                        .id("presetMenu")
                        .comes("presetMenu")
                        .occlude()
                        .min_w(px(232.))
                        .p_1()
                        .rounded(px(RADIUS_SM))
                        .border_1()
                        .border_color(border())
                        .bg(surface_solid())
                        .shadow(vec![shadow_of(shadow_ink(0.55), 0., 10., 34.)])
                        .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                            this.preset_ui.menu = None;
                            cx.notify();
                        }))
                        .children(items.into_iter().enumerate().map(|(i, it)| {
                            if it.separator {
                                return div().h(px(1.)).my_1().mx_2().bg(border()).into_any_element();
                            }
                            let (is_danger, action) = (it.danger, it.action);
                            div()
                                .id(("presetMenuItem", i))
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
                                .on_click(cx.listener(move |this, _, window, cx| this.pick_preset_menu(action, window, cx)))
                                .into_any_element()
                        })),
                    |this, _| this.preset_ui.menu = None,
                    cx,
                )),
            )
            .with_priority(1)
            .into_any_element(),
        )
    }

    /// The picked item: the menu closes first, then the card's action runs.
    fn pick_preset_menu(&mut self, action: PresetAction, window: &mut gpui::Window, cx: &mut Context<Self>) {
        let Some(menu) = self.preset_ui.menu.take() else { return };
        cx.notify();
        let id = menu.id;
        let Some(p) = self.presets.iter().find(|p| p["id"].as_str() == Some(id.as_str())).cloned() else { return };
        let name = p["name"].as_str().unwrap_or("").to_string();
        match action {
            PresetAction::Update => self.update_preset(id, cx),
            PresetAction::Rename => self.rename_preset(id, name, window, cx),
            PresetAction::Publish => self.community_publish(id, None, window, cx),
            PresetAction::Unpublish => {
                if let Some(pub_id) = p["source"]["published"].as_str() {
                    let pub_id = pub_id.to_string();
                    self.community_unpublish(pub_id, false, window, cx);
                }
            }
            PresetAction::Delete => self.delete_preset(id, name, window, cx),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels(items: &[PresetMenuItem]) -> Vec<String> {
        items.iter().map(|i| if i.separator { "|".to_string() } else { i.label.clone() }).collect()
    }

    #[test]
    fn the_menu_offers_update_rename_and_delete_without_community() {
        assert_eq!(
            labels(&menu_entries(CommunityShare::Off)),
            vec![L!("Обновить по текущему состоянию"), L!("Переименовать"), "|".to_string(), L!("Удалить")]
        );
    }

    #[test]
    fn a_published_preset_offers_the_take_down() {
        let items = menu_entries(CommunityShare::Published);
        assert!(labels(&items).contains(&L!("Снять с публикации в сообществе")));
        assert_eq!(items[2].action, PresetAction::Unpublish);
        assert!(items.last().unwrap().danger);
    }

    #[test]
    fn an_unpublished_preset_offers_publishing() {
        for share in [CommunityShare::Ready, CommunityShare::SignedOut] {
            let items = menu_entries(share);
            assert!(labels(&items).contains(&L!("Опубликовать в сообществе")));
            assert_eq!(items[2].action, PresetAction::Publish);
        }
    }
}
