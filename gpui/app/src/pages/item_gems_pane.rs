//! The gems tab of a slot (renderer/catalog/builder/GemsPane.tsx): the game's prismatic colours and
//! one of the player's own, for the five items that can be recoloured. The colour is built as a
//! mod of its own through `arcana:install`.

use super::items::LitRoom;
use gpui::{AnyElement, Context, FontWeight, SharedString, anchored, deferred, div, hsla, prelude::*, px};
use serde_json::json;

use super::item_slot::{FX_GAP, FX_MIN, columns, rows_of};
use super::pad::thumb;
use super::widgets::{Btn, Size, btn, hung};
use crate::feel::Lit;
use crate::chrome::ToastKind;
use crate::icons::icon;
use crate::item_choice::option_of;
use crate::item_gems::{FOLLOWERS, Gem, Palette, Rgb, built_with, from_hex, gem_color, gem_of, gem_set_of, hsv, left_behind, palette_from, rgb_of, to_hex};
use crate::theme::*;
use crate::{L, Shell};

/// What the gems tabs keep while a hero's window is open.
#[derive(Default)]
pub struct GemsUi {
    pub palette: Option<Palette>,
    pub failed: bool,
    /// the colours chosen and not saved, by set
    pub drafts: std::collections::HashMap<String, Rgb>,
    /// the set whose own-colour picker is open
    pub open: Option<String>,
    /// the picker's hue, saturation and value: a black has no hue of its own to come back to
    hsv: [f32; 3],
    busy: bool,
    /// the items given the arcana's colour since the hero was opened: a refusal is not asked again
    followed: Vec<&'static str>,
}

fn rgba([r, g, b]: Rgb) -> gpui::Rgba {
    gpui::rgb(u32::from_be_bytes([0, r, g, b]))
}

