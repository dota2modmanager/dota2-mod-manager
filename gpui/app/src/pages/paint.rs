//! The hero recolour window (renderer/catalog/paint/PaintModal.tsx, PaintEditor.tsx, PaintTiles.tsx,
//! PaintCanvas.tsx, renderer/views/hero-paint.ts): on the left the hero in 3D with his own layers
//! under him, on the right either the editor and tiles or the texture drawing canvas, and the
//! ValveResourceFormat note when needed. Reached from a hero's window in Items, and back.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use futures::StreamExt;
use futures::channel::mpsc::{UnboundedSender, unbounded};
use gpui::{
    AnyElement, Context, CursorStyle, DispatchPhase, FontWeight, HitboxBehavior, Image, ImageFormat, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ObjectFit, RenderImage, SharedString, Window, anchored, canvas,
    deferred, div, hsla, img, prelude::*, px,
};
use serde_json::{Value, json};

use super::pref3d::Place;
use super::item_slot::{columns, rows_of};
use super::items::{close_button, ward_foot};
use super::pad::thumb;
use super::widgets::{Btn, Size, btn, hung};
use crate::feel::Lit;
use crate::chrome::ToastKind;
use crate::hero_paint::{
    GRAD_LIGHT_DEFAULT, MATERIAL_PRESETS, Mats, PaintCell, PaintEditorModel, PaintGem, PaintModel, PaintModelEditor,
    PaintMode, PaintPartPicture, READY_COLORS, SET_THEMES, TRIO_DARK, TRIO_LIGHT, Zone, parse_installed, parse_layers,
    parse_part_picture, part_name, rgba_hex, shade_png, split_key,
};
use crate::icons::icon;
use crate::item_gems::{Rgb, from_hex, hsv, rgb_of, to_hex};
use crate::paint_canvas::{DrawTool, LayerSnapshot, PaintCanvas, StrokeOpts, decode_data_uri, encode_png, png_data_uri};
use crate::previews::from_data_uri;
use crate::theme::*;
use crate::{L, Shell};

const TILE_MIN: f32 = 184.;
const TILE_GAP: f32 = 12.;
const MODE_MIN: f32 = 146.;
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
    Draw,
}

/// One queued background PNG encode + `paint:art:save` call.
struct SaveJob {
    epoch: u64,
    seq: u64,
    hero: String,
    part_key: String,
    snapshot: Option<LayerSnapshot>,
}

/// Active texture-drawing screen state (`PaintCanvas.tsx`).
struct PaintDraw {
    layer: String,
    part: String,
    tool: DrawTool,
    color: String,
    size: u32,
    opacity: u8,
    zoom: f32,
    canvas: Option<PaintCanvas>,
    image: Option<Arc<RenderImage>>,
    load_seq: u64,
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
    /// Bumped after each completed `paint:art:save` so the 3D hero stage can reload textures.
    pub art_version: u64,
    /// Decoded ability icons from `paint:icons`, by ability key.
    icons: HashMap<String, Arc<Image>>,
    /// Decoded small textures of model parts from `paint:parts`, by compiled texture path.
    part_imgs: HashMap<String, Arc<Image>>,
    /// Part texture paths already requested from `paint:parts`.
    asked_parts: HashSet<String>,
    /// Shaded copies of portraits and ability icons, by `"{src}|{hex}|{mode}"`. `None` while shading.
    shaded: HashMap<String, Option<Arc<Image>>>,
    /// Saved drawings as data URIs from `paint:art` and completed saves, by part key.
    art_uris: HashMap<String, String>,
    /// Unsaved / in-flight drawing layers by part key, keeping strokes across part switches.
    art_pending: HashMap<String, (u64, Option<LayerSnapshot>)>,
    /// Base texture PNG bytes from `paint:art:base`, by texture file (`None` while reading).
    bases: HashMap<String, Option<Vec<u8>>>,
    /// Open drawing canvas screen (`None`: normal colour editor and tiles).
    drawing: Option<PaintDraw>,
    /// Replaced drawing `RenderImage`s returned to GPUI's atlas on the next frame (`window.drop_image`).
    stale_draw: Vec<Arc<RenderImage>>,
    /// Sequential background saver channel (one PNG encode + `paint:art:save` at a time).
    save_tx: Option<UnboundedSender<SaveJob>>,
    save_seq: u64,
    pub picker: Option<PickerTarget>,
    picker_hsv: [f32; 3],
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
            art_version: 0,
            icons: HashMap::new(),
            part_imgs: HashMap::new(),
            asked_parts: HashSet::new(),
            shaded: HashMap::new(),
            art_uris: HashMap::new(),
            art_pending: HashMap::new(),
            bases: HashMap::new(),
            drawing: None,
            stale_draw: Vec::new(),
            save_tx: None,
            save_seq: 0,
            picker: None,
            picker_hsv: [0., 0., 1.],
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

