//! The hero recolour window (renderer/catalog/paint/PaintModal.tsx, PaintEditor.tsx, PaintTiles.tsx,
//! renderer/views/hero-paint.ts): on the left the hero in 3D with his own layers under him, on the
//! right the editor for the layer picked or for all of them, then his items and abilities as tiles,
//! and the ValveResourceFormat note when needed. Reached from a hero's window in Items, and back.
//! Texture drawing (PaintCanvas.tsx) is not ported here.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, Context, FontWeight, Image, ImageFormat, ObjectFit, SharedString, Window, anchored, deferred, div,
    hsla, img, prelude::*, px,
};
use serde_json::{Value, json};

use super::item_slot::{columns, rows_of};
use super::items::{close_button, ward_foot};
use super::mod_window::{ease_in, ease_out, lerp};
use super::pad::thumb;
use super::widgets::{Btn, Size, btn};
use crate::chrome::ToastKind;
use crate::hero_paint::{
    GRAD_LIGHT_DEFAULT, MATERIAL_PRESETS, PaintCell, PaintEditorModel, PaintGem, PaintModel,
    PaintModelEditor, PaintMode, PaintPartPicture, READY_COLORS, SET_THEMES, TRIO_DARK, TRIO_LIGHT, Zone,
    parse_installed, parse_layers, parse_part_picture, rgba_hex, shade_png, split_key,
};
use crate::icons::icon;
use crate::item_gems::{Rgb, from_hex, hsv, rgb_of, to_hex};
use crate::previews::from_data_uri;
use crate::theme::*;
use crate::{L, Shell};

const OPEN: Duration = Duration::from_millis(250);
const CLOSE: Duration = Duration::from_millis(180);
const TILE_MIN: f32 = 184.;
const TILE_GAP: f32 = 12.;
const MODE_MIN: f32 = 165.;
const MODE_GAP: f32 = 8.;
const SLIDER_MIN: f32 = 240.;
const SLIDER_GAP: f32 = 12.;

/// Static pad ids for the five material channels (`m`, `g`, `s`, `r`, `d`).
const MAT_SLIDER_IDS: [&str; 5] = ["paintMat0", "paintMat1", "paintMat2", "paintMat3", "paintMat4"];

/// Which swatch owns the open HSV colour picker popover.
#[derive(Clone, PartialEq, Eq)]
pub enum PickerTarget {
    Main,
    To,
    Dark,
    Layer(String),
}

/// The paint window's state kept on `Shell`.
pub struct PaintUi {
    /// `MM_GPUI_PAGE=paint:<hero id>`: opened once `cosmetics:slots` has loaded.
    pub open_on_load: Option<String>,
    /// The open hero id (`"juggernaut"`), or `None` when the window is closed.
    pub hero: Option<String>,
    pub label: String,
    pub worn: Vec<String>,
    pub model: PaintModel,
    pub loading: bool,
    pub busy: bool,
    pub vrf: bool,
    pub getting_tool: bool,
    /// Decoded ability icons from `paint:icons`, by ability key.
    icons: HashMap<String, Arc<Image>>,
    /// Decoded small textures of model parts from `paint:parts`, by compiled texture path.
    part_imgs: HashMap<String, Arc<Image>>,
    /// Part texture paths already requested from `paint:parts`.
    asked_parts: HashSet<String>,
    /// Shaded copies of portraits and ability icons, by `"{src}|{hex}|{mode}"`. `None` while shading.
    shaded: HashMap<String, Option<Arc<Image>>>,
    pub picker: Option<PickerTarget>,
    picker_hsv: [f32; 3],
    opened: Instant,
    closing: Option<Instant>,
    epoch: u64,
}

impl Default for PaintUi {
    fn default() -> Self {
        PaintUi {
            open_on_load: None,
            hero: None,
            label: String::new(),
            worn: vec![],
            model: PaintModel::default(),
            loading: false,
            busy: false,
            vrf: true,
            getting_tool: false,
            icons: HashMap::new(),
            part_imgs: HashMap::new(),
            asked_parts: HashSet::new(),
            shaded: HashMap::new(),
            picker: None,
            picker_hsv: [0., 0., 1.],
            opened: Instant::now(),
            closing: None,
            epoch: 0,
        }
    }
}

impl PaintUi {
    pub fn is_open(&self) -> bool {
        self.hero.is_some()
    }

    /// What the window would put on now (`hero-paint-model.ts wantedValues`).
    pub fn values(&self) -> BTreeMap<String, String> {
        self.model.values()
    }
}

fn rgb_rgba([r, g, b]: Rgb) -> gpui::Rgba {
    gpui::rgb(u32::from_be_bytes([0, r, g, b]))
}

fn mat_names() -> [(String, String); 5] {
    [
        (
            L!("Металл"),
            L!("Отражение мира вместо своего цвета: серебро и хром. Для цветного блеска — Глянец и Блеск"),
        ),
        (L!("Глянец"), L!("Насколько резкий блик")),
        (L!("Блеск"), L!("Насколько яркий блик")),
        (L!("Обводка"), L!("Свет по краям силуэта")),
        (L!("Узор"), L!("Детальная текстура поверх цвета: светящийся узор арканы, бегущий огонь. 0 — только свой цвет")),
    ]
}

fn preset_name(key: &str) -> String {
    match key {
        "game" => L!("Как в игре"),
        "matte" => L!("Матовый"),
        "gloss" => L!("Глянец"),
        "metal" => L!("Металл"),
        "chrome" => L!("Хром"),
        _ => key.to_string(),
    }
}

fn theme_name(key: &str) -> String {
    match key {
        "blood" => L!("Чёрно-красный"),
        "gold" => L!("Чёрно-золотой"),
        "ice" => L!("Бело-синий"),
        "toxic" => L!("Тёмный яд"),
        _ => key.to_string(),
    }
}

fn mode_meta(mode: PaintMode) -> (&'static str, String, String) {
    match mode {
        PaintMode::Tint => (
            "format_paint",
            L!("Оттенок"),
            L!("Цветные части берут цвет, серые и металл остаются"),
        ),
        PaintMode::Keep => (
            "texture",
            L!("Сохранить детали"),
            L!("Меняется только тон: яркость и насыщенность каждой детали остаются свои"),
        ),
        PaintMode::Full => (
            "imagesearch_roller",
            L!("Целиком"),
            L!("Красится всё, серое и металл тоже"),
        ),
        PaintMode::Rgb => (
            "gradient",
            L!("Радуга"),
            L!("Тон бежит по кругу цветов вдоль текстуры"),
        ),
        PaintMode::Trio => (
            "palette",
            L!("Три цвета"),
            L!("Цветные части берут первый цвет, металл и серое расходятся на тёмный и светлый"),
        ),
        PaintMode::Grad => (
            "contrast",
            L!("Градиент"),
            L!("Тёмное — в первый цвет, светлое и блики — во второй: рисунок текстуры остаётся"),
        ),
    }
}

const MODE_ORDER: [PaintMode; 6] = [
    PaintMode::Tint,
    PaintMode::Keep,
    PaintMode::Full,
    PaintMode::Rgb,
    PaintMode::Trio,
    PaintMode::Grad,
];

