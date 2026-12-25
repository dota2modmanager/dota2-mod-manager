//! The own-cursor window of the Workshop (renderer/catalog/cursor/CursorModal.tsx, CursorPanel.tsx,
//! design.ts, kinds.ts, draw.ts, views/catalog/cursor.ts): every cursor of the game taken from the
//! game, from one of the game's cursor sets, or from a picture of the user's, drawn at each size
//! the game keeps it in (the image crate does the drawing the web does on a canvas) and written by
//! the core. A picture is picked in a dialog or dropped on the cursor editor (a cursor's tile or
//! preview). Not ported: the strip that wears the result as a real mouse cursor (GPUI cannot set
//! an image cursor).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use base64::Engine;
use gpui::{div, img, prelude::*, px, AnyElement, Context, FontWeight, Image, ImageFormat, ObjectFit, SharedString};
use image::RgbaImage;
use serde_json::{json, Map, Value};

use super::profile::grid_cols_fill;
use super::studio::StudioTool;
use super::widgets::{btn, Btn, Size};
use crate::feel::Lit;
use crate::chrome::ToastKind;
use crate::icons::icon;
use crate::theme::*;
use crate::{L, Shell};

/// design.ts Source: where a cursor's picture comes from.
#[derive(Clone, PartialEq, Debug)]
pub enum Source {
    Game,
    Pack(String),
    /// the user's picture by its sha1, and the hotspot as a share of the cursor
    Own { picture: String, hot: [f32; 2] },
}

type Design = BTreeMap<String, Source>;

fn is_id(s: &str) -> bool {
    s.len() == 40 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn is_pack(s: &str) -> bool {
    let Some((a, b)) = s.split_once('/') else { return false };
    matches!(a.to_lowercase().as_str(), "valve" | "workshop") && !b.is_empty() && b.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
}

fn is_cursor_name(s: &str) -> bool {
    s.strip_prefix("cursor_").is_some_and(|r| !r.is_empty() && r.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_'))
}

/// design.ts cleanDesign: a stored design read back, whatever an older or a broken record holds.
pub fn clean_design(raw: &Value) -> Design {
    let share = |v: &Value| v.as_f64().filter(|n| n.is_finite()).map_or(0., |n| n.clamp(0., 1.)) as f32;
    let mut out = Design::new();
    for (name, s) in raw["states"].as_object().into_iter().flatten() {
        if !is_cursor_name(name) {
            continue;
        }
        match s["from"].as_str() {
            Some("pack") if s["pack"].as_str().is_some_and(is_pack) => {
                out.insert(name.clone(), Source::Pack(s["pack"].as_str().unwrap().into()));
            }
            Some("own") if s["picture"].as_str().is_some_and(is_id) => {
                out.insert(name.clone(), Source::Own { picture: s["picture"].as_str().unwrap().into(), hot: [share(&s["hot"][0]), share(&s["hot"][1])] });
            }
            _ => {}
        }
    }
    out
}

/// The design as the core stores it (cursor:install's first argument).
fn design_json(d: &Design) -> Value {
    let mut states = Map::new();
    for (name, s) in d {
        match s {
            Source::Game => {}
            Source::Pack(p) => {
                states.insert(name.clone(), json!({ "from": "pack", "pack": p }));
            }
            Source::Own { picture, hot } => {
                states.insert(name.clone(), json!({ "from": "own", "picture": picture, "hot": hot }));
            }
        }
    }
    json!({ "states": states })
}

fn source_of(d: &Design, name: &str) -> Source {
    d.get(name).cloned().unwrap_or(Source::Game)
}

/// design.ts withSource: the game's own is no entry at all.
fn with_source(d: &mut Design, name: &str, s: Source) {
    if s == Source::Game {
        d.remove(name);
    } else {
        d.insert(name.to_string(), s);
    }
}

/// design.ts wholePack: the set every changed cursor comes from, when it covers what it has.
fn whole_pack(d: &Design, packs: &[(String, Vec<String>)]) -> Option<String> {
    let used: HashSet<&str> = d.values().map(|s| if let Source::Pack(p) = s { p.as_str() } else { "" }).collect();
    if used.len() != 1 {
        return None;
    }
    let p = packs.iter().find(|p| used.contains(p.0.as_str()))?;
    p.1.iter().all(|n| matches!(d.get(n), Some(Source::Pack(_)))).then(|| p.0.clone())
}

/// design.ts tipOf: the opaque pixel nearest the top left corner, as a share of the picture.
fn tip_of(img: &RgbaImage) -> [f32; 2] {
    let (w, h) = img.dimensions();
    let mut best = u32::MAX;
    let mut at = [0u32, 0u32];
    for y in 0..h {
        for x in 0..w {
            if img.get_pixel(x, y)[3] < 128 || x + y >= best {
                continue;
            }
            best = x + y;
            at = [x, y];
        }
    }
    [if w > 1 { at[0] as f32 / w as f32 } else { 0. }, if h > 1 { at[1] as f32 / h as f32 } else { 0. }]
}

/// design.ts place: where a picture of w by h goes in a square of `size`: as large as fits, in the middle.
fn place(w: f32, h: f32, size: f32) -> [f32; 4] {
    let k = size / w.max(h).max(1.);
    [(size - w * k) / 2., (size - h * k) / 2., w * k, h * k]
}

/// draw.ts drawPicture: the picture fitted into a transparent square.
fn draw_square(src: &RgbaImage, size: u32) -> RgbaImage {
    let [x, y, w, h] = place(src.width() as f32, src.height() as f32, size as f32);
    let r = image::imageops::resize(src, (w.round() as u32).max(1), (h.round() as u32).max(1), image::imageops::FilterType::Lanczos3);
    let mut canvas = RgbaImage::new(size, size);
    image::imageops::overlay(&mut canvas, &r, x.round() as i64, y.round() as i64);
    canvas
}

fn png_of(img: &RgbaImage) -> Vec<u8> {
    let mut out = Vec::new();
    let _ = img.write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png);
    out
}

/// kinds.ts packName: a set's folder (valve/ti9, workshop/bts3_cursor_pack) as a name to read.
fn pack_name(id: &str) -> String {
    let leaf = id.rsplit('/').next().unwrap_or(id);
    // ASCII lowercase preserves byte lengths, so subtracting an ASCII suffix length is always a valid UTF-8 boundary
    let lower = leaf.to_ascii_lowercase();
    let mut cut = leaf.len();
    for suf in ["cursor_pack", "cursors", "cursor"] {
        if lower.ends_with(suf) {
            cut = leaf.len() - suf.len();
            break;
        }
    }
    let base = leaf[..cut].strip_suffix('_').unwrap_or(&leaf[..cut]);
    let name = base
        .split('_')
        .filter(|w| !w.is_empty())
        .map(|w| {
            let l = w.to_lowercase();
            let digits = |p: &str| l.strip_prefix(p).is_some_and(|r| r.bytes().all(|c| c.is_ascii_digit()));
            if (digits("ti") && l.len() > 2) || digits("bts") || l == "pw" || l == "sltv" || l == "dc" {
                w.to_uppercase()
            } else {
                let mut c = w.chars();
                c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str())
            }
        })
        .collect::<Vec<_>>()
        .join(" ");
    if name.is_empty() { leaf.to_string() } else { name }
}