    fn retire_draw_image(&mut self) {
        if let Some(old) = self.drawing.as_mut().and_then(|d| d.image.take()) {
            self.stale_draw.push(old);
        }
    }

    fn clear_drawing(&mut self) {
        self.retire_draw_image();
        self.drawing = None;
        if self.picker == Some(PickerTarget::Draw) {
            self.picker = None;
        }
    }

    fn is_stroke_active(&self) -> bool {
        self.drawing.as_ref().and_then(|d| d.canvas.as_ref()).is_some_and(PaintCanvas::is_drawing)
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
        if let Some(note) = self.off("recolor") {
            self.toast(note, ToastKind::Info, cx);
            return;
        }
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
        self.paint.art_uris.clear();
        self.paint.art_pending.clear();
        self.paint.bases.clear();
        self.paint.clear_drawing();
        self.paint.picker = None;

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
        self.paint.clear_drawing();
        self.paint.picker = None;
        if self.items_hero.as_deref() != Some(hero.as_str()) {
            self.open_hero(hero, cx);
        } else {
            cx.notify();
        }
    }

    /// Ctrl+Z undo while the texture drawing canvas is open (`PaintCanvas.tsx`).
    pub fn paint_follow_window(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        cx.observe_keystrokes(|this, e, _, cx| {
            let mods = &e.keystroke.modifiers;
            if this.paint.is_open()
                && this.paint.drawing.is_some()
                && e.action.is_none()
                && (mods.control || mods.platform)
                && !mods.alt
                && (e.keystroke.key.eq_ignore_ascii_case("z") || e.keystroke.key == "я")
            {
                this.paint_draw_undo(cx);
            }
        })
        .detach();
    }