impl Shell {
    /// Open the hero recolour window (`hero-paint.ts openPaint`).
    pub fn open_paint(&mut self, hero: String, label: String, worn: Vec<String>, cx: &mut Context<Self>) {
        let hero = hero.strip_prefix("npc_dota_hero_").unwrap_or(&hero).to_string();
        self.paint.epoch = self.paint.epoch.wrapping_add(1);
        let epoch = self.paint.epoch;
        let cached_gems: Vec<PaintGem> = self
            .items_ui
            .gems
            .palette
            .as_ref()
            .map(|p| {
                p.gems
                    .iter()
                    .map(|g| PaintGem { key: g.key.clone(), name: g.name.clone(), hex: to_hex(g.rgb).to_ascii_lowercase() })
                    .collect()
            })
            .unwrap_or_default();

        self.paint.hero = Some(hero.clone());
        self.paint.label = label;
        self.paint.worn = worn.clone();
        self.paint.model = PaintModel { gems: cached_gems, ..Default::default() };
        self.paint.loading = true;
        self.paint.busy = false;
        self.paint.vrf = true;
        self.paint.getting_tool = false;
        self.paint.icons.clear();
        self.paint.part_imgs.clear();
        self.paint.asked_parts.clear();
        self.paint.shaded.clear();
        self.paint.picker = None;
        self.paint.opened = Instant::now();
        self.paint.closing = None;

        // warm upright hero portrait
        let _ = self.portrait(&hero, cx);

        let args = vec![json!(hero), json!(worn)];
        self.call("paint:state", args, cx, move |this, r, cx| {
            if this.paint.epoch != epoch {
                return;
            }
            this.paint.loading = false;
            match r {
                Err(e) => {
                    this.paint.hero = None;
                    let msg = if e.is_empty() { L!("Не удалось прочитать файлы героя") } else { e };
                    this.toast(msg, ToastKind::Error, cx);
                }
                Ok(v) => {
                    let layers = parse_layers(&v["layers"]);
                    let installed = parse_installed(&v["installed"]);
                    let vrf = v["vrf"].as_bool().unwrap_or(false);
                    let gems = std::mem::take(&mut this.paint.model.gems);
                    let mut model = PaintModel::from_state(layers, installed);
                    model.gems = gems;
                    this.paint.model = model;
                    this.paint.vrf = vrf;
                    this.paint_load_extras(epoch, &hero, cx);
                }
            }
        });
        cx.notify();
    }

    /// Back arrow: close the recolour window and return to the hero's window in Items.
    pub fn paint_back(&mut self, cx: &mut Context<Self>) {
        let Some(hero) = self.paint.hero.take() else { return };
        self.paint.picker = None;
        self.paint.closing = None;
        if self.items_hero.as_deref() != Some(hero.as_str()) {
            self.open_hero(hero, cx);
        } else {
            self.items_ui.closing = None;
            cx.notify();
        }
    }

    /// Close button or backdrop click: dismiss the modal overlay whole (`closeOverlay`).
    pub fn close_paint(&mut self, cx: &mut Context<Self>) {
        self.paint.picker = None;
        if self.paint.closing.is_none() {
            let p = ease_out(self.paint.opened.elapsed().as_secs_f32() / OPEN.as_secs_f32());
            self.paint.closing = Some(Instant::now() - CLOSE.mul_f32(1. - p));
        }
        self.items_hero = None;
        self.items_ui.closing = None;
        cx.notify();
    }

    /// Escape closes the colour picker first, then the paint window itself.
    pub fn paint_escape(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.paint.is_open() {
            return false;
        }
        if self.paint.picker.is_some() {
            self.paint.picker = None;
            cx.notify();
        } else {
            self.close_paint(cx);
        }
        true
    }

    /// Load ability icons, prismatic gems, and any saved drawing keys after `paint:state`.
    fn paint_load_extras(&mut self, epoch: u64, hero: &str, cx: &mut Context<Self>) {
        let abilities: Vec<String> = self.paint.model.abilities().into_iter().map(|a| a.key).collect();
        if !abilities.is_empty() {
            let backend = self.backend.clone();
            cx.spawn(async move |this, cx| {
                let got: HashMap<String, Arc<Image>> = cx
                    .background_executor()
                    .spawn(async move {
                        let Ok(v) = backend.call("paint:icons", vec![json!(abilities)]) else { return HashMap::new() };
                        v.as_object()
                            .into_iter()
                            .flatten()
                            .filter_map(|(k, uri)| Some((k.clone(), from_data_uri(uri.as_str()?)?)))
                            .collect()
                    })
                    .await;
                let _ = this.update(cx, |this, cx| {
                    if this.paint.epoch == epoch {
                        this.paint.icons = got;
                        cx.notify();
                    }
                });
            })
            .detach();
        }

        if self.paint.model.gems.is_empty() {
            self.call("arcana:state", vec![], cx, move |this, r, _| {
                if this.paint.epoch != epoch {
                    return;
                }
                if let Ok(v) = r {
                    let gems: Vec<PaintGem> = v["gems"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|g| {
                            let rgb = [0, 1, 2].map(|i| g["rgb"].get(i)?.as_f64().map(|n| n.round().clamp(0., 255.) as u8));
                            let rgb = [rgb[0]?, rgb[1]?, rgb[2]?];
                            Some(PaintGem {
                                key: g["key"].as_str()?.to_string(),
                                name: g["name"].as_str().unwrap_or("").to_string(),
                                hex: to_hex(rgb).to_ascii_lowercase(),
                            })
                        })
                        .collect();
                    this.paint.model.gems = gems;
                }
            });
        }

        self.call("paint:art", vec![json!(hero)], cx, move |this, r, _| {
            if this.paint.epoch != epoch {
                return;
            }
            if let Ok(v) = r
                && let Some(obj) = v.as_object()
            {
                this.paint.model.art_keys = obj.keys().cloned().collect();
            }
        });
    }

