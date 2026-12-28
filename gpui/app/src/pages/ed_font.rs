//! The fonts window of the Workshop. One half is the catalog's fonts, each with its picture, put on
//! and taken off right here. The other is the user's own: the game's text, its bold weights and its
//! titles, each in a font file of theirs (mm-core looks/own_font.rs), with a line drawn with it. A
//! pick is put on at once, and the last font put on takes the place of the one before.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

use base64::Engine;
use gpui::{AnyElement, Context, FontWeight, SharedString, div, prelude::*, px};
use serde_json::{Value, json};

use super::mod_window_actions::{install_failed, install_payload};
use super::widgets::{Btn, Size, btn};
use crate::chrome::ToastKind;
use crate::data::ModCard;
use crate::icons::{ICON_FONT, ICON_FONT_FILLED, icon};
use crate::theme::*;
use crate::{L, Shell};

/// The parts in the order the core names them (own_font.rs PARTS).
const PARTS: [&str; 3] = ["text", "bold", "title"];
/// own_font.rs MAX_FONT, which the window cannot see: asked here so a huge file is not even read.
const MAX_FONT: u64 = 40 * 1024 * 1024;

/// A part's font as font:state answers it.
struct Loaded {
    file: String,
    family: Option<String>,
    russian: bool,
    bytes: Vec<u8>,
}

/// What a card shows of the font on its part.
struct Own {
    file: String,
    /// the file itself, for the titles to take the text's
    bytes: Arc<Vec<u8>>,
    russian: bool,
    /// the family and weight to draw the sample line with; None where there is no sample
    sample: Option<(SharedString, u16)>,
}

#[derive(Default)]
pub struct FontUi {
    /// the user's own half of the window, not the catalog's
    own: bool,
    /// the catalog font being put on or taken off
    moving: Option<String>,
    read: bool,
    /// bumped on every reading, so a late answer cannot put an older state back
    req: u64,
    /// None until font:state has answered
    parts: Option<[Option<Own>; 3]>,
    /// the part being changed
    busy: Option<&'static str>,
    /// what the text system was already given, by content, and whether it took it
    added: HashMap<u64, bool>,
}

impl FontUi {
    /// The window opened again. What the text system holds stays with it for the whole run, and a
    /// change still on its way keeps the window busy.
    pub(super) fn reset(&mut self) {
        *self = FontUi {
            req: self.req.wrapping_add(1),
            busy: self.busy,
            moving: self.moving.take(),
            added: std::mem::take(&mut self.added),
            ..Default::default()
        };
    }
}

/// Whether a line may be drawn with the user's family. Registered under a name the window draws
/// itself with, his file would take that font's place all over the app.
fn can_sample(family: &str) -> bool {
    ![FONT, HEAD, mono(), ICON_FONT, ICON_FONT_FILLED].iter().any(|own| own.eq_ignore_ascii_case(family.trim()))
}

fn too_big(len: u64) -> bool {
    len > MAX_FONT
}

/// The weight the file calls itself (OS/2), of the first font of a collection. The sample asks for
/// exactly that one: asked for a bolder one, Windows would embolden it, and the game does not.
fn weight_of(b: &[u8]) -> Option<u16> {
    let u16_at = |at: usize| b.get(at..at + 2).map(|v| u16::from_be_bytes([v[0], v[1]]));
    let u32_at = |at: usize| b.get(at..at + 4).map(|v| u32::from_be_bytes([v[0], v[1], v[2], v[3]]) as usize);
    let start = if b.starts_with(b"ttcf") { u32_at(12)? } else { 0 };
    let entry = (0..usize::from(u16_at(start + 4)?))
        .map(|i| start + 12 + 16 * i)
        .find(|&at| b.get(at..at + 4) == Some(b"OS/2".as_slice()))?;
    u16_at(u32_at(entry + 8)? + 4)
}

fn parse(v: &Value) -> [Option<Loaded>; 3] {
    PARTS.map(|p| {
        let on = &v["parts"][p];
        let bytes = base64::engine::general_purpose::STANDARD.decode(on["font"]["$b64"].as_str()?).ok()?;
        Some(Loaded {
            file: on["file"].as_str().unwrap_or("").to_string(),
            family: on["family"].as_str().map(str::to_string),
            russian: on["russian"] != false,
            bytes,
        })
    })
}