    /// Close button or backdrop click: dismiss the modal overlay whole (`closeOverlay`).
    pub fn close_paint(&mut self, cx: &mut Context<Self>) {
        self.paint.picker = None;
        self.paint.hero = None;
        self.paint.clear_drawing();
        self.items_hero = None;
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
                this.paint.art_uris = obj
                    .iter()
                    .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string())))
                    .collect();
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
                    this.paint.model.art_changed = false;
                    this.load_library(cx);
                    let left = v["record"]["generated"]["left"].as_u64().unwrap_or(0);
                    if left > 0 {
                        this.toast(
                            L!(
                                "{0}: частицы перекрашены, но текстур осталось как в игре: {1}. Почему, написано в журнале.",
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
            Some(PickerTarget::Draw) => {
                if let Some(d) = &mut self.paint.drawing {
                    d.color = hex.to_ascii_lowercase();
                }
            }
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
        for old in std::mem::take(&mut self.paint.stale_draw) {
            let _ = window.drop_image(old);
        }
        let hero = self.paint.hero.clone()?;
        if let Some(note) = self.off("recolor") {
            let head = div()
                .flex()
                .items_center()
                .justify_between()
                .child(div().font_family(HEAD).text_size(px(TEXT_LG)).font_weight(FontWeight::BOLD).child(L!("Перекраска героя")))
                .child(close_button("paintClose").on_click(cx.listener(|this, _, _, cx| this.close_paint(cx))));
            let box_el = div()
                .w(px(460.))
                .p(px(22.))
                .rounded(px(RADIUS_MD))
                .bg(surface_solid())
                .border_1()
                .border_color(border_strong())
                .flex()
                .flex_col()
                .gap(px(14.))
                .child(head)
                .child(crate::switches::off_inline(note));
            return Some(
                crate::toast_tray::covering()
                    .id("paintOverlay")
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(gpui::rgba(0x030306db))
                    .occlude()
                    .on_click(cx.listener(|this, _, _, cx| this.close_paint(cx)))
                    .child(box_el.on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation()))
                    .into_any_element(),
            );
        }
        Some(self.paint_window(&hero, window, cx))
    }

    fn paint_window(&mut self, hero: &str, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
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
        let right = self.paint_right_column(right_w, vh, on_count, total, cx);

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

        crate::toast_tray::covering()
            .id("paint-overlay")
            .absolute()
            .size_full()
            .occlude()
            .bg(gpui::rgba(0x030306b2))
            .on_click(cx.listener(|this, _, _, cx| this.close_paint(cx)))
            .child(
                div()
                    .id("paintModal")
                    .absolute()
                    .left(px((vw - w) / 2.))
                    .top(px((vh - h) / 2.))
                    .w(px(w))
                    .h(px(h))
                    .flex()
                    .flex_col()
                    .gap_3()
                    .pt_4()
                    .px_5()
                    .rounded(px(RADIUS_LG))
                    .bg(surface_solid())
                    .border_1()
                    .border_color(win_edge())
                    .shadow(win_light())
                    .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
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
        let stage_view = self.gate3d(Place::Paint, hero, fallback, window, cx, |this, fallback, window, cx| {
            this.hero3d_stage(hero, fallback, window, cx)
        });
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
                    .lit(gpui::rgba(0), Some(border_strong()))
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

    /// Right column: either the texture drawing screen, or editor + tiles + VRF note.
    fn paint_right_column(&mut self, width: f32, vh: f32, on_count: usize, total: usize, cx: &mut Context<Self>) -> AnyElement {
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
        if self.paint.drawing.is_some() {
            return self.paint_draw_panel(width, vh, cx);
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
            L!("Цвет, режим и материал для всех включённых. Нажми на часть героя, чтобы покрасить её отдельно.")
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
                        .lit(surface_hover(), Some(border_strong()))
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

        let draw_open = m.model.as_ref().is_some_and(|me| !me.parts.is_empty()).then(|| {
            div().flex().child(
                btn("paintDrawOpen", Btn::Plain, Size::Sm, Some("brush"), L!("Рисовать на текстуре"))
                    .on_click(cx.listener(|this, _, _, cx| this.paint_open_draw(cx))),
            )
        });

        let model_section = m.model.as_ref().map(|me| self.paint_model_editor(me, width - 32., cx));
        let all_material = m
            .all_mats
            .as_ref()
            .map(|mats| self.paint_materials(mats, width - 32., cx).pt_2().border_t_1().border_color(border()));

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
                        .lit(gpui::rgba(0), Some(if active { primary() } else { border_strong() }))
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
            .children(draw_open)
            .children(model_section)
            .children(all_material)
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
            .child(self.paint_materials(&m.mats, width, cx))
            .children(no_masks)
            .into_any_element()
    }

    /// The material presets and sliders: of the part picked, or of every model that is on.
    fn paint_materials(&self, mats: &Mats, width: f32, cx: &mut Context<Self>) -> gpui::Div {
        let matched_preset = MATERIAL_PRESETS.iter().find(|p| p.mats == *mats).map(|p| p.key);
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
                let v = mats[i];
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
                        .hover(|s| s.text_color(text())).lit(surface_hover(), None)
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

        div().flex().flex_col().gap_2().child(presets_row).child(rows_of(sliders, slider_cols, 6.))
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
                    .lit(gpui::rgba(0), Some(border_strong()))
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
                    .lit(gpui::rgba(0), Some(border_strong()))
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
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.paint.picker = None;
                cx.notify();
            }))
            .child(square)
            .child(line)
            .child(digits);
        deferred(anchored().snap_to_window_with_margin(px(8.)).child(hung(panel, |this, _| this.paint.picker = None, cx))).with_priority(2).into_any_element()
    }

    /// Open the texture drawing screen for the selected model layer (`hero-paint.ts draw`).
    fn paint_open_draw(&mut self, cx: &mut Context<Self>) {
        let Some(sel) = self.paint.model.selected.as_deref() else { return };
        let k = split_key(sel);
        let Some(layer) = self.paint.model.layers.iter().find(|l| l.id == k.layer) else { return };
        if layer.parts.is_empty() {
            return;
        }
        // the part of that name is the model itself; the first by name may be an effect's shell
        let part = k.part.unwrap_or_else(|| {
            layer
                .parts
                .iter()
                .find(|p| p.id.ends_with("_body") || p.id.ends_with("_body_color"))
                .unwrap_or(&layer.parts[0])
                .id
                .clone()
        });
        let color = self.paint_draw_colors().into_iter().next().unwrap_or_else(|| "#c40f2c".to_string());
        self.paint.clear_drawing();
        self.paint.picker = None;
        self.paint.drawing = Some(PaintDraw {
            layer: k.layer,
            part,
            tool: DrawTool::Brush,
            color,
            size: 8,
            opacity: 100,
            zoom: 1.0,
            canvas: None,
            image: None,
            load_seq: 1,
        });
        self.paint_load_draw_canvas(cx);
        cx.notify();
    }

    /// Switch the part being drawn on inside the drawing screen.
    fn paint_draw_part(&mut self, part: String, cx: &mut Context<Self>) {
        if self.paint.drawing.as_ref().is_none_or(|d| d.part == part) {
            return;
        }
        self.paint.retire_draw_image();
        if let Some(d) = &mut self.paint.drawing {
            d.part = part;
            d.canvas = None;
            d.load_seq = d.load_seq.wrapping_add(1);
        }
        if self.paint.picker == Some(PickerTarget::Draw) {
            self.paint.picker = None;
        }
        self.paint_load_draw_canvas(cx);
        cx.notify();
    }

    /// Leave the drawing screen back to the editor and tiles ("Готово").
    fn paint_draw_done(&mut self, cx: &mut Context<Self>) {
        self.paint.clear_drawing();
        cx.notify();
    }

    /// Colours offered beside the brush picker (`hero-paint.ts drawModel`).
    fn paint_draw_colors(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let candidates = [
            Some(self.paint.model.all.as_str()),
            self.paint.model.all_to.as_deref(),
            self.paint.model.all_dark.as_deref(),
            Some("#c40f2c"),
            Some("#e8e4e0"),
            Some("#17171d"),
        ];
        for hex in candidates.into_iter().flatten() {
            let lower = hex.to_ascii_lowercase();
            if !lower.is_empty() && !out.contains(&lower) {
                out.push(lower);
            }
        }
        out
    }

    /// Texture file path for the currently active drawing part.
    fn paint_draw_file(&self) -> Option<String> {
        let d = self.paint.drawing.as_ref()?;
        self.paint
            .model
            .layers
            .iter()
            .find(|l| l.id == d.layer)
            .and_then(|l| l.parts.iter().find(|p| p.id == d.part))
            .map(|p| p.file.clone())
    }

    /// Ensure the active part's base texture is fetched once, then decode into `PaintCanvas` off the UI thread.
    fn paint_load_draw_canvas(&mut self, cx: &mut Context<Self>) {
        let Some(file) = self.paint_draw_file() else { return };
        match self.paint.bases.get(&file) {
            Some(Some(_)) => self.paint_build_draw_canvas(cx),
            Some(None) => {}
            None => {
                self.paint.bases.insert(file.clone(), None);
                let epoch = self.paint.epoch;
                let backend = self.backend.clone();
                let req_file = file.clone();
                cx.spawn(async move |this, cx| {
                    let res = cx
                        .background_executor()
                        .spawn(async move {
                            let v = backend.call("paint:art:base", vec![json!(req_file)])?;
                            let uri = v["picture"]
                                .as_str()
                                .filter(|s| !s.is_empty())
                                .ok_or_else(|| L!("Не удалось прочитать текстуру"))?;
                            decode_data_uri(uri).ok_or_else(|| L!("Не удалось прочитать текстуру"))
                        })
                        .await;
                    let _ = this.update(cx, |this, cx| {
                        if this.paint.epoch != epoch {
                            return;
                        }
                        match res {
                            Err(e) => {
                                this.paint.bases.remove(&file);
                                if this.paint_draw_file().as_deref() == Some(file.as_str()) {
                                    this.paint.clear_drawing();
                                }
                                let msg = if e.is_empty() { L!("Не удалось прочитать текстуру") } else { e };
                                this.toast(msg, ToastKind::Error, cx);
                                cx.notify();
                            }
                            Ok(bytes) => {
                                this.paint.bases.insert(file.clone(), Some(bytes));
                                if this.paint_draw_file().as_deref() == Some(file.as_str()) {
                                    this.paint_build_draw_canvas(cx);
                                }
                                cx.notify();
                            }
                        }
                    });
                })
                .detach();
            }
        }
    }

    /// Decode base texture + existing art into a `PaintCanvas` and initial `RenderImage` on a background thread.
    fn paint_build_draw_canvas(&mut self, cx: &mut Context<Self>) {
        let Some(file) = self.paint_draw_file() else { return };
        let Some(Some(base_bytes)) = self.paint.bases.get(&file).cloned() else { return };
        let Some(d) = self.paint.drawing.as_ref() else { return };
        let epoch = self.paint.epoch;
        let load_seq = d.load_seq;
        let part_key = format!("{}@{}", d.layer, d.part);
        let pending = self.paint.art_pending.get(&part_key).map(|(_, snap)| snap.clone());
        let saved_uri = if pending.is_none() { self.paint.art_uris.get(&part_key).cloned() } else { None };

        cx.spawn(async move |this, cx| {
            let built = cx
                .background_executor()
                .spawn(async move {
                    let canvas = match pending {
                        Some(Some(LayerSnapshot { width: pw, height: ph, rgba })) => {
                            let base_img = image::load_from_memory(&base_bytes)
                                .map_err(|e| e.to_string())?
                                .to_rgba8();
                            let (bw, bh) = base_img.dimensions();
                            if bw == 0 || bh == 0 {
                                return Err("empty texture".to_string());
                            }
                            if pw == bw && ph == bh {
                                PaintCanvas::new(bw, bh, base_img.into_raw(), Some(rgba))
                            } else {
                                let mut c = PaintCanvas::new(bw, bh, base_img.into_raw(), None);
                                if let Some(im) = image::RgbaImage::from_raw(pw, ph, rgba) {
                                    c.place_image(&im);
                                }
                                c
                            }
                        }
                        Some(None) => PaintCanvas::from_image_bytes(&base_bytes, None)?,
                        None => {
                            let art_bytes = saved_uri.as_deref().and_then(decode_data_uri);
                            PaintCanvas::from_image_bytes(&base_bytes, art_bytes.as_deref())?
                        }
                    };
                    let img = canvas_render_image(&canvas).ok_or_else(|| L!("Не удалось прочитать текстуру"))?;
                    Ok::<(PaintCanvas, Arc<RenderImage>), String>((canvas, img))
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.paint.epoch != epoch {
                    return;
                }
                let matches = this.paint.drawing.as_ref().is_some_and(|d| d.load_seq == load_seq);
                if !matches {
                    if let Ok((_, img)) = built {
                        this.paint.stale_draw.push(img);
                    }
                    return;
                }
                match built {
                    Err(e) => {
                        this.paint.clear_drawing();
                        let msg = if e.is_empty() { L!("Не удалось прочитать текстуру") } else { e };
                        this.toast(msg, ToastKind::Error, cx);
                    }
                    Ok((canvas, img)) => {
                        this.paint.retire_draw_image();
                        if let Some(d) = &mut this.paint.drawing {
                            d.canvas = Some(canvas);
                            d.image = Some(img);
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn paint_refresh_draw_image(&mut self) {
        let next = self.paint.drawing.as_ref().and_then(|d| d.canvas.as_ref()).and_then(canvas_render_image);
        if let Some(img) = next {
            self.paint.retire_draw_image();
            if let Some(d) = &mut self.paint.drawing {
                d.image = Some(img);
            }
        }
    }

    fn paint_draw_down(&mut self, x: f32, y: f32, shift: bool, alt: bool, cx: &mut Context<Self>) {
        if self.paint.picker.is_some() {
            self.paint.picker = None;
        }
        let Some(d) = &mut self.paint.drawing else { return };
        let Some(c) = &mut d.canvas else { return };
        if d.tool == DrawTool::Pipette || alt {
            let rgb = c.pick(x, y);
            d.color = to_hex(rgb).to_ascii_lowercase();
            if d.tool == DrawTool::Pipette {
                d.tool = DrawTool::Brush;
            }
            cx.notify();
            return;
        }
        let color = from_hex(&d.color).unwrap_or([196, 15, 44]);
        let opts = StrokeOpts { tool: d.tool, color, size: d.size as f32, opacity: d.opacity as f32 / 100. };
        c.begin_stroke(x, y, shift, opts);
        self.paint_refresh_draw_image();
        cx.notify();
    }

    fn paint_draw_move(&mut self, x: f32, y: f32, cx: &mut Context<Self>) {
        let changed = self
            .paint
            .drawing
            .as_mut()
            .and_then(|d| d.canvas.as_mut())
            .is_some_and(|c| c.extend_stroke(x, y));
        if changed {
            self.paint_refresh_draw_image();
            cx.notify();
        }
    }

    fn paint_draw_up(&mut self, cx: &mut Context<Self>) {
        let ended = self
            .paint
            .drawing
            .as_mut()
            .and_then(|d| d.canvas.as_mut())
            .is_some_and(PaintCanvas::end_stroke);
        if ended {
            self.paint_enqueue_save(cx);
            cx.notify();
        }
    }

    fn paint_draw_undo(&mut self, cx: &mut Context<Self>) {
        let undone = self
            .paint
            .drawing
            .as_mut()
            .and_then(|d| d.canvas.as_mut())
            .is_some_and(PaintCanvas::undo);
        if undone {
            self.paint_refresh_draw_image();
            self.paint_enqueue_save(cx);
            cx.notify();
        }
    }

    fn paint_draw_clear(&mut self, cx: &mut Context<Self>) {
        let Some(c) = self.paint.drawing.as_mut().and_then(|d| d.canvas.as_mut()) else { return };
        c.clear();
        self.paint_refresh_draw_image();
        self.paint_enqueue_save(cx);
        cx.notify();
    }

    fn paint_draw_own_image(&mut self, cx: &mut Context<Self>) {
        let Some(load_seq) = self.paint.drawing.as_ref().filter(|d| d.canvas.is_some()).map(|d| d.load_seq) else {
            return;
        };
        let epoch = self.paint.epoch;
        cx.spawn(async move |this, cx| {
            let picked = cx
                .background_executor()
                .spawn(async move {
                    let path = rfd::FileDialog::new()
                        .set_title(L!("Своя картинка"))
                        .add_filter("PNG, JPG, WebP", &["png", "jpg", "jpeg", "webp"])
                        .pick_file()?;
                    let bytes = std::fs::read(&path).ok()?;
                    image::load_from_memory(&bytes).ok().map(|im| im.to_rgba8())
                })
                .await;
            let Some(img) = picked else { return };
            let _ = this.update(cx, |this, cx| {
                if this.paint.epoch != epoch {
                    return;
                }
                let Some(d) = this.paint.drawing.as_mut().filter(|d| d.load_seq == load_seq) else { return };
                let Some(c) = d.canvas.as_mut() else { return };
                c.place_image(&img);
                this.paint_refresh_draw_image();
                this.paint_enqueue_save(cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Queue PNG encoding and `paint:art:save` off the UI thread, strictly one save at a time in order.
    fn paint_enqueue_save(&mut self, cx: &mut Context<Self>) {
        let Some(hero) = self.paint.hero.clone() else { return };
        let Some(d) = self.paint.drawing.as_ref() else { return };
        let Some(c) = d.canvas.as_ref() else { return };
        let part_key = format!("{}@{}", d.layer, d.part);
        let snapshot = c.snapshot_for_save();

        self.paint.model.art_changed = true;
        self.paint.save_seq = self.paint.save_seq.wrapping_add(1);
        let seq = self.paint.save_seq;
        self.paint.art_pending.insert(part_key.clone(), (seq, snapshot.clone()));

        self.paint_ensure_saver(cx);
        if let Some(tx) = &self.paint.save_tx {
            let _ = tx.unbounded_send(SaveJob { epoch: self.paint.epoch, seq, hero, part_key, snapshot });
        }
    }

    fn paint_ensure_saver(&mut self, cx: &mut Context<Self>) {
        if self.paint.save_tx.is_some() {
            return;
        }
        let (tx, mut rx) = unbounded::<SaveJob>();
        self.paint.save_tx = Some(tx);
        let backend = self.backend.clone();
        cx.spawn(async move |this, cx| {
            while let Some(job) = rx.next().await {
                let backend = backend.clone();
                let hero = job.hero.clone();
                let part_key = job.part_key.clone();
                let snapshot = job.snapshot;
                let res = cx
                    .background_executor()
                    .spawn(async move {
                        let uri = match snapshot {
                            Some(LayerSnapshot { width: w, height: h, rgba }) => {
                                let png =
                                    encode_png(w, h, &rgba).ok_or_else(|| L!("Не удалось сохранить рисунок"))?;
                                Some(png_data_uri(&png))
                            }
                            None => None,
                        };
                        let arg = match &uri {
                            Some(u) => json!(u),
                            None => Value::Null,
                        };
                        backend.call("paint:art:save", vec![json!(hero), json!(part_key), arg])?;
                        Ok::<Option<String>, String>(uri)
                    })
                    .await;
                let _ = this.update(cx, |this, cx| {
                    if this.paint.epoch != job.epoch {
                        return;
                    }
                    if this.paint.art_pending.get(&job.part_key).is_some_and(|(s, _)| *s == job.seq) {
                        this.paint.art_pending.remove(&job.part_key);
                    }
                    match res {
                        Err(e) => {
                            let msg = if e.is_empty() { L!("Не удалось сохранить рисунок") } else { e };
                            this.toast(msg, ToastKind::Error, cx);
                        }
                        Ok(uri) => {
                            match uri {
                                Some(u) => {
                                    this.paint.art_uris.insert(job.part_key.clone(), u);
                                    if !this.paint.model.art_keys.contains(&job.part_key) {
                                        this.paint.model.art_keys.push(job.part_key.clone());
                                    }
                                }
                                None => {
                                    this.paint.art_uris.remove(&job.part_key);
                                    this.paint.model.art_keys.retain(|k| k != &job.part_key);
                                }
                            }
                            this.paint.art_version = this.paint.art_version.wrapping_add(1);
                            // Re-read the part's small thumbnail and colour zones (hero-paint.ts saveArt).
                            let k = split_key(&job.part_key);
                            let file = this
                                .paint
                                .model
                                .layers
                                .iter()
                                .find(|l| l.id == k.layer)
                                .and_then(|l| l.parts.iter().find(|p| Some(p.id.as_str()) == k.part.as_deref()))
                                .map(|p| p.file.clone());
                            if let Some(f) = file {
                                this.paint.asked_parts.remove(&f);
                                this.paint_load_parts(&k.layer, cx);
                            }
                        }
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    /// `PaintCanvas.tsx`: texture drawing screen in place of the editor and tiles.
    fn paint_draw_panel(&self, width: f32, vh: f32, cx: &mut Context<Self>) -> AnyElement {
        let Some(d) = self.paint.drawing.as_ref() else {
            return div().into_any_element();
        };
        let parts: Vec<(String, String)> = self
            .paint
            .model
            .layers
            .iter()
            .find(|l| l.id == d.layer)
            .map(|l| l.parts.iter().map(|p| (p.id.clone(), part_name(&p.id))).collect())
            .unwrap_or_default();
        let active_part = d.part.clone();
        let tool = d.tool;
        let color = d.color.clone();
        let size = d.size;
        let opacity = d.opacity;
        let zoom = d.zoom;
        let steps = d.canvas.as_ref().map_or(0, PaintCanvas::undo_steps);
        let ready = d.canvas.is_some();
        let colors = self.paint_draw_colors();

        let head = div()
            .flex()
            .items_center()
            .gap_3()
            .child(
                btn("paintDrawDone", Btn::Plain, Size::Sm, Some("arrow_back"), L!("Готово"))
                    .on_click(cx.listener(|this, _, _, cx| this.paint_draw_done(cx))),
            )
            .child(div().text_size(px(TEXT_SM)).font_weight(FontWeight::SEMIBOLD).child(L!("Рисунок на текстуре")));

        let parts_row = (parts.len() > 1).then(|| {
            let mut row = div().flex().flex_wrap().items_center().gap_1();
            for (pid, pname) in parts {
                let active = pid == active_part;
                let id_for_click = pid.clone();
                row = row.child(
                    pill_button(SharedString::from(format!("paintDrawPart-{pid}")), active, false, 30., 999.)
                        .child(pname)
                        .on_click(cx.listener(move |this, _, _, cx| this.paint_draw_part(id_for_click.clone(), cx))),
                );
            }
            row
        });

        let tools_meta = [
            (DrawTool::Brush, "brush", L!("Кисть"), "paintToolBrush"),
            (DrawTool::Eraser, "ink_eraser", L!("Ластик"), "paintToolEraser"),
            (DrawTool::Pipette, "colorize", L!("Пипетка"), "paintToolPipette"),
        ];
        let mut tools_row = div().flex().flex_wrap().items_center().gap_2();
        for (t, ic, name, id) in tools_meta {
            let active = tool == t;
            tools_row = tools_row.child(
                pill_button(id, active, false, 30., 999.)
                    .child(icon(ic, 15.).text_color(if active { primary() } else { muted() }))
                    .child(name)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(d) = &mut this.paint.drawing {
                            d.tool = t;
                        }
                        cx.notify();
                    })),
            );
        }

        tools_row = tools_row.child(self.paint_swatch("paintDrawColor", PickerTarget::Draw, &color, 28., false, cx));

        let lower = color.to_ascii_lowercase();
        for (i, hex) in colors.into_iter().enumerate() {
            let c = rgba_hex(&hex, primary());
            let active = lower == hex;
            tools_row = tools_row.child(
                div()
                    .id(("paintDrawReady", i))
                    .size(px(22.))
                    .flex_none()
                    .rounded_full()
                    .bg(c)
                    .border_1()
                    .border_color(if active { white() } else { mix(c, 0.6, border()) })
                    .when(active, |el| el.shadow(vec![shadow_of(c, 0., 0., 8.)]))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(d) = &mut this.paint.drawing {
                            d.color = hex.clone();
                        }
                        this.paint.picker = None;
                        cx.notify();
                    })),
            );
        }

        tools_row = tools_row
            .child(
                btn("paintDrawUndo", Btn::Ghost, Size::Sm, Some("undo"), L!("Отменить"))
                    .when(steps == 0, |b| b.opacity(0.45))
                    .when(steps > 0, |b| b.on_click(cx.listener(|this, _, _, cx| this.paint_draw_undo(cx)))),
            )
            .child(
                btn("paintDrawClear", Btn::Ghost, Size::Sm, Some("delete"), L!("Стереть всё"))
                    .when(!ready, |b| b.opacity(0.45))
                    .when(ready, |b| b.on_click(cx.listener(|this, _, _, cx| this.paint_draw_clear(cx)))),
            )
            .child(
                btn("paintDrawOwn", Btn::Ghost, Size::Sm, Some("upload"), L!("Своя картинка"))
                    .when(!ready, |b| b.opacity(0.45))
                    .when(ready, |b| b.on_click(cx.listener(|this, _, _, cx| this.paint_draw_own_image(cx)))),
            );

        let zoom_text = if ((zoom * 2.).round() as i32) % 2 == 0 {
            format!("×{}", zoom.round() as i32)
        } else {
            format!("×{zoom:.1}")
        };
        let (slider_cols, _) = columns((width - 12.).max(SLIDER_MIN), SLIDER_MIN, SLIDER_GAP);
        let draw_sliders = vec![
            draw_slider_row(
                L!("Размер"),
                self.slider("paintDrawSize", (size.saturating_sub(1)) as f32 / 95., false, cx, |this, x, _, _| {
                    if let Some(d) = &mut this.paint.drawing {
                        d.size = (1. + x * 95.).round().clamp(1., 96.) as u32;
                    }
                }),
                size.to_string(),
            ),
            draw_slider_row(
                L!("Плотность"),
                self.slider("paintDrawOpacity", (opacity.saturating_sub(5)) as f32 / 95., false, cx, |this, x, _, _| {
                    if let Some(d) = &mut this.paint.drawing {
                        d.opacity = (((5. + x * 95.) / 5.).round() * 5.).clamp(5., 100.) as u8;
                    }
                }),
                format!("{opacity}%"),
            ),
            draw_slider_row(
                L!("Масштаб"),
                self.slider("paintDrawZoom", (zoom - 1.) / 5., false, cx, |this, x, _, _| {
                    if let Some(d) = &mut this.paint.drawing {
                        d.zoom = ((1. + x * 5.) * 2.).round().clamp(2., 12.) / 2.;
                    }
                }),
                zoom_text,
            ),
        ];

        let view_h = (vh * 0.52).max(260.);
        let view_w = (width - 12.).max(200.);
        let view_body: AnyElement = match (d.canvas.as_ref(), d.image.clone()) {
            (Some(c), Some(image)) => {
                let (tw, th) = (c.width(), c.height());
                let aspect = tw as f32 / th.max(1) as f32;
                let base_w = view_w.min(view_h * aspect);
                let sheet_w = (base_w * zoom).max(1.);
                let sheet_h = (sheet_w / aspect).max(1.);
                let sheet = self.paint_draw_sheet(image, tw, th, sheet_w, sheet_h, cx);
                if sheet_w <= view_w {
                    div().w_full().min_h(px(view_h)).flex().justify_center().items_start().child(sheet).into_any_element()
                } else {
                    div().w(px(sheet_w)).h(px(sheet_h)).child(sheet).into_any_element()
                }
            }
            _ => div()
                .w_full()
                .h(px(view_h))
                .flex()
                .items_center()
                .justify_center()
                .child(icon("progress_activity", 28.).text_color(muted()))
                .into_any_element(),
        };

        let viewport = div()
            .id("paintDrawView")
            .flex_none()
            .h(px(view_h))
            .w_full()
            .overflow_scroll()
            .rounded(px(RADIUS_SM))
            .border_1()
            .border_color(border())
            .bg(gpui::rgba(0x0000_0059))
            .child(view_body);

        let hint = div().text_size(px(TEXT_XS)).text_color(faint()).child(L!(
            "Shift — прямая линия, Alt — взять цвет. Нарисованное хранится на этом компьютере; перекраска и материал накладываются и на него."
        ));

        div()
            .id("paintDraw")
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_y_scroll()
            .pr_2()
            .pb_3()
            .flex()
            .flex_col()
            .gap_2()
            .child(head)
            .children(parts_row)
            .child(tools_row)
            .child(rows_of(draw_sliders, slider_cols, SLIDER_GAP))
            .child(viewport)
            .child(hint)
            .into_any_element()
    }

    /// The scaled texture picture and pointer capture overlay over it.
    fn paint_draw_sheet(
        &self,
        image: Arc<RenderImage>,
        tw: u32,
        th: u32,
        sheet_w: f32,
        sheet_h: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let shell = cx.entity();
        let active = self.paint.is_stroke_active();
        let (fw, fh) = (tw as f32, th as f32);
        let overlay = canvas(
            |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |bounds, hitbox, window, _| {
                window.set_cursor_style(CursorStyle::Crosshair, &hitbox);
                let to_tex = move |p: gpui::Point<gpui::Pixels>| {
                    let nx = f32::from(p.x - bounds.left()) / f32::from(bounds.size.width).max(1.);
                    let ny = f32::from(p.y - bounds.top()) / f32::from(bounds.size.height).max(1.);
                    (nx * fw, ny * fh)
                };
                let down_shell = shell.clone();
                window.on_mouse_event(move |e: &MouseDownEvent, phase, window, cx| {
                    if phase == DispatchPhase::Bubble && e.button == MouseButton::Left && hitbox.is_hovered(window) {
                        cx.stop_propagation();
                        let (x, y) = to_tex(e.position);
                        down_shell.update(cx, |this, cx| {
                            this.paint_draw_down(x, y, e.modifiers.shift, e.modifiers.alt, cx);
                        });
                    }
                });
                let up_shell = shell.clone();
                window.on_mouse_event(move |e: &MouseUpEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture && e.button == MouseButton::Left {
                        up_shell.update(cx, |this, cx| {
                            if this.paint.is_stroke_active() {
                                this.paint_draw_up(cx);
                            }
                        });
                    }
                });
                if active {
                    let move_shell = shell.clone();
                    window.on_mouse_event(move |e: &MouseMoveEvent, phase, _, cx| {
                        if phase == DispatchPhase::Capture {
                            let (x, y) = to_tex(e.position);
                            let held = e.pressed_button == Some(MouseButton::Left);
                            move_shell.update(cx, |this, cx| {
                                if held {
                                    this.paint_draw_move(x, y, cx);
                                } else if this.paint.is_stroke_active() {
                                    this.paint_draw_up(cx);
                                }
                            });
                        }
                    });
                }
            },
        )
        .absolute()
        // without a corner it lands under the picture, where its place in the flow would be
        .top_0()
        .left_0()
        .size_full();

        div()
            .relative()
            .flex_none()
            .w(px(sheet_w))
            .h(px(sheet_h))
            .cursor(CursorStyle::Crosshair)
            .child(img(image).size_full().object_fit(ObjectFit::Fill))
            .child(overlay)
            .into_any_element()
    }
}

fn canvas_render_image(c: &PaintCanvas) -> Option<Arc<RenderImage>> {
    let buf = image::RgbaImage::from_raw(c.width(), c.height(), c.composite_bgra().to_vec())?;
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(buf)])))
}

fn draw_slider_row(name: String, slider: AnyElement, value: String) -> AnyElement {
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .items_center()
        .gap_2()
        .text_size(px(TEXT_XS))
        .child(div().w(px(68.)).flex_none().text_color(muted()).child(name))
        .child(div().flex_1().min_w(px(80.)).child(slider))
        .child(div().w(px(40.)).flex_none().text_right().text_color(muted()).child(value))
        .into_any_element()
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
        .lit(gpui::rgba(0), Some(if active { primary() } else { border_strong() }))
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