impl Shell {
    /// The gems and what is saved of them, when the hero has an item with one.
    pub(super) fn load_gems(&mut self, hero: &str, cx: &mut Context<Self>) {
        self.items_ui.gems.drafts.clear();
        self.items_ui.gems.open = None;
        self.items_ui.gems.followed.clear();
        let Some(d) = self.items.as_ref() else { return };
        let Some(h) = d.hero(hero) else { return };
        if !h.all.iter().any(|&i| d.slots[i].options.iter().any(|o| gem_set_of(&o.name).is_some())) {
            return;
        }
        let backend = self.backend.clone();
        cx.spawn(async move |this, cx| {
            let read = async move { backend.call("arcana:state", vec![]).map(|v| palette_from(&v)) };
            let got = cx.background_executor().spawn(read).await;
            let _ = this.update(cx, |this, cx| {
                this.items_ui.gems.failed = got.is_err();
                if let Ok(p) = got {
                    this.items_ui.gems.palette = Some(p);
                    this.gems_follow(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The sets of the items on this hero, the choices not on yet counted as worn.
    pub(super) fn gems_worn(&self, hero: &str) -> Vec<&'static str> {
        let Some((d, h)) = self.items.as_ref().and_then(|d| Some((d, d.hero(hero)?))) else { return vec![] };
        let of = |&i: &usize| {
            let s = &d.slots[i];
            gem_set_of(&option_of(s, &self.items_ui.drafts.of(s).item)?.name)
        };
        h.slots.iter().filter_map(of).collect()
    }

    /// The colour a set shows on this hero now.
    pub(super) fn gem_now(&self, hero: &str, set: &str) -> Rgb {
        let items = self.items_ui.gems.palette.as_ref().map_or(&[][..], |p| &p.items);
        gem_color(set, items, &self.items_ui.gems.drafts, self.gems_worn(hero).contains(&"terrorblade-arcana"))
    }

    /// Colours what the hero wears and the arcana's saved colour has not reached (`left_behind`).
    pub(super) fn gems_follow(&mut self, cx: &mut Context<Self>) {
        let Some(hero) = self.items_hero.clone() else { return };
        if self.items_ui.gems.busy || self.busy_item.is_some() || !self.waiting(&hero).is_empty() {
            return;
        }
        let worn = self.gems_worn(&hero);
        let gems = &mut self.items_ui.gems;
        let Some(palette) = gems.palette.as_ref() else { return };
        let mut sets = left_behind(&palette.items, &worn);
        sets.retain(|(set, _)| !gems.followed.contains(set));
        gems.followed.extend(sets.iter().map(|(set, _)| *set));
        self.save_gems(sets, false, cx);
    }

    /// The hex line typed into: a whole colour is taken as it is finished.
    pub fn gem_typed(&mut self, text: &str, cx: &mut Context<Self>) {
        let Some(set) = self.items_ui.gems.open.clone() else { return };
        if let Some(c) = from_hex(text).filter(|c| *c != rgb_of(self.items_ui.gems.hsv)) {
            self.items_ui.gems.hsv = hsv(c);
            self.items_ui.gems.drafts.insert(set, c);
        }
        cx.notify();
    }

    /// The picker moved by the mouse.
    fn gem_moved(&mut self, change: impl FnOnce(&mut [f32; 3]), cx: &mut Context<Self>) {
        let Some(set) = self.items_ui.gems.open.clone() else { return };
        change(&mut self.items_ui.gems.hsv);
        let c = rgb_of(self.items_ui.gems.hsv);
        self.items_ui.gems.drafts.insert(set, c);
        self.gem_input.update(cx, |i, cx| i.set_text(&to_hex(c), cx));
        cx.notify();
    }

    fn open_gem_picker(&mut self, set: &str, now: Rgb, cx: &mut Context<Self>) {
        if self.items_ui.gems.open.take().is_none() {
            self.items_ui.gems.hsv = hsv(now);
            self.items_ui.gems.open = Some(set.to_string());
            self.gem_input.update(cx, |i, cx| i.set_text(&to_hex(now), cx));
        }
        cx.notify();
    }

    /// `own`: the player has the item in the game, and only its effects are coloured.
    fn save_gem(&mut self, hero: &str, set: &'static str, color: Rgb, own: bool, cx: &mut Context<Self>) {
        if self.items_ui.gems.busy {
            return;
        }
        let items = self.items_ui.gems.palette.as_ref().map_or(&[][..], |p| &p.items);
        let worn = if own { FOLLOWERS.to_vec() } else { self.gems_worn(hero) };
        self.save_gems(built_with(set, color, items, &worn), own, cx);
    }

    /// The first of these, then the rest: one build at a time.
    fn save_gems(&mut self, mut sets: Vec<(&'static str, Rgb)>, own: bool, cx: &mut Context<Self>) {
        if sets.is_empty() {
            return;
        }
        let (set, color) = sets.remove(0);
        let gems = &mut self.items_ui.gems;
        let Some(item) = gems.palette.as_ref().and_then(|p| p.items.iter().find(|i| i.set == set)) else { return };
        let kept = item.installed.as_ref().map(|(_, mode, _)| mode.clone()).filter(|_| !own);
        let mode = kept.unwrap_or_else(|| "recolor".into());
        gems.busy = true;
        let args = vec![json!(set), json!(color), json!(mode)];
        self.call("arcana:install", args, cx, move |this, r, cx| {
            this.items_ui.gems.busy = false;
            match r {
                Ok(v) => {
                    let on = v["record"]["enabled"] != false;
                    let items = this.items_ui.gems.palette.as_mut().map(|p| &mut p.items);
                    if let Some(i) = items.and_then(|l| l.iter_mut().find(|i| i.set == set)) {
                        i.installed = Some((color, mode, on));
                    }
                    if !sets.is_empty() {
                        return this.save_gems(sets, own, cx);
                    }
                    this.toast(L!("Цвет сохранён в «Моих модах»"), ToastKind::Info, cx);
                }
                Err(e) => this.toast(e, ToastKind::Error, cx),
            }
            this.load_library(cx);
        });
        cx.notify();
    }

    /// `equipped`: the item is on, not only chosen.
    pub(super) fn gems_pane(
        &mut self,
        hero: &str,
        set: &'static str,
        equipped: bool,
        width: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let color = self.gem_now(hero, set);
        let ui = &self.items_ui.gems;
        let busy = ui.busy;
        let open = ui.open.as_deref() == Some(set);
        let valid = !open || from_hex(self.gem_input.read(cx).text()).is_some();
        let palette = ui.palette.clone().unwrap_or_default();
        let available = palette.items.iter().any(|i| i.set == set && i.available);
        let failed = ui.failed;

        let mut gems = palette.gems;
        let original = gem_of(set);
        if !gems.iter().any(|g| g.rgb == original) {
            let picture = palette.own.get(&original).cloned();
            gems.insert(0, Gem { key: "original".into(), name: L!("Как в игре"), rgb: original, picture });
        }
        let custom = !gems.iter().any(|g| g.rgb == color);

        let (cols, card_w) = columns(width, FX_MIN, FX_GAP);
        let media_h = (card_w * 2. / 3.).floor();
        let own = Gem { key: "custom".into(), name: L!("Свой цвет"), rgb: color, picture: None };
        let picker = open.then(|| self.gem_picker(cx));
        let own = gem_card(&own, "colorize", custom, media_h)
            .when(!busy, |d| d.on_click(cx.listener(move |this, _, _, cx| this.open_gem_picker(set, color, cx))));
        // under its card, over the ones below
        let picker = picker.map(|p| div().absolute().left_0().top(gpui::relative(1.)).child(p));
        let cell = |card: gpui::Stateful<gpui::Div>| div().relative().flex_1().min_w_0().flex().child(card);
        let own = cell(own).children(picker).into_any_element();
        let rest = gems.iter().map(|g| {
            let rgb = g.rgb;
            let card = gem_card(g, "diamond", rgb == color, media_h).when(!busy, |d| {
                d.on_click(cx.listener(move |this, _, _, cx| {
                    this.items_ui.gems.open = None;
                    this.items_ui.gems.drafts.insert(set.to_string(), rgb);
                    cx.notify();
                }))
            });
            cell(card).into_any_element()
        });
        let cards: Vec<AnyElement> = std::iter::once(own).chain(rest).collect();

        let (for_effects, for_all) = (hero.to_string(), hero.to_string());
        let ready = !busy && valid && available;
        let reset = btn("gemReset", Btn::Ghost, Size::Sm, None, L!("Сбросить изменения"))
            .when(busy, |d| d.opacity(0.45))
            .when(!busy, |d| {
                d.on_click(cx.listener(move |this, _, _, cx| {
                    this.items_ui.gems.drafts.remove(set);
                    this.items_ui.gems.open = None;
                    cx.notify();
                }))
            });
        // for the item the player already has in the game: the model stays the game's own
        let effects = btn("gemOwnBtn", Btn::Ghost, Size::Sm, Some("auto_fix_high"), L!("Только эффекты"))
            .when(!ready, |d| d.opacity(0.45))
            .when(ready, |d| d.on_click(cx.listener(move |this, _, _, cx| this.save_gem(&for_effects, set, color, true, cx))));
        let (ic, words) =
            if busy { ("hourglass_top", L!("Собираю…")) } else { ("palette", L!("Сохранить цвет")) };
        let save = btn("gemSave", Btn::Primary, Size::Md, Some(ic), words)
            .when(!(ready && equipped), |d| d.opacity(0.45))
            .when(ready && equipped, |d| {
                d.on_click(cx.listener(move |this, _, _, cx| this.save_gem(&for_all, set, color, false, cx)))
            });
        let words = L!("Надень предмет, чтобы увидеть цвет в 3D и сохранить его. Если он уже есть у тебя в игре, можно покрасить только его эффекты.");
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .gap_3()
            .when(!equipped, |d| d.child(div().text_size(px(TEXT_XS)).text_color(faint()).child(words)))
            .when(failed, |d| {
                d.child(div().text_size(px(TEXT_SM)).text_color(danger()).child(L!("Не удалось загрузить самоцветы")))
            })
            .child(
                div()
                    .id("gemGrid")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .lit_room()
                    .when(busy, |d| d.opacity(0.6))
                    .child(rows_of(cards, cols, FX_GAP)),
            )
            .child(
                div().flex_none().flex().flex_wrap().items_center().justify_end().gap_2().child(reset).child(effects).child(save),
            )
            .into_any_element()
    }

    /// The colour of the player's own: a square of one hue, the hues under it, and its digits.
    fn gem_picker(&self, cx: &mut Context<Self>) -> AnyElement {
        let [h, s, v] = self.items_ui.gems.hsv;
        let fade = |angle: f32, from: gpui::Hsla, to: gpui::Hsla| {
            let stop = gpui::linear_color_stop;
            div().absolute().size_full().rounded(px(RADIUS_XS)).bg(gpui::linear_gradient(angle, stop(from, 0.), stop(to, 1.)))
        };
        let (clear_white, clear_black) = (hsla(0., 0., 1., 0.), hsla(0., 0., 0., 0.));
        let square = div()
            .relative()
            .w(px(200.))
            .h(px(112.))
            .rounded(px(RADIUS_XS))
            .bg(rgba(rgb_of([h, 1., 1.])))
            .cursor_pointer()
            .child(fade(90., hsla(0., 0., 1., 1.), clear_white))
            .child(fade(0., hsla(0., 0., 0., 1.), clear_black))
            .child(thumb(s, 1. - v, rgba(rgb_of([h, s, v]))).border_2().border_color(white()))
            .child(self.pad("gemSquare", cx, |this, [x, y], _, cx| {
                this.gem_moved(|c| (c[1], c[2]) = (x, 1. - y), cx)
            }));
        let hues = (0..6).map(|i| {
            let at = |n: u32| gpui::linear_color_stop(rgba(rgb_of([(n * 60) as f32, 1., 1.])), (n - i) as f32);
            div().flex_1().h_full().bg(gpui::linear_gradient(90., at(i), at(i + 1)))
        });
        let line = div()
            .relative()
            .h(px(12.))
            .flex()
            .cursor_pointer()
            .children(hues)
            .child(thumb(h / 360., 0.5, rgba(rgb_of([h, 1., 1.]))).border_2().border_color(white()))
            .child(self.pad("gemHue", cx, |this, [x, _], _, cx| this.gem_moved(|c| c[0] = (x * 360.).min(359.9), cx)));
        let valid = from_hex(self.gem_input.read(cx).text()).is_some();
        let digits = div()
            .h(px(32.))
            .px_3()
            .flex()
            .items_center()
            .rounded(px(RADIUS_XS))
            .border_1()
            .border_color(if valid { border() } else { danger() })
            .bg(surface())
            .child(div().flex_1().min_w_0().child(self.gem_input.clone()));
        let panel = div()
            .id("gemPicker")
            .occlude()
            .mt_1()
            .p_2()
            .flex()
            .flex_col()
            .gap_2()
            .rounded(px(12.))
            .border_1()
            .border_color(border())
            .bg(surface_solid())
            .shadow(vec![shadow_of(shadow_ink(0.4), 0., 8., 24.)])
            // not a press on what is under it
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(square)
            .child(line)
            .child(digits);
        deferred(anchored().snap_to_window_with_margin(px(8.)).child(hung(panel, |this, _| this.items_ui.gems.open = None, cx))).with_priority(2).into_any_element()
    }
}

/// `.ward-gem-card`: the socket in the gem's colour, or a glyph where the game has no art.
fn gem_card(gem: &Gem, glyph: &str, on: bool, media_h: f32) -> gpui::Stateful<gpui::Div> {
    let r = px(RADIUS_LG - 1.);
    let top = gpui::Corners { top_left: r, top_right: r, bottom_left: px(0.), bottom_right: px(0.) };
    let c = rgba(gem.rgb);
    let media = match &gem.picture {
        Some(p) => crate::cover_of(Some(p.clone()), top),
        None => div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .child(icon(glyph, 28.).text_color(mix(c, 0.45, white())))
            .into_any_element(),
    };
    // GPUI has no radial gradient: the same two colours, from the top down
    let stop = gpui::linear_color_stop;
    let glow = gpui::linear_gradient(180., stop(mix(c, 0.55, surface_solid()), 0.), stop(mix(c, 0.16, surface_solid()), 1.));
    div()
        .id(SharedString::from(format!("gem-{}", gem.key)))
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .rounded(px(RADIUS_LG))
        .bg(surface())
        .border_1()
        .border_color(if on { primary() } else { border() })
        .when(on, |d| d.shadow(vec![shadow_of(alpha(primary(), 0.2), 0., 0., 18.)]))
        .cursor_pointer()
        .lit(surface_hover(), Some(if on { primary() } else { alpha(primary(), 0.5) }))
        .child(div().w_full().h(px(media_h)).flex_none().relative().rounded_t(r).bg(glow).child(media))
        .child(
            div()
                .p_2()
                .text_size(px(TEXT_SM))
                .font_weight(FontWeight::BOLD)
                .child(div().truncate().child(gem.name.clone())),
        )
}