impl Shell {
    fn font_read(&mut self, cx: &mut Context<Self>) {
        let f = &mut self.studio.font;
        f.read = true;
        f.req = f.req.wrapping_add(1);
        let req = f.req;
        self.call("font:state", vec![], cx, move |this, r, cx| match r {
            Ok(v) => {
                // megabytes of base64: not on the window's thread
                cx.spawn(async move |this, cx| {
                    let parts = cx.background_executor().spawn(async move { parse(&v) }).await;
                    let _ = this.update(cx, |this, cx| {
                        if this.studio.font.req == req {
                            this.font_show(parts, cx);
                        }
                    });
                })
                .detach();
            }
            Err(e) => {
                if this.studio.font.req == req {
                    this.studio.font.parts = Some(Default::default());
                    this.toast(e, ToastKind::Error, cx);
                }
            }
        });
    }

    fn font_show(&mut self, parts: [Option<Loaded>; 3], cx: &mut Context<Self>) {
        let parts = parts.map(|p| {
            p.map(|l| {
                let sample = l.family.filter(|f| can_sample(f)).and_then(|family| {
                    let mut h = DefaultHasher::new();
                    l.bytes.hash(&mut h);
                    let weight = weight_of(&l.bytes).unwrap_or(400);
                    let taken = *self.studio.font.added.entry(h.finish()).or_insert_with(|| {
                        // a font the text system will not take has no sample, that is all
                        cx.text_system()
                            .add_fonts(vec![l.bytes.clone().into()])
                            .map_err(|e| log::warn!("own font sample: {e}"))
                            .is_ok()
                    });
                    taken.then(|| (SharedString::from(family), weight))
                });
                Own { file: l.file, bytes: Arc::new(l.bytes), russian: l.russian, sample }
            })
        });
        self.studio.font.parts = Some(parts);
        cx.notify();
    }