struct Kind {
    name: String,
    label: String,
    group: &'static str,
}

/// kinds.ts TABLE and kindsOf: the game's cursors in the window's order, then any the table does not know.
fn kinds_of(names: &[String]) -> Vec<Kind> {
    type KindRow = (&'static str, fn() -> String, &'static str);
    let table: [KindRow; 23] = [
        ("cursor_default", || L!("Обычный"), "pointer"),
        ("cursor_default_enemy", || L!("На враге"), "pointer"),
        ("cursor_default_team", || L!("На союзнике"), "pointer"),
        ("cursor_move", || L!("Приказ идти"), "pointer"),
        ("cursor_learn_ability", || L!("Изучить способность"), "pointer"),
        ("cursor_attack_default", || L!("Атака"), "attack"),
        ("cursor_attack_enemy", || L!("Атака по врагу"), "attack"),
        ("cursor_attack_team", || L!("Атака по союзнику"), "attack"),
        ("cursor_attack_illegal", || L!("Атаковать нельзя"), "attack"),
        ("cursor_spell_default", || L!("Прицел способности"), "spell"),
        ("cursor_spell_enemy", || L!("Прицел на враге"), "spell"),
        ("cursor_spell_team", || L!("Прицел на союзнике"), "spell"),
        ("cursor_spell_illegal", || L!("Применить нельзя"), "spell"),
        ("cursor_spell_walkto", || L!("Подойти и применить"), "spell"),
        ("cursor_buy", || L!("Купить"), "shop"),
        ("cursor_cannot_buy", || L!("Купить нельзя"), "shop"),
        ("cursor_item_drop", || L!("Выбросить предмет"), "shop"),
        ("cursor_db_default", || L!("В меню"), "menu"),
        ("cursor_db_default_highlight", || L!("В меню, на кнопке"), "menu"),
        ("cursor_db_ibeam", || L!("Ввод текста"), "menu"),
        ("cursor_hand_open", || L!("Рука"), "other"),
        ("cursor_hand_closed", || L!("Рука, схватил"), "other"),
        ("cursor_coach", || L!("Тренер"), "other"),
    ];
    let mut out: Vec<Kind> = table.iter().filter(|k| names.iter().any(|n| n == k.0)).map(|k| Kind { name: k.0.into(), label: k.1(), group: k.2 }).collect();
    let mut rest: Vec<&String> = names.iter().filter(|n| !table.iter().any(|k| k.0 == n.as_str())).collect();
    rest.sort();
    out.extend(rest.into_iter().map(|n| Kind { name: n.clone(), label: n.trim_start_matches("cursor_").replace('_', " "), group: "other" }));
    out
}

struct GameCur {
    name: String,
    sizes: Vec<u32>,
    hot: [f32; 2],
    pic: Option<Arc<Image>>,
}

struct PackCur {
    uri: String,
    hot: [f32; 2],
    pic: Option<Arc<Image>>,
}

struct Pack {
    id: String,
    cursors: BTreeMap<String, PackCur>,
}

struct Pic {
    png: Vec<u8>,
    img: Arc<Image>,
}

/// A picture of the user's, made at most 256px, kept as a PNG by its sha1 (cursor.ts takePicture).
struct Taken {
    id: String,
    png: Vec<u8>,
    tip: [f32; 2],
    size: [f32; 2],
}

