//! The item colour window (renderer/catalog/arcana/ArcanaModal.tsx, ArcanaCard.tsx, heroes.ts,
//! tint.ts, views/catalog/arcana.ts): an arcana's own picture out of the game in the colour being
//! chosen, the colours of a mod's looks, the game's prismatic gems and one of the player's own, then
//! the build. The colour of the own button is a hex line: the system colour dialog has no GPUI twin
//! (the picker of item_gems_pane.rs is bound to the slots' state, so it is not reused). Pointing at
//! a colour shows the picture in it.

use std::sync::Arc;

use gpui::{div, img, point, prelude::*, px, AnyElement, BoxShadow, Context, Entity, FontWeight, Image, ObjectFit, SharedString};
use serde_json::{json, Value};

use super::widgets::{btn, Btn, Size};
use crate::feel::Lit;
use crate::chrome::ToastKind;
use crate::icons::icon;
use crate::item_gems::{from_hex, gem_of, hsv, rgb_of, to_hex, Rgb};
use crate::text_input::{self, TextInput};
use crate::theme::*;
use crate::{L, Shell};

/// arcana_service.rs WINDOWS: the sets the window builds.
pub const SETS: [&str; 5] = ["terrorblade-arcana", "techies-arcana", "terrorblade-span", "terrorblade-scythes", "razor-crest"];

/// The set the core named, as one of the windows' own names.
pub fn set_static(set: &str) -> Option<&'static str> {
    SETS.iter().copied().find(|s| *s == set)
}

/// The colour Terrorblade's arcana comes with (tint.ts GEM).
const GEM: Rgb = [255, 60, 40];

/// heroes.ts arcanaWords: the hero under the item's name.
fn hero_of(set: &str, name: &str) -> String {
    match set {
        "terrorblade-arcana" | "terrorblade-span" | "terrorblade-scythes" => L!("Террорблейд"),
        "techies-arcana" => L!("Течис"),
        "razor-crest" => L!("Разор"),
        _ => name.to_string(),
    }
}

/// ArcanaModal.tsx presets: the colours offered, the arcana's own gem first.
fn presets(set: &str) -> Vec<(Rgb, String)> {
    vec![
        (gem_of(set), L!("Как в игре")),
        ([255, 193, 220], L!("Розовый")),
        ([163, 92, 255], L!("Фиолетовый")),
        ([60, 120, 255], L!("Синий")),
        ([0, 210, 200], L!("Бирюзовый")),
        ([76, 255, 106], L!("Зелёный")),
        ([255, 194, 60], L!("Золотой")),
        ([242, 242, 255], L!("Белый")),
    ]
}

#[derive(Default)]
pub struct ArcanaUi {
    /// arcana:state whole: { arcanas, gems }
    state: Option<Value>,
    read: bool,
    loading: bool,
    set: Option<&'static str>,
    chosen: Rgb,
    /// the colour under the mouse, which the picture shows instead of the chosen one
    pointed: Option<Rgb>,
    /// true once the user picked a colour or an initial installed colour was applied
    chosen_ready: bool,
    /// the colour of the own button, once one was typed
    own: Option<Rgb>,
    own_open: bool,
    /// "mod", "recolor", or "remove" while the core runs
    busy: Option<&'static str>,
    /// bumped on each open so a late reply from another set cannot touch this one
    epoch: u64,
    hex: Option<Entity<TextInput>>,
    /// the tinted picture drawn last, by what it was drawn from, and the key currently encoding off-thread
    pic: Option<(String, Arc<Image>)>,
    pic_pending: Option<String>,
}

/// tint.ts redGlow: how much Reflection's Shade lights a pixel, bright and much redder than the rest.
fn red_glow(r: f32, g: f32, b: f32) -> f32 {
    let red = (((r - g.max(b)) / r.max(1.)) * 1.6).clamp(0., 1.);
    red * ((r - 60.) / 90.).clamp(0., 1.)
}

