//! The hero portraits window of the Workshop (renderer/catalog/portraits/PortraitStudio.tsx,
//! PortraitPanel.tsx, cut.ts, views/catalog/portraits.ts): every hero of the game's picker, and a
//! hero up close with the game's picture beside his own. The picture is cut to each size the game
//! keeps it in, filling it from the middle (the image crate does what the web does on a canvas).
//! The movie shown while the pointer is on the hero is in portrait_movie.rs.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use base64::Engine;
use gpui::{div, img, prelude::*, px, AnyElement, Context, Entity, FontWeight, Image, ImageFormat, ObjectFit, SharedString, Window};
use image::RgbaImage;
use serde_json::{json, Value};

use super::profile::grid_cols_fill;
use super::studio::StudioTool;
use super::widgets::{btn, Btn, Size};
use crate::chrome::ToastKind;
use crate::icons::icon;
use crate::text_input::{self, TextInput};
use crate::theme::*;
use crate::{L, Shell};

/// A picture of the hero the picker draws, and the size the user's picture is cut to for it.
#[derive(Clone, Debug, PartialEq)]
struct Target {
    path: String,
    width: u32,
    height: u32,
}

/// bg encode.ts coverRect: the part of a w x h picture that fills tw x th from the middle.
fn cover_rect(w: u32, h: u32, tw: u32, th: u32) -> [u32; 4] {
    let (w, h, tw, th) = (w.max(1), h.max(1), tw.max(1), th.max(1));
    let k = (tw as f32 / w as f32).max(th as f32 / h as f32);
    let (cw, ch) = (((tw as f32 / k).round() as u32).clamp(1, w), ((th as f32 / k).round() as u32).clamp(1, h));
    [(w - cw) / 2, (h - ch) / 2, cw, ch]
}

/// cut.ts cutPng: one PNG of the picture at width x height.
pub(super) fn cut_png(src: &RgbaImage, width: u32, height: u32) -> Vec<u8> {
    let [x, y, w, h] = cover_rect(src.width(), src.height(), width, height);
    let part = image::imageops::crop_imm(src, x, y, w, h).to_image();
    let out = image::imageops::resize(&part, width, height, image::imageops::FilterType::Lanczos3);
    let mut png = Vec::new();
    let _ = out.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png);
    png
}

/// What the install button says (PortraitPanel.tsx).
fn install_label(mine: bool, installed: bool) -> String {
    if !mine && installed {
        L!("Вернуть как в игре")
    } else if installed {
        L!("Обновить")
    } else {
        L!("Поставить")
    }
}

/// A picture the user picked: where it is, what it looks like small, and its name for the record.
struct Picked {
    path: PathBuf,
    preview: Arc<Image>,
    name: String,
}

#[derive(Default)]
pub struct PortraitsUi {
    read: bool,
    heroes: Vec<(String, String)>,
    /// hero -> a picture of the user's is on
    own: HashMap<String, bool>,
    filter: Option<Entity<TextInput>>,
    query: String,
    open: Option<String>,
    targets: Vec<Target>,
    /// the user's picture on now, as the core answered it
    have: Option<Arc<Image>>,
    picked: Option<Picked>,
    drop_still: bool,
    pub(crate) movie: super::portrait_movie::PortraitMovie,
    pub(super) mine_view: bool,
    busy: bool,
    loading: bool,
}

impl Shell {
    /// views/catalog/portraits.ts openPortraits.
    pub fn open_portraits(&mut self, cx: &mut Context<Self>) {
        self.studio_open(StudioTool::Portraits, cx);
    }

    fn portraits_read(&mut self, cx: &mut Context<Self>) {
        self.studio.portraits.read = true;
        self.call("portraits:state", vec![], cx, |this, r, cx| match r {
            Ok(v) => {
                let p = &mut this.studio.portraits;
                let mut list: Vec<(String, String)> = v["heroes"].as_array().into_iter().flatten().map(|h| (h["hero"].as_str().unwrap_or("").to_string(), h["name"].as_str().unwrap_or("").to_string())).collect();
                list.sort_by_key(|a| a.1.to_lowercase());
                p.heroes = list;
                p.own = v["own"].as_object().into_iter().flatten().map(|(k, o)| (k.clone(), o["still"] == true || o["movie"] == true)).collect();
                cx.notify();
            }
            Err(e) => this.toast(e, ToastKind::Error, cx),
        });
    }