    /// Fetch model part thumbnails and colour zones once a model layer is selected (`hero-paint.ts partPictures`).
    fn paint_load_parts(&mut self, layer_id: &str, cx: &mut Context<Self>) {
        let Some(hero) = self.paint.hero.clone() else { return };
        let Some(layer) = self.paint.model.layers.iter().find(|l| l.id == layer_id) else { return };
        if !layer.kind.is_model() {
            return;
        }
        let files: Vec<String> = layer
            .parts
            .iter()
            .map(|p| p.file.clone())
            .filter(|f| !self.paint.asked_parts.contains(f))
            .collect();
        if files.is_empty() {
            return;
        }
        for f in &files {
            self.paint.asked_parts.insert(f.clone());
        }
        let epoch = self.paint.epoch;
        let layer_id = layer_id.to_string();
        let backend = self.backend.clone();
        cx.spawn(async move |this, cx| {
            let (pics, imgs) = cx
                .background_executor()
                .spawn(async move {
                    let v = backend
                        .call("paint:parts", vec![json!(files), json!(hero), json!(layer_id)])
                        .unwrap_or(Value::Null);
                    let mut pics: Vec<(String, PaintPartPicture)> = Vec::new();
                    let mut imgs: Vec<(String, Arc<Image>)> = Vec::new();
                    for f in files {
                        let parsed = v.get(&f).map(parse_part_picture).unwrap_or_default();
                        if let Some(uri) = parsed.picture.as_deref()
                            && let Some(img) = from_data_uri(uri)
                        {
                            imgs.push((f.clone(), img));
                        }
                        pics.push((f, parsed));
                    }
                    (pics, imgs)
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.paint.epoch != epoch {
                    return;
                }
                for (f, p) in pics {
                    this.paint.model.pictures.insert(f, p);
                }
                for (f, img) in imgs {
                    this.paint.part_imgs.insert(f, img);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn paint_select(&mut self, id: String, cx: &mut Context<Self>) {
        let layer_id = split_key(&id).layer;
        self.paint.model.selected = Some(id);
        self.paint.picker = None;
        self.paint_load_parts(&layer_id, cx);
        cx.notify();
    }

    fn paint_toggle(&mut self, id: String, cx: &mut Context<Self>) {
        let turned_on = self.paint.model.toggle(&id);
        if turned_on {
            let layer_id = split_key(&id).layer;
            self.paint_load_parts(&layer_id, cx);
        }
        cx.notify();
    }

    fn paint_get_tool(&mut self, cx: &mut Context<Self>) {
        if self.paint.getting_tool {
            return;
        }
        let epoch = self.paint.epoch;
        self.paint.getting_tool = true;
        self.call("tools:install", vec![json!("vrf")], cx, move |this, r, cx| {
            if this.paint.epoch != epoch {
                return;
            }
            this.paint.getting_tool = false;
            match r {
                Err(e) => this.toast(e, ToastKind::Error, cx),
                Ok(_) => {
                    this.paint.vrf = true;
                    // retry part pictures that may have failed without VRF
                    this.paint.asked_parts.clear();
                    this.paint.model.pictures.clear();
                    if let Some(sel) = this.paint.model.selected.clone() {
                        let layer_id = split_key(&sel).layer;
                        this.paint_load_parts(&layer_id, cx);
                    }
                }
            }
        });
        cx.notify();
    }

    fn paint_apply(&mut self, cx: &mut Context<Self>) {
        let Some(hero) = self.paint.hero.clone() else { return };
        let want = self.paint.values();
        if self.paint.busy || (want.is_empty() && self.paint.model.art_keys.is_empty()) {
            return;
        }
        let epoch = self.paint.epoch;
        let label = self.paint.label.clone();
        let worn = self.paint.worn.clone();
        self.paint.busy = true;
        let args = vec![json!(hero), json!(want), json!(label), json!(worn)];
        self.call("paint:install", args, cx, move |this, r, cx| {
            if this.paint.epoch != epoch {
                return;
            }
            this.paint.busy = false;
            match r {
                Err(e) => {
                    let msg = if e.is_empty() { L!("Не удалось перекрасить героя") } else { e };
                    this.toast(msg, ToastKind::Error, cx);
                }
                Ok(v) => {
                    this.paint.model.installed = Some(want);
                    this.load_library(cx);
                    let left = v["record"]["generated"]["left"].as_u64().unwrap_or(0);
                    if left > 0 {
                        this.toast(
                            L!(
                                "{0}: частицы перекрашены, но текстур осталось как в игре: {1}. Их собирает компилятор из Dota 2 Workshop Tools, подробности в журнале.",
                                label,
                                left
                            ),
                            ToastKind::Error,
                            cx,
                        );
                    } else {
                        this.toast(L!("Готово: {0} в новых цветах. Запусти игру, чтобы увидеть.", label), ToastKind::Ok, cx);
                    }
                }
            }
        });
        cx.notify();
    }

    /// Apply a chosen hex colour to whichever swatch target the popover is editing.
    fn paint_apply_picker_hex(&mut self, hex: &str) {
        match self.paint.picker.clone() {
            Some(PickerTarget::Main) => self.paint.model.editor_color(hex),
            Some(PickerTarget::To) => self.paint.model.editor_to(hex),
            Some(PickerTarget::Dark) => self.paint.model.editor_dark(hex),
            Some(PickerTarget::Layer(id)) => self.paint.model.set_color(&id, hex),
            None => {}
        }
    }

    fn paint_open_picker(&mut self, target: PickerTarget, current_hex: &str, cx: &mut Context<Self>) {
        if self.paint.picker.as_ref() == Some(&target) {
            self.paint.picker = None;
            cx.notify();
            return;
        }
        let rgb = from_hex(current_hex).unwrap_or([127, 90, 240]);
        self.paint.picker_hsv = hsv(rgb);
        self.paint.picker = Some(target);
        self.paint_input.update(cx, |i, cx| i.set_text(&to_hex(rgb), cx));
        cx.notify();
    }

    /// Called when the user types into the paint colour picker's hex input.
    pub fn paint_hex_typed(&mut self, text: &str, cx: &mut Context<Self>) {
        if self.paint.picker.is_none() {
            return;
        }
        if let Some(c) = from_hex(text).filter(|c| *c != rgb_of(self.paint.picker_hsv)) {
            self.paint.picker_hsv = hsv(c);
            self.paint_apply_picker_hex(&to_hex(c).to_ascii_lowercase());
        }
        cx.notify();
    }

    fn paint_picker_moved(&mut self, change: impl FnOnce(&mut [f32; 3]), cx: &mut Context<Self>) {
        if self.paint.picker.is_none() {
            return;
        }
        change(&mut self.paint.picker_hsv);
        let c = rgb_of(self.paint.picker_hsv);
        let hex = to_hex(c);
        self.paint_apply_picker_hex(&hex.to_ascii_lowercase());
        self.paint_input.update(cx, |i, cx| i.set_text(&hex, cx));
        cx.notify();
    }

    /// Return a shaded copy of `src` when `tint` is `Some((hex, mode))`, shading asynchronously off
    /// the UI thread and returning `src` until ready (`shade.ts useShaded`).
    fn paint_shaded(
        &mut self,
        src_key: &str,
        src: Option<Arc<Image>>,
        tint: Option<(&str, PaintMode)>,
        cx: &mut Context<Self>,
    ) -> Option<Arc<Image>> {
        let src = src?;
        let Some((hex, mode)) = tint else { return Some(src) };
        let Some(rgb) = from_hex(hex) else { return Some(src) };
        let key = format!("{src_key}|{hex}|{}", mode.as_str());
        match self.paint.shaded.get(&key) {
            Some(Some(img)) => return Some(img.clone()),
            Some(None) => return Some(src),
            None => {}
        }
        self.paint.shaded.insert(key.clone(), None);
        let epoch = self.paint.epoch;
        let bytes = src.bytes().to_vec();
        cx.spawn(async move |this, cx| {
            let shaded = cx
                .background_executor()
                .spawn(async move {
                    let rgba = image::load_from_memory(&bytes).ok()?.to_rgba8();
                    let png = shade_png(&rgba, rgb, mode)?;
                    Some(Arc::new(Image::from_bytes(ImageFormat::Png, png)))
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.paint.epoch == epoch
                    && let Some(img) = shaded
                {
                    this.paint.shaded.insert(key, Some(img));
                    cx.notify();
                }
            });
        })
        .detach();
        Some(src)
    }

    /// The paint window overlay drawn over the app (`main.rs`).
    pub fn paint_window_layer(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let hero = self.paint.hero.clone()?;
        let p = match self.paint.closing {
            Some(at) if at.elapsed() >= CLOSE => {
                self.paint.hero = None;
                self.paint.closing = None;
                return None;
            }
            Some(at) => 1. - ease_in(at.elapsed().as_secs_f32() / CLOSE.as_secs_f32()),
            None => ease_out(self.paint.opened.elapsed().as_secs_f32() / OPEN.as_secs_f32()),
        };
        if self.paint.closing.is_some() || p < 1. {
            window.request_animation_frame();
        }
        Some(self.paint_window(&hero, p, window, cx))
    }

    fn paint_window(&mut self, hero: &str, p: f32, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let view = window.viewport_size();
        let (vw, vh) = (f32::from(view.width), f32::from(view.height));
        let (w, h) = ((vw * 0.96).min(1360.), vh * 0.92);
        let inner = w - 40.;
        let gap = 20.;
        let left_w = (inner * 0.40).clamp(300., 480.);
        let right_w = (inner - left_w - gap).max(320.);

        let want = self.paint.values();
        let on_count = self.paint.model.on_layer_count(&want);
        let total = self.paint.model.layers.len();
        let summary = self.paint.model.summary(&want);
        let action = self.paint.model.action(&want, self.paint.busy);
        let label = self.paint.label.clone();

        let head = div()
            .flex_none()
            .flex()
            .items_center()
            .gap_3()
            .min_h(px(40.))
            .child(
                btn("paintBack", Btn::Ghost, Size::Sm, Some("arrow_back"), label.clone())
                    .on_click(cx.listener(|this, _, _, cx| this.paint_back(cx))),
            )
            .child(div().font_family(HEAD).text_size(px(TEXT_LG)).font_weight(FontWeight::BOLD).child(L!("Перекраска")))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .text_size(px(TEXT_SM))
                    .text_color(faint())
                    .child(L!("свой цвет для каждой части героя"))
                    .child(format!("· {}", L!("слоёв включено: {0} из {1}", on_count, total))),
            )
            .child(div().flex_1())
            .child(close_button("paintCloseBtn").on_click(cx.listener(|this, _, _, cx| this.close_paint(cx))));

        let left = self.paint_left_column(hero, &label, left_w, window, cx);
        let right = self.paint_right_column(right_w, on_count, total, cx);

        let body = div()
            .flex_1()
            .min_h_0()
            .flex()
            .gap(px(gap))
            .child(left)
            .child(right);

        let foot = ward_foot(if summary.is_empty() { L!("Ни один слой не включён") } else { summary }).child(
            btn("paintApplyBtn", Btn::Primary, Size::Md, Some(action.icon), action.label)
                .when(action.off, |d| d.opacity(0.45))
                .when(!action.off, |d| d.on_click(cx.listener(|this, _, _, cx| this.paint_apply(cx)))),
        );

        let s = lerp(0.96, 1., p);
        let (ww, wh) = (w * s, h * s);
        div()
            .id("paint-overlay")
            .absolute()
            .size_full()
            .occlude()
            .bg(gpui::rgba(0x0303_0600 | ((0.7 * p * 255.) as u32)))
            .on_click(cx.listener(|this, _, _, cx| this.close_paint(cx)))
            .child(
                div()
                    .id("paintModal")
                    .absolute()
                    .left(px((vw - ww) / 2.))
                    .top(px((vh - wh) / 2. + (1. - p) * 12.))
                    .w(px(ww))
                    .h(px(wh))
                    .opacity(p)
                    .flex()
                    .flex_col()
                    .gap_3()
                    .pt_4()
                    .px_5()
                    .rounded(px(RADIUS_LG))
                    .bg(surface_solid())
                    .border_1()
                    .border_color(border_strong())
                    .shadow(vec![shadow_of(shadow_ink(0.6), 0., 24., 64.)])
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .child(head)
                    .child(body)
                    .child(foot),
            )
            .into_any_element()
    }

    /// Left column: the 3D hero stage and the hero's own layers under it (`PaintModal.tsx .paint-hero`).
    fn paint_left_column(
        &mut self,
        hero: &str,
        label: &str,
        width: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let portrait_img = self.portrait(hero, cx);
        let fallback = match portrait_img.clone() {
            Some(p) => div()
                .w(px((width * 0.7).min(220.)))
                .aspect_ratio(2. / 3.)
                .rounded(px(RADIUS_SM))
                .shadow(vec![shadow_of(shadow_ink(0.6), 0., 12., 32.)])
                .child(crate::cover_of(Some(p), gpui::Corners::all(px(RADIUS_SM))))
                .into_any_element(),
            None => icon("person", 48.).text_color(faint()).into_any_element(),
        };
        let stage_view = self.hero3d_stage(hero, fallback, window, cx);
        let stage = div()
            .id("paintStage")
            .flex_1()
            .min_h(px(320.))
            .flex()
            .items_center()
            .justify_center()
            .overflow_hidden()
            .rounded(px(RADIUS_MD))
            .border_1()
            .border_color(border())
            .bg(gpui::linear_gradient(
                0.,
                gpui::linear_color_stop(surface_hover(), 0.),
                gpui::linear_color_stop(bg_deep(), 0.75),
            ))
            .child(stage_view);

        let body_cell = self.paint.model.cell("body");
        let fx_cell = self.paint.model.cell("effects");
        let port_cell = self.paint.model.cell("portrait");

        let port_tint = port_cell.as_ref().filter(|c| c.on).map(|c| (c.color.as_str(), c.mode));
        let shown_port = self.paint_shaded(&format!("portrait:{hero}"), portrait_img, port_tint, cx);
        let fx_ring = fx_cell.as_ref().filter(|c| c.on).map(|c| rgba_hex(&c.color, primary()));

        let port_box = div()
            .id("paintHeroPortrait")
            .flex_none()
            .w(px(64.))
            .h(px(85.))
            .flex()
            .items_center()
            .justify_center()
            .overflow_hidden()
            .rounded(px(RADIUS_SM))
            .bg(bg_deep())
            .border_1()
            .border_color(fx_ring.unwrap_or_else(border))
            .when_some(fx_ring, |d, c| d.shadow(vec![shadow_of(alpha(c, 0.45), 0., 0., 18.)]))
            .when_some(port_cell.as_ref(), |d, c| {
                let id = c.id.clone();
                d.cursor_pointer()
                    .hover(|s| s.border_color(border_strong()))
                    .on_click(cx.listener(move |this, _, _, cx| this.paint_select(id.clone(), cx)))
            })
            .child(match shown_port {
                Some(p) => img(p).size_full().object_fit(ObjectFit::Cover).into_any_element(),
                None => icon("person", 28.).text_color(faint()).into_any_element(),
            });

        let mut chips: Vec<AnyElement> = Vec::new();
        if let Some(c) = body_cell {
            chips.push(self.paint_chip(&c, L!("Тело"), cx));
        }
        if let Some(c) = fx_cell {
            chips.push(self.paint_chip(&c, L!("Атака и прочее"), cx));
        }
        if let Some(c) = port_cell {
            chips.push(self.paint_chip(&c, L!("Иконка и портрет"), cx));
        }

        let hero_layers = div()
            .flex_none()
            .flex()
            .items_center()
            .gap_3()
            .child(port_box)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(div().font_family(HEAD).text_size(px(TEXT_MD)).font_weight(FontWeight::SEMIBOLD).truncate().child(label.to_string()))
                    .child(div().flex().flex_wrap().gap_1().children(chips)),
            );

        div()
            .w(px(width))
            .flex_none()
            .min_h_0()
            .flex()
            .flex_col()
            .gap_3()
            .child(stage)
            .child(hero_layers)
            .into_any_element()
    }

    /// Right column: editor, all on/off, items, abilities, VRF note, general note.
    fn paint_right_column(&mut self, width: f32, on_count: usize, total: usize, cx: &mut Context<Self>) -> AnyElement {
        if self.paint.loading {
            return div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .justify_center()
                .child(icon("progress_activity", 28.).text_color(muted()))
                .into_any_element();
        }
        let editor_model = self.paint.model.editor_of();
        let editor = self.paint_editor(&editor_model, width - 12., cx);

        let all_on = on_count < total;
        let every_row = div().flex().justify_end().child(
            btn(
                "paintEvery",
                Btn::Ghost,
                Size::Sm,
                Some(if all_on { "select_all" } else { "deselect" }),
                if all_on { L!("Включить все") } else { L!("Выключить все") },
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.paint.model.every(all_on);
                cx.notify();
            })),
        );

        let items = self.paint.model.items();
        let abilities = self.paint.model.abilities();
        let (tile_cols, _) = columns((width - 12.).max(TILE_MIN), TILE_MIN, TILE_GAP);

        let items_section = (!items.is_empty()).then(|| {
            let tiles: Vec<AnyElement> = items
                .iter()
                .map(|it| {
                    let model = self.paint.model.cell(&format!("itemModel:{}", it.key));
                    let effect = self.paint.model.cell(&format!("item:{}", it.key));
                    self.paint_item_tile(&it.key, &it.name, model, effect, cx)
                })
                .collect();
            div()
                .flex()
                .flex_col()
                .gap_3()
                .child(section_head("checkroom", L!("Предметы")))
                .child(rows_of(tiles, tile_cols, TILE_GAP))
        });

        let abilities_section = (!abilities.is_empty()).then(|| {
            let tiles: Vec<AnyElement> = abilities
                .iter()
                .map(|a| {
                    let effect = self.paint.model.cell(&format!("ability:{}", a.key));
                    let icon_cell = self.paint.model.cell(&format!("abilityIcon:{}", a.key));
                    self.paint_ability_tile(&a.key, &a.name, effect, icon_cell, cx)
                })
                .collect();
            div()
                .flex()
                .flex_col()
                .gap_3()
                .child(section_head("bolt", L!("Способности")))
                .child(rows_of(tiles, tile_cols, TILE_GAP))
        });

        let vrf_box = (!self.paint.vrf).then(|| {
            let getting = self.paint.getting_tool;
            div()
                .p_3()
                .rounded(px(RADIUS_MD))
                .border_1()
                .border_color(border_strong())
                .bg(surface())
                .flex()
                .items_center()
                .gap_3()
                .child(
                    div().flex_1().min_w_0().text_size(px(TEXT_XS)).text_color(muted()).child(L!(
                        "Иконки, тело и предметы почти все сжаты: их читает ValveResourceFormat, его нужно один раз скачать. Собирает их компилятор Valve из Dota 2 Workshop Tools. Без него они останутся как в игре."
                    )),
                )
                .child(
                    btn(
                        "paintToolBtn",
                        Btn::Plain,
                        Size::Sm,
                        Some(if getting { "progress_activity" } else { "download" }),
                        L!("Скачать ValveResourceFormat"),
                    )
                    .when(getting, |d| d.opacity(0.45))
                    .when(!getting, |d| d.on_click(cx.listener(|this, _, _, cx| this.paint_get_tool(cx)))),
                )
        });

        let note = div().text_size(px(TEXT_XS)).text_color(faint()).child(L!(
            "Цвет берут частицы, где он записан числом. Часть эффектов красит текстура: они останутся как в игре. Предмет и тело красятся по своей текстуре цвета, в выбранном режиме."
        ));

        div()
            .id("paintMain")
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_y_scroll()
            .pr_2()
            .pb_3()
            .flex()
            .flex_col()
            .gap_4()
            .child(editor)
            .child(every_row)
            .children(items_section)
            .children(abilities_section)
            .children(vrf_box)
            .child(note)
            .into_any_element()
    }

    /// `PaintEditor.tsx`: colour swatch(es), ready palette & gems, themes, threshold, model editor, modes.
    fn paint_editor(&mut self, m: &PaintEditorModel, width: f32, cx: &mut Context<Self>) -> AnyElement {
        let lower = m.color.to_ascii_lowercase();
        let gems = self.paint.model.gems.clone();
        let matched_gem = gems.iter().find(|g| g.hex.eq_ignore_ascii_case(&lower)).cloned();

        let main_swatch = self.paint_swatch("paintAll", PickerTarget::Main, &m.color, 40., m.keep && m.id.is_some(), cx);
        let grad_swatches = (m.mode == PaintMode::Grad && m.model.is_some()).then(|| {
            let to = m.to.as_deref().unwrap_or(GRAD_LIGHT_DEFAULT);
            div()
                .flex_none()
                .flex()
                .items_center()
                .gap_1()
                .child(icon("arrow_forward", 16.).text_color(muted()))
                .child(self.paint_swatch("paintTo", PickerTarget::To, to, 40., false, cx))
        });
        let trio_swatches = (m.mode == PaintMode::Trio && (m.model.is_some() || m.id.is_none())).then(|| {
            let to = m.to.as_deref().unwrap_or(TRIO_LIGHT);
            let dark = m.dark.as_deref().unwrap_or(TRIO_DARK);
            div()
                .flex_none()
                .flex()
                .items_center()
                .gap_1()
                .child(self.paint_swatch("paintTo", PickerTarget::To, to, 40., false, cx))
                .child(self.paint_swatch("paintDark", PickerTarget::Dark, dark, 40., false, cx))
        });

        let desc = if m.id.is_none() {
            L!("Цвет и режим для всех включённых. Нажми на часть героя, чтобы покрасить её отдельно.")
        } else if m.picture {
            L!("Цвет этой части; режим говорит, как текстура его берёт.")
        } else {
            L!("Эффект берёт только цвет: его частицы окрашиваются в выбранный тон.")
        };

        let tools = m.id.clone().map(|sel_id| {
            let on = m.on;
            let keep = m.keep;
            div()
                .flex_none()
                .flex()
                .flex_wrap()
                .justify_end()
                .gap_1()
                .child(
                    btn(
                        "paintEditorToggle",
                        Btn::Ghost,
                        Size::Sm,
                        Some(if on { "toggle_on" } else { "toggle_off" }),
                        if on { L!("Включён") } else { L!("Выключен") },
                    )
                    .on_click(cx.listener(move |this, _, _, cx| this.paint_toggle(sel_id.clone(), cx))),
                )
                .when(m.picture, |d| {
                    d.child(
                        btn("paintEditorKeep", Btn::Ghost, Size::Sm, Some("format_color_reset"), L!("Цвет игры"))
                            .when(keep, |b| b.bg(primary_dim()).text_color(primary()))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.paint.model.editor_keep();
                                cx.notify();
                            })),
                    )
                })
                .child(
                    btn("paintEditorAll", Btn::Ghost, Size::Sm, Some("select_all"), L!("Для всех")).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.paint.model.selected = None;
                            this.paint.picker = None;
                            cx.notify();
                        }),
                    ),
                )
        });

        let head = div()
            .flex()
            .items_start()
            .gap_3()
            .child(main_swatch)
            .children(grad_swatches)
            .children(trio_swatches)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .gap_2()
                            .child(div().text_size(px(TEXT_SM)).font_weight(FontWeight::SEMIBOLD).truncate().child(m.title.clone()))
                            .when_some(matched_gem.as_ref(), |d, g| {
                                d.child(div().flex_none().text_size(px(TEXT_XS)).text_color(muted()).child(g.name.clone()))
                            }),
                    )
                    .child(div().text_size(px(TEXT_XS)).text_color(muted()).child(desc))
                    .when(m.sub, |d| {
                        d.child(div().text_size(px(TEXT_XS)).text_color(muted()).child(L!(
                            "Красится только эта часть или эти цвета текстуры; остальное — как у всего слоя."
                        )))
                    })
                    .when_some(m.shared.as_ref(), |d, shared| {
                        d.child(
                            div()
                                .flex()
                                .items_center()
                                .gap_1()
                                .text_size(px(TEXT_XS))
                                .text_color(muted())
                                .child(icon("link", 15.).text_color(primary()))
                                .child(L!("Общая текстура с: {0}. В игре у них один цвет, поэтому они красятся вместе.", shared)),
                        )
                    }),
            )
            .children(tools);

        // Ready colours + prismatic gems
        let mut palette = div().flex().flex_wrap().items_center().gap_2();
        for (i, &hex) in READY_COLORS.iter().enumerate() {
            let c = rgba_hex(hex, primary());
            let active = lower == hex;
            palette = palette.child(
                div()
                    .id(("paintReady", i))
                    .size(px(22.))
                    .flex_none()
                    .rounded_full()
                    .bg(c)
                    .border_1()
                    .border_color(if active { white() } else { mix(c, 0.6, border()) })
                    .when(active, |d| d.shadow(vec![shadow_of(c, 0., 0., 8.)]))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.paint.model.editor_color(hex);
                        this.paint.picker = None;
                        cx.notify();
                    })),
            );
        }
        if !gems.is_empty() {
            palette = palette.child(div().w(px(1.)).h(px(18.)).bg(border()));
            for (i, g) in gems.iter().enumerate() {
                let c = rgba_hex(&g.hex, primary());
                let active = matched_gem.as_ref().is_some_and(|mg| mg.key == g.key);
                let hex = g.hex.clone();
                palette = palette.child(
                    div()
                        .id(("paintGem", i))
                        .size(px(20.))
                        .flex_none()
                        .rounded(px(4.))
                        .bg(c)
                        .border_1()
                        .border_color(if active { white() } else { mix(c, 0.6, border()) })
                        .when(active, |d| d.shadow(vec![shadow_of(c, 0., 0., 8.)]))
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.paint.model.editor_color(&hex);
                            this.paint.picker = None;
                            cx.notify();
                        })),
                );
            }
        }

        // Ready three-colour sets when editing all layers
        let themes = m.id.is_none().then(|| {
            let mut row = div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_1()
                .child(model_row_label(L!("Набор")));
            for t in &SET_THEMES {
                let key = t.key;
                row = row.child(
                    div()
                        .id(SharedString::from(format!("paintTheme-{key}")))
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .px(px(10.))
                        .py(px(4.))
                        .rounded(px(RADIUS_SM))
                        .border_1()
                        .border_color(border())
                        .bg(surface())
                        .text_size(px(TEXT_XS))
                        .text_color(text())
                        .cursor_pointer()
                        .hover(|s| s.bg(surface_hover()).border_color(border_strong()))
                        .child(dot(t.accent, 10.))
                        .child(dot(t.light, 10.))
                        .child(dot(t.dark, 10.))
                        .child(theme_name(key))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.paint.model.editor_theme(key);
                            this.paint.picker = None;
                            cx.notify();
                        })),
                );
            }
            row
        });

        // Gradient / Trio threshold slider
        let threshold = (matches!(m.mode, PaintMode::Grad | PaintMode::Trio) && m.model.is_some()).then(|| {
            let val = m.at.unwrap_or(if m.mode == PaintMode::Trio { 55 } else { 50 });
            div()
                .flex()
                .items_center()
                .gap_2()
                .text_size(px(TEXT_XS))
                .child(div().w(px(64.)).flex_none().text_color(muted()).child(L!("Порог")))
                .child(div().flex_1().min_w(px(120.)).child(self.slider("paintGradAt", val as f32 / 100., false, cx, |this, x, _, _| {
                    let n = (x * 100.).round().clamp(0., 100.) as u8;
                    this.paint.model.editor_at(n);
                })))
                .child(div().w(px(36.)).flex_none().text_right().text_color(muted()).child(val.to_string()))
        });

        let model_section = m.model.as_ref().map(|me| self.paint_model_editor(me, width - 32., cx));

        let modes_section = m.picture.then(|| {
            let avail: Vec<PaintMode> = MODE_ORDER
                .into_iter()
                .filter(|&mode| (mode != PaintMode::Grad || m.model.is_some()) && (mode != PaintMode::Trio || m.model.is_some() || m.id.is_none()))
                .collect();
            let (cols, _) = columns((width - 32.).max(MODE_MIN), MODE_MIN, MODE_GAP);
            let cards: Vec<AnyElement> = avail
                .into_iter()
                .map(|mode| {
                    let active = m.mode == mode;
                    let (ic, title, hint) = mode_meta(mode);
                    div()
                        .id(SharedString::from(format!("paintMode-{}", mode.as_str())))
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .items_start()
                        .gap_2()
                        .py_2()
                        .px_3()
                        .rounded(px(RADIUS_SM))
                        .border_1()
                        .border_color(if active { primary() } else { border() })
                        .bg(if active { mix(primary(), 0.14, bg_deep()) } else { bg_deep() })
                        .cursor_pointer()
                        .hover(move |s| s.border_color(if active { primary() } else { border_strong() }))
                        .child(icon(ic, 18.).text_color(if active { primary() } else { muted() }))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(2.))
                                .child(div().text_size(px(TEXT_SM)).font_weight(FontWeight::SEMIBOLD).child(title))
                                .child(div().text_size(px(TEXT_XS)).line_height(px(15.)).text_color(muted()).child(hint)),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.paint.model.editor_mode(mode);
                            cx.notify();
                        }))
                        .into_any_element()
                })
                .collect();
            rows_of(cards, cols, MODE_GAP)
        });

        div()
            .id("paintEditor")
            .flex_none()
            .flex()
            .flex_col()
            .gap_3()
            .py_3()
            .px_4()
            .rounded(px(RADIUS_MD))
            .border_1()
            .border_color(border())
            .bg(surface())
            .child(head)
            .child(palette)
            .children(themes)
            .children(threshold)
            .children(model_section)
            .children(modes_section)
            .into_any_element()
    }

    /// `PaintEditor.tsx ModelEditor`: parts, texture colour zones, material presets & sliders.
    fn paint_model_editor(&self, m: &PaintModelEditor, width: f32, cx: &mut Context<Self>) -> AnyElement {
        let parts_row = (m.parts.len() > 1).then(|| {
            let mut row = div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_1()
                .child(model_row_label(L!("Часть")));
            let whole = m.part.is_none();
            row = row.child(
                pill_button("paintPartAll", whole, false, 36., RADIUS_MD)
                    .child(icon("select_all", 16.).text_color(if whole { primary() } else { muted() }))
                    .child(L!("Вся модель"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.paint.model.editor_part(None);
                        this.paint.picker = None;
                        cx.notify();
                    })),
            );
            for p in &m.parts {
                let active = m.part.as_deref() == Some(p.id.as_str());
                let pid = p.id.clone();
                let pic = self.paint.part_imgs.get(&p.file).cloned();
                let thumb_el: AnyElement = match pic {
                    Some(i) => div()
                        .size(px(30.))
                        .flex_none()
                        .rounded(px(RADIUS_SM - 2.))
                        .overflow_hidden()
                        .child(img(i).size_full().object_fit(ObjectFit::Cover))
                        .into_any_element(),
                    None => icon("deployed_code", 16.).text_color(muted()).into_any_element(),
                };
                row = row.child(
                    pill_button(SharedString::from(format!("paintPart-{}", p.id)), active, p.painted, 36., RADIUS_MD)
                        .pl(px(3.))
                        .max_w(px(180.))
                        .child(thumb_el)
                        .child(div().min_w_0().truncate().child(p.name.clone()))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.paint.model.editor_part(Some(&pid));
                            this.paint.picker = None;
                            cx.notify();
                        })),
                );
            }
            row
        });

        let mut zones_row = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_1()
            .child(model_row_label(L!("Цвета")));
        zones_row = zones_row.child(
            pill_button("paintZoneAll", m.zone.is_none(), false, 30., 999.)
                .child(L!("Все"))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.paint.model.editor_zone(None);
                    this.paint.picker = None;
                    cx.notify();
                })),
        );
        for z in &m.zones {
            let active = m.zone == Some(z.zone);
            let zone: Zone = z.zone;
            zones_row = zones_row.child(
                pill_button(SharedString::from(format!("paintZone-{}", zone.as_str())), active, z.painted, 30., 999.)
                    .child(dot(&z.hex, 12.))
                    .child(z.name.clone())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.paint.model.editor_zone(Some(zone));
                        this.paint.picker = None;
                        cx.notify();
                    })),
            );
        }
        if m.loading {
            zones_row = zones_row.child(icon("progress_activity", 16.).text_color(muted()));
        }

        let matched_preset = MATERIAL_PRESETS.iter().find(|p| p.mats == m.mats).map(|p| p.key);
        let mut presets_row = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_1()
            .child(model_row_label(L!("Материал")));
        for p in &MATERIAL_PRESETS {
            let active = matched_preset == Some(p.key);
            let key = p.key;
            presets_row = presets_row.child(
                pill_button(SharedString::from(format!("paintPreset-{key}")), active, false, 30., 999.)
                    .child(icon(p.icon, 15.).text_color(if active { primary() } else { muted() }))
                    .child(preset_name(key))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.paint.model.editor_preset(key);
                        cx.notify();
                    })),
            );
        }

        let names = mat_names();
        let (slider_cols, _) = columns(width.max(SLIDER_MIN), SLIDER_MIN, SLIDER_GAP);
        let sliders: Vec<AnyElement> = names
            .into_iter()
            .enumerate()
            .map(|(i, (name, _hint))| {
                let v = m.mats[i];
                let shown = v.unwrap_or(50) as f32 / 100.;
                let slider_el = self.slider(MAT_SLIDER_IDS[i], shown, false, cx, move |this, x, _, _| {
                    let step = ((x * 20.).round() * 5.).clamp(0., 100.) as u8;
                    this.paint.model.editor_mat(i, Some(step));
                });
                let clear = v.map(|_| {
                    div()
                        .id(("paintMatClear", i))
                        .size(px(22.))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .text_color(muted())
                        .cursor_pointer()
                        .hover(|s| s.bg(surface_hover()).text_color(text()))
                        .child(icon("close", 14.))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.paint.model.editor_mat(i, None);
                            cx.notify();
                        }))
                });
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap_2()
                    .text_size(px(TEXT_XS))
                    .child(div().w(px(64.)).flex_none().text_color(text()).child(name))
                    .child(div().flex_1().min_w(px(80.)).when(v.is_none(), |d| d.opacity(0.45)).child(slider_el))
                    .child(
                        div()
                            .w(px(72.))
                            .flex_none()
                            .text_right()
                            .text_color(muted())
                            .child(match v {
                                Some(n) => format!("{n}%"),
                                None => L!("как в игре"),
                            }),
                    )
                    .child(div().w(px(22.)).flex_none().children(clear))
                    .into_any_element()
            })
            .collect();

        let no_masks = (!m.masks).then(|| {
            div()
                .flex()
                .items_center()
                .gap_1()
                .text_size(px(TEXT_XS))
                .text_color(muted())
                .child(icon("info", 15.).text_color(primary()))
                .child(L!(
                    "У материала этой части нет масок: в игре изменится только цвет, металл и блеск останутся как были."
                ))
        });

        div()
            .flex()
            .flex_col()
            .gap_2()
            .pt_2()
            .border_t_1()
            .border_color(border())
            .children(parts_row)
            .child(zones_row)
            .child(presets_row)
            .child(rows_of(sliders, slider_cols, 6.))
            .children(no_masks)
            .into_any_element()
    }

    /// `PaintTiles.tsx ItemTile`: wide item picture + name + `Цвет`/`Эффект` chips.
    fn paint_item_tile(
        &mut self,
        key: &str,
        name: &str,
        model: Option<PaintCell>,
        effect: Option<PaintCell>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let on = model.as_ref().is_some_and(|c| c.on) || effect.as_ref().is_some_and(|c| c.on);
        let sel = model.as_ref().is_some_and(|c| c.selected) || effect.as_ref().is_some_and(|c| c.selected);
        let pick_id = model.as_ref().or(effect.as_ref()).map(|c| c.id.clone());
        let fx_ring = effect.as_ref().filter(|c| c.on).map(|c| rgba_hex(&c.color, primary()));
        let tint = model.as_ref().filter(|c| c.on).map(|c| rgba_hex(&c.color, primary()));
        let pic = self.item_icon(name, cx);

        let pic_box = div()
            .id(SharedString::from(format!("paintItemPic-{key}")))
            .relative()
            .w(px(112.))
            .h(px(74.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .overflow_hidden()
            .rounded(px(RADIUS_SM))
            .bg(bg_deep())
            .border_1()
            .border_color(fx_ring.unwrap_or_else(border))
            .when_some(fx_ring, |d, c| d.shadow(vec![shadow_of(alpha(c, 0.45), 0., 0., 18.)]))
            .when_some(pick_id, |d, id| {
                d.cursor_pointer()
                    .hover(|s| s.border_color(border_strong()))
                    .on_click(cx.listener(move |this, _, _, cx| this.paint_select(id.clone(), cx)))
            })
            .child(match pic {
                Some(p) => img(p).size_full().object_fit(ObjectFit::Cover).into_any_element(),
                None => icon("checkroom", 28.).text_color(faint()).into_any_element(),
            })
            .when_some(tint, |d, c| d.child(div().absolute().size_full().bg(alpha(c, 0.35))));

        let mut chips = Vec::new();
        if let Some(c) = model {
            chips.push(self.paint_chip(&c, L!("Цвет"), cx));
        }
        if let Some(c) = effect {
            chips.push(self.paint_chip(&c, L!("Эффект"), cx));
        }
        paint_tile(on, sel, pic_box.into_any_element(), name, chips)
    }

    /// `PaintTiles.tsx AbilityTile`: square ability icon (shaded when icon layer is on) + name + chips.
    fn paint_ability_tile(
        &mut self,
        key: &str,
        name: &str,
        effect: Option<PaintCell>,
        icon_cell: Option<PaintCell>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let on = effect.as_ref().is_some_and(|c| c.on) || icon_cell.as_ref().is_some_and(|c| c.on);
        let sel = effect.as_ref().is_some_and(|c| c.selected) || icon_cell.as_ref().is_some_and(|c| c.selected);
        let pick_id = effect.as_ref().or(icon_cell.as_ref()).map(|c| c.id.clone());
        let fx_ring = effect.as_ref().filter(|c| c.on).map(|c| rgba_hex(&c.color, primary()));
        let raw = self.paint.icons.get(key).cloned();
        let tint = icon_cell.as_ref().filter(|c| c.on).map(|c| (c.color.as_str(), c.mode));
        let shown = self.paint_shaded(&format!("ability:{key}"), raw, tint, cx);

        let pic_box = div()
            .id(SharedString::from(format!("paintAbilPic-{key}")))
            .w(px(72.))
            .h(px(72.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .overflow_hidden()
            .rounded(px(RADIUS_SM))
            .bg(bg_deep())
            .border_1()
            .border_color(fx_ring.unwrap_or_else(border))
            .when_some(fx_ring, |d, c| d.shadow(vec![shadow_of(alpha(c, 0.45), 0., 0., 18.)]))
            .when_some(pick_id, |d, id| {
                d.cursor_pointer()
                    .hover(|s| s.border_color(border_strong()))
                    .on_click(cx.listener(move |this, _, _, cx| this.paint_select(id.clone(), cx)))
            })
            .child(match shown {
                Some(p) => img(p).size_full().object_fit(ObjectFit::Cover).into_any_element(),
                None => icon("bolt", 28.).text_color(faint()).into_any_element(),
            });

        let mut chips = Vec::new();
        if let Some(c) = effect {
            chips.push(self.paint_chip(&c, L!("Эффект"), cx));
        }
        if let Some(c) = icon_cell {
            chips.push(self.paint_chip(&c, L!("Иконка"), cx));
        }
        paint_tile(on, sel, pic_box.into_any_element(), name, chips)
    }

    /// `PaintTiles.tsx Chip`: layer toggle pill with a mini colour swatch beside it.
    fn paint_chip(&self, cell: &PaintCell, label: String, cx: &mut Context<Self>) -> AnyElement {
        let c = rgba_hex(&cell.color, primary());
        let id = cell.id.clone();
        let swatch = self.paint_swatch(
            SharedString::from(format!("paintChipSw-{}", cell.id)),
            PickerTarget::Layer(cell.id.clone()),
            &cell.color,
            16.,
            false,
            cx,
        );
        div()
            .flex()
            .items_center()
            .gap_1()
            .pl_2()
            .pr_1()
            .py(px(2.))
            .rounded_full()
            .border_1()
            .border_color(if cell.selected {
                primary()
            } else if cell.on {
                mix(c, 0.7, border())
            } else {
                border()
            })
            .bg(if cell.on { mix(c, 0.14, bg_deep()) } else { bg_deep() })
            .when(cell.selected, |d| d.shadow(vec![shadow_of(alpha(primary(), 0.35), 0., 0., 6.)]))
            .child(
                div()
                    .id(SharedString::from(format!("paintChip-{}", cell.id)))
                    .text_size(px(TEXT_XS))
                    .text_color(if cell.on { text() } else { faint() })
                    .cursor_pointer()
                    .hover(|s| s.text_color(text()))
                    .child(label)
                    .on_click(cx.listener(move |this, _, _, cx| this.paint_toggle(id.clone(), cx))),
            )
            .child(div().when(!cell.on, |d| d.opacity(0.45)).child(swatch))
            .into_any_element()
    }

    /// A round colour well that opens the HSV colour picker popover (`item_gems_pane.rs gem_picker`).
    fn paint_swatch(
        &self,
        id: impl Into<gpui::ElementId>,
        target: PickerTarget,
        hex: &str,
        size: f32,
        keep: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let c = rgba_hex(hex, primary());
        let open = self.paint.picker.as_ref() == Some(&target);
        let hex_owned = hex.to_string();
        let popover = open.then(|| self.paint_color_picker(cx));
        let well = div()
            .id(id)
            .size(px(size))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(if keep { bg_deep() } else { c })
            .border_1()
            .border_color(if open { primary() } else if keep { border_strong() } else { mix(c, 0.6, border()) })
            .cursor_pointer()
            .when(keep, |d| d.child(icon("format_color_reset", (size * 0.5).max(12.)).text_color(muted())))
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.paint_open_picker(target.clone(), &hex_owned, cx);
            }));
        div()
            .relative()
            .flex_none()
            .child(well)
            .children(popover.map(|p| div().absolute().left_0().top(gpui::relative(1.)).child(p)))
            .into_any_element()
    }

    /// HSV square + hue strip + hex field popover (`item_gems_pane.rs gem_picker`).
    fn paint_color_picker(&self, cx: &mut Context<Self>) -> AnyElement {
        let [h, s, v] = self.paint.picker_hsv;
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
            .bg(rgb_rgba(rgb_of([h, 1., 1.])))
            .cursor_pointer()
            .child(fade(90., hsla(0., 0., 1., 1.), clear_white))
            .child(fade(0., hsla(0., 0., 0., 1.), clear_black))
            .child(thumb(s, 1. - v, rgb_rgba(rgb_of([h, s, v]))).border_2().border_color(white()))
            .child(self.pad("paintSquare", cx, |this, [x, y], _, cx| {
                this.paint_picker_moved(|c| (c[1], c[2]) = (x, 1. - y), cx)
            }));
        let hues = (0..6).map(|i| {
            let at = |n: u32| gpui::linear_color_stop(rgb_rgba(rgb_of([(n * 60) as f32, 1., 1.])), (n - i) as f32);
            div().flex_1().h_full().bg(gpui::linear_gradient(90., at(i), at(i + 1)))
        });
        let line = div()
            .relative()
            .h(px(12.))
            .flex()
            .cursor_pointer()
            .children(hues)
            .child(thumb(h / 360., 0.5, rgb_rgba(rgb_of([h, 1., 1.]))).border_2().border_color(white()))
            .child(self.pad("paintHue", cx, |this, [x, _], _, cx| {
                this.paint_picker_moved(|c| c[0] = (x * 360.).min(359.9), cx)
            }));
        let valid = from_hex(self.paint_input.read(cx).text()).is_some();
        let digits = div()
            .h(px(32.))
            .px_3()
            .flex()
            .items_center()
            .rounded(px(RADIUS_XS))
            .border_1()
            .border_color(if valid { border() } else { danger() })
            .bg(surface())
            .child(div().flex_1().min_w_0().child(self.paint_input.clone()));
        let panel = div()
            .id("paintPicker")
            .occlude()
            .mt_1()
            .p_2()
            .flex()
            .flex_col()
            .gap_2()
            .rounded(px(RADIUS_SM))
            .border_1()
            .border_color(border())
            .bg(surface_solid())
            .shadow(vec![shadow_of(shadow_ink(0.45), 0., 8., 24.)])
            .on_click(|_, _, cx| cx.stop_propagation())
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.paint.picker = None;
                cx.notify();
            }))
            .child(square)
            .child(line)
            .child(digits);
        deferred(anchored().snap_to_window_with_margin(px(8.)).child(panel)).with_priority(2).into_any_element()
    }
}