/// tint.ts hueGlow: how much a gem of hue `gh` lights a pixel, near its hue, bright and saturated.
fn hue_glow(gh: f32, r: f32, g: f32, b: f32) -> f32 {
    let [h, s, v] = hsv([r as u8, g as u8, b as u8]);
    let off = (h - gh).abs().min(360. - (h - gh).abs());
    let near = (1. - off / 18.).max(0.);
    near * ((s - 0.45) / 0.3).clamp(0., 1.) * ((v - 0.55) / 0.3).clamp(0., 1.)
}

/// tint.ts tinted: the glow of the gem takes the chosen hue, its saturation and brightness scaled by
/// the chosen colour's; the rest of the picture stays.
pub fn tint(pic: &mut image::RgbaImage, rgb: Rgb, gem: Rgb) {
    if rgb == gem {
        return;
    }
    let [th, ts, tv] = hsv(rgb);
    let gem_hue = hsv(gem)[0];
    for p in pic.pixels_mut() {
        let [r, g, b] = [p.0[0] as f32, p.0[1] as f32, p.0[2] as f32];
        let lit = if gem == GEM { red_glow(r, g, b) } else { hue_glow(gem_hue, r, g, b) };
        if lit <= 0. {
            continue;
        }
        let [_, s, v] = hsv([p.0[0], p.0[1], p.0[2]]);
        let next = rgb_of([th, (s * ts).min(1.), (v * tv).min(1.)]);
        for c in 0..3 {
            p.0[c] = (p.0[c] as f32 + (next[c] as f32 - p.0[c] as f32) * lit).round().clamp(0., 255.) as u8;
        }
    }
}

/// tint.ts trim: a set's art stands on nothing, so it is cut to what is drawn on it.
fn trim(pic: image::RgbaImage) -> image::RgbaImage {
    let (w, h) = pic.dimensions();
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
    let mut any = false;
    for (x, y, p) in pic.enumerate_pixels() {
        if p.0[3] >= 16 {
            any = true;
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
        }
    }
    if !any {
        return pic;
    }
    image::imageops::crop_imm(&pic, x0, y0, x1 - x0 + 1, y1 - y0 + 1).to_image()
}

fn png_of(pic: &image::RgbaImage) -> Option<Arc<Image>> {
    let mut png = std::io::Cursor::new(vec![]);
    pic.write_to(&mut png, image::ImageFormat::Png).ok()?;
    Some(Arc::new(Image::from_bytes(gpui::ImageFormat::Png, png.into_inner())))
}

/// A set's picture in the colour it was built in, for My mods.
pub fn coloured(pic: &Image, colour: Rgb, set: &str) -> Option<Arc<Image>> {
    let mut out = trim(image::load_from_memory(pic.bytes()).ok()?.to_rgba8());
    tint(&mut out, colour, gem_of(set));
    png_of(&out)
}

fn rgba([r, g, b]: Rgb) -> gpui::Rgba {
    gpui::rgb(u32::from_be_bytes([0, r, g, b]))
}

fn rgb_in(v: &Value) -> Option<Rgb> {
    let l = v.as_array()?;
    Some([l.first()?.as_u64()? as u8, l.get(1)?.as_u64()? as u8, l.get(2)?.as_u64()? as u8])
}

impl Shell {
    /// views/catalog/arcana.ts load: the state, the tiles' list with it.
    fn studio_arcana_load(&mut self, cx: &mut Context<Self>) {
        self.studio.arcana.read = true;
        self.studio.arcana.loading = true;
        let epoch = self.studio.arcana.epoch;
        self.call("arcana:state", vec![], cx, move |this, r, cx| {
            this.studio.arcana.loading = false;
            match r {
                Ok(v) => {
                    this.studio.arcanas = v["arcanas"].as_array().cloned().unwrap_or_default().into_iter().filter(|a| a["available"] == true).collect();
                    let ui = &mut this.studio.arcana;
                    if ui.epoch == epoch && !ui.chosen_ready
                        && let Some(set) = ui.set
                        && let Some(c) = v["arcanas"].as_array().and_then(|l| l.iter().find(|a| a["set"] == set)).and_then(|a| rgb_in(&a["installed"]["color"]))
                    {
                        ui.chosen = c;
                        ui.chosen_ready = true;
                        if let Some(h) = ui.hex.clone() {
                            h.update(cx, |i, cx| i.set_text(&to_hex(c), cx));
                        }
                    }
                    this.studio.arcana.state = Some(v);
                }
                Err(e) => this.toast(e, ToastKind::Error, cx),
            }
            cx.notify();
        });
    }