    /// portraits.ts pick: the hero up close, his sizes and his own picture read.
    fn portraits_pick(&mut self, hero: String, reset: bool, cx: &mut Context<Self>) {
        let p = &mut self.studio.portraits;
        if reset {
            p.picked = None;
            p.drop_still = false;
            p.mine_view = true;
            p.targets.clear();
            p.have = None;
            p.movie.forget();
        }
        p.open = Some(hero.clone());
        p.loading = true;
        self.call("portraits:hero", vec![json!(hero)], cx, move |this, r, cx| {
            let p = &mut this.studio.portraits;
            let current = p.open.as_deref() == Some(hero.as_str());
            if current {
                p.loading = false;
            }
            match r {
                Ok(v) if current => {
                    p.targets = v["targets"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(|t| Target { path: t["path"].as_str().unwrap_or("").into(), width: t["width"].as_u64().unwrap_or(0) as u32, height: t["height"].as_u64().unwrap_or(0) as u32 })
                        .filter(|t| !t.path.is_empty() && t.width > 0 && t.height > 0)
                        .collect();
                    p.have = v["ownStill"].as_str().and_then(crate::previews::from_data_uri);
                    p.movie.read(&v, !reset);
                    if !reset {
                        p.picked = None;
                        p.drop_still = false;
                    }
                }
                Ok(_) => {}
                Err(e) => this.toast(e, ToastKind::Error, cx),
            }
            if current {
                this.portrait_play(cx);
            }
            cx.notify();
        });
        cx.notify();
    }

    fn portraits_choose(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let got = cx
                .background_executor()
                .spawn(async move {
                    let path = rfd::FileDialog::new().set_title(L!("Своя картинка…")).add_filter("PNG, JPG, WebP, GIF", &["png", "jpg", "jpeg", "webp", "gif"]).pick_file()?;
                    let r = std::fs::read(&path).map_err(|e| e.to_string()).and_then(|b| {
                        let im = image::load_from_memory(&b).map_err(|_| L!("Нужна картинка"))?;
                        let small = im.thumbnail(256, 256).to_rgba8();
                        let mut png = Vec::new();
                        small.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).map_err(|e| e.to_string())?;
                        Ok((path.clone(), png))
                    });
                    Some(r)
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                match got {
                    None => {}
                    Some(Err(e)) => this.toast(e, ToastKind::Error, cx),
                    Some(Ok((path, png))) => {
                        let p = &mut this.studio.portraits;
                        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                        p.picked = Some(Picked { path, preview: Arc::new(Image::from_bytes(ImageFormat::Png, png)), name });
                        p.drop_still = false;
                        p.mine_view = true;
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// portraits.ts install: the picture cut for every target, then the core builds the pak.
    fn portraits_install(&mut self, cx: &mut Context<Self>) {
        let p = &mut self.studio.portraits;
        let Some(hero) = p.open.clone() else { return };
        if p.busy || p.targets.is_empty() {
            return;
        }
        p.busy = true;
        let targets = p.targets.clone();
        let (path, source) = match &p.picked {
            Some(k) => (Some(k.path.clone()), Some(mm_core::js::slice_utf16(&k.name, 200))),
            None => (None, None),
        };
        let (movie, movie_name, drop_movie) = p.movie.to_send();
        let source = source.or(movie_name.map(|n| mm_core::js::slice_utf16(&n, 200)));
        let drop_still = p.drop_still && path.is_none();
        let drops: Vec<&str> = [("still", drop_still), ("movie", drop_movie)].into_iter().filter(|d| d.1).map(|d| d.0).collect();
        let drops = json!(drops);
        cx.notify();
        cx.spawn(async move |this, cx| {
            let stills = cx
                .background_executor()
                .spawn(async move {
                    let Some(path) = path else { return Ok(vec![]) };
                    let src = image::open(&path).map_err(|_| L!("Нужна картинка"))?.to_rgba8();
                    Ok::<Vec<Value>, String>(
                        targets
                            .iter()
                            .map(|t| json!({ "path": t.path, "png": { "$b64": base64::engine::general_purpose::STANDARD.encode(cut_png(&src, t.width, t.height)) } }))
                            .collect(),
                    )
                })
                .await;
            let _ = this.update(cx, |this, cx| match stills {
                Err(e) => {
                    this.studio.portraits.busy = false;
                    this.toast(e, ToastKind::Error, cx);
                    cx.notify();
                }
                Ok(stills) => {
                    let h = hero.clone();
                    this.call("portraits:set", vec![json!(hero), Value::Array(stills), movie, drops, json!(source)], cx, move |this, r, cx| {
                        this.studio.portraits.busy = false;
                        match r {
                            Ok(v) => {
                                let on = !v["record"].is_null();
                                this.toast(if on { L!("Собрано и стоит в «Моих модах»") } else { L!("Портрет как в игре") }, ToastKind::Ok, cx);
                                this.studio.portraits.own.insert(h.clone(), on);
                                this.call("portraits:state", vec![], cx, |this, r, _| {
                                    if let Ok(v) = r {
                                        this.studio.portraits_state = Some(v);
                                    }
                                });
                                this.load_library(cx);
                                if this.studio.portraits.open.as_deref() == Some(h.as_str()) {
                                    this.portraits_pick(h, false, cx);
                                }
                            }
                            Err(e) => this.toast(e, ToastKind::Error, cx),
                        }
                        cx.notify();
                    });
                }
            });
        })
        .detach();
    }

    fn portraits_grid(&mut self, inner_w: f32, cx: &mut Context<Self>) -> AnyElement {
        if self.studio.portraits.filter.is_none() {
            let input = cx.new(|cx| TextInput::new(L!("Поиск…"), cx).with_size(13.));
            cx.subscribe(&input, |this, input, _: &text_input::Changed, cx| {
                this.studio.portraits.query = input.read(cx).text().to_string();
                cx.notify();
            })
            .detach();
            self.studio.portraits.filter = Some(input);
        }
        let q = self.studio.portraits.query.trim().to_lowercase();
        let shown: Vec<(String, String)> = self.studio.portraits.heroes.iter().filter(|h| q.is_empty() || h.1.to_lowercase().contains(&q) || h.0.contains(&q)).cloned().collect();
        // portraits.css .portrait-grid: repeat(auto-fill, minmax(88px, 1fr)), gap 12px 8px
        let cols = grid_cols_fill((inner_w - 12.).max(160.), 88., 8.);
        let mut grid = div().grid().grid_cols(cols).gap_x(px(8.)).gap_y(px(12.)).p(px(4.));
        for (hero, name) in shown {
            let pic = self.portrait(&hero, cx);
            let on = self.studio.portraits.own.get(&hero).copied().unwrap_or(false);
            let h = hero.clone();
            grid = grid.child(
                div()
                    .id(SharedString::from(format!("portrait-{hero}")))
                    .relative()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(4.))
                    .cursor_pointer()
                    .hover(|s| s.opacity(0.9))
                    .child(
                        div()
                            .relative()
                            .w_full()
                            .h(px(116.))
                            .rounded(px(RADIUS_SM))
                            .overflow_hidden()
                            .bg(gpui::black())
                            .border_1()
                            .border_color(alpha(white(), 0.08))
                            .child(match pic {
                                Some(p) => img(p).size_full().object_fit(ObjectFit::Cover).into_any_element(),
                                None => div().size_full().flex().items_center().justify_center().child(icon("person", 24.).text_color(faint())).into_any_element(),
                            }),
                    )
                    .child(div().w_full().text_center().truncate().text_size(px(TEXT_XS)).text_color(muted()).child(name))
                    .when(on, |d| {
                        d.child(
                            div()
                                .absolute()
                                .top(px(4.))
                                .right(px(4.))
                                .rounded_full()
                                .bg(bg_deep())
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(icon("check_circle", 13.).text_color(primary())),
                        )
                    })
                    .on_click(cx.listener(move |this, _, _, cx| this.portraits_pick(h.clone(), true, cx))),
            );
        }
        let filter = self.studio.portraits.filter.clone().unwrap();
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(Shell::studio_search_box(filter))
            .child(div().id("portraitGrid").max_h(px(520.)).overflow_y_scroll().child(grid))
            .into_any_element()
    }

    /// PortraitStudio focus + PortraitPanel (portraits.css): big stage + game/mine view toggle on
    /// the left, panel card with Было -> Стало and actions on the right.
    fn portraits_detail(&mut self, hero: String, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let name = self.studio.portraits.heroes.iter().find(|h| h.0 == hero).map_or(hero.clone(), |h| h.1.clone());
        let game = self.portrait(&hero, cx);
        let frame = self.portrait_frame(window);
        let p = &self.studio.portraits;
        let own_pic = p.picked.as_ref().map(|k| k.preview.clone()).or_else(|| if p.drop_still { None } else { p.have.clone() });
        let installed_now = p.own.get(&hero).copied().unwrap_or(false);
        let dirty = p.picked.is_some() || p.drop_still || p.movie.is_dirty();
        let can_install = dirty && !p.targets.is_empty() && !p.movie.is_encoding();
        let any_own = own_pic.is_some() || p.movie.is_own();
        let busy = p.busy;
        let has_own = own_pic.is_some();
        let mine_view = p.mine_view;
        let stage_pic = if mine_view { own_pic.clone().or(game.clone()) } else { game.clone() };
        let stage = div()
            .flex_1()
            .min_w_0()
            .py(px(12.))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(16.))
            .child(
                div()
                    .id("portraitStage")
                    .on_hover(cx.listener(|this, on: &bool, _, cx| this.portrait_hovered(*on, cx)))
                    .relative()
                    .w(px(260.))
                    .h(px(344.))
                    .rounded(px(RADIUS_SM))
                    .overflow_hidden()
                    .bg(gpui::black())
                    .border_1()
                    .border_color(alpha(white(), 0.08))
                    .child(match stage_pic {
                        _ if frame.is_some() => img(frame.unwrap()).size_full().object_fit(ObjectFit::Cover).into_any_element(),
                        Some(i) => img(i).size_full().object_fit(ObjectFit::Cover).into_any_element(),
                        None => div().size_full().flex().items_center().justify_center().child(icon("person", 36.).text_color(faint())).into_any_element(),
                    })
                    .child(
                        div()
                            .absolute()
                            .left_0()
                            .right_0()
                            .bottom_0()
                            .pt(px(16.))
                            .px(px(8.))
                            .pb(px(8.))
                            .bg(gpui::linear_gradient(180., gpui::linear_color_stop(gpui::rgba(0x00000000), 0.), gpui::linear_color_stop(gpui::rgba(0x000000cc), 1.)))
                            .font_family(HEAD)
                            .text_size(px(TEXT_MD))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(white())
                            .text_center()
                            .child(name.to_uppercase()),
                    ),
            )
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .child(Shell::studio_style_btn("portraitViewGame".into(), !mine_view, L!("Как в игре"), None).on_click(cx.listener(|this, _, _, cx| {
                        this.studio.portraits.mine_view = false;
                        cx.notify();
                    })))
                    .child(Shell::studio_style_btn("portraitViewMine".into(), mine_view, L!("Как будет"), None).on_click(cx.listener(|this, _, _, cx| {
                        this.studio.portraits.mine_view = true;
                        cx.notify();
                    }))),
            );
        // portraits.css .portrait-was: uppercase label ABOVE the 96x127 (142:188) card
        let pic = |i: Option<Arc<Image>>, same: bool| -> AnyElement {
            match i {
                Some(i) => div().w(px(96.)).h(px(127.)).rounded(px(RADIUS_SM)).overflow_hidden().border_1().border_color(border()).child(img(i).size_full().object_fit(ObjectFit::Cover)).into_any_element(),
                None => div().w(px(96.)).h(px(127.)).flex().items_center().justify_center().rounded(px(RADIUS_SM)).border_1().border_color(border_strong()).text_size(px(TEXT_XS)).text_color(faint()).text_center().child(if same { L!("как в игре") } else { String::new() }).into_any_element(),
            }
        };
        let was = |label: String, el: AnyElement| {
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(4.))
                .child(div().text_size(px(TEXT_XS)).text_color(muted()).child(label.to_uppercase()))
                .child(el)
        };
        let install = if busy {
            Shell::studio_busy_btn("portraitInstallBtn", L!("Собираю…")).into_any_element()
        } else {
            btn("portraitInstallBtn", Btn::Primary, Size::Md, Some("download"), install_label(any_own, installed_now))
                .when(!can_install, |d| d.opacity(0.45))
                .when(can_install, |d| d.on_click(cx.listener(|this, _, _, cx| this.portraits_install(cx))))
                .into_any_element()
        };
        let panel = div()
            .w(px(360.))
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(16.))
            .p(px(16.))
            .rounded(px(RADIUS_MD))
            .bg(surface())
            .border_1()
            .border_color(border())
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.))
                    .child(btn("portraitBack", Btn::Ghost, Size::Sm, Some("arrow_back"), L!("Все герои")).on_click(cx.listener(|this, _, _, cx| {
                        let p = &mut this.studio.portraits;
                        p.open = None;
                        p.picked = None;
                        p.drop_still = false;
                        p.movie.forget();
                        cx.notify();
                    })))
                    .child(div().font_family(HEAD).text_size(px(TEXT_LG)).font_weight(FontWeight::SEMIBOLD).truncate().child(name)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(div().text_size(px(TEXT_SM)).font_weight(FontWeight::SEMIBOLD).child(L!("Портрет в выборе героя")))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(12.))
                            .child(was(L!("Было"), pic(game, false)))
                            .child(icon("arrow_forward", 18.).text_color(primary()))
                            .child(was(L!("Стало"), pic(own_pic, true))),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(px(8.))
                            .child(btn("portraitStillBtn", Btn::Plain, Size::Md, Some("add_photo_alternate"), if has_own { L!("Другая картинка…") } else { L!("Своя картинка…") }).on_click(cx.listener(|this, _, _, cx| this.portraits_choose(cx))))
                            .when(has_own, |d| {
                                d.child(btn("portraitStillDrop", Btn::Ghost, Size::Md, None, L!("Как в игре")).on_click(cx.listener(|this, _, _, cx| {
                                    let p = &mut this.studio.portraits;
                                    p.picked = None;
                                    // only mark drop_still if there is actually an installed portrait to take off
                                    p.drop_still = p.have.is_some();
                                    cx.notify();
                                })))
                            }),
                    ),
            )
            .child(self.portrait_movie_part(cx))
            .child(Shell::studio_actions().child(install))
            .child(Shell::studio_note(L!("Картинка обрезается под портрет игры по центру. Видео до 12 секунд, без звука, по кругу.")));
        div().flex().items_start().gap(px(16.)).child(stage).child(panel).into_any_element()
    }

    pub fn studio_portraits_body(&mut self, inner_w: f32, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if !self.studio.portraits.read {
            self.portraits_read(cx);
        }
        match self.studio.portraits.open.clone() {
            Some(h) => self.portraits_detail(h, window, cx),
            None => self.portraits_grid(inner_w, cx),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wide_picture_is_cropped_from_the_middle() {
        assert_eq!(cover_rect(1000, 500, 256, 256), [250, 0, 500, 500]);
        assert_eq!(cover_rect(500, 1000, 256, 256), [0, 250, 500, 500]);
        assert_eq!(cover_rect(256, 256, 256, 256), [0, 0, 256, 256]);
        assert_eq!(cover_rect(0, 0, 0, 0), [0, 0, 1, 1]);
    }

    #[test]
    fn the_cut_is_exactly_the_size_the_game_wants() {
        let src = RgbaImage::from_pixel(40, 10, image::Rgba([10, 20, 30, 255]));
        let png = cut_png(&src, 8, 12);
        let back = image::load_from_memory(&png).unwrap();
        assert_eq!((back.width(), back.height()), (8, 12));
    }

    #[test]
    fn the_button_says_what_it_will_do() {
        assert_eq!(install_label(false, true), L!("Вернуть как в игре"));
        assert_eq!(install_label(true, true), L!("Обновить"));
        assert_eq!(install_label(true, false), L!("Поставить"));
    }
}