    /// The file picked, read and put on its part.
    fn font_choose(&mut self, part: &'static str, cx: &mut Context<Self>) {
        if self.studio.font.busy.is_some() {
            return;
        }
        self.studio.font.busy = Some(part);
        cx.notify();
        cx.spawn(async move |this, cx| {
            let got = cx
                .background_executor()
                .spawn(async move {
                    let path = rfd::FileDialog::new()
                        .set_title(L!("Выбрать шрифт…"))
                        .add_filter("TTF, OTF, WOFF", &["ttf", "otf", "ttc", "woff"])
                        .pick_file()?;
                    let read = || {
                        if too_big(std::fs::metadata(&path).map_err(|e| e.to_string())?.len()) {
                            return Err(L!("Шрифт больше {0} МБ", MAX_FONT / 1024 / 1024));
                        }
                        let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
                        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                        Ok::<_, String>((
                            name,
                            json!({ "$b64": base64::engine::general_purpose::STANDARD.encode(bytes) }),
                        ))
                    };
                    Some(read())
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                match got {
                    None => this.studio.font.busy = None,
                    Some(Err(e)) => {
                        this.studio.font.busy = None;
                        this.toast(e, ToastKind::Error, cx);
                    }
                    Some(Ok((name, font))) => this.font_set(part, json!(name), font, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Nulls put the game's own font back on the part.
    fn font_set(&mut self, part: &'static str, name: Value, font: Value, cx: &mut Context<Self>) {
        self.studio.font.busy = Some(part);
        let on = !font.is_null();
        self.call("font:set", vec![json!(part), name, font], cx, move |this, r, cx| {
            this.studio.font.busy = None;
            match r {
                Ok(_) => {
                    this.toast(
                        if on {
                            L!("Шрифт стоит. Перезапусти Доту")
                        } else {
                            L!("Шрифт из игры. Перезапусти Доту")
                        },
                        ToastKind::Ok,
                        cx,
                    );
                    this.load_library(cx);
                    this.font_read(cx);
                }
                Err(e) => this.toast(e, ToastKind::Error, cx),
            }
            cx.notify();
        });
        cx.notify();
    }

    /// The body text's font on the titles as well.
    fn font_same(&mut self, cx: &mut Context<Self>) {
        let own =
            self.studio.font.parts.as_ref().and_then(|p| p[0].as_ref()).map(|o| (o.file.clone(), o.bytes.clone()));
        let Some((name, bytes)) = own.filter(|_| self.studio.font.busy.is_none()) else {
            return;
        };
        self.studio.font.busy = Some("title");
        cx.notify();
        cx.spawn(async move |this, cx| {
            let font =
                cx.background_executor()
                    .spawn(async move {
                        json!({ "$b64": base64::engine::general_purpose::STANDARD.encode(bytes.as_slice()) })
                    })
                    .await;
            let _ = this.update(cx, |this, cx| this.font_set("title", json!(name), font, cx));
        })
        .detach();
    }

    /// A catalog font put on, over whichever was on before.
    fn font_put(&mut self, m: &ModCard, cx: &mut Context<Self>) {
        if self.studio.font.moving.is_some() || self.studio.font.busy.is_some() {
            return;
        }
        if !self.settings.dota_path_valid {
            self.toast(L!("Сначала укажи путь к Dota 2 в настройках"), ToastKind::Info, cx);
            return;
        }
        let name = m.name.to_string();
        self.studio.font.moving = Some(name.clone());
        self.call("mods:install", vec![install_payload(m, usize::MAX)], cx, move |this, r, cx| {
            this.studio.font.moving = None;
            match r {
                Ok(_) => {
                    this.toast(L!("Шрифт стоит. Перезапусти Доту"), ToastKind::Ok, cx);
                    this.refresh_download_counts(cx);
                    // the user's own may have just left
                    this.font_read(cx);
                }
                Err(e) => this.toast(install_failed(&name, &e), ToastKind::Error, cx),
            }
            this.load_library(cx);
            cx.notify();
        });
        cx.notify();
    }

    fn font_drop(&mut self, id: String, name: String, cx: &mut Context<Self>) {
        if self.studio.font.moving.is_some() || self.studio.font.busy.is_some() {
            return;
        }
        self.studio.font.moving = Some(name);
        self.call("mods:remove", vec![json!(id)], cx, move |this, r, cx| {
            this.studio.font.moving = None;
            match r {
                Ok(_) => this.toast(L!("Шрифт из игры. Перезапусти Доту"), ToastKind::Ok, cx),
                Err(e) => this.toast(e, ToastKind::Error, cx),
            }
            this.load_library(cx);
            cx.notify();
        });
        cx.notify();
    }

    /// One font of the catalog: its picture, its name and author, and the button.
    fn font_shelf_card(&mut self, m: &ModCard, cx: &mut Context<Self>) -> AnyElement {
        let on = self
            .installed
            .iter()
            .find(|i| i.category_id == m.cat_id && i.catalog_name == m.name.as_ref())
            .map(|i| i.id.clone());
        let f = &self.studio.font;
        let moving = f.moving.as_deref() == Some(m.name.as_ref());
        let locked = f.moving.is_some() || f.busy.is_some();
        let id = SharedString::from(format!("fontShelf-{}", m.name));
        let button = match (&on, moving) {
            (_, true) => btn(
                id,
                Btn::Plain,
                Size::Sm,
                Some("progress_activity"),
                if on.is_some() { L!("Убрать") } else { L!("Поставить") },
            )
            .opacity(0.6),
            (Some(rec), _) => {
                let (rec, name) = (rec.clone(), m.name.to_string());
                btn(id, Btn::Plain, Size::Sm, Some("close"), L!("Убрать"))
                    .when(locked, |b| b.opacity(0.45))
                    .when(!locked, |b| {
                        b.on_click(cx.listener(move |this, _, _, cx| this.font_drop(rec.clone(), name.clone(), cx)))
                    })
            }
            (None, _) => {
                let m = m.clone();
                btn(id, Btn::Primary, Size::Sm, Some("download"), L!("Поставить"))
                    .when(locked, |b| b.opacity(0.45))
                    .when(!locked, |b| b.on_click(cx.listener(move |this, _, _, cx| this.font_put(&m, cx))))
            }
        };
        let picture = self.cover_top(m.preview.as_deref(), cx);
        div()
            .min_w_0()
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(px(RADIUS_LG))
            .border_1()
            .border_color(if on.is_some() { installed() } else { border() })
            .bg(surface())
            .child(picture)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .p(px(10.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(TEXT_SM))
                                    .font_weight(FontWeight::BOLD)
                                    .child(m.name.clone()),
                            )
                            .when(!m.author.is_empty(), |d| {
                                d.child(
                                    div().truncate().text_size(px(TEXT_XS)).text_color(muted()).child(m.author.clone()),
                                )
                            }),
                    )
                    .child(div().flex_none().child(button)),
            )
            .into_any_element()
    }

    /// The catalog's fonts, as its site has them.
    fn font_shelf(&mut self, inner_w: f32, cx: &mut Context<Self>) -> AnyElement {
        let mods = self.catalog.category("fonts").map(|c| c.mods.clone()).unwrap_or_default();
        if mods.is_empty() {
            return div()
                .py(px(28.))
                .flex()
                .justify_center()
                .text_size(px(TEXT_SM))
                .text_color(muted())
                .child(L!("Каталог ещё не загрузился"))
                .into_any_element();
        }
        let mut grid = div().grid().grid_cols(((inner_w / 250.).floor() as u16).clamp(1, 4)).gap(px(10.)).pr(px(4.));
        for m in &mods {
            grid = grid.child(self.font_shelf_card(m, cx));
        }
        div().id("fontShelf").max_h(px(430.)).overflow_y_scroll().child(grid).into_any_element()
    }

    fn font_card(&self, n: usize, title: String, hint: String, cx: &mut Context<Self>) -> AnyElement {
        let part = PARTS[n];
        let f = &self.studio.font;
        let own = f.parts.as_ref().and_then(|p| p[n].as_ref());
        let has = own.is_some();
        // with no font of its own the bold text takes the body's, when that one is picked
        let of_body = part == "bold" && f.parts.as_ref().is_some_and(|p| p[0].is_some());
        // until the state is here, and while anything is being changed
        let locked = f.parts.is_none() || f.busy.is_some() || f.moving.is_some();
        let same = part == "title"
            && f.parts.as_ref().and_then(|p| p[0].as_ref()).is_some_and(|t| own.is_none_or(|o| o.bytes != t.bytes));
        let pick = if f.busy == Some(part) {
            Shell::studio_busy_btn(SharedString::from(format!("fontPick-{part}")), L!("Выбрать шрифт…"))
        } else {
            btn(
                SharedString::from(format!("fontPick-{part}")),
                Btn::Primary,
                Size::Md,
                Some("font_download"),
                L!("Выбрать шрифт…"),
            )
            .when(locked, |b| b.opacity(0.45))
            .when(!locked, |b| b.on_click(cx.listener(move |this, _, _, cx| this.font_choose(part, cx))))
        };
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .p(px(14.))
            .rounded(px(RADIUS_MD))
            .border_1()
            .border_color(if has { mix(primary(), 0.55, border()) } else { border() })
            .bg(surface())
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_baseline()
                    .gap(px(8.))
                    .child(div().font_family(HEAD).font_weight(FontWeight::BOLD).text_size(px(TEXT_MD)).child(title))
                    .child(div().text_size(px(TEXT_XS)).text_color(muted()).child(hint)),
            )
            .child(
                div().w_full().truncate().text_size(px(TEXT_SM)).text_color(if has { text() } else { faint() }).child(
                    match own {
                        Some(o) => o.file.clone(),
                        None if of_body => L!("Как основной"),
                        None => L!("Как в игре"),
                    },
                ),
            )
            .when_some(own.and_then(|o| o.sample.clone()), |d, (family, weight)| {
                d.child(
                    div()
                        .font_family(family)
                        .font_weight(FontWeight(f32::from(weight)))
                        .text_size(px(20.))
                        .line_height(px(30.))
                        .child(L!("Рошан убит! 12:45 Desolator")),
                )
            })
            .when(own.is_some_and(|o| !o.russian), |d| {
                d.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .text_size(px(TEXT_SM))
                        .text_color(danger())
                        .child(icon("warning", 16.))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(L!("В этом шрифте нет русских букв: Дота возьмёт для них другой")),
                        ),
                )
            })
            .child(
                Shell::studio_actions()
                    .child(pick)
                    .when(same, |d| {
                        d.child(
                            btn("fontSame", Btn::Plain, Size::Md, Some("content_copy"), L!("Как основной"))
                                .when(locked, |b| b.opacity(0.45))
                                .when(!locked, |b| b.on_click(cx.listener(|this, _, _, cx| this.font_same(cx)))),
                        )
                    })
                    .when(has, |d| {
                        d.child(
                            btn(
                                SharedString::from(format!("fontBack-{part}")),
                                Btn::Ghost,
                                Size::Md,
                                Some("restart_alt"),
                                L!("Как в игре"),
                            )
                            .when(locked, |b| b.opacity(0.45))
                            .when(!locked, |b| {
                                b.on_click(
                                    cx.listener(move |this, _, _, cx| {
                                        this.font_set(part, Value::Null, Value::Null, cx)
                                    }),
                                )
                            }),
                        )
                    }),
            )
            .into_any_element()
    }

    pub fn studio_font_body(&mut self, inner_w: f32, cx: &mut Context<Self>) -> AnyElement {
        if !self.studio.font.read {
            self.font_read(cx);
        }
        let on_own = self.studio.font.own;
        let half = |id: &'static str, own: bool, label: String, cx: &mut Context<Self>| {
            Shell::studio_style_btn(id.into(), on_own == own, label, None).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.studio.font.own = own;
                    cx.notify();
                },
            ))
        };
        let halves = div().flex().gap(px(8.)).child(half("fontShelfTab", false, L!("Библиотека"), cx)).child(half(
            "fontOwnTab",
            true,
            L!("Из своего файла"),
            cx,
        ));
        let body = div().flex().flex_col().gap(px(12.)).child(halves);
        if !on_own {
            let shelf = self.font_shelf(inner_w, cx);
            return body
                .child(shelf)
                .child(Shell::studio_note(L!("Шрифт видишь только ты. Одновременно стоит один: новый занимает место прежнего. Чтобы он появился, перезапусти Доту.")))
                .into_any_element();
        }
        body
            .child(self.font_card(0, L!("Основной текст"), L!("Описания, чат, интерфейс"), cx))
            .child(self.font_card(1, L!("Жирный текст"), L!("Не выбран — берётся основной"), cx))
            .child(self.font_card(2, L!("Заголовки"), L!("Имена героев, названия"), cx))
            .child(Shell::studio_note(L!("Шрифт видишь только ты. Одновременно стоит один: этот займёт место шрифта из библиотеки. Толщину и высоту строк приложение подгоняет под шрифт Доты. Чтобы изменения появились, перезапусти Доту.")))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_apps_own_families_are_never_given_to_the_text_system_again() {
        for own in ["Inter", "inter", " Exo 2 ", "Material Symbols Rounded"] {
            assert!(!can_sample(own), "{own}");
        }
        assert!(can_sample("Comic Sans MS") && can_sample("Inter Tight"));
    }

    #[test]
    fn a_font_over_the_limit_is_refused_before_it_is_read() {
        assert!(!too_big(MAX_FONT));
        assert!(too_big(MAX_FONT + 1));
    }

    #[test]
    fn the_sample_takes_the_weight_written_in_the_file() {
        let real = include_bytes!("../../assets/fonts/Exo2-ExtraBold.ttf");
        assert_eq!(weight_of(real), Some(800));
        assert_eq!(weight_of(include_bytes!("../../assets/fonts/Inter-Regular.ttf")), Some(400));
        for n in 0..64 {
            assert_eq!(weight_of(&real[..n]), None);
        }
    }

    #[test]
    fn the_state_is_read_part_by_part() {
        let v = json!({ "parts": { "text": null, "bold": { "file": "b.ttf", "family": "B", "russian": false, "font": { "$b64": "AAEC" } }, "title": null } });
        let [text, bold, title] = parse(&v);
        assert!(text.is_none() && title.is_none());
        let bold = bold.unwrap();
        assert_eq!(
            (bold.file.as_str(), bold.family.as_deref(), bold.russian, bold.bytes),
            ("b.ttf", Some("B"), false, vec![0, 1, 2])
        );
    }
}