    /// openArcanaWindow: the colour starts at the one built, else at the arcana's own gem.
    pub fn studio_arcana_open(&mut self, set: &'static str, built: Option<Rgb>, cx: &mut Context<Self>) {
        let now = built.or_else(|| self.studio.arcanas.iter().find(|a| a["set"] == set).and_then(|a| rgb_in(&a["installed"]["color"])));
        let ui = &mut self.studio.arcana;
        ui.epoch = ui.epoch.wrapping_add(1);
        ui.pointed = None;
        ui.set = Some(set);
        ui.chosen = now.unwrap_or_else(|| gem_of(set));
        ui.chosen_ready = now.is_some();
        ui.own = None;
        ui.own_open = false;
        ui.busy = None;
        ui.pic = None;
        ui.pic_pending = None;
        if let Some(h) = ui.hex.clone() {
            let text = to_hex(ui.chosen);
            h.update(cx, |i, cx| i.set_text(&text, cx));
        }
        self.studio_arcana_load(cx);
    }

    fn arcana_choose(&mut self, c: Rgb, own: bool, cx: &mut Context<Self>) {
        let ui = &mut self.studio.arcana;
        if ui.busy.is_some() {
            return;
        }
        ui.chosen = c;
        ui.chosen_ready = true;
        if own {
            ui.own = Some(c);
        }
        if ui.own_open && !own && let Some(h) = ui.hex.clone() {
            h.update(cx, |i, cx| i.set_text(&to_hex(c), cx));
        }
        cx.notify();
    }

    /// arcana.ts install: the colour goes to the core, the mod lands in My mods.
    fn arcana_install(&mut self, mode: &'static str, cx: &mut Context<Self>) {
        let ui = &mut self.studio.arcana;
        let Some(set) = ui.set else { return };
        if ui.busy.is_some() {
            return;
        }
        ui.busy = Some(mode);
        let epoch = ui.epoch;
        let args = vec![json!(set), json!(ui.chosen), json!(mode)];
        self.call("arcana:install", args, cx, move |this, r, cx| {
            if this.studio.arcana.epoch == epoch {
                this.studio.arcana.busy = None;
            }
            match r {
                Ok(_) => {
                    let text = if mode == "mod" { L!("Аркана собрана и стоит в «Моих модах»") } else { L!("Цвет арканы стоит в «Моих модах»") };
                    this.toast(text, ToastKind::Ok, cx);
                    this.load_library(cx);
                    this.studio_arcana_load(cx);
                }
                Err(e) => this.toast(e, ToastKind::Error, cx),
            }
            cx.notify();
        });
        cx.notify();
    }

    /// arcana.ts remove: the built mod goes, the tiles and My mods are read again.
    fn arcana_remove(&mut self, id: String, cx: &mut Context<Self>) {
        if self.studio.arcana.busy.is_some() {
            return;
        }
        self.studio.arcana.busy = Some("remove");
        let epoch = self.studio.arcana.epoch;
        self.call("mods:remove", vec![json!(id)], cx, move |this, r, cx| {
            if this.studio.arcana.epoch == epoch {
                this.studio.arcana.busy = None;
            }
            match r {
                Ok(_) => {
                    this.toast(L!("Аркана убрана"), ToastKind::Ok, cx);
                    this.load_library(cx);
                    this.studio_arcana_load(cx);
                }
                Err(e) => this.toast(e, ToastKind::Error, cx),
            }
            cx.notify();
        });
        cx.notify();
    }