fn take_picture(bytes: &[u8]) -> Result<Taken, String> {
    let src = image::load_from_memory(bytes).map_err(|_| L!("Не удалось открыть картинку"))?.to_rgba8();
    let k = (256. / src.width().max(src.height()) as f32).min(1.);
    let src = if k < 1. {
        image::imageops::resize(&src, ((src.width() as f32 * k).round() as u32).max(1), ((src.height() as f32 * k).round() as u32).max(1), image::imageops::FilterType::Lanczos3)
    } else {
        src
    };
    let png = png_of(&src);
    Ok(Taken { id: mm_core::safe_zip::sha1_hex(&png), tip: tip_of(&src), size: [src.width() as f32, src.height() as f32], png })
}

fn uri_bytes(uri: &str) -> Option<Vec<u8>> {
    base64::engine::general_purpose::STANDARD.decode(uri.split_once(',')?.1).ok()
}

fn b64(b: &[u8]) -> Value {
    json!({ "$b64": base64::engine::general_purpose::STANDARD.encode(b) })
}

fn round3(v: f32) -> f32 {
    (v * 1000.).round() / 1000.
}

#[derive(Default)]
pub struct CursorUi {
    read: bool,
    epoch: u64,
    game: Vec<GameCur>,
    packs: Vec<Pack>,
    kinds: Vec<Kind>,
    design: Design,
    installed_id: Option<String>,
    /// design_json of what is on now
    saved: String,
    selected: Option<String>,
    pics: HashMap<String, Pic>,
    busy: bool,
}

impl CursorUi {
    pub fn reset(&mut self) {
        let epoch = self.epoch.wrapping_add(1);
        *self = Self { epoch, ..Self::default() };
    }

    fn picture_of(&self, name: &str, s: &Source) -> Option<(Arc<Image>, [f32; 2])> {
        match s {
            Source::Game => None,
            Source::Own { picture, hot } => self.pics.get(picture).map(|p| (p.img.clone(), *hot)),
            Source::Pack(id) => {
                let c = self.packs.iter().find(|p| &p.id == id)?.cursors.get(name)?;
                Some((c.pic.clone()?, c.hot))
            }
        }
    }
}

fn pic_view(i: Option<Arc<Image>>, size: f32) -> AnyElement {
    match i {
        Some(i) => img(i).size(px(size)).object_fit(ObjectFit::Contain).into_any_element(),
        None => div().size(px(size)).into_any_element(),
    }
}

const GROUPS: [&str; 6] = ["pointer", "attack", "spell", "shop", "menu", "other"];

fn group_title(id: &str) -> String {
    match id {
        "pointer" => L!("Указатель"),
        "attack" => L!("Атака"),
        "spell" => L!("Способности"),
        "shop" => L!("Магазин и предметы"),
        "menu" => L!("Меню"),
        _ => L!("Остальное"),
    }
}

fn source_label(s: &Source) -> String {
    match s {
        Source::Own { .. } => L!("Своя"),
        Source::Pack(p) => pack_name(p),
        Source::Game => L!("Игра"),
    }
}

/// The kinds of picture a cursor is made of.
const PICTURES: [&str; 6] = ["png", "jpg", "jpeg", "webp", "bmp", "gif"];

/// The picture among the files dropped on the cursor editor.
fn dropped_picture(paths: &[std::path::PathBuf]) -> Option<std::path::PathBuf> {
    paths.iter().find(|p| p.extension().and_then(|e| e.to_str()).is_some_and(|e| PICTURES.contains(&e.to_ascii_lowercase().as_str()))).cloned()
}

impl Shell {
    /// views/catalog/cursor.ts openCursor.
    pub fn open_cursor(&mut self, cx: &mut Context<Self>) {
        self.studio_open(StudioTool::Cursor, cx);
    }

    fn cursor_read(&mut self, cx: &mut Context<Self>) {
        self.studio.cursor.read = true;
        let epoch = self.studio.cursor.epoch;
        self.call("cursor:state", vec![], cx, move |this, r, cx| match r {
            Ok(v) => {
                let c = &mut this.studio.cursor;
                if c.epoch != epoch {
                    return;
                }
                let pair = |v: &Value| [v[0].as_f64().unwrap_or(0.) as f32, v[1].as_f64().unwrap_or(0.) as f32];
                c.game = v["cursors"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|g| GameCur {
                        name: g["name"].as_str().unwrap_or("").into(),
                        sizes: g["sizes"].as_array().into_iter().flatten().filter_map(|s| s.as_u64().map(|s| s as u32)).collect(),
                        hot: pair(&g["hot"]),
                        pic: g["picture"].as_str().and_then(crate::previews::from_data_uri),
                    })
                    .collect();
                c.packs = v["packs"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|p| Pack {
                        id: p["id"].as_str().unwrap_or("").into(),
                        cursors: p["cursors"]
                            .as_object()
                            .into_iter()
                            .flatten()
                            .map(|(n, k)| (n.clone(), PackCur { uri: k["picture"].as_str().unwrap_or("").into(), hot: pair(&k["hot"]), pic: k["picture"].as_str().and_then(crate::previews::from_data_uri) }))
                            .collect(),
                    })
                    .collect();
                c.kinds = kinds_of(&c.game.iter().map(|g| g.name.clone()).collect::<Vec<_>>());
                c.design = Design::new();
                c.installed_id = None;
                if v["installed"].is_object() {
                    for (id, uri) in v["installed"]["pictures"].as_object().into_iter().flatten() {
                        let (Some(u), Some(bytes)) = (uri.as_str(), uri.as_str().and_then(uri_bytes)) else { continue };
                        if let Some(img) = crate::previews::from_data_uri(u) {
                            c.pics.entry(id.clone()).or_insert(Pic { png: bytes, img });
                        }
                    }
                    // a picture the folder lost, or a set the game no longer has, is the game's cursor again
                    let d = clean_design(&v["installed"]["design"]);
                    c.design = d
                        .into_iter()
                        .filter(|(_, s)| match s {
                            Source::Own { picture, .. } => c.pics.contains_key(picture),
                            Source::Pack(p) => c.packs.iter().any(|x| &x.id == p),
                            Source::Game => false,
                        })
                        .collect();
                    c.installed_id = v["installed"]["id"].as_str().map(str::to_string);
                }
                c.saved = design_json(&c.design).to_string();
                cx.notify();
            }
            Err(e) => this.toast(e, ToastKind::Error, cx),
        });
    }