fn section_head(ic: &str, title: String) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .gap_2()
        .text_size(px(TEXT_SM))
        .font_weight(FontWeight::BOLD)
        .text_color(muted())
        .child(icon(ic, 16.))
        .child(title)
}

fn model_row_label(text: String) -> gpui::Div {
    div()
        .min_w(px(72.))
        .text_size(px(TEXT_XS))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(muted())
        .child(text)
}

fn dot(hex: &str, size: f32) -> gpui::Div {
    let c = rgba_hex(hex, muted());
    div()
        .size(px(size))
        .flex_none()
        .rounded_full()
        .bg(c)
        .border_1()
        .border_color(mix(c, 0.5, border()))
}

fn pill_button(id: impl Into<gpui::ElementId>, active: bool, painted: bool, h: f32, r: f32) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .relative()
        .h(px(h))
        .px(px(10.))
        .flex()
        .items_center()
        .gap(px(6.))
        .rounded(px(r))
        .border_1()
        .border_color(if active { primary() } else { border() })
        .bg(if active { mix(primary(), 0.14, bg_deep()) } else { bg_deep() })
        .text_size(px(TEXT_XS))
        .text_color(text())
        .cursor_pointer()
        .hover(move |s| s.border_color(if active { primary() } else { border_strong() }))
        .when(painted, |d| {
            d.child(div().absolute().left(px(6.)).right(px(6.)).bottom_0().h(px(2.)).rounded_full().bg(primary()))
        })
}

fn paint_tile(on: bool, sel: bool, pic: AnyElement, name: &str, chips: Vec<AnyElement>) -> AnyElement {
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .items_center()
        .gap_2()
        .p_3()
        .rounded(px(RADIUS_MD))
        .bg(surface())
        .border_1()
        .border_color(if sel { primary() } else if on { border() } else { alpha(border(), 0.) })
        .when(sel, |d| d.shadow(vec![shadow_of(alpha(primary(), 0.25), 0., 0., 12.)]))
        .child(pic)
        .child(div().w_full().text_center().truncate().text_size(px(TEXT_SM)).font_weight(FontWeight::SEMIBOLD).child(name.to_string()))
        .child(div().flex().flex_wrap().justify_center().gap_1().children(chips))
        .into_any_element()
}