    /// The mouse came onto a colour or left it. The next one can be entered before this one is left.
    fn arcana_point(&mut self, c: Rgb, over: bool, cx: &mut Context<Self>) {
        let at = &mut self.studio.arcana.pointed;
        let next = if over { Some(c) } else { at.filter(|was| *was != c) };
        if *at != next {
            *at = next;
            cx.notify();
        }
    }

    /// The picture in the chosen colour, or the one pointed at, tinted off the window's thread whenever the colour changes.
    fn arcana_picture(&mut self, a: &Value, set: &'static str, cx: &mut Context<Self>) -> Option<Arc<Image>> {
        let base = match a["picture"].as_str().and_then(crate::previews::from_data_uri) {
            Some(i) => i,
            // Techies' art is block-compressed: the item pictures' loader has it by the item's name
            None => self.item_icon(a["name"].as_str().unwrap_or(""), cx)?,
        };
        let chosen = self.studio.arcana.pointed.unwrap_or(self.studio.arcana.chosen);
        let key = format!("{set}|{chosen:?}|{}", base.bytes().len());
        if let Some((k, pic)) = &self.studio.arcana.pic && *k == key {
            return Some(pic.clone());
        }
        if self.studio.arcana.pic_pending.as_deref() != Some(key.as_str()) {
            self.studio.arcana.pic_pending = Some(key.clone());
            let bytes = base.bytes().to_vec();
            let epoch = self.studio.arcana.epoch;
            cx.spawn(async move |this, cx| {
                let out = cx
                    .background_executor()
                    .spawn(async move {
                        let mut pic = image::load_from_memory(&bytes).ok()?.to_rgba8();
                        pic = trim(pic);
                        tint(&mut pic, chosen, gem_of(set));
                        png_of(&pic)
                    })
                    .await;
                let _ = this.update(cx, |this, cx| {
                    let ui = &mut this.studio.arcana;
                    if ui.epoch == epoch && ui.pic_pending.as_deref() == Some(key.as_str()) {
                        ui.pic_pending = None;
                        if let Some(img) = out {
                            ui.pic = Some((key, img));
                        }
                        cx.notify();
                    }
                });
            })
            .detach();
        }
        self.studio.arcana.pic.as_ref().map(|(_, p)| p.clone()).or(Some(base))
    }