    /// A picture picked in the dialog, or `dropped` on the cursor's tile, read off the window's thread.
    fn cursor_own(&mut self, name: String, dropped: Option<std::path::PathBuf>, cx: &mut Context<Self>) {
        let epoch = self.studio.cursor.epoch;
        cx.spawn(async move |this, cx| {
            let got = cx
                .background_executor()
                .spawn(async move {
                    let f = match dropped {
                        Some(f) => f,
                        None => rfd::FileDialog::new().set_title(L!("Своя картинка…")).add_filter("PNG, JPG, WebP, BMP, GIF", &PICTURES).pick_file()?,
                    };
                    Some(std::fs::read(&f).map_err(|e| e.to_string()).and_then(|b| take_picture(&b)))
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.studio.cursor.epoch != epoch {
                    return;
                }
                match got {
                    None => {}
                    Some(Err(e)) => this.toast(e, ToastKind::Error, cx),
                    Some(Ok(t)) => {
                        let c = &mut this.studio.cursor;
                        let b = place(t.size[0], t.size[1], 1.);
                        let spell = c.kinds.iter().find(|k| k.name == name).is_some_and(|k| k.group == "spell");
                        // the spell cursors aim with their middle; anything else with its tip, wherever the picture sits
                        let hot = if spell { [0.5, 0.5] } else { [b[0] + t.tip[0] * b[2], b[1] + t.tip[1] * b[3]] };
                        let image = Arc::new(Image::from_bytes(ImageFormat::Png, t.png.clone()));
                        c.pics.entry(t.id.clone()).or_insert(Pic { png: t.png, img: image });
                        c.selected = Some(name.clone());
                        with_source(&mut c.design, &name, Source::Own { picture: t.id, hot: [round3(hot[0]), round3(hot[1])] });
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// cursor.ts install: each cursor that is not the game's drawn at each size, then written by the core.
    fn cursor_install(&mut self, cx: &mut Context<Self>) {
        let c = &mut self.studio.cursor;
        if c.busy {
            return;
        }
        c.busy = true;
        // what to draw, as bytes the background thread can take
        type CursorJob = (String, [f32; 2], Vec<u8>, Vec<u32>);
        let mut jobs: Vec<CursorJob> = vec![];
        for k in &c.kinds {
            let s = source_of(&c.design, &k.name);
            let Some(g) = c.game.iter().find(|g| g.name == k.name) else { continue };
            let bytes = match &s {
                Source::Game => continue,
                Source::Own { picture, .. } => c.pics.get(picture).map(|p| p.png.clone()),
                Source::Pack(id) => c.packs.iter().find(|p| &p.id == id).and_then(|p| p.cursors.get(&k.name)).and_then(|p| uri_bytes(&p.uri)),
            };
            let (Some(bytes), Some((_, hot))) = (bytes, c.picture_of(&k.name, &s)) else { continue };
            let mut sizes = g.sizes.clone();
            sizes.push(32);
            sizes.sort_unstable();
            sizes.dedup();
            jobs.push((k.name.clone(), hot, bytes, sizes));
        }
        let design = design_json(&c.design);
        let pictures: Vec<Value> = c
            .design
            .values()
            .filter_map(|s| if let Source::Own { picture, .. } = s { Some(picture.clone()) } else { None })
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .filter_map(|id| c.pics.get(&id).map(|p| json!({ "id": id, "png": b64(&p.png) })))
            .collect();
        let installed = c.installed_id.clone();
        let epoch = c.epoch;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let drawn = cx
                .background_executor()
                .spawn(async move {
                    jobs.into_iter()
                        .map(|(name, hot, bytes, sizes)| {
                            let src = image::load_from_memory(&bytes).map_err(|_| L!("Не удалось нарисовать курсор"))?.to_rgba8();
                            let mut pngs = Map::new();
                            for s in sizes {
                                pngs.insert(s.to_string(), b64(&png_of(&draw_square(&src, s))));
                            }
                            Ok(json!({ "name": name, "hot": hot, "pngs": pngs }))
                        })
                        .collect::<Result<Vec<Value>, String>>()
                })
                .await;
            let _ = this.update(cx, |this, cx| match drawn {
                Err(e) => {
                    if this.studio.cursor.epoch == epoch {
                        this.studio.cursor.busy = false;
                    }
                    this.toast(e, ToastKind::Error, cx);
                    cx.notify();
                }
                Ok(drawn) if drawn.is_empty() && installed.is_some() => {
                    // every cursor the game's again: the set is no more
                    let key = design.to_string();
                    this.call("mods:remove", vec![json!(installed)], cx, move |this, r, cx| {
                        let c = &mut this.studio.cursor;
                        if c.epoch == epoch {
                            c.busy = false;
                        }
                        match r {
                            Ok(_) => {
                                if c.epoch == epoch {
                                    c.installed_id = None;
                                    c.saved = key;
                                }
                                this.toast(L!("Курсоры снова как в игре"), ToastKind::Ok, cx);
                                this.load_library(cx);
                            }
                            Err(e) => this.toast(e, ToastKind::Error, cx),
                        }
                        cx.notify();
                    });
                }
                Ok(drawn) if drawn.is_empty() => {
                    if this.studio.cursor.epoch == epoch {
                        this.studio.cursor.busy = false;
                    }
                    cx.notify();
                }
                Ok(drawn) => {
                    let key = design.to_string();
                    this.call("cursor:install", vec![design, Value::Array(drawn), Value::Array(pictures)], cx, move |this, r, cx| {
                        let c = &mut this.studio.cursor;
                        if c.epoch == epoch {
                            c.busy = false;
                        }
                        match r {
                            Ok(v) => {
                                if c.epoch == epoch {
                                    if let Some(id) = v["record"]["id"].as_str() {
                                        c.installed_id = Some(id.to_string());
                                    }
                                    c.saved = key;
                                }
                                this.toast(L!("Собрано и стоит в «Моих модах»"), ToastKind::Ok, cx);
                                this.load_library(cx);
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

    fn cursor_set(&mut self, name: &str, s: Source, cx: &mut Context<Self>) {
        with_source(&mut self.studio.cursor.design, name, s);
        cx.notify();
    }

    /// A file dropped on a cursor tile or preview: a picture sets that cursor, anything else shows
    /// the wrong-file error and never reaches the window's mod drop.
    fn cursor_drop(&mut self, name: String, paths: &[std::path::PathBuf], cx: &mut Context<Self>) {
        self.file_drag = false;
        match dropped_picture(paths) {
            Some(p) => self.cursor_own(name, Some(p), cx),
            None => {
                self.toast(L!("Не удалось открыть картинку"), ToastKind::Error, cx);
                cx.notify();
            }
        }
    }

    /// A file dropped on the cursor editor outside a specific tile goes to the selected cursor.
    pub fn cursor_drop_selected(&mut self, paths: &[std::path::PathBuf], cx: &mut Context<Self>) {
        let target = self
            .studio
            .cursor
            .selected
            .clone()
            .or_else(|| self.studio.cursor.kinds.first().map(|k| k.name.clone()));
        match target {
            Some(name) => self.cursor_drop(name, paths, cx),
            None => {
                self.file_drag = false;
                if dropped_picture(paths).is_none() {
                    self.toast(L!("Не удалось открыть картинку"), ToastKind::Error, cx);
                }
                cx.notify();
            }
        }
    }

    /// CursorModal Packs (cursor-maker.css `.cursor-pack`): the sets, a click puts a whole set on.
    fn cursor_packs(&self, cx: &mut Context<Self>) -> AnyElement {
        let c = &self.studio.cursor;
        let none = c.kinds.iter().all(|k| source_of(&c.design, &k.name) == Source::Game);
        let sets: Vec<(String, Vec<String>)> = c.packs.iter().map(|p| (p.id.clone(), p.cursors.keys().filter(|n| c.kinds.iter().any(|k| &k.name == *n)).cloned().collect())).collect();
        let whole = whole_pack(&c.design, &sets);
        let checker = gpui::rgb(0x161b22);
        let card = |id: SharedString, pic: Option<Arc<Image>>, name: String, on: bool| {
            div()
                .id(id)
                .w(px(76.))
                .flex_none()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(4.))
                .py(px(6.))
                .px(px(4.))
                .rounded(px(RADIUS_MD))
                .border_1()
                .border_color(if on { primary() } else { border() })
                .bg(surface())
                .text_color(if on { text() } else { muted() })
                .cursor_pointer()
                .hover(|s| s.text_color(text())).lit(surface_hover(), None)
                .child(div().size(px(40.)).rounded(px(RADIUS_SM)).bg(checker).flex().items_center().justify_center().child(pic_view(pic, 32.)))
                .child(div().w_full().text_center().truncate().text_size(px(TEXT_XS)).child(name))
        };
        let def = c.game.iter().find(|g| g.name == "cursor_default").and_then(|g| g.pic.clone());
        let mut row = div().id("cursorPacks").flex().gap(px(8.)).overflow_x_scroll().p(px(2.));
        row = row.child(card("cursorPackGame".into(), def, L!("Как в игре"), none).on_click(cx.listener(|this, _, _, cx| {
            this.studio.cursor.design.clear();
            cx.notify();
        })));
        for (i, p) in c.packs.iter().enumerate() {
            let first = p.cursors.get("cursor_default").or_else(|| p.cursors.values().next()).and_then(|k| k.pic.clone());
            let (id, names) = (p.id.clone(), sets[i].1.clone());
            row = row.child(card(SharedString::from(format!("cursorPack{i}")), first, pack_name(&p.id), whole.as_deref() == Some(p.id.as_str())).on_click(cx.listener(move |this, _, _, cx| {
                // withPack on an empty design: every cursor the set has takes it
                let d = &mut this.studio.cursor.design;
                d.clear();
                for n in &names {
                    d.insert(n.clone(), Source::Pack(id.clone()));
                }
                cx.notify();
            })));
        }
        div()
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(div().flex().items_baseline().gap(px(8.)).child(div().text_size(px(TEXT_SM)).font_weight(FontWeight::SEMIBOLD).child(L!("Наборы курсоров из Доты"))).child(div().text_size(px(TEXT_XS)).text_color(faint()).child(L!("клик — поставить набор целиком"))))
            .child(row)
            .into_any_element()
    }

    fn cursor_grid(&self, main_w: f32, cx: &mut Context<Self>) -> AnyElement {
        let c = &self.studio.cursor;
        let sel = c.selected.clone().or_else(|| c.kinds.first().map(|k| k.name.clone()));
        let cols = grid_cols_fill((main_w - 8.).max(160.), 104., 8.);
        let checker = gpui::rgb(0x161b22);
        let mut col = div().flex().flex_col().gap(px(12.));
        for g in GROUPS {
            let kinds: Vec<&Kind> = c.kinds.iter().filter(|k| k.group == g).collect();
            if kinds.is_empty() {
                continue;
            }
            let mut grid = div().grid().grid_cols(cols).gap(px(8.));
            for (i, k) in kinds.iter().enumerate() {
                let s = source_of(&c.design, &k.name);
                let game = c.game.iter().find(|x| x.name == k.name).and_then(|x| x.pic.clone());
                let shown = c.picture_of(&k.name, &s).map(|p| p.0).or(game);
                let name = k.name.clone();
                let on = sel.as_deref() == Some(k.name.as_str());
                let chip_color = match s {
                    Source::Own { .. } => success(),
                    Source::Pack(_) => primary(),
                    Source::Game => faint(),
                };
                let dropped_on = name.clone();
                grid = grid.child(
                    div()
                        .id(SharedString::from(format!("cursorTile-{g}-{i}")))
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(4.))
                        .py(px(8.))
                        .px(px(4.))
                        .rounded(px(RADIUS_MD))
                        .border_1()
                        .border_color(if on { primary() } else { border() })
                        .bg(surface())
                        .cursor_pointer()
                        .lit(surface_hover(), None)
                        .child(div().size(px(56.)).rounded(px(RADIUS_SM)).bg(checker).flex().items_center().justify_center().child(pic_view(shown, 44.)))
                        .child(div().w_full().text_center().truncate().text_size(px(TEXT_XS)).line_height(gpui::relative(1.25)).child(k.label.clone()))
                        .child(div().w_full().text_center().truncate().text_size(px(10.)).text_color(chip_color).child(source_label(&s)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.studio.cursor.selected = Some(name.clone());
                            cx.notify();
                        }))
                        // a picture dropped on the tile is that cursor's; non-pictures stay inside this editor
                        .drag_over::<gpui::ExternalPaths>(|s, paths, _, _| if dropped_picture(paths.paths()).is_some() { s.bg(alpha(primary(), 0.14)).border_color(primary()) } else { s })
                        .on_drop(cx.listener(move |this, paths: &gpui::ExternalPaths, _, cx| {
                            this.cursor_drop(dropped_on.clone(), paths.paths(), cx);
                        })),
                );
            }
            col = col.child(div().flex().flex_col().gap(px(8.)).child(Shell::studio_side_label(group_title(g), None)).child(grid));
        }
        col.into_any_element()
    }

    /// CursorPanel (cursor-maker.css `.cursor-panel`): card with game beside result, and where it comes from.
    fn cursor_panel(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let c = &self.studio.cursor;
        let k = c.selected.as_ref().and_then(|n| c.kinds.iter().find(|k| &k.name == n)).or_else(|| c.kinds.first())?;
        let name = k.name.clone();
        let s = source_of(&c.design, &name);
        let own = matches!(s, Source::Own { .. });
        let g = c.game.iter().find(|x| x.name == name);
        let game = g.and_then(|g| g.pic.clone());
        let (mine, hot) = match c.picture_of(&name, &s) {
            Some((i, h)) => (Some(i), h),
            None => (game.clone(), g.map_or([0., 0.], |g| g.hot)),
        };
        let checker = gpui::rgb(0x161b22);
        let drop_name = name.clone();
        let mut big = div()
            .id("cursorBigMine")
            .relative()
            .size(px(92.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(RADIUS_SM))
            .bg(checker)
            .when(own, |d| d.border_1().border_color(success()))
            .drag_over::<gpui::ExternalPaths>(|s, paths, _, _| if dropped_picture(paths.paths()).is_some() { s.border_1().border_color(primary()).bg(alpha(primary(), 0.14)) } else { s })
            .on_drop(cx.listener(move |this, paths: &gpui::ExternalPaths, _, cx| {
                this.cursor_drop(drop_name.clone(), paths.paths(), cx);
            }))
            .child(pic_view(mine, 92.))
            .child(
                div()
                    .absolute()
                    .left(gpui::relative(hot[0]))
                    .top(gpui::relative(hot[1]))
                    .ml(px(-4.))
                    .mt(px(-4.))
                    .size(px(8.))
                    .rounded_full()
                    .bg(gpui::rgb(0xff3b30))
                    .border_2()
                    .border_color(white()),
            );
        if own {
            let n = name.clone();
            big = big.cursor_pointer().child(self.pad("cursorHot", cx, move |this, [x, y], _, cx| {
                let d = &mut this.studio.cursor.design;
                if let Some(Source::Own { hot, .. }) = d.get_mut(&n) {
                    *hot = [round3(x), round3(y)];
                }
                cx.notify();
            }));
        }
        let mut sources = div().flex().flex_wrap().gap(px(6.));
        let src_btn = |id: SharedString, pic: Option<Arc<Image>>, on: bool| {
            div()
                .id(id)
                .size(px(40.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(RADIUS_SM))
                .bg(checker)
                .border_1()
                .border_color(if on { primary() } else { border() })
                .cursor_pointer()
                .lit(gpui::rgba(0), Some(if on { primary() } else { border_strong() }))
                .child(pic_view(pic, 30.))
        };
        let n = name.clone();
        sources = sources.child(src_btn("cursorSrcGame".into(), game.clone(), s == Source::Game).on_click(cx.listener(move |this, _, _, cx| this.cursor_set(&n, Source::Game, cx))));
        for (i, p) in c.packs.iter().enumerate() {
            let Some(pc) = p.cursors.get(&name) else { continue };
            let (n, id) = (name.clone(), p.id.clone());
            sources = sources.child(src_btn(SharedString::from(format!("cursorSrc{i}")), pc.pic.clone(), s == Source::Pack(p.id.clone())).on_click(cx.listener(move |this, _, _, cx| this.cursor_set(&n, Source::Pack(id.clone()), cx))));
        }
        let n = name.clone();
        Some(
            div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .p(px(12.))
                .rounded(px(RADIUS_MD))
                .bg(bg_elev())
                .border_1()
                .border_color(border())
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(div().text_size(px(TEXT_BASE)).font_weight(FontWeight::SEMIBOLD).child(k.label.clone()))
                        .child(div().text_size(px(TEXT_XS)).text_color(faint()).child(source_label(&s))),
                )
                .child(
                    div()
                        .my(px(4.))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(8.))
                        .child(div().flex().flex_col().items_center().gap(px(4.)).child(div().size(px(92.)).flex().items_center().justify_center().rounded(px(RADIUS_SM)).bg(checker).child(pic_view(game, 92.))).child(div().text_size(px(TEXT_XS)).text_color(muted()).child(L!("В игре"))))
                        .child(icon("arrow_forward", 20.).text_color(faint()))
                        .child(div().flex().flex_col().items_center().gap(px(4.)).child(big).child(div().text_size(px(TEXT_XS)).text_color(muted()).child(if own { L!("Клик — точка нажатия") } else { L!("Будет") }))),
                )
                .child(div().text_size(px(TEXT_XS)).text_color(muted()).child(L!("Взять из набора Доты")))
                .child(div().id("cursorSources").max_h(px(92.)).overflow_y_scroll().p(px(2.)).child(sources))
                .child(
                    btn("cursorOwnBtn", Btn::Plain, Size::Md, Some("add_photo_alternate"), if own { L!("Другая картинка…") } else { L!("Своя картинка…") })
                        .w_full()
                        .when(own, |d| d.border_color(success()))
                        .on_click(cx.listener(move |this, _, _, cx| this.cursor_own(n.clone(), None, cx))),
                )
                .child(div().text_size(px(TEXT_XS)).text_color(faint()).line_height(gpui::relative(1.4)).child(L!("Картинку можно просто перетащить на курсор. PNG с прозрачным фоном выглядит лучше всего.")))
                .into_any_element(),
        )
    }

    pub fn studio_cursor_body(&mut self, inner_w: f32, cx: &mut Context<Self>) -> AnyElement {
        if !self.studio.cursor.read {
            self.cursor_read(cx);
        }
        let main_w = (inner_w - 320. - 16.).max(260.);
        let packs = self.cursor_packs(cx);
        let grid = self.cursor_grid(main_w, cx);
        let panel = self.cursor_panel(cx);
        let c = &self.studio.cursor;
        let changed = c.design.len();
        let current = design_json(&c.design).to_string();
        let (installed, saved, busy) = (c.installed_id.is_some(), current == c.saved, c.busy);
        let off = (changed == 0 && !installed) || (installed && saved);
        let install = if busy {
            Shell::studio_busy_btn("cursorInstallBtn", L!("Собираю…")).into_any_element()
        } else {
            btn("cursorInstallBtn", Btn::Primary, Size::Md, Some("download"), if installed { if saved { L!("Стоит") } else { L!("Обновить") } } else { L!("Поставить") })
                .when(off, |d| d.opacity(0.45))
                .when(!off, |d| d.on_click(cx.listener(|this, _, _, cx| this.cursor_install(cx))))
                .into_any_element()
        };
        div()
            .id("cursorEditor")
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(px(12.))
            .drag_over::<gpui::ExternalPaths>(|s, paths, _, _| if dropped_picture(paths.paths()).is_some() { s.rounded(px(RADIUS_MD)).bg(alpha(primary(), 0.05)) } else { s })
            .on_drop(cx.listener(|this, paths: &gpui::ExternalPaths, _, cx| {
                this.cursor_drop_selected(paths.paths(), cx);
            }))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .gap(px(16.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .min_h_0()
                            .flex()
                            .flex_col()
                            .gap(px(12.))
                            .child(packs)
                            .child(div().id("cursorGroups").flex_1().min_h_0().overflow_y_scroll().pr(px(4.)).child(grid)),
                    )
                    .child(div().id("cursorSide").w(px(320.)).flex_none().min_h_0().overflow_y_scroll().children(panel)),
            )
            .child(
                Shell::studio_actions()
                    .flex_none()
                    .gap(px(12.))
                    .child(install)
                    .child(div().text_size(px(TEXT_SM)).text_color(muted()).child(L!("Изменено курсоров: {0} из {1}", changed, c.kinds.len())))
                    .child(div().ml_auto().max_w(px(420.)).text_size(px(TEXT_XS)).text_color(faint()).text_right().child(L!("Одновременно включён только один набор курсоров. Каждый курсор пишется во всех четырёх размерах из настроек Доты."))),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn own(id: &str) -> Source {
        Source::Own { picture: id.into(), hot: [0.1, 0.2] }
    }

    #[test]
    fn a_dropped_picture_is_told_from_a_mod() {
        let p = |n: &str| std::path::PathBuf::from(n);
        for ok in ["a.png", "Sword.PNG", "b.jpg", "c.JPEG", "d.webp", "e.BMP", "f.gif"] {
            assert_eq!(dropped_picture(&[p(ok)]), Some(p(ok)), "{ok}");
        }
        assert_eq!(dropped_picture(&[p("a.vpk"), p("Sword.PNG"), p("other.bmp")]), Some(p("Sword.PNG")));
        assert_eq!(dropped_picture(&[p("a.vpk"), p("pack.zip"), p("p.d2mm"), p("note.txt"), p("png")]), None);
        assert_eq!(dropped_picture(&[]), None);
    }

    #[test]
    fn bmp_picture_is_decoded_for_cursor() {
        let mut bmp = std::io::Cursor::new(vec![]);
        RgbaImage::from_pixel(16, 16, image::Rgba([40, 180, 90, 255]))
            .write_to(&mut bmp, image::ImageFormat::Bmp)
            .unwrap();
        let taken = take_picture(&bmp.into_inner()).unwrap();
        assert_eq!(taken.size, [16., 16.]);
        assert!(is_id(&taken.id));
    }

    #[test]
    fn the_games_own_cursor_is_no_entry() {
        let mut d = Design::new();
        with_source(&mut d, "cursor_move", Source::Pack("valve/ti9".into()));
        assert_eq!(design_json(&d), json!({ "states": { "cursor_move": { "from": "pack", "pack": "valve/ti9" } } }));
        with_source(&mut d, "cursor_move", Source::Game);
        assert!(d.is_empty());
    }

    #[test]
    fn a_broken_record_reads_back_clean() {
        let id = "a".repeat(40);
        let raw = json!({ "states": {
            "cursor_a": { "from": "own", "picture": id, "hot": [2, -1] },
            "cursor_b": { "from": "own", "picture": "short" },
            "cursor_c": { "from": "pack", "pack": "valve/ti9" },
            "cursor_d": { "from": "pack", "pack": "../x" },
            "Bad": { "from": "pack", "pack": "valve/ti9" },
        } });
        let d = clean_design(&raw);
        assert_eq!(d.len(), 2);
        assert_eq!(d["cursor_a"], Source::Own { picture: id, hot: [1., 0.] });
        assert_eq!(d["cursor_c"], Source::Pack("valve/ti9".into()));
        assert_eq!(clean_design(&design_json(&d)), d);
    }

    #[test]
    fn a_set_is_whole_when_it_covers_what_it_has() {
        let packs = vec![("valve/ti9".to_string(), vec!["cursor_a".to_string(), "cursor_b".to_string()])];
        let mut d = Design::new();
        d.insert("cursor_a".into(), Source::Pack("valve/ti9".into()));
        assert_eq!(whole_pack(&d, &packs), None);
        d.insert("cursor_b".into(), Source::Pack("valve/ti9".into()));
        assert_eq!(whole_pack(&d, &packs).as_deref(), Some("valve/ti9"));
        d.insert("cursor_c".into(), own(&"b".repeat(40)));
        assert_eq!(whole_pack(&d, &packs), None);
    }

    #[test]
    fn the_tip_is_the_opaque_pixel_nearest_the_corner() {
        let mut im = RgbaImage::new(4, 4);
        im.put_pixel(3, 3, image::Rgba([0, 0, 0, 255]));
        im.put_pixel(2, 1, image::Rgba([0, 0, 0, 255]));
        im.put_pixel(0, 0, image::Rgba([0, 0, 0, 100]));
        assert_eq!(tip_of(&im), [0.5, 0.25]);
    }

    #[test]
    fn a_wide_picture_is_fitted_in_the_middle_of_the_square() {
        assert_eq!(place(200., 100., 1.), [0., 0.25, 1., 0.5]);
        let im = draw_square(&RgbaImage::from_pixel(8, 4, image::Rgba([255, 0, 0, 255])), 32);
        assert_eq!(im.dimensions(), (32, 32));
        assert_eq!(im.get_pixel(16, 16)[3], 255);
        assert_eq!(im.get_pixel(16, 2)[3], 0);
    }

    #[test]
    fn sets_are_named_as_kinds_ts_does() {
        assert_eq!(pack_name("valve/ti9"), "TI9");
        assert_eq!(pack_name("workshop/bts3_cursor_pack"), "BTS3");
        assert_eq!(pack_name("workshop/golden_cursors"), "Golden");
        assert_eq!(pack_name("valve/cursor_pack"), "cursor_pack");
        // Kelvin sign (3 bytes) lowercases to ASCII 'k' (1 byte); must not panic on UTF-8 slice
        assert!(!pack_name("workshop/foo_cursor_pac\u{212a}").is_empty());
    }
}