    /// The window's body; top media sits full-bleed above .modal-body (ArcanaModal.tsx).
    pub fn studio_arcana_body(&mut self, set: &'static str, modal_w: f32, cx: &mut Context<Self>) -> (String, String, Option<AnyElement>, AnyElement) {
        if !self.studio.arcana.read {
            self.studio_arcana_load(cx);
        }
        let a = self.studio.arcana.state.as_ref().and_then(|s| s["arcanas"].as_array()?.iter().find(|a| a["set"] == set).cloned());
        let Some(a) = a else {
            let el = if self.studio.arcana.loading {
                div().child(Shell::studio_busy_btn("arcanaLoading", L!("Собираю…"))).into_any_element()
            } else {
                Shell::studio_note(L!("Не удалось прочитать файлы игры")).into_any_element()
            };
            return (String::new(), String::new(), None, el);
        };
        if self.studio.arcana.hex.is_none() {
            let input = cx.new(|cx| TextInput::new("#FFAF00", cx).with_size(13.));
            cx.subscribe(&input, |this, input, _: &text_input::Changed, cx| {
                let text = input.read(cx).text().to_string();
                if let Some(c) = from_hex(&text).filter(|c| *c != this.studio.arcana.chosen) {
                    this.arcana_choose(c, true, cx);
                }
            })
            .detach();
            self.studio.arcana.hex = Some(input);
        }
        let name = a["name"].as_str().unwrap_or("").to_string();
        let color_only = a["colorOnly"] == true;
        let installed = rgb_in(&a["installed"]["color"]).map(|c| (c, a["installed"]["mode"].as_str().unwrap_or("mod").to_string()));
        let installed_id = a["installed"]["id"].as_str().map(str::to_string);
        let whole = !color_only && installed.as_ref().is_none_or(|(_, m)| m != "recolor");
        let chosen = self.studio.arcana.chosen;
        let busy = self.studio.arcana.busy;
        let own_open = self.studio.arcana.own_open;
        let own = self.studio.arcana.own.or_else(|| {
            let is_preset = presets(set).iter().any(|p| p.0 == chosen);
            let gem_picked = self.studio.arcana.state.as_ref().is_some_and(|s| s["gems"].as_array().is_some_and(|g| g.iter().any(|g| rgb_in(&g["rgb"]) == Some(chosen))));
            (!is_preset && !gem_picked).then_some(chosen)
        });
        let picture = self.arcana_picture(&a, set, cx);

        // sub line: the hero, what it is built from, what stands now
        let mut sub = format!("{} · {}", hero_of(set, &name), if color_only { L!("эффекты в цвете самоцвета") } else { L!("аркана из файлов игры") });
        if let Some((c, _)) = &installed {
            let what = if whole || color_only { L!("стоит") } else { L!("стоит только цвет") };
            sub = format!("{sub} · {what} {}", to_hex(*c).to_uppercase());
        }

        // catalog.css .modal-media.arcana-media: aspect-ratio 16/7, bg-elev, cutout 90% height
        let media_h = (modal_w * 7. / 16.).min(320.);
        let media = div()
            .w_full()
            .h(px(media_h))
            .flex()
            .items_center()
            .justify_center()
            .bg(bg_elev())
            .overflow_hidden()
            .child(match picture {
                Some(p) => img(p).h(gpui::relative(0.9)).w_full().object_fit(ObjectFit::Contain).into_any_element(),
                None => icon("palette", 40.).text_color(faint()).into_any_element(),
            })
            .into_any_element();

        // .style-row: the presets, then the own colour (with colorize glyph before a custom colour is picked)
        let mut row: Vec<AnyElement> = vec![];
        for (i, (c, label)) in presets(set).into_iter().enumerate() {
            row.push(
                style_btn(SharedString::from(format!("arcanaPreset{i}")), Some(c), label, c == chosen)
                    .on_hover(cx.listener(move |this, over: &bool, _, cx| this.arcana_point(c, *over, cx)))
                    .on_click(cx.listener(move |this, _, _, cx| this.arcana_choose(c, false, cx)))
                    .into_any_element(),
            );
        }
        let own_on = own.is_some_and(|c| c == chosen);
        let own_label = own.map_or_else(|| L!("Свой цвет"), |c| to_hex(c).to_uppercase());
        let own_btn = style_btn("arcanaOwn".into(), own, own_label, own_on)
            .when_some(own, |d, c| d.on_hover(cx.listener(move |this, over: &bool, _, cx| this.arcana_point(c, *over, cx))))
            .on_click(cx.listener(|this, _, _, cx| {
            this.studio.arcana.own_open = !this.studio.arcana.own_open;
            if this.studio.arcana.own_open && let Some(h) = this.studio.arcana.hex.clone() {
                let text = to_hex(this.studio.arcana.chosen);
                h.update(cx, |i, cx| i.set_text(&text, cx));
            }
            cx.notify();
        }));
        row.push(own_btn.into_any_element());
        let hex = self.studio.arcana.hex.clone().unwrap();
        let valid = from_hex(hex.read(cx).text()).is_some();
        let hex_row = own_open.then(|| {
            div()
                .h(px(32.))
                .w(px(160.))
                .px_3()
                .flex()
                .items_center()
                .rounded(px(RADIUS_XS))
                .border_1()
                .border_color(if valid { border() } else { danger() })
                .bg(surface())
                .child(div().flex_1().min_w_0().child(hex.clone()))
        });

        // .arcana-gems: the game's prismatic gems as 20px dots (catalog.css)
        let gems: Vec<(String, String, Rgb)> = self
            .studio
            .arcana
            .state
            .as_ref()
            .and_then(|s| s["gems"].as_array())
            .map(|l| l.iter().filter_map(|g| Some((g["key"].as_str()?.to_string(), g["name"].as_str().unwrap_or("").to_string(), rgb_in(&g["rgb"])?))).collect())
            .unwrap_or_default();
        let shown = self.studio.arcana.pointed.unwrap_or(chosen);
        let picked = gems.iter().find(|g| g.2 == shown).map(|g| g.1.clone()).unwrap_or_default();
        let gems_block = (!gems.is_empty()).then(|| {
            let dots = gems.iter().map(|(key, _, c)| {
                let c = *c;
                let col = rgba(c);
                let on = c == chosen;
                div()
                    .id(SharedString::from(format!("arcanaGem-{key}")))
                    .size(px(20.))
                    .rounded_full()
                    .bg(col)
                    .border_1()
                    .border_color(mix(col, 0.60, border()))
                    .when(on, |d| {
                        d.shadow(vec![
                            BoxShadow { color: bg_deep().into(), offset: point(px(0.), px(0.)), blur_radius: px(0.), spread_radius: px(2.), inset: false },
                            BoxShadow { color: col.into(), offset: point(px(0.), px(0.)), blur_radius: px(0.), spread_radius: px(4.), inset: false },
                            shadow_of(col, 0., 0., 10.),
                        ])
                    })
                    .cursor_pointer()
                    .on_hover(cx.listener(move |this, over: &bool, _, cx| this.arcana_point(c, *over, cx)))
                    .on_click(cx.listener(move |this, _, _, cx| this.arcana_choose(c, false, cx)))
            });
            div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(
                    div()
                        .flex()
                        .gap(px(8.))
                        .text_size(px(TEXT_XS))
                        .child(div().text_color(faint()).child(L!("Призматические самоцветы")))
                        .child(div().text_color(muted()).child(picked)),
                )
                .child(div().flex().flex_wrap().gap(px(4.)).children(dots))
        });

        // .modal-actions: build, replace, remove, and the other build pushed right (.arcana-mode)
        let current = installed.as_ref().is_some_and(|(c, _)| *c == chosen);
        let main_btn: AnyElement = if busy.is_some() {
            Shell::studio_busy_btn("arcanaBusy", L!("Собираю…")).into_any_element()
        } else if let Some((_, mode)) = &installed {
            let mode: &'static str = if mode == "recolor" { "recolor" } else { "mod" };
            if current {
                btn("arcanaInstallBtn", Btn::Primary, Size::Md, Some("check"), L!("Установлено")).opacity(0.6).into_any_element()
            } else {
                btn("arcanaInstallBtn", Btn::Primary, Size::Md, Some("palette"), L!("Перекрасить")).on_click(cx.listener(move |this, _, _, cx| this.arcana_install(mode, cx))).into_any_element()
            }
        } else {
            let mode = if color_only { "recolor" } else { "mod" };
            btn("arcanaInstallBtn", Btn::Primary, Size::Md, Some("download"), L!("Установить")).on_click(cx.listener(move |this, _, _, cx| this.arcana_install(mode, cx))).into_any_element()
        };
        let mut actions = Shell::studio_actions().child(main_btn);
        if let (Some(id), None) = (installed_id, busy) {
            actions = actions.child(btn("arcanaRemoveBtn", Btn::Danger, Size::Md, Some("delete"), L!("Убрать")).on_click(cx.listener(move |this, _, _, cx| this.arcana_remove(id.clone(), cx))));
        }
        if busy.is_none() && !color_only {
            let (label, mode) = if whole { (L!("Аркана уже куплена? Только цвет"), "recolor") } else { (L!("Поставить аркану целиком"), "mod") };
            actions = actions.child(btn("arcanaModeBtn", Btn::Ghost, Size::Sm, None, label).ml_auto().on_click(cx.listener(move |this, _, _, cx| this.arcana_install(mode, cx))));
        }
        let note = if color_only {
            L!("Перекрашивает эффекты предмета, когда он надет: твой собственный или выбранный в конструкторе предметов. Сам предмет не даёт.")
        } else if whole {
            L!("Собирается из файлов твоей игры: модель, эффекты и иконки. Звуков и эффекта убийства арканы нет, их даёт сам предмет. После обновления Доты соберётся заново сам.")
        } else {
            L!("Только цвет: перекрашивает аркану, которая у тебя уже есть. Модель и свечение даёт сама игра.")
        };
        let body = div()
            .flex()
            .flex_col()
            .gap(px(13.))
            .child(div().flex().flex_wrap().gap(px(8.)).children(row))
            .children(hex_row)
            .children(gems_block)
            .child(actions)
            .child(Shell::studio_note(note))
            .into_any_element();
        (name, sub, Some(media), body)
    }
}

/// modal.css `.style-btn` / catalog.css `.arcana-own`: pill tinted by its colour, with a glowing
/// 10px dot (or `colorize` glyph before a custom colour is chosen).
fn style_btn(id: SharedString, c: Option<Rgb>, label: String, on: bool) -> gpui::Stateful<gpui::Div> {
    let col = c.map(rgba).unwrap_or_else(primary);
    div()
        .id(id)
        .py(px(7.))
        .px(px(15.))
        .flex()
        .items_center()
        .gap(px(8.))
        .rounded_full()
        .border_1()
        .border_color(if on { col } else { alpha(col, 0.55) })
        .bg(alpha(col, if on { 0.22 } else { 0.14 }))
        .text_size(px(TEXT_SM))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(if on { text() } else { muted() })
        .when(on, |d| d.shadow(vec![shadow_of(alpha(col, 0.32), 0., 0., 16.)]))
        .cursor_pointer()
        .hover(|s| s.text_color(text())).lit(gpui::rgba(0), Some(if on { col } else { alpha(col, 0.80) }))
        .child(match c {
            Some(_) => div().size(px(10.)).flex_none().rounded_full().bg(col).shadow(vec![shadow_of(alpha(col, 0.70), 0., 0., 8.)]).into_any_element(),
            None => icon("colorize", 17.).into_any_element(),
        })
        .child(label)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(p: [u8; 4]) -> image::RgbaImage {
        image::RgbaImage::from_pixel(1, 1, image::Rgba(p))
    }

    #[test]
    fn the_gems_own_colour_leaves_the_picture_alone() {
        let mut pic = one([255, 60, 40, 255]);
        tint(&mut pic, GEM, GEM);
        assert_eq!(pic.get_pixel(0, 0).0, [255, 60, 40, 255]);
    }

    #[test]
    fn a_red_glow_takes_the_chosen_hue_and_dark_armour_stays() {
        let mut glow = one([255, 40, 30, 255]);
        tint(&mut glow, [60, 120, 255], GEM);
        let [r, _, b, _] = glow.get_pixel(0, 0).0;
        assert!(b > r, "blue expected, got {:?}", glow.get_pixel(0, 0).0);
        let mut armour = one([60, 20, 20, 255]);
        tint(&mut armour, [60, 120, 255], GEM);
        assert_eq!(armour.get_pixel(0, 0).0, [60, 20, 20, 255]);
    }

    #[test]
    fn a_picture_is_cut_to_what_is_drawn() {
        let mut pic = image::RgbaImage::new(8, 8);
        pic.put_pixel(2, 3, image::Rgba([1, 2, 3, 255]));
        pic.put_pixel(4, 5, image::Rgba([1, 2, 3, 255]));
        assert_eq!(trim(pic).dimensions(), (3, 3));
        assert_eq!(trim(image::RgbaImage::new(4, 4)).dimensions(), (4, 4));
    }

    #[test]
    fn only_the_five_sets_are_the_windows() {
        assert_eq!(set_static("razor-crest"), Some("razor-crest"));
        assert_eq!(set_static("pudge-arcana"), None);
    }
}
